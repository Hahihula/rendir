use std::collections::HashMap;
use std::path::PathBuf;

/// Represents a content item (e.g., a markdown file)
#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
pub struct ContentItem {
    /// File path (if from a file)
    pub path: Option<PathBuf>,

    /// Raw content
    pub content: String,

    /// Frontmatter flattened to strings (lists joined with `,`; nested maps
    /// omitted). Convenience view for simple `{{ key }}` templates.
    pub metadata: HashMap<String, String>,

    /// Frontmatter as typed JSON, exactly as written (`{}` if none).
    #[serde(default = "empty_object")]
    pub meta: serde_json::Value,

    /// Rendered HTML content
    pub rendered_content: Option<String>,

    /// Plain text of the rendered content (whitespace-normalised).
    #[serde(default)]
    pub text: String,

    /// Related content items (by reference)
    pub related_items: Vec<RelatedContent>,

    /// Image file paths referenced in this content (local)
    pub image_references: Vec<PathBuf>,

    /// Remote image URLs referenced in this content
    #[serde(default)]
    pub remote_references: Vec<String>,

    /// Language code (e.g., "en", "de", "cs", "zh")
    #[serde(default)]
    pub language: Option<String>,

    /// All available translations of this page
    #[serde(default)]
    pub translations: Vec<Translation>,

    /// Whether this content was generated from fallback language
    #[serde(default)]
    pub is_fallback: bool,
}

fn empty_object() -> serde_json::Value {
    serde_json::Value::Object(Default::default())
}

/// Represents a translation of a page
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Translation {
    /// Language code
    pub language: String,
    /// URL to the translated page
    pub url: String,
    /// Title of the translated page
    pub title: String,
    /// Whether this translation actually exists or is a fallback
    #[serde(default)]
    pub exists: bool,
}

/// Represents a supported language
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Language {
    /// Language code (e.g., "en", "de", "cs", "zh")
    pub code: String,
    /// Native name (e.g., "English", "Deutsch", "Čeština", "中文")
    pub name: String,
    /// Whether this is the default/fallback language
    #[serde(default)]
    pub is_default: bool,
}

/// Represents a relationship between content items
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct RelatedContent {
    /// Type of relationship
    pub relation_type: RelationType,

    /// Path to the related content
    pub path: PathBuf,
}

/// Types of relationships between content items
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub enum RelationType {
    Parent,
    Child,
    Sibling,
    Tag,
    Category,
    Custom(String),
}

// =============================================================================
// Vue Store Types - Data structures for Vue SPA templates
// =============================================================================

/// Slide layout types for slideshow Vue components
#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
pub enum SlideLayout {
    #[serde(rename = "full")]
    #[default]
    Full,
    #[serde(rename = "split-left")]
    SplitLeft,
    #[serde(rename = "split-right")]
    SplitRight,
    #[serde(rename = "center")]
    Center,
    #[serde(rename = "list")]
    List,
    #[serde(rename = "image-bg")]
    ImageBg,
}

/// A single slide in a slideshow
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Slide {
    pub id: usize,
    #[serde(rename = "type")]
    pub layout: SlideLayout,
    pub title: String,
    pub content: String,
    pub notes: String,
    #[serde(default)]
    pub images: Vec<String>,
}

/// Vue store data for a slideshow
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SlideshowStore {
    pub title: String,
    pub slides: Vec<Slide>,
    #[serde(default)]
    pub current_slide_index: usize,
    #[serde(default)]
    pub images: std::collections::HashMap<String, String>,
}

// -----------------------------------------------------------------------------
// Site store — data-driven model shared by site-level (blog-like) templates
// -----------------------------------------------------------------------------

/// Excerpt length (characters) used when an item has no `description`.
pub const EXCERPT_CHARS: usize = 150;

/// Site-wide metadata, from `rendir.toml` `[site]` (or `book.toml` fallback).
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SiteMeta {
    pub title: String,
    pub description: String,
    /// Public root URL, e.g. `https://example.gitlab.io/`. Empty if unknown.
    pub base_url: String,
    pub author: String,
    /// Default content language code, e.g. `en`.
    pub language: String,
    /// Id (path without `.md`) of the page written to `index.html`.
    /// Empty means [`SiteMeta::DEFAULT_HOME`].
    pub home: String,
}

impl SiteMeta {
    pub const DEFAULT_HOME: &'static str = "index";

    /// Id of the home page (`home`, or `index` when unset).
    pub fn home_id(&self) -> &str {
        if self.home.is_empty() { Self::DEFAULT_HOME } else { &self.home }
    }
}

/// Summary of one content item. Carries the item's full frontmatter in `meta`
/// (typed, exactly as written) plus a few derived fields; templates decide
/// what an item *is* (post, project, page, …) by looking at `meta`.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct ItemSummary {
    /// Source path relative to the content root, without `.md`.
    pub id: String,
    /// Output URL relative to the site (or language) root.
    pub url: String,
    /// Frontmatter as a JSON object (`{}` when there is none).
    pub meta: serde_json::Value,
    /// `meta.tags` normalised to a list (accepts a list or a comma string).
    pub tags: Vec<String>,
    /// `meta.description` if it is a string, else the start of the text.
    pub excerpt: String,
    /// Word count of the item's plain text.
    pub words: usize,
    /// Whether this item was filled in from another language (i18n only).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_fallback: bool,
}

