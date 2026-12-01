//! Client-side runtime files shipped with every site: Vue and rendir's own
//! scripts, written to `<output>/assets/rendir/` so built sites never depend
//! on a CDN at view time ("launch and forget").
//!
//! Vue is embedded in the binary as a fallback. The CLI first tries to fetch
//! a fresh build matching `[build] vue` (a binary baked into a CI image may
//! be years old); the embedded copy is used when that fails or with
//! `--offline`. Network access lives in the CLI — this module only validates
//! and writes.

use std::path::Path;

/// Vue production build embedded in the binary (see `templates/vendor/`).
pub const VUE_EMBEDDED: &str = include_str!("templates/vendor/vue.global.prod.js");
/// Version of [`VUE_EMBEDDED`]; a test keeps it in sync with the file header.
pub const VUE_EMBEDDED_VERSION: &str = "3.5.46";

const SEARCH_JS: &str = include_str!("templates/shared/search.js");
const LANGUAGE_SELECTOR_JS: &str = include_str!("templates/shared/language-selector.js");

/// Output folder for runtime files, relative to the output root.
pub const ASSET_DIR: &str = "assets/rendir";
pub const VUE_FILE: &str = "vue.js";
pub const SEARCH_FILE: &str = "search.js";
pub const LANGUAGE_SELECTOR_FILE: &str = "language-selector.js";

/// Placeholder for the Vue `<script src>` in the non-theme built-in templates
/// (mdbook, slideshow); resolve it with [`set_vue_src`].
pub const VUE_SRC_PLACEHOLDER: &str = "{{RENDIR_VUE_SRC}}";

/// Default `[build] vue`: latest Vue 3.x.
pub const DEFAULT_VUE_SPEC: &str = "3";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VueSource {
    /// Downloaded at build time from this URL.
    Fetched(String),
    /// The copy embedded in the binary.
    Embedded,
}

#[derive(Debug, Clone)]
pub struct VueBuild {
    pub js: String,
    pub version: String,
    pub source: VueSource,
}

impl VueBuild {
    pub fn embedded() -> Self {
        Self {
            js: VUE_EMBEDDED.to_string(),
            version: VUE_EMBEDDED_VERSION.to_string(),
            source: VueSource::Embedded,
        }
    }
}

/// CDN URL of the Vue global production build for a version spec.
pub fn unpkg_url(spec: &str) -> String {
    format!("https://unpkg.com/vue@{spec}/dist/vue.global.prod.js")
}

/// A version spec is `3`, `3.5` or `3.5.46`.
pub fn is_valid_spec(spec: &str) -> bool {
    let parts: Vec<&str> = spec.split('.').collect();
    (1..=3).contains(&parts.len())
        && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Whether `version` (e.g. `3.5.46`) satisfies `spec` (`3`, `3.5`, `3.5.46`).
pub fn version_matches(spec: &str, version: &str) -> bool {
    let mut v = version.split('.');
    spec.split('.').all(|s| v.next() == Some(s))
}

/// Read the version from a Vue build's license header (`* vue v3.5.46`).
pub fn vue_version_of(js: &str) -> Option<&str> {
    let head = &js[..js.len().min(300)];
    let start = head.find("vue v")? + "vue v".len();
    let rest = &head[start..];
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
    let version = rest[..end].trim_end_matches('.');
    (!version.is_empty()).then_some(version)
}

/// Check that downloaded content is a Vue global build satisfying `spec`;
/// returns its version.
pub fn validate_vue(js: &str, spec: &str) -> Result<String, String> {
    let version = vue_version_of(js).ok_or("response is not a Vue build (no version header)")?;
    if !js.contains("var Vue=") && !js.contains("var Vue =") {
        return Err(format!("Vue {version} response is not the global build"));
    }
    if !version_matches(spec, version) {
        return Err(format!("got Vue {version}, which does not match `vue = \"{spec}\"`"));
    }
    Ok(version.to_string())
}

/// Write the runtime files to `<output>/assets/rendir/`.
pub fn write_runtime_assets(output: &Path, vue: &VueBuild) -> std::io::Result<()> {
    let dir = output.join(ASSET_DIR);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(VUE_FILE), &vue.js)?;
    std::fs::write(dir.join(SEARCH_FILE), SEARCH_JS)?;
    std::fs::write(dir.join(LANGUAGE_SELECTOR_FILE), LANGUAGE_SELECTOR_JS)?;
    Ok(())
}

/// Relative URL of a runtime file from a page at `rel_out` (relative to the
/// output root), e.g. `../assets/rendir/vue.js`.
pub fn runtime_src(rel_out: &Path, file: &str) -> String {
    let depth = rel_out.parent().map_or(0, |p| p.components().count());
    format!("{}{ASSET_DIR}/{file}", "../".repeat(depth))
}

/// Resolve [`VUE_SRC_PLACEHOLDER`] in a rendered page.
pub fn set_vue_src(html: &str, src: &str) -> String {
    html.replace(VUE_SRC_PLACEHOLDER, src)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_version_constant_matches_file() {
        assert_eq!(vue_version_of(VUE_EMBEDDED), Some(VUE_EMBEDDED_VERSION));
        assert_eq!(validate_vue(VUE_EMBEDDED, "3").as_deref(), Ok(VUE_EMBEDDED_VERSION));
    }

    #[test]
    fn specs() {
        for ok in ["3", "3.5", "3.5.46"] {
            assert!(is_valid_spec(ok), "{ok}");
        }
        for bad in ["", "latest", "3.", ".3", "^3", "3.5.46.1", "3.x"] {
            assert!(!is_valid_spec(bad), "{bad}");
        }
    }

    #[test]
    fn matching() {
        assert!(version_matches("3", "3.5.46"));
        assert!(version_matches("3.5", "3.5.46"));
        assert!(version_matches("3.5.46", "3.5.46"));
        assert!(!version_matches("3.4", "3.5.46"));
        assert!(!version_matches("4", "3.5.46"));
        assert!(!version_matches("3.5", "3.50.1"));
    }

    #[test]
    fn rejects_non_vue_responses() {
        assert!(validate_vue("<html>Not found</html>", "3").is_err());
        assert!(validate_vue("/** vue v4.0.0 **/var Vue=1", "3").unwrap_err().contains("4.0.0"));
        assert!(validate_vue("/** vue v3.6.0 **/export default 1", "3").is_err());
    }

    #[test]
    fn runtime_src_depths() {
        assert_eq!(runtime_src(Path::new("index.html"), VUE_FILE), "assets/rendir/vue.js");
        assert_eq!(runtime_src(Path::new("en/posts/a.html"), VUE_FILE), "../../assets/rendir/vue.js");
    }

    #[test]
    fn writes_runtime_files() {
        let dir = tempfile::tempdir().unwrap();
        write_runtime_assets(dir.path(), &VueBuild::embedded()).unwrap();
        let base = dir.path().join(ASSET_DIR);
        assert_eq!(std::fs::read_to_string(base.join(VUE_FILE)).unwrap(), VUE_EMBEDDED);
        assert!(base.join(SEARCH_FILE).exists());
        assert!(base.join(LANGUAGE_SELECTOR_FILE).exists());
    }
}
