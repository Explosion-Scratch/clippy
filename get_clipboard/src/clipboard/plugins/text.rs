use std::fs;

use anyhow::{Result, anyhow};
use regex::Regex;
use serde_json::json;
use std::sync::LazyLock;

static COLOR_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})|(rgb|hsl)a?\s*\([\d\s.,%/a-z-]+\))$",
    )
    .ok()
});

use crate::clipboard::snapshot::ClipboardSnapshot;
use crate::clipboard::snapshot::{FileOutput, truncate_summary};
use crate::data::model::EntryKind;
use crate::util::text::collapse_whitespace;

use super::{
    ClipboardJsonFormat, ClipboardPlugin, DisplayContent, PluginCapture, PluginContext,
    PluginImport,
};

pub static TEXT_PLUGIN: &TextPlugin = &TextPlugin;

pub struct TextPlugin;

impl ClipboardPlugin for TextPlugin {
    fn id(&self) -> &'static str {
        "text"
    }

    fn kind(&self) -> &'static str {
        "text"
    }

    fn priority(&self) -> u8 {
        2
    }

    fn get_preview_format_order(&self) -> u8 {
        3
    }

    fn entry_kind(&self) -> EntryKind {
        EntryKind::Text
    }

    fn matches(&self, snapshot: &ClipboardSnapshot) -> bool {
        snapshot
            .text
            .as_ref()
            .map(|text| !text.is_empty())
            .unwrap_or(false)
    }

    fn capture(&self, snapshot: &ClipboardSnapshot) -> Option<PluginCapture> {
        let text = snapshot.text.as_ref()?;
        if text.is_empty() {
            return None;
        }

        let files = vec![FileOutput {
            filename: "text__content.txt".to_string(),
            bytes: text.clone().into_bytes(),
        }];

        Some(PluginCapture {
            plugin_id: self.id(),
            kind: self.kind(),
            entry_kind: self.entry_kind(),
            priority: self.priority(),
            summary: Some(truncate_summary(text)),
            files,
            metadata: json!({
                "length": text.chars().count(),
            }),
            byte_size: text.len() as u64,
            sources: Vec::new(),
        })
    }

    fn to_clipboard_items(
        &self,
        ctx: &PluginContext<'_>,
    ) -> Result<Vec<crate::clipboard::mac::ClipboardContent>> {
        let text = read_text(ctx)?;
        Ok(vec![crate::clipboard::mac::ClipboardContent::Text(text)])
    }

    fn display_content(&self, ctx: &PluginContext<'_>) -> Result<DisplayContent> {
        read_text(ctx).map(DisplayContent::Text)
    }

    fn export_json(&self, ctx: &PluginContext<'_>) -> Result<serde_json::Value> {
        read_text(ctx).map(serde_json::Value::String)
    }

    fn import_json(&self, format: &ClipboardJsonFormat) -> Result<PluginImport> {
        let text = format
            .data
            .as_str()
            .map(|value| value.to_string())
            .ok_or_else(|| anyhow!("text plugin expects string data"))?;

        let files = vec![FileOutput {
            filename: "text__content.txt".to_string(),
            bytes: text.clone().into_bytes(),
        }];

        let mut capture = PluginCapture {
            plugin_id: self.id(),
            kind: self.kind(),
            entry_kind: self.entry_kind(),
            priority: self.priority(),
            summary: Some(truncate_summary(&text)),
            files,
            metadata: json!({
                "length": text.chars().count(),
            }),
            byte_size: text.len() as u64,
            sources: Vec::new(),
        };
        capture.finalize_metadata();

        Ok(PluginImport {
            capture,
            clipboard_contents: vec![crate::clipboard::mac::ClipboardContent::Text(text)],
        })
    }

    fn detail_log(&self, ctx: &PluginContext<'_>) -> Result<Vec<(String, String)>> {
        let length = read_text(ctx)?.chars().count();
        Ok(vec![
            ("kind".into(), self.kind().into()),
            ("length".into(), length.to_string()),
        ])
    }

    fn get_summary(&self, is_tty: bool, ctx: &PluginContext<'_>) -> Option<String> {
        if is_tty {
            ctx.metadata.summary.clone()
        } else {
            read_text(ctx).ok().map(|text| {
                let head: String = text.chars().take(4000).collect();
                collapse_whitespace(&head)
            })
        }
    }

    fn get_preview_data(&self, ctx: &PluginContext<'_>) -> Result<serde_json::Value> {
        let text_content = read_text(ctx)?;
        let trimmed = text_content.trim();
        let is_svg = trimmed.starts_with("<svg") && trimmed.ends_with("</svg>");

        let is_color = COLOR_RE.as_ref().is_some_and(|re| re.is_match(trimmed));

        // Laying out megabytes of text would freeze the preview.
        let (shown, is_truncated) = clip_preview(&text_content);
        let content = if is_svg {
            text_content.clone()
        } else {
            html_escape::encode_text(shown).to_string()
        };

        let is_url = !is_svg
            && !is_color
            && (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
            && !trimmed.contains(char::is_whitespace);

        let mut result = json!({
            "content": content,
            "raw_text": text_content,
            "is_truncated": is_truncated && !is_svg,
            "is_svg": is_svg,
            "is_color": is_color,
            "color_value": if is_color { trimmed } else { "" },
            "is_url": is_url,
            "url": if is_url { trimmed } else { "" }
        });

        if is_url {
            if let Ok(url) = url::Url::parse(trimmed) {
                if let Some(preview) = crate::website_fetcher::fetch_website_data(&url) {
                    if let Some(obj) = result.as_object_mut() {
                        obj.insert(
                            "link_preview".to_string(),
                            json!({
                                "title": preview.title,
                                "description": preview.description,
                                "image": preview.image,
                                "favicon": preview.favicon,
                                "url": trimmed
                            }),
                        );
                    }
                }
            }
        }

        Ok(result)
    }
}

fn read_text(ctx: &PluginContext<'_>) -> Result<String> {
    if let Some(file) = ctx.stored_files.first() {
        return file.read_string();
    }
    let fallback = ctx.item_dir.join(&ctx.metadata.content_filename);
    if fallback.exists() {
        return fs::read_to_string(&fallback)
            .map_err(|err| anyhow!("Failed to read {}: {err}", fallback.display()));
    }
    Err(anyhow!("text content not available"))
}

fn clip_preview(text: &str) -> (&str, bool) {
    const MAX_PREVIEW_CHARS: usize = 100_000;
    match text.char_indices().nth(MAX_PREVIEW_CHARS) {
        Some((end, _)) => (&text[..end], true),
        None => (text, false),
    }
}
