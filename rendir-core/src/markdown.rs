use crate::components::{Component, ComponentRegistry};
use crate::types::ContentItem;
use pulldown_cmark::{Options, Parser, html};
use regex::Regex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Process markdown to recognize custom components
fn process_components(content: &str, registry: &ComponentRegistry) -> String {
    let opening_tag_regex = Regex::new(r"<([A-Z][A-Za-z0-9]+)(\s+[^>]*)?(?:/>|>)").unwrap();
    let attr_regex = Regex::new(r#"([a-zA-Z0-9_-]+)="([^"]*)""#).unwrap();
    let md_attr_regex =
        Regex::new(r#"([a-zA-Z0-9_-]+)="([^"]*)"|([a-zA-Z0-9_-]+)=([^"\s]+)"#).unwrap();

    let mut result = content.to_string();
    let mut replacements = Vec::new();

    // Find all opening tags
    for cap in opening_tag_regex.captures_iter(content) {
        let component_name = &cap[1];
        let attrs_str = cap.get(2).map_or("", |m| m.as_str());
        let full_match = cap.get(0).unwrap();

        // Check if this is a self-closing tag
        if full_match.as_str().ends_with("/>") {
            // Self-closing component
            // Parse attributes
            let mut attributes = HashMap::new();
            for attr_match in attr_regex.captures_iter(attrs_str) {
                attributes.insert(attr_match[1].to_string(), attr_match[2].to_string());
            }

            let component = Component {
                name: component_name.to_string(),
                attributes,
                content: None,
            };

            if registry.has_component(component_name) {
                replacements.push((
                    full_match.start(),
                    full_match.end(),
                    registry.render(&component),
                ));
            }
        } else {
            // Opening tag, now look for the matching closing tag
            let closing_tag = format!("</{}>", component_name);
            if let Some(end_pos) = result[full_match.end()..].find(&closing_tag) {
                let content_end = full_match.end() + end_pos;
                let component_content = &result[full_match.end()..content_end];

                // Parse attributes
                let mut attributes = HashMap::new();
                for attr_match in attr_regex.captures_iter(attrs_str) {
                    attributes.insert(attr_match[1].to_string(), attr_match[2].to_string());
                }

                let component = Component {
                    name: component_name.to_string(),
                    attributes,
                    content: Some(component_content.to_string()),
                };

                if registry.has_component(component_name) {
                    replacements.push((
                        full_match.start(),
                        content_end + closing_tag.len(),
                        registry.render(&component),
                    ));
                }
            }
        }
    }

    // Apply replacements in reverse order to not invalidate positions
    replacements.sort_by_key(|(start, _, _)| std::cmp::Reverse(*start));
    for (start, end, replacement) in replacements {
        result.replace_range(start..end, &replacement);
    }

    // Process markdown special syntax
    let md_component_regex = Regex::new(r":::([\w-]+)(?:\{([^}]*)\})?([\s\S]*?):::").unwrap();

    md_component_regex
        .replace_all(&result, |caps: &regex::Captures| {
            let component_name = &caps[1];
            let attrs_str = caps.get(2).map_or("", |m| m.as_str());
            let content = caps.get(3).map(|m| m.as_str().trim().to_string());

            // Parse attributes
            let mut attributes = HashMap::new();
            for attr_match in md_attr_regex.captures_iter(attrs_str) {
                let key = attr_match
                    .get(1)
                    .or_else(|| attr_match.get(3))
                    .unwrap()
                    .as_str();
                let value = attr_match
                    .get(2)
                    .or_else(|| attr_match.get(4))
                    .unwrap()
                    .as_str();
                attributes.insert(key.to_string(), value.to_string());
            }

            // Create and render the component
            let component = Component {
                name: component_name.to_string(),
                attributes,
                content,
            };

            if registry.has_component(component_name) {
                registry.render(&component)
            } else {
                format!("<!-- Unknown component: {} -->", component_name)
            }
        })
        .to_string()
}

/// Parsed YAML frontmatter.
struct Frontmatter {
    /// Flattened string view (see [`ContentItem::metadata`]).
    strings: HashMap<String, String>,
    /// Typed view, always a JSON object.
    meta: serde_json::Value,
}

/// Split a document into frontmatter and body.
///
/// Frontmatter is a leading `---` line, YAML, and a closing `---` line (LF or
/// CRLF; the closing line may be the last line of the file). Invalid YAML is
/// reported on stderr and treated as empty frontmatter.
fn extract_frontmatter(content: &str) -> (Frontmatter, &str) {
    let empty = Frontmatter {
        strings: HashMap::new(),
        meta: serde_json::Value::Object(Default::default()),
    };

    let Some((yaml, body)) = split_frontmatter(content) else {
        return (empty, content);
    };

    let value = match serde_yaml::from_str::<serde_yaml::Value>(yaml) {
        Ok(v) => yaml_to_json(v),
        Err(e) => {
            eprintln!("Warning: invalid frontmatter YAML ignored: {e}");
            return (empty, body);
        }
    };
    let serde_json::Value::Object(map) = value else {
        // Empty frontmatter (`null`) or a non-mapping document.
        return (empty, body);
    };

    let strings = map
        .iter()
        .filter_map(|(k, v)| flatten_scalar_or_list(v).map(|s| (k.clone(), s)))
        .filter(|(_, s)| !s.is_empty())
        .collect();

    (
        Frontmatter {
            strings,
            meta: serde_json::Value::Object(map),
        },
        body,
    )
}

/// Find the YAML between the opening and closing `---` lines.
fn split_frontmatter(content: &str) -> Option<(&str, &str)> {
    let first_line_end = content.find('\n')?;
    if content[..first_line_end].trim_end_matches('\r') != "---" {
        return None;
    }
    let yaml_start = first_line_end + 1;
    let mut pos = yaml_start;
    while pos <= content.len() {
        let line_end = content[pos..].find('\n').map_or(content.len(), |i| pos + i);
        if content[pos..line_end].trim_end_matches('\r') == "---" {
            let body_start = (line_end + 1).min(content.len());
            return Some((&content[yaml_start..pos], &content[body_start..]));
        }
        if line_end == content.len() {
            break;
        }
        pos = line_end + 1;
    }
    None
}

/// Convert YAML to JSON, stringifying non-string mapping keys and unwrapping
/// YAML tags.
fn yaml_to_json(value: serde_yaml::Value) -> serde_json::Value {
    use serde_json::Value as J;
    use serde_yaml::Value as Y;
    match value {
        Y::Null => J::Null,
        Y::Bool(b) => J::Bool(b),
        Y::Number(n) => {
            if let Some(i) = n.as_i64() {
                J::from(i)
            } else if let Some(u) = n.as_u64() {
                J::from(u)
            } else {
                n.as_f64()
                    .and_then(serde_json::Number::from_f64)
                    .map_or(J::Null, J::Number)
            }
        }
        Y::String(s) => J::String(s),
        Y::Sequence(seq) => J::Array(seq.into_iter().map(yaml_to_json).collect()),
        Y::Mapping(map) => J::Object(
            map.into_iter()
                .filter_map(|(k, v)| {
                    let key = match yaml_to_json(k) {
                        J::String(s) => s,
                        J::Null => return None,
                        other => other.to_string(),
                    };
                    Some((key, yaml_to_json(v)))
                })
                .collect(),
        ),
        Y::Tagged(tagged) => yaml_to_json(tagged.value),
    }
}

/// String view of a frontmatter value: scalars as text, lists of scalars
/// joined with `,`; `None` for maps and nested lists.
fn flatten_scalar_or_list(value: &serde_json::Value) -> Option<String> {
    use serde_json::Value as J;
    let scalar = |v: &J| match v {
        J::String(s) => Some(s.clone()),
        J::Number(n) => Some(n.to_string()),
        J::Bool(b) => Some(b.to_string()),
        _ => None,
    };
    match value {
        J::Array(items) => Some(items.iter().filter_map(scalar).collect::<Vec<_>>().join(",")),
        other => scalar(other),
    }
}

/// Parse markdown content into a ContentItem with component support
pub fn parse_markdown(content: &str, registry: Option<&ComponentRegistry>) -> ContentItem {
    parse_markdown_with_path(content, registry, None)
}

/// Parse markdown content into a ContentItem with component support and source path
pub fn parse_markdown_with_path(
    content: &str,
    registry: Option<&ComponentRegistry>,
    path: Option<PathBuf>,
) -> ContentItem {
    // Extract frontmatter
    let (frontmatter, content_without_frontmatter) = extract_frontmatter(content);

    // Process components if registry is provided
    let processed_content = if let Some(reg) = registry {
        process_components(content_without_frontmatter, reg)
    } else {
        content_without_frontmatter.to_string()
    };

    // Convert markdown to HTML
    let html_output = parse_markdown_fragment(&processed_content);

    // Extract local references (images and links) if path is provided
    let local_references = if let Some(ref p) = path {
        let source_dir = get_source_dir(p);
        extract_local_references(content)
            .into_iter()
            .map(|rel_path| {
                if let Some(ref dir) = source_dir {
                    resolve_image_path(&rel_path, dir)
                } else {
                    PathBuf::from(rel_path)
                }
            })
            .collect()
    } else {
        Vec::new()
    };

    // Extract remote image references
    let remote_references = extract_remote_image_references(content);

    ContentItem {
        path,
        content: content.to_string(),
        metadata: frontmatter.strings,
        meta: frontmatter.meta,
        text: crate::text::html_to_text(&html_output),
        rendered_content: Some(html_output),
        related_items: Vec::new(),
        image_references: local_references,
        remote_references,
        language: None,
        translations: Vec::new(),
        is_fallback: false,
    }
}

// Helper function to parse markdown fragments
pub fn parse_markdown_fragment(content: &str) -> String {
    // Set up parser options
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);

    // Parse the content
    let parser = Parser::new_ext(content, options);

    // Convert markdown to HTML
    let mut html_output = String::new();
    html::push_html(&mut html_output, parser);

    html_output
}

/// Extract all image references from markdown content
/// Returns a list of image source paths (the part inside `![alt](path)`)
pub fn extract_image_references(content: &str) -> Vec<String> {
    let image_regex = Regex::new(r"!\[([^\]]*)\]\(([^)]+)\)").unwrap();
    image_regex
        .captures_iter(content)
        .map(|cap| cap[2].to_string())
        .collect()
}

/// Extract all local file references from markdown content (images, links, etc.)
/// Returns a list of paths that appear to be local references (not URLs)
pub fn extract_local_references(content: &str) -> Vec<String> {
    let mut references = Vec::new();

    let image_regex = Regex::new(r"!\[([^\]]*)\]\(([^)]+)\)").unwrap();
    let image_matches: Vec<_> = image_regex.captures_iter(content).collect();
    for cap in &image_matches {
        let path = &cap[2];
        if is_local_path(path) {
            references.push(path.to_string());
        }
    }

    let link_regex = Regex::new(r"\[([^\]]*)\]\(([^)]+)\)").unwrap();
    for cap in link_regex.captures_iter(content) {
        let full_match_start = cap.get(0).map(|m| m.start()).unwrap_or(0);
        let check_pos = full_match_start.saturating_sub(2);
        let snippet = &content[check_pos..];
        if snippet.starts_with("![") {
            continue;
        }
        let path = &cap[2];
        if is_local_path(path) {
            references.push(path.to_string());
        }
    }

    references
}

/// Check if a path is a local path (not a URL)
fn is_local_path(path: &str) -> bool {
    !path.starts_with("http://")
        && !path.starts_with("https://")
        && !path.starts_with("//")
        && !path.starts_with("mailto:")
        && !path.starts_with("tel:")
}

/// Check if a path is a remote URL (http/https)
fn is_remote_url(path: &str) -> bool {
    path.starts_with("http://") || path.starts_with("https://")
}

/// Extract all remote image references from markdown content
/// Returns a list of remote image URLs
pub fn extract_remote_image_references(content: &str) -> Vec<String> {
    let image_regex = Regex::new(r"!\[([^\]]*)\]\(([^)]+)\)").unwrap();
    image_regex
        .captures_iter(content)
        .map(|cap| cap[2].to_string())
        .filter(|path| is_remote_url(path))
        .collect()
}

/// Get the directory containing a file path (for relative path resolution)
pub fn get_source_dir(file_path: &Path) -> Option<PathBuf> {
    file_path.parent().map(|p| p.to_path_buf())
}

/// Resolve a relative image path against a source directory
pub fn resolve_image_path(relative_path: &str, source_dir: &Path) -> PathBuf {
    if Path::new(relative_path).is_absolute() {
        PathBuf::from(relative_path)
    } else {
        source_dir.join(relative_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn frontmatter_keeps_types() {
        let md = "---\ntitle: Hello\ndate: 2026-11-22\nweight: 3\nratio: 0.5\ndraft: false\ntags: [a, b]\nhero:\n  art: chip\n  lines: [1, 2]\n---\nBody\n";
        let item = parse_markdown(md, None);
        assert_eq!(
            item.meta,
            json!({
                "title": "Hello",
                "date": "2026-11-22",
                "weight": 3,
                "ratio": 0.5,
                "draft": false,
                "tags": ["a", "b"],
                "hero": { "art": "chip", "lines": [1, 2] }
            })
        );
    }

    #[test]
    fn frontmatter_string_view_keeps_scalars() {
        // Regression: numbers and booleans used to be dropped.
        let md = "---\nweight: 3\ndraft: false\ntags: [a, b]\nhero:\n  art: chip\n---\nBody\n";
        let item = parse_markdown(md, None);
        assert_eq!(item.metadata.get("weight").map(String::as_str), Some("3"));
        assert_eq!(item.metadata.get("draft").map(String::as_str), Some("false"));
        assert_eq!(item.metadata.get("tags").map(String::as_str), Some("a,b"));
        assert!(!item.metadata.contains_key("hero"));
    }

    #[test]
    fn frontmatter_yaml_comments_are_ignored() {
        let item = parse_markdown("---\ndate: 2026-10-01   # adjust later\n---\nx\n", None);
        assert_eq!(item.meta["date"], "2026-10-01");
    }

    #[test]
    fn frontmatter_crlf_and_eof_delimiters() {
        let crlf = parse_markdown("---\r\ntitle: A\r\n---\r\nBody\r\n", None);
        assert_eq!(crlf.meta["title"], "A");
        assert!(crlf.rendered_content.unwrap().contains("Body"));

        let eof = parse_markdown("---\ntitle: B\n---", None);
        assert_eq!(eof.meta["title"], "B");
    }

    #[test]
    fn no_or_invalid_frontmatter_gives_empty_object() {
        assert_eq!(parse_markdown("# Hi\n", None).meta, json!({}));
        assert_eq!(parse_markdown("---\n: [\n---\nx\n", None).meta, json!({}));
        assert_eq!(parse_markdown("---\n---\nx\n", None).meta, json!({}));
    }

    #[test]
    fn text_is_extracted_from_rendered_html() {
        let item = parse_markdown("Point it at a **directory**.\n\n- one\n- two\n", None);
        assert_eq!(item.text, "Point it at a directory. one two");
    }
}
