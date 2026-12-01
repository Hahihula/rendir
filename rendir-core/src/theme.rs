//! Themes: a set of named layouts plus optional static assets.
//!
//! A theme folder looks like:
//!
//! ```text
//! my-theme/
//! ├── index.html     # layout "index" (used by the home page by default)
//! ├── post.html      # layout "post"
//! ├── page.html      # any other layout, picked with `layout: page`
//! └── assets/        # copied as-is to <output>/assets/
//! ```
//!
//! A single `.html` file is a theme whose every layout is that file.

use crate::types::SiteStore;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const BLOG_INDEX: &str = include_str!("templates/blog/index.html");
const BLOG_POST: &str = include_str!("templates/blog/post.html");

/// Layout used by the home page when it sets no `layout:`.
pub const HOME_LAYOUT: &str = "index";

#[derive(Debug, Clone)]
pub struct Theme {
    /// Where the theme came from, for messages (`builtin:blog`, a path).
    pub name: String,
    layouts: BTreeMap<String, String>,
    /// A single-file theme: this layout serves every name.
    catch_all: Option<String>,
    /// `<theme>/assets`, if it exists.
    pub assets_dir: Option<PathBuf>,
}

impl Theme {
    /// The built-in blog theme (`index` + `post`).
    pub fn builtin_blog() -> Self {
        Self {
            name: "builtin:blog".to_string(),
            layouts: BTreeMap::from([
                ("index".to_string(), BLOG_INDEX.to_string()),
                ("post".to_string(), BLOG_POST.to_string()),
            ]),
            catch_all: None,
            assets_dir: None,
        }
    }

    /// Load a theme from a folder (every `*.html` is a layout named after its
    /// file stem) or a single `.html` file.
    pub fn from_path(path: &Path) -> Result<Self, String> {
        let name = path.display().to_string();
        if path.is_file() {
            let content = std::fs::read_to_string(path)
                .map_err(|e| format!("failed to read theme {name}: {e}"))?;
            return Ok(Self {
                name,
                layouts: BTreeMap::new(),
                catch_all: Some(content),
                assets_dir: None,
            });
        }

        let entries = std::fs::read_dir(path).map_err(|e| format!("failed to read theme {name}: {e}"))?;
        let mut layouts = BTreeMap::new();
        for entry in entries.flatten() {
            let file = entry.path();
            if file.is_file() && file.extension().is_some_and(|e| e == "html") {
                let stem = file.file_stem().unwrap_or_default().to_string_lossy().to_string();
                let content = std::fs::read_to_string(&file)
                    .map_err(|e| format!("failed to read layout {}: {e}", file.display()))?;
                layouts.insert(stem, content);
            }
        }
        if layouts.is_empty() {
            return Err(format!("theme {name} contains no .html layouts"));
        }
        let assets = path.join("assets");
        Ok(Self {
            name,
            layouts,
            catch_all: None,
            assets_dir: assets.is_dir().then_some(assets),
        })
    }

    /// Names of the layouts this theme provides.
    pub fn layout_names(&self) -> Vec<&str> {
        self.layouts.keys().map(String::as_str).collect()
    }

    /// The template for `layout`, or a descriptive error.
    pub fn layout(&self, layout: &str) -> Result<&str, String> {
        if let Some(t) = self.layouts.get(layout) {
            return Ok(t);
        }
        if let Some(t) = &self.catch_all {
            return Ok(t);
        }
        Err(format!(
            "layout '{layout}' not found in theme {} (available: {}). \
             Set `layout:` in the page's frontmatter or `[build] default_layout` in rendir.toml.",
            self.name,
            self.layout_names().join(", ")
        ))
    }
}

/// Paths and snippets that depend on where a page is written.
pub struct PageEnv<'a> {
    /// Relative path from the page to its (language) site root, e.g. `../`.
    pub root: &'a str,
    /// Relative path from the page to the output's `assets/`, e.g. `../assets/`.
    pub assets: &'a str,
    /// `<link rel="alternate" hreflang …>` tags (i18n builds), else empty.
    pub hreflang: &'a str,
}

/// Render one page: `[[ … ]]` placeholders are filled from
/// `{ site, params, page, root, assets, rendir: { store, vue, search_js,
/// language_selector_js, hreflang } }`.
///
/// `rendir.vue` / `rendir.search_js` / `rendir.language_selector_js` are
/// `<script src>` tags for the runtime files in `assets/rendir/` (see
/// [`crate::runtime`]).
pub fn render_page(template: &str, store: &SiteStore, env: &PageEnv) -> crate::template::Rendered {
    use crate::runtime::{ASSET_DIR, LANGUAGE_SELECTOR_FILE, SEARCH_FILE, VUE_FILE};
    let store_json = crate::render::store_json(store, r#"{"site":{"title":"Error"}}"#);
    // `env.assets` points at `assets/`; runtime files live in `assets/rendir/`.
    let runtime_dir = ASSET_DIR.trim_start_matches("assets/");
    let script = |file: &str| format!(r#"<script src="{}{runtime_dir}/{file}"></script>"#, env.assets);
    let ctx = serde_json::json!({
        "site": store.site,
        "params": store.params,
        "page": store.page,
        "root": env.root,
        "assets": env.assets,
        "rendir": {
            "store": store_json,
            "vue": script(VUE_FILE),
            "search_js": script(SEARCH_FILE),
            "language_selector_js": script(LANGUAGE_SELECTOR_FILE),
            "hreflang": env.hreflang,
        },
    });
    crate::template::render(template, &ctx)
}

/// Relative path (`""`, `"../"`, `"../../"`, …) from a page at `rel_out`
/// (relative to the root it should point back to) to that root.
pub fn relative_root(rel_out: &Path) -> String {
    let depth = rel_out.parent().map_or(0, |p| p.components().count());
    "../".repeat(depth)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_blog_has_index_and_post() {
        let t = Theme::builtin_blog();
        assert_eq!(t.layout_names(), ["index", "post"]);
        assert!(t.layout("post").is_ok());
        let err = t.layout("page").unwrap_err();
        assert!(err.contains("'page'") && err.contains("index, post"), "{err}");
    }

    #[test]
    fn folder_theme_loads_layouts_and_assets() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "home").unwrap();
        std::fs::write(dir.path().join("page.html"), "page").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "ignored").unwrap();
        std::fs::create_dir(dir.path().join("assets")).unwrap();

        let t = Theme::from_path(dir.path()).unwrap();
        assert_eq!(t.layout_names(), ["index", "page"]);
        assert_eq!(t.layout("page").unwrap(), "page");
        assert_eq!(t.assets_dir.as_deref(), Some(dir.path().join("assets").as_path()));
    }

    #[test]
    fn empty_folder_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Theme::from_path(dir.path()).is_err());
    }

    #[test]
    fn single_file_theme_serves_every_layout() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("one.html");
        std::fs::write(&file, "one").unwrap();
        let t = Theme::from_path(&file).unwrap();
        assert_eq!(t.layout("anything").unwrap(), "one");
    }

    #[test]
    fn relative_roots() {
        assert_eq!(relative_root(Path::new("index.html")), "");
        assert_eq!(relative_root(Path::new("posts/a.html")), "../");
        assert_eq!(relative_root(Path::new("a/b/c.html")), "../../");
    }
}
