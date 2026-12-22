use html_escape::decode_html_entities;
use parking_lot::Mutex;
use regex::Regex;
use std::collections::HashMap;
use std::io::Read;
use std::sync::LazyLock;
use std::time::Duration;
use url::{Host, Url};

const TIMEOUT: Duration = Duration::from_millis(2_500);
/// The metadata is in the document head; the rest is not needed.
const MAX_BODY_BYTES: u64 = 512 * 1024;
const MAX_CACHED_PAGES: usize = 200;

/// What a link preview shows. Missing values are empty.
#[derive(Debug, Clone, Default)]
pub struct WebsiteData {
    pub title: String,
    pub description: String,
    pub favicon: String,
    pub image: String,
}

#[derive(Debug, Default)]
struct RawMeta {
    title: Option<String>,
    description: Option<String>,
    og: HashMap<String, String>,
    twitter: HashMap<String, String>,
    links: HashMap<String, String>,
    other: HashMap<String, String>,
}

/// Finds the elements that describe the page. Comments, scripts, styles and
/// images are matched first, because they may contain text that looks the same.
static ELEMENT_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?isx)
        <!--.*?-->
        | <script\b.*?</script\s*>
        | <style\b.*?</style\s*>
        | <svg\b.*?</svg\s*>
        | <title\b[^>]*>(?<title>.*?)</title\s*>
        | <(?<name>meta|link)\b(?<attributes>(?:"[^"]*"|'[^']*'|[^'">])*)>"#,
    )
    .ok()
});

static ATTRIBUTE_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"([a-zA-Z][\w:-]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#).ok()
});

fn attributes(source: &str) -> HashMap<String, String> {
    let Some(regex) = ATTRIBUTE_RE.as_ref() else {
        return HashMap::new();
    };
    regex
        .captures_iter(source)
        .filter_map(|found| {
            let name = found.get(1)?.as_str().to_ascii_lowercase();
            let value = (2..=4).find_map(|group| found.get(group))?.as_str();
            Some((name, decode_html_entities(value).into_owned()))
        })
        .collect()
}

fn extract_raw_meta(page: &str, base_url: &Url) -> RawMeta {
    let mut meta = RawMeta::default();
    let Some(regex) = ELEMENT_RE.as_ref() else {
        return meta;
    };
    for element in regex.captures_iter(page) {
        if let Some(title) = element.name("title") {
            meta.title
                .get_or_insert_with(|| decode_html_entities(title.as_str()).trim().to_string());
            continue;
        }
        let (Some(name), Some(source)) = (element.name("name"), element.name("attributes")) else {
            continue;
        };
        let mut attributes = attributes(source.as_str());
        if name.as_str().eq_ignore_ascii_case("link") {
            if let (Some(rel), Some(href)) = (attributes.remove("rel"), attributes.get("href")) {
                let resolved = base_url
                    .join(href)
                    .map_or_else(|_| href.clone(), |url| url.to_string());
                meta.links.insert(rel, resolved);
            }
            continue;
        }
        let property = attributes
            .remove("property")
            .or_else(|| attributes.remove("name"));
        let content = attributes
            .remove("content")
            .or_else(|| attributes.remove("value"));
        let (Some(property), Some(content)) = (property, content) else {
            continue;
        };
        match property.split_once(':') {
            Some(("og", name)) => meta.og.insert(name.to_string(), content),
            Some(("twitter", name)) => meta.twitter.insert(name.to_string(), content),
            _ if property == "description" => meta.description.replace(content),
            _ => meta.other.insert(property, content),
        };
    }
    meta
}