impl ItemSummary {
    pub fn new(id: String, url: String, meta: serde_json::Value, text: &str) -> Self {
        let tags = tags_from_meta(&meta);
        let excerpt = match meta.get("description").and_then(|d| d.as_str()) {
            Some(desc) if !desc.trim().is_empty() => desc.trim().to_string(),
            _ => {
                // Don't start the excerpt by repeating the title (a leading
                // `# Title` heading in the body).
                let title = meta.get("title").and_then(|t| t.as_str()).unwrap_or("").trim();
                let body = match text.strip_prefix(title) {
                    Some(rest) if !title.is_empty() && rest.starts_with(char::is_whitespace) => rest,
                    _ => text,
                };
                crate::text::excerpt(body, EXCERPT_CHARS)
            }
        };
        Self {
            id,
            url,
            meta,
            tags,
            excerpt,
            words: crate::text::word_count(text),
            is_fallback: false,
        }
    }

    /// `meta.title` if it is a string.
    pub fn title(&self) -> Option<&str> {
        self.meta.get("title").and_then(|t| t.as_str())
    }
}

/// Normalise `meta.tags` (a YAML list or a comma-separated string) to a list.
pub fn tags_from_meta(meta: &serde_json::Value) -> Vec<String> {
    let scalar = |v: &serde_json::Value| match v {
        serde_json::Value::String(s) => Some(s.trim().to_string()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(b.to_string()),
        _ => None,
    };
    match meta.get("tags") {
        Some(serde_json::Value::Array(list)) => list.iter().filter_map(scalar).collect(),
        Some(serde_json::Value::String(s)) => s.split(',').map(|t| t.trim().to_string()).collect(),
        Some(other) => scalar(other).into_iter().collect(),
        None => Vec::new(),
    }
    .into_iter()
    .filter(|t| !t.is_empty())
    .collect()
}

/// The page currently being rendered: its summary plus rendered HTML.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct PageData {
    #[serde(flatten)]
    pub summary: ItemSummary,
    pub html: String,
}

/// Store embedded into site-level templates as `STORE_DATA`.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct SiteStore {
    pub site: SiteMeta,
    /// Free-form `[params]` from `rendir.toml`, passed through untouched.
    pub params: serde_json::Value,
    /// The page being rendered, if any.
    pub page: Option<PageData>,
    /// Relative path from the page to the site (or language) root, e.g.
    /// `../`. Prefix item `url`s with it to link from nested pages.
    #[serde(default)]
    pub root: String,
    /// Every content item except `page`, sorted by `id`.
    pub items: Vec<ItemSummary>,
    /// Tag counts over `items`, most used first.
    pub tags: Vec<TagCount>,
    /// JSON-serialized BuiltSearchIndex for client-side full-text search.
    /// Only embedded into layouts that mention `search_index` (it is large).
    #[serde(default)]
    pub search_index: String,
    /// Available languages for i18n
    #[serde(default)]
    pub languages: Vec<Language>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct TagCount {
    pub name: String,
    pub count: usize,
}

/// Count tags over items; sorted by count (desc), then name.
pub fn aggregate_tags<'a>(items: impl IntoIterator<Item = &'a ItemSummary>) -> Vec<TagCount> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for item in items {
        for tag in &item.tags {
            *counts.entry(tag.clone()).or_default() += 1;
        }
    }
    let mut tags: Vec<TagCount> = counts
        .into_iter()
        .map(|(name, count)| TagCount { name, count })
        .collect();
    tags.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    tags
}

/// Vue store data for mdbook
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct MdBookStore {
    pub title: String,
    pub chapters: Vec<ChapterStore>,
    pub current_chapter: ChapterStore,
    /// JSON-serialized BuiltSearchIndex for client-side full-text search
    #[serde(default)]
    pub search_index: String,
    /// Available languages for i18n
    #[serde(default)]
    pub languages: Vec<Language>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct ChapterStore {
    pub title: String,
    pub url: String,
    pub content: String,
    #[serde(default)]
    pub plain_text: String,
    pub level: usize,
    pub children: Vec<ChapterStore>,
    pub prev_chapter: Option<ChapterNav>,
    pub next_chapter: Option<ChapterNav>,
    /// Available translations for this chapter
    #[serde(default)]
    pub translations: Vec<Translation>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct ChapterNav {
    pub title: String,
    pub url: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tags_accept_list_or_comma_string() {
        assert_eq!(tags_from_meta(&json!({ "tags": ["a", " b ", 3] })), ["a", "b", "3"]);
        assert_eq!(tags_from_meta(&json!({ "tags": "meta, rust,, vue" })), ["meta", "rust", "vue"]);
        assert!(tags_from_meta(&json!({})).is_empty());
    }

    #[test]
    fn excerpt_prefers_description() {
        let with = ItemSummary::new("a".into(), "a.html".into(), json!({ "description": " Desc " }), "Body text");
        assert_eq!(with.excerpt, "Desc");
        let without = ItemSummary::new("b".into(), "b.html".into(), json!({}), "Body text");
        assert_eq!(without.excerpt, "Body text");
        assert_eq!(without.words, 2);
    }

    #[test]
    fn excerpt_skips_leading_title() {
        let meta = json!({ "title": "Rust" });
        let s = ItemSummary::new("a".into(), "a".into(), meta.clone(), "Rust Rust is great");
        assert_eq!(s.excerpt, "Rust is great");
        // Only a whole-word prefix is skipped.
        let s = ItemSummary::new("b".into(), "b".into(), meta, "Rustaceans unite");
        assert_eq!(s.excerpt, "Rustaceans unite");
    }

    #[test]
    fn tag_counts_sorted_by_count_then_name() {
        let item = |tags: serde_json::Value| ItemSummary::new("x".into(), "x".into(), json!({ "tags": tags }), "");
        let items = [item(json!(["b", "a"])), item(json!(["b"])), item(json!(["c"]))];
        let names: Vec<_> = aggregate_tags(&items).into_iter().map(|t| (t.name, t.count)).collect();
        assert_eq!(names, [("b".to_string(), 2), ("a".to_string(), 1), ("c".to_string(), 1)]);
    }
}
