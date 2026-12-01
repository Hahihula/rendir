//! Site configuration: `rendir.toml`, falling back to mdbook's `book.toml`.
//!
//! ```toml
//! [site]
//! title = "My site"
//! description = "What it is about"
//! base_url = "https://example.gitlab.io/"
//! author = "me"
//! language = "en"
//! home = "index"      # page written to index.html (default: index)
//!
//! [build]
//! default_layout = "post"   # layout for pages without `layout:` (default: post)
//! vue = "3"                 # Vue version fetched at build time: 3, 3.5 or 3.5.46
//!
//! [params]            # free-form; passed to templates untouched
//! links = [{ label = "GitHub", url = "https://github.com/me" }]
//! ```

use crate::mdbook::BookToml;
use crate::types::SiteMeta;
use serde::Deserialize;
use std::path::Path;

pub const CONFIG_FILE: &str = "rendir.toml";

#[derive(Debug, Clone, PartialEq)]
pub struct SiteConfig {
    pub site: SiteMeta,
    pub build: BuildConfig,
    /// Free-form `[params]` table as JSON (always an object).
    pub params: serde_json::Value,
}

/// `[build]`: how pages are turned into files.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BuildConfig {
    /// Layout for pages without `layout:` in their frontmatter. Empty means
    /// [`BuildConfig::DEFAULT_LAYOUT`].
    pub default_layout: String,
    /// Vue version spec (`3`, `3.5`, `3.5.46`). Empty means
    /// [`crate::runtime::DEFAULT_VUE_SPEC`].
    pub vue: String,
}

impl BuildConfig {
    pub const DEFAULT_LAYOUT: &'static str = "post";

    pub fn default_layout(&self) -> &str {
        if self.default_layout.is_empty() { Self::DEFAULT_LAYOUT } else { &self.default_layout }
    }

    pub fn vue_spec(&self) -> &str {
        if self.vue.is_empty() { crate::runtime::DEFAULT_VUE_SPEC } else { &self.vue }
    }
}

