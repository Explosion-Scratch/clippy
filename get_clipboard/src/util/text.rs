//! Text helpers: extracting readable text from markup and fitting text to a
//! terminal row.

use unicode_width::UnicodeWidthChar;

/// Readable text of an HTML fragment: tags, comments, styles and scripts are
/// dropped and entities decoded.
pub fn strip_html(html: &str) -> String {
    let mut text = String::with_capacity(html.len() / 2);
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        push_html_text(&mut text, &rest[..start]);
        rest = &rest[start..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let is_tag = rest[1..]
            .starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!' || c == '?');
        if !is_tag {
            text.push('<');
            rest = &rest[1..];
            continue;
        }
        let Some(end) = rest.find('>') else {
            rest = "";
            break;
        };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        for hidden in ["style", "script", "head"] {
            let opens = tag
                .get(..hidden.len())
                .is_some_and(|name| name.eq_ignore_ascii_case(hidden))
                && !tag[hidden.len()..].starts_with(|c: char| c.is_ascii_alphanumeric());
            if opens {
                rest = skip_element(rest, hidden);
                break;
            }
        }
        if !is_inline_tag(tag) {
            text.push('\n');
        }
    }
    push_html_text(&mut text, rest);
    tidy_lines(&html_escape::decode_html_entities(&text))
}

/// Line breaks in HTML source are ordinary spaces.
fn push_html_text(text: &mut String, source: &str) {
    text.extend(source.chars().map(|c| match c {
        '\n' | '\r' => ' ',
        c => c,
    }));
}

/// Collapse spaces within lines and drop empty lines.
fn tidy_lines(text: &str) -> String {
    text.lines()
        .map(collapse_whitespace)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Inline tags do not separate words: `<b>bo</b>ld` reads "bold".
fn is_inline_tag(tag: &str) -> bool {
    const INLINE: [&str; 14] = [
        "a", "b", "code", "em", "font", "i", "mark", "s", "small", "span", "strong", "sub", "sup",
        "u",
    ];
    let name = tag
        .trim_start_matches('/')
        .split(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap_or("");
    INLINE
        .iter()
        .any(|inline| name.eq_ignore_ascii_case(inline))
}

fn skip_element<'a>(rest: &'a str, name: &str) -> &'a str {
    let mut from = 0;
    while let Some(found) = rest[from..].find("</") {
        let close = from + found + 2;
        let matches = rest
            .get(close..close + name.len())
            .is_some_and(|tag| tag.eq_ignore_ascii_case(name));
        if matches {
            return rest[close..]
                .find('>')
                .map_or("", |end| &rest[close + end + 1..]);
        }
        from = close;
    }
    rest
}

/// Readable text of an RTF document. Formatting groups are dropped.
pub fn strip_rtf(rtf: &str) -> String {
    const HIDDEN: [&str; 9] = [
        "fonttbl",
        "colortbl",
        "stylesheet",
        "info",
        "pict",
        "object",
        "header",
        "footer",
        "listtable",
    ];
    let mut text = String::new();
    // Whether each open group is hidden.
    let mut groups = vec![false];
    let mut skip_fallback = false;
    let mut chars = rtf.chars().peekable();
    while let Some(ch) = chars.next() {
        let hidden = groups.last().copied().unwrap_or(false);
        match ch {
            '{' => groups.push(hidden),
            '}' => {
                groups.pop();
            }
            '\r' | '\n' => {}
            '\\' => match chars.peek().copied() {
                Some('\'') => {
                    chars.next();
                    let hex: String = chars.by_ref().take(2).collect();
                    if !hidden
                        && !skip_fallback
                        && let Ok(byte) = u8::from_str_radix(&hex, 16)
                    {
                        text.push(char::from(byte));
                    }
                    skip_fallback = false;
                }
                Some('*') => {
                    chars.next();
                    if let Some(group) = groups.last_mut() {
                        *group = true;
                    }
                }
                Some(c) if c.is_ascii_alphabetic() => {
                    let mut word = String::new();
                    while let Some(c) = chars.next_if(char::is_ascii_alphabetic) {
                        word.push(c);
                    }
                    let mut number = String::new();
                    while let Some(c) = chars.next_if(|c| c.is_ascii_digit() || *c == '-') {
                        number.push(c);
                    }
                    chars.next_if_eq(&' ');
                    if HIDDEN.contains(&word.as_str()) {
                        if let Some(group) = groups.last_mut() {
                            *group = true;
                        }
                    } else if !hidden {
                        match word.as_str() {
                            "par" | "line" | "row" => text.push('\n'),
                            "tab" | "cell" => text.push(' '),
                            "u" => {
                                let code = number.parse::<i32>().unwrap_or(0);
                                let code = if code < 0 { code + 65536 } else { code };
                                if let Some(c) = u32::try_from(code).ok().and_then(char::from_u32) {
                                    text.push(c);
                                }
                                skip_fallback = true;
                            }
                            _ => {}
                        }
                    }
                }
                Some(c) => {
                    chars.next();
                    if !hidden {
                        text.push(if matches!(c, '\\' | '{' | '}') {
                            c
                        } else {
                            ' '
                        });
                    }
                }
                None => {}
            },
            _ if skip_fallback => skip_fallback = false,
            _ if !hidden => text.push(ch),
            _ => {}
        }
    }
    tidy_lines(&text)
}