fn parse_meta(meta: RawMeta, base_url: &Url) -> WebsiteData {
    let image = [
        meta.og.get("image"),
        meta.twitter.get("image:src"),
        meta.twitter.get("image"),
        meta.other.get("image"),
    ];
    let icon = [
        "icon",
        "shortcut icon",
        "favicon",
        "alternate icon",
        "apple-touch-icon",
    ]
    .map(|name| meta.links.get(name));
    let title = [
        meta.title.as_ref(),
        meta.og.get("title"),
        meta.twitter.get("title"),
        meta.og.get("site_name"),
    ];
    let description = [
        meta.description.as_ref(),
        meta.og.get("description"),
        meta.twitter.get("description"),
    ];
    let first = |candidates: &[Option<&String>]| {
        candidates
            .iter()
            .flatten()
            .map(|value| value.trim())
            .find(|value| !value.is_empty())
            .unwrap_or_default()
            .to_string()
    };
    WebsiteData {
        title: first(&title),
        description: first(&description),
        favicon: web_url(&first(&icon), base_url),
        image: web_url(&first(&image), base_url),
    }
}

/// Absolute http(s) URL that is safe inside a quoted CSS `url()`.
fn web_url(value: &str, base_url: &Url) -> String {
    if value.is_empty() {
        return String::new();
    }
    match base_url.join(value) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => url
            .as_str()
            .replace('\'', "%27")
            .replace('(', "%28")
            .replace(')', "%29"),
        _ => String::new(),
    }
}

/// Previews must not reach into the local network.
fn is_public(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => {
            name.contains('.') && !name.ends_with(".local") && !name.ends_with(".localhost")
        }
        Some(Host::Ipv4(ip)) => {
            !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified())
        }
        Some(Host::Ipv6(_)) | None => false,
    }
}

/// Fetch title, description and images of a page. Results, including failures,
/// are remembered so browsing the history does not repeat requests.
pub fn fetch_website_data(url: &Url) -> Option<WebsiteData> {
    static CACHE: LazyLock<Mutex<HashMap<String, Option<WebsiteData>>>> =
        LazyLock::new(Mutex::default);

    if let Some(cached) = CACHE.lock().get(url.as_str()) {
        return cached.clone();
    }
    let data = if is_public(url) {
        request_website_data(url)
    } else {
        None
    };
    let mut cache = CACHE.lock();
    if cache.len() >= MAX_CACHED_PAGES {
        cache.clear();
    }
    cache.insert(url.to_string(), data.clone());
    data
}

fn request_website_data(url: &Url) -> Option<WebsiteData> {
    let response = ureq::AgentBuilder::new()
        .timeout(TIMEOUT)
        .build()
        .get(url.as_str())
        .set("User-Agent", "Mozilla/5.0 (Macintosh) Clippy link preview")
        .call()
        .ok()?;
    if !response.content_type().contains("html") {
        return None;
    }
    let mut body = Vec::new();
    // A page that is cut off by the timeout may still contain the metadata.
    let _ = response
        .into_reader()
        .take(MAX_BODY_BYTES)
        .read_to_end(&mut body);
    let page = String::from_utf8_lossy(&body);
    let data = parse_meta(extract_raw_meta(&page, url), url);
    (!data.title.is_empty()).then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_page_metadata() {
        let url = Url::parse("https://example.com/post/1").unwrap();
        let page = r#"<!-- <title>Old</title> --><script>"<title>No</title>"</script>
            <TITLE> Q&amp;A </TITLE><meta property="og:image" content="/cover's.png">
            <meta content='a > b' name=description /><svg><title>Icon</title></svg>
            <link rel="icon" href="javascript:alert(1)">"#;
        let data = parse_meta(extract_raw_meta(page, &url), &url);
        assert_eq!(data.title, "Q&A");
        assert_eq!(data.description, "a > b");
        assert_eq!(data.image, "https://example.com/cover%27s.png");
        assert_eq!(data.favicon, "");
    }

    #[test]
    fn local_addresses_are_not_requested() {
        let is_public = |url| is_public(&Url::parse(url).unwrap());
        assert!(is_public("https://example.com"));
        for url in [
            "http://localhost:3016",
            "http://192.168.1.1",
            "http://router.local",
            "http://[::1]/",
        ] {
            assert!(!is_public(url), "{url}");
        }
    }
}