impl Default for SiteConfig {
    fn default() -> Self {
        Self {
            site: SiteMeta::default(),
            build: BuildConfig::default(),
            params: serde_json::Value::Object(Default::default()),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct RawConfig {
    site: RawSite,
    build: RawBuild,
    params: toml::Table,
}

/// `[site]` with unknown keys rejected, so typos like `baseurl` are caught.
/// Anything custom belongs in `[params]`.
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct RawSite {
    title: String,
    description: String,
    base_url: String,
    author: String,
    language: String,
    home: String,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct RawBuild {
    default_layout: String,
    vue: String,
}

impl SiteConfig {
    /// Parse `rendir.toml` content.
    pub fn parse(content: &str) -> Result<Self, String> {
        let raw: RawConfig = toml::from_str(content).map_err(|e| e.to_string())?;
        if !raw.build.vue.is_empty() && !crate::runtime::is_valid_spec(&raw.build.vue) {
            return Err(format!(
                "[build] vue = \"{}\" is not a version: use a major (\"3\"), minor (\"3.5\") or exact (\"3.5.46\") version",
                raw.build.vue
            ));
        }
        Ok(Self {
            site: SiteMeta {
                title: raw.site.title,
                description: raw.site.description,
                base_url: raw.site.base_url,
                author: raw.site.author,
                language: raw.site.language,
                home: raw.site.home,
            },
            build: BuildConfig {
                default_layout: raw.build.default_layout,
                vue: raw.build.vue,
            },
            params: toml_to_json(toml::Value::Table(raw.params)),
        })
    }

    /// Site metadata from an mdbook `book.toml` (no `[params]`).
    pub fn from_book_toml(book: &BookToml) -> Self {
        Self {
            site: SiteMeta {
                title: book.book.title.clone().unwrap_or_default(),
                description: book.book.description.clone().unwrap_or_default(),
                author: book.author().unwrap_or_default(),
                language: book.book.language.clone().unwrap_or_default(),
                ..SiteMeta::default()
            },
            ..Self::default()
        }
    }

    /// Load the configuration for a content directory.
    ///
    /// 1. `<input>/rendir.toml` — errors are returned (a broken config should
    ///    fail the build, not silently produce a site titled "Book").
    /// 2. `<input>/book.toml` — mdbook compatibility; parse errors are warned
    ///    about and ignored, since mdbook projects may use tables we don't know.
    /// 3. Defaults.
    pub fn load(input: &Path) -> Result<Self, String> {
        let config_path = input.join(CONFIG_FILE);
        if config_path.exists() {
            let content = std::fs::read_to_string(&config_path)
                .map_err(|e| format!("failed to read {}: {e}", config_path.display()))?;
            return Self::parse(&content)
                .map_err(|e| format!("invalid {}: {e}", config_path.display()));
        }

        let book_path = input.join("book.toml");
        if book_path.exists() {
            let parsed = std::fs::read_to_string(&book_path)
                .map_err(|e| e.to_string())
                .and_then(|c| BookToml::try_parse(&c));
            match parsed {
                Ok(book) => return Ok(Self::from_book_toml(&book)),
                Err(e) => eprintln!("Warning: ignoring invalid {}: {e}", book_path.display()),
            }
        }

        Ok(Self::default())
    }

    /// Site title, or `fallback` when none is configured.
    pub fn title_or(&self, fallback: &str) -> String {
        if self.site.title.is_empty() {
            fallback.to_string()
        } else {
            self.site.title.clone()
        }
    }
}

/// Convert TOML to JSON; datetimes become their RFC 3339 string.
fn toml_to_json(value: toml::Value) -> serde_json::Value {
    use serde_json::Value as J;
    match value {
        toml::Value::String(s) => J::String(s),
        toml::Value::Integer(i) => J::from(i),
        toml::Value::Float(f) => serde_json::Number::from_f64(f).map_or(J::Null, J::Number),
        toml::Value::Boolean(b) => J::Bool(b),
        toml::Value::Datetime(d) => J::String(d.to_string()),
        toml::Value::Array(a) => J::Array(a.into_iter().map(toml_to_json).collect()),
        toml::Value::Table(t) => J::Object(t.into_iter().map(|(k, v)| (k, toml_to_json(v))).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_site_and_params() {
        let cfg = SiteConfig::parse(
            r#"
[site]
title = "hahihula"
base_url = "https://hahihula.gitlab.io/"

[params]
since = 2008
links = [{ label = "GitHub", url = "https://github.com/hahihula" }]
born = 2026-12-01

[params.neofetch]
os = "Espressif"
"#,
        )
        .unwrap();
        assert_eq!(cfg.site.title, "hahihula");
        assert_eq!(cfg.site.base_url, "https://hahihula.gitlab.io/");
        assert_eq!(cfg.site.description, "");
        assert_eq!(
            cfg.params,
            json!({
                "since": 2008,
                "links": [{ "label": "GitHub", "url": "https://github.com/hahihula" }],
                "born": "2026-12-01",
                "neofetch": { "os": "Espressif" }
            })
        );
    }

    #[test]
    fn home_and_default_layout() {
        let cfg = SiteConfig::parse("[site]\nhome = \"landing\"\n[build]\ndefault_layout = \"page\"\n").unwrap();
        assert_eq!(cfg.site.home_id(), "landing");
        assert_eq!(cfg.build.default_layout(), "page");

        let defaults = SiteConfig::default();
        assert_eq!(defaults.site.home_id(), "index");
        assert_eq!(defaults.build.default_layout(), "post");
    }

    #[test]
    fn vue_spec() {
        assert_eq!(SiteConfig::default().build.vue_spec(), "3");
        assert_eq!(SiteConfig::parse("[build]\nvue = \"3.5\"\n").unwrap().build.vue_spec(), "3.5");
        let err = SiteConfig::parse("[build]\nvue = \"latest\"\n").unwrap_err();
        assert!(err.contains("latest"), "{err}");
    }

    #[test]
    fn rejects_unknown_site_keys() {
        let err = SiteConfig::parse("[site]\nbaseurl = \"x\"\n").unwrap_err();
        assert!(err.contains("baseurl"), "{err}");
    }

    #[test]
    fn rejects_unknown_top_level_tables() {
        assert!(SiteConfig::parse("[parmas]\na = 1\n").is_err());
    }

    #[test]
    fn empty_config_is_default() {
        assert_eq!(SiteConfig::parse("").unwrap(), SiteConfig::default());
    }

    #[test]
    fn load_prefers_rendir_toml_over_book_toml() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("book.toml"), "[book]\ntitle = \"Book title\"\n").unwrap();
        assert_eq!(SiteConfig::load(dir.path()).unwrap().site.title, "Book title");

        std::fs::write(dir.path().join("rendir.toml"), "[site]\ntitle = \"Site title\"\n").unwrap();
        assert_eq!(SiteConfig::load(dir.path()).unwrap().site.title, "Site title");
    }

    #[test]
    fn load_fails_on_broken_rendir_toml() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("rendir.toml"), "[site\n").unwrap();
        assert!(SiteConfig::load(dir.path()).is_err());
    }

    #[test]
    fn load_without_any_config_is_default() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(SiteConfig::load(dir.path()).unwrap(), SiteConfig::default());
    }
}