/// Turn any text into a single line without control characters.
pub fn collapse_whitespace(input: &str) -> String {
    let mut line = String::with_capacity(input.len());
    for word in input.split(|c: char| c.is_whitespace() || c.is_control()) {
        if word.is_empty() {
            continue;
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    line
}

/// Single line of at most `max_chars` characters.
pub fn clip_chars(input: &str, max_chars: usize) -> String {
    // Enough input for the result, without scanning a huge clipboard item.
    let head: String = input
        .trim_start()
        .chars()
        .take(max_chars * 4 + 64)
        .collect();
    let line = collapse_whitespace(&head);
    if line.chars().count() <= max_chars {
        return line;
    }
    let mut clipped: String = line.chars().take(max_chars.saturating_sub(1)).collect();
    clipped.push('…');
    clipped
}

/// Single line that occupies at most `max_width` terminal columns.
pub fn fit_width(input: &str, max_width: usize) -> String {
    let head: String = input
        .trim_start()
        .chars()
        .take(max_width * 4 + 64)
        .collect();
    let line = collapse_whitespace(&head);
    let mut fitted = String::new();
    let mut width = 0;
    // Length and width of the longest prefix that leaves room for the ellipsis.
    let mut cut = 0;
    for ch in line.chars() {
        let char_width = display_char_width(ch);
        if width + char_width > max_width {
            fitted.truncate(cut);
            if max_width > 0 {
                fitted.push('…');
            }
            return fitted;
        }
        fitted.push(ch);
        width += char_width;
        if width < max_width {
            cut = fitted.len();
        }
    }
    fitted
}

/// Terminals disagree about the width of emoji sequences, so every character
/// that may be drawn wide counts as wide; a row then never wraps.
fn display_char_width(ch: char) -> usize {
    match ch {
        '\u{2600}'..='\u{27BF}' | '\u{2B00}'..='\u{2BFF}' | '\u{1F000}'..='\u{1FAFF}' => 2,
        _ => ch.width().unwrap_or(0),
    }
}

pub fn display_width(input: &str) -> usize {
    input.chars().map(display_char_width).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_html_markup() {
        let html = "<head><style>p { color: red }</style></head><p class=\"x\">Fi<b>sh</b> &amp; chips</p><!-- no --> 1 < 2";
        assert_eq!(strip_html(html), "Fish & chips\n1 < 2");
    }

    #[test]
    fn strips_rtf_markup() {
        let rtf = r"{\rtf1\ansi{\fonttbl{\f0 Helvetica;}}\f0\fs24 Hello \b world\par caf\'e9}";
        assert_eq!(strip_rtf(rtf), "Hello world\ncafé");
    }

    #[test]
    fn rows_never_exceed_the_terminal_width() {
        for input in [
            "plain text that is long",
            "日本語のテキスト",
            "a\tb\nc\u{1b}[31m",
            "👩‍💻 emoji ☕️ row",
        ] {
            for width in 0..20 {
                let row = fit_width(input, width);
                assert!(
                    display_width(&row) <= width,
                    "{row:?} is wider than {width}"
                );
                assert!(!row.chars().any(char::is_control));
            }
        }
    }
}
