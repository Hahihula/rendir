//! Plain-text helpers: HTML → text, excerpts, word counts.
//!
//! Text is derived from the *rendered* HTML (not the markdown source) so that
//! custom components, which expand into HTML, contribute their text too.

/// Tags whose boundaries separate words (block-level / line-breaking).
const BLOCK_TAGS: &[&str] = &[
    "address", "article", "aside", "blockquote", "br", "dd", "details", "div", "dl", "dt",
    "figcaption", "figure", "footer", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hr", "img",
    "li", "main", "nav", "ol", "p", "pre", "section", "summary", "table", "tbody", "td", "tfoot",
    "th", "thead", "tr", "ul",
];

/// Tags whose content is never visible text.
const SKIP_CONTENT_TAGS: &[&str] = &["script", "style", "template"];

/// Convert an HTML fragment to whitespace-normalised plain text.
///
/// Block-level tag boundaries become spaces (so `<p>a</p><p>b</p>` → `a b`),
/// inline tags vanish without splitting words (`f<em>o</em>o` → `foo`),
/// `<script>`/`<style>`/`<template>` contents are dropped and common entities
/// are decoded.
pub fn html_to_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    let mut skip_until: Option<String> = None;

    while let Some(lt) = rest.find('<') {
        if skip_until.is_none() {
            push_decoded(&mut out, &rest[..lt]);
        }
        let after = &rest[lt + 1..];
        let Some(gt) = after.find('>') else {
            // Unterminated tag: treat the rest as text.
            if skip_until.is_none() {
                push_decoded(&mut out, &rest[lt..]);
            }
            rest = "";
            break;
        };
        let tag = &after[..gt];
        rest = &after[gt + 1..];

        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();

        if let Some(until) = &skip_until {
            if closing && &name == until {
                skip_until = None;
            }
            continue;
        }
        if !closing && SKIP_CONTENT_TAGS.contains(&name.as_str()) && !tag.ends_with('/') {
            skip_until = Some(name);
            continue;
        }
        if BLOCK_TAGS.contains(&name.as_str()) {
            out.push(' ');
        }
    }
    if skip_until.is_none() {
        push_decoded(&mut out, rest);
    }

    collapse_whitespace(&out)
}

/// Excerpt: the first `max_chars` characters of `text`, cut at a word
/// boundary, with `…` appended when truncated.
pub fn excerpt(text: &str, max_chars: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let cut: String = text.chars().take(max_chars).collect();
    // If the limit falls exactly on a word boundary, keep the whole last word.
    let next_is_space = text.chars().nth(max_chars).is_some_and(char::is_whitespace);
    let cut = match cut.rfind(char::is_whitespace) {
        _ if next_is_space => cut.as_str(),
        Some(i) if i > 0 => &cut[..i],
        _ => cut.as_str(),
    };
    format!("{}…", cut.trim_end_matches(|c: char| c.is_whitespace() || ",.;:".contains(c)))
}

/// Number of whitespace-separated words.
pub fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn push_decoded(out: &mut String, s: &str) {
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        match after.find(';').filter(|&semi| semi <= 10) {
            Some(semi) => {
                let entity = &after[..=semi];
                match decode_entity(entity) {
                    Some(decoded) => out.push_str(&decoded),
                    None => out.push_str(entity),
                }
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
}

/// Decode a single `&…;` entity; `None` if unknown.
pub fn decode_entity(entity: &str) -> Option<String> {
    let named = match entity {
        "&amp;" => Some('&'),
        "&lt;" => Some('<'),
        "&gt;" => Some('>'),
        "&quot;" => Some('"'),
        "&apos;" | "&#39;" => Some('\''),
        "&nbsp;" => Some(' '),
        _ => None,
    };
    if let Some(c) = named {
        return Some(c.to_string());
    }
    let num = entity.strip_prefix("&#")?.strip_suffix(';')?;
    let code = match num.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => num.parse().ok()?,
    };
    char::from_u32(code).map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_first_word_after_tag() {
        // Regression: the old heuristic dropped "Point" and leaked "</p>".
        let html = "<p>Point it at a directory</p>\n<ul>\n<li>Code: x</li>\n</ul>\n";
        assert_eq!(html_to_text(html), "Point it at a directory Code: x");
    }

    #[test]
    fn inline_tags_do_not_split_words() {
        assert_eq!(html_to_text("<p>f<em>o</em>o <a href=\"#\">bar</a></p>"), "foo bar");
    }

    #[test]
    fn block_tags_separate_words() {
        assert_eq!(html_to_text("<p>a</p><p>b</p><h2>c</h2>"), "a b c");
    }

    #[test]
    fn skips_script_and_style() {
        assert_eq!(
            html_to_text("<p>a</p><script>var x = '<p>';</script><style>p{}</style><p>b</p>"),
            "a b"
        );
    }

    #[test]
    fn decodes_entities() {
        assert_eq!(html_to_text("<p>a &amp; b &lt;c&gt; &#x41;&#66; &unknown; R&D</p>"), "a & b <c> AB &unknown; R&D");
    }

    #[test]
    fn excerpt_cuts_at_word_boundary() {
        assert_eq!(excerpt("short text", 150), "short text");
        assert_eq!(excerpt("one two three four", 9), "one two…");
        assert_eq!(excerpt("one, two three", 5), "one…");
    }

    #[test]
    fn excerpt_handles_multibyte() {
        assert_eq!(excerpt("ahoj světe jak se máš", 10), "ahoj světe…");
    }

    #[test]
    fn counts_words() {
        assert_eq!(word_count(" a  b\nc "), 3);
    }
}
