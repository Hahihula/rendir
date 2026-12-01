use anyhow::{Result, anyhow};
use clap::{Parser, Subcommand};
use notify::{RecursiveMode, Watcher};
use rendir_core::components::{ComponentRegistry, builtins::register_builtin_components};
use rendir_core::{
    get_builtin_template,
    i18n::I18nBuilder,
    mdbook::{BookToml, Chapter, Summary},
    parse_markdown_with_path, render_html, render_mdbook_vue,
    render_slideshow_vue, render_with_template,
    rss::{RssFeed, RssItem, absolute_url, parse_date_to_rfc2822, strip_html},
    search::{SearchDocument, SearchIndex},
    runtime::{self, VueBuild, VueSource},
    site::SiteConfig,
    theme::{HOME_LAYOUT, PageEnv, Theme, relative_root, render_page as render_theme_page},
    types::{
        ChapterNav, ChapterStore, ContentItem, ItemSummary, Language, PageData, SiteStore,
        aggregate_tags,
    },
};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Cursor};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;
use tiny_http::{Header, Response, Server};
use walkdir::WalkDir;

#[derive(Parser)]
#[command(author, version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Convert a single markdown file to HTML.
    Convert {
        /// Input markdown file.
        #[arg(short, long)]
        input: PathBuf,
        /// Output HTML file (prints to stdout if omitted).
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Built-in template name, a local template path, or a registry name.
        #[arg(short, long)]
        template: Option<PathBuf>,
    },
    /// Build a site from a directory of markdown files.
    Build {
        /// Input directory.
        #[arg(short, long)]
        input: PathBuf,
        /// Output directory.
        #[arg(short, long)]
        output: PathBuf,
        /// Built-in template name, a local template path, or a registry name.
        #[arg(short, long)]
        template: Option<PathBuf>,
        /// Don't download Vue; use the copy embedded in rendir.
        #[arg(long, env = "RENDIR_OFFLINE", value_parser = clap::builder::BoolishValueParser::new())]
        offline: bool,
    },
    /// Watch the input/template, rebuild on change, and serve the result locally.
    Dev {
        /// Input directory.
        #[arg(short, long)]
        input: PathBuf,
        /// Output directory.
        #[arg(short, long)]
        output: PathBuf,
        /// Built-in template name, a local template path, or a registry name.
        #[arg(short, long)]
        template: Option<PathBuf>,
        /// Port for the local dev server.
        #[arg(short, long, default_value_t = 3000)]
        port: u16,
        /// Don't download Vue; use the copy embedded in rendir.
        #[arg(long, env = "RENDIR_OFFLINE", value_parser = clap::builder::BoolishValueParser::new())]
        offline: bool,
    },
}

// ---------------------------------------------------------------------------
// Template resolution
// ---------------------------------------------------------------------------

/// Where the template(s) for a build come from.
///
/// Resolution order is: built-in name → existing local path → template
/// registry. The registry does not exist yet (see [`TemplateSource::from_registry`]).
enum TemplateSource {
    /// A recognised built-in template (`blog`, `slideshow`, `mdbook`, …),
    /// looked up by name via [`get_builtin_template`].
    Builtin { name: String },
    /// A custom template on the local filesystem (a single `.html` file, or a
    /// directory whose `index.html` is the entry template).
    Custom { path: PathBuf },
    /// A template fetched from the remote template registry.
    // TODO: constructed once the template registry exists.
    #[allow(dead_code)]
    Registry { name: String },
}

impl TemplateSource {
    /// Resolve the `--template` argument to a concrete source.
    fn resolve(arg: &Path) -> Result<Self> {
        let name = arg.to_string_lossy();

        // 1. A reserved built-in name wins (e.g. `blog`, `slideshow`, `mdbook`).
        if get_builtin_template(&name).is_some() {
            return Ok(Self::Builtin {
                name: name.into_owned(),
            });
        }
        // 2. An existing path on disk (file or directory).
        if arg.exists() {
            return Ok(Self::Custom {
                path: arg.to_path_buf(),
            });
        }
        // 3. Otherwise, fall back to the template registry.
        Self::from_registry(&name)
    }

    /// TODO: look the template up in the remote template repository once it
    /// exists, returning `Self::Registry { name }` on success or a descriptive
    /// error if it cannot be found.
    fn from_registry(_name: &str) -> Result<Self> {
        unimplemented!("template registry lookup is not implemented yet")
    }

    /// The built-in name, if this source is a built-in.
    fn builtin_name(&self) -> Option<&str> {
        match self {
            Self::Builtin { name } => Some(name),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Vue runtime (fresh download, embedded fallback)
// ---------------------------------------------------------------------------

/// Overrides the Vue download URL (e.g. an internal mirror).
const VUE_URL_ENV: &str = "RENDIR_VUE_URL";
const VUE_FETCH_TIMEOUT: Duration = Duration::from_secs(10);

/// Fetched builds, per URL, for the life of the process (dev rebuilds).
static VUE_CACHE: std::sync::Mutex<Option<(String, VueBuild)>> = std::sync::Mutex::new(None);

/// The Vue build to ship: a fresh download matching `spec`, else the
/// embedded copy if it satisfies `spec`, else an error.
fn resolve_vue(spec: &str, offline: bool) -> Result<VueBuild> {
    let embedded = VueBuild::embedded();
    let embedded_ok = runtime::version_matches(spec, &embedded.version);

    if offline {
        if embedded_ok {
            println!("Vue {} (embedded, --offline)", embedded.version);
            return Ok(embedded);
        }
        return Err(anyhow!(
            "--offline: the embedded Vue {} does not satisfy [build] vue = \"{spec}\"",
            embedded.version
        ));
    }

    let url = std::env::var(VUE_URL_ENV).unwrap_or_else(|_| runtime::unpkg_url(spec));
    if let Some((cached_url, build)) = VUE_CACHE.lock().unwrap().as_ref()
        && *cached_url == url
    {
        return Ok(build.clone());
    }

    match fetch_vue(&url, spec) {
        Ok(build) => {
            println!("Vue {} (downloaded from {url})", build.version);
            *VUE_CACHE.lock().unwrap() = Some((url, build.clone()));
            Ok(build)
        }
        Err(e) if embedded_ok => {
            eprintln!(
                "Warning: could not download Vue \"{spec}\" from {url}: {e}\n         \
                 using the embedded Vue {} instead",
                embedded.version
            );
            Ok(embedded)
        }
        Err(e) => Err(anyhow!(
            "could not download Vue \"{spec}\" from {url} ({e}), and the embedded Vue {} \
             does not satisfy it",
            embedded.version
        )),
    }
}

fn fetch_vue(url: &str, spec: &str) -> Result<VueBuild> {
    let client = reqwest::blocking::Client::builder()
        .timeout(VUE_FETCH_TIMEOUT)
        .build()?;
    let response = client.get(url).send()?;
    if !response.status().is_success() {
        return Err(anyhow!("HTTP {}", response.status()));
    }
    let js = response.text()?;
    let version = runtime::validate_vue(&js, spec).map_err(|e| anyhow!(e))?;
    Ok(VueBuild {
        js,
        version,
        source: VueSource::Fetched(url.to_string()),
    })
}

/// Point a non-theme built-in page's Vue `<script src>` at the runtime file.
fn finish_builtin_page(html: &str, output: &Path, page_path: &Path) -> String {
    let rel = page_path.strip_prefix(output).unwrap_or(page_path);
    runtime::set_vue_src(html, &runtime::runtime_src(rel, runtime::VUE_FILE))
}

// ---------------------------------------------------------------------------
// Remote assets
// ---------------------------------------------------------------------------

fn download_remote_asset(url: &str, dest: &Path) -> Result<()> {
    let response = reqwest::blocking::get(url)?;
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = File::create(dest)?;
    let mut content = Cursor::new(response.bytes()?);
    std::io::copy(&mut content, &mut file)?;
    Ok(())
}

fn get_remote_filename(url: &str) -> String {
    url.split('/')
        .next_back()
        .unwrap_or("asset")
        .split('?')
        .next()
        .unwrap_or("asset")
        .to_string()
}

// ---------------------------------------------------------------------------
// Site model + small shared helpers
// ---------------------------------------------------------------------------

struct SiteItem {
    rel_path: PathBuf,
    output_path: PathBuf,
    file_stem: String,
    rendered: String,
    metadata: HashMap<String, String>,
    /// Typed frontmatter (JSON object).
    meta: serde_json::Value,
    /// Plain text of `rendered`.
    text: String,
    is_fallback: bool,
    asset_references: Vec<PathBuf>,
    remote_references: Vec<String>,
}

impl SiteItem {
    /// Relative path with the `.md` extension stripped.
    fn rel_path_str(&self) -> String {
        self.rel_path.to_string_lossy().replace(".md", "")
    }

    /// A minimal [`ContentItem`] carrying just this item's metadata and HTML.
    fn content_item(&self) -> ContentItem {
        ContentItem {
            metadata: self.metadata.clone(),
            rendered_content: Some(self.rendered.clone()),
            ..Default::default()
        }
    }
}

/// Split a comma-separated `tags` metadata value into trimmed tags.
fn split_tags(raw: Option<&String>) -> Vec<String> {
    raw.map(|t| t.split(',').map(|s| s.trim().to_string()).collect())
        .unwrap_or_default()
}

/// Slug for a chapter path: extension and any `src/` prefix removed.
fn chapter_slug(path: &Path) -> String {
    path.to_string_lossy().replace(".md", "").replace("src/", "")
}

/// Output URL for a chapter path (`chapter_slug` + `.html`).
fn chapter_url(path: &Path) -> String {
    format!("{}.html", chapter_slug(path))
}

fn warn_if_small(path: &Path, html: &str) {
    if html.len() < 500 {
        eprintln!(
            "WARNING: Generated file '{}' is very small ({} bytes). Possible template issue.",
            path.display(),
            html.len()
        );
    }
}

// ---------------------------------------------------------------------------
// Markdown scanning
// ---------------------------------------------------------------------------

fn scan_markdown_dir(
    src_dir: &Path,
    output_dir: &Path,
    registry: &ComponentRegistry,
    lang_code: Option<&str>,
) -> Result<(Vec<SearchDocument>, Vec<SiteItem>)> {
    let mut search_docs = Vec::new();
    let mut items = Vec::new();

    for entry in WalkDir::new(src_dir) {
        let entry = entry?;
        let path = entry.path();

        if !path.is_file() || path.extension().is_none_or(|ext| ext != "md") {
            continue;
        }

        let content = fs::read_to_string(path)?;
        let item = parse_markdown_with_path(&content, Some(registry), Some(path.to_path_buf()));

        let rel_path = path.strip_prefix(src_dir).unwrap_or(path);
        let rel_path_str = rel_path.to_string_lossy().replace(".md", "");
        let file_stem = rel_path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Chapter".to_string());

        let plain_content = item.text.clone();

        // Ids match `ItemSummary::id` so templates can join search hits to
        // items; each language has its own index, so no language prefix.
        let id = rel_path_str.clone();
        let url = match lang_code {
            Some(code) => format!("{code}/{}.html", rel_path_str.replace("src/", "")),
            None => format!("{}.html", rel_path_str.replace("src/", "")),
        };

        search_docs.push(SearchDocument {
            id,
            title: item
                .metadata
                .get("title")
                .cloned()
                .unwrap_or_else(|| file_stem.clone()),
            content: plain_content,
            url,
            tags: vec![],
        });

        items.push(SiteItem {
            output_path: output_dir.join(rel_path).with_extension("html"),
            rel_path: rel_path.to_path_buf(),
            file_stem,
            rendered: item.rendered_content.unwrap_or_default(),
            metadata: item.metadata,
            meta: item.meta,
            text: item.text,
            is_fallback: false,
            asset_references: item.image_references,
            remote_references: item.remote_references,
        });
    }

    Ok((search_docs, items))
}

/// Build the JSON search index from a set of documents (empty string if none).
fn build_search_index(docs: &[SearchDocument]) -> String {
    if docs.is_empty() {
        return String::new();
    }
    let mut idx = SearchIndex::new();
    for doc in docs {
        idx.add_document(doc.clone());
    }
    serde_json::to_string(&idx.build()).unwrap_or_else(|e| {
        eprintln!("Search JSON error: {e}");
        String::new()
    })
}

// ---------------------------------------------------------------------------
// mdbook navigation + chapter stores
// ---------------------------------------------------------------------------

fn render_nav_tree(chapters: &[Chapter]) -> String {
    let mut html = String::new();
    for chapter in chapters {
        html.push_str(&format!(
            "<li><a href=\"{}\">{}</a>",
            chapter_url(&chapter.path),
            chapter.title
        ));
        if !chapter.children.is_empty() {
            html.push_str("<ul class=\"section\">");
            html.push_str(&render_nav_tree(&chapter.children));
            html.push_str("</ul>");
        }
        html.push_str("</li>\n");
    }
    html
}

/// Depth-first flattening of the chapter tree.
fn get_all_chapters(chapters: &[Chapter]) -> Vec<&Chapter> {
    fn collect<'a>(chapters: &'a [Chapter], out: &mut Vec<&'a Chapter>) {
        for ch in chapters {
            out.push(ch);
            collect(&ch.children, out);
        }
    }
    let mut out = Vec::new();
    collect(chapters, &mut out);
    out
}

/// Rendered HTML for the item matching a chapter path.
fn rendered_for(items: &[SiteItem], path: &Path) -> String {
    let slug = chapter_slug(path);
    items
        .iter()
        .find(|i| i.rel_path_str().replace("src/", "") == slug)
        .map(|i| i.rendered.clone())
        .unwrap_or_default()
}

fn build_chapter_store(
    chapter: &Chapter,
    all_chapters: &[&Chapter],
    current_idx: usize,
    content: String,
    all_items: &[SiteItem],
    plain_text_map: &HashMap<String, String>,
) -> ChapterStore {
    let url = chapter_url(&chapter.path);
    let nav = |ch: &Chapter| ChapterNav {
        title: ch.title.clone(),
        url: chapter_url(&ch.path),
    };

    let prev_chapter = (current_idx > 0).then(|| nav(all_chapters[current_idx - 1]));
    let next_chapter = (current_idx + 1 < all_chapters.len()).then(|| nav(all_chapters[current_idx + 1]));

    let children = chapter
        .children
        .iter()
        .map(|child| {
            let child_idx = all_chapters
                .iter()
                .position(|c| c.path == child.path)
                .unwrap_or(current_idx);
            let child_content = rendered_for(all_items, &child.path);
            build_chapter_store(
                child,
                all_chapters,
                child_idx,
                child_content,
                all_items,
                plain_text_map,
            )
        })
        .collect();

    ChapterStore {
        title: chapter.title.clone(),
        plain_text: plain_text_map
            .get(&url.replace(".html", ""))
            .cloned()
            .unwrap_or_default(),
        url,
        content,
        level: chapter.level,
        children,
        prev_chapter,
        next_chapter,
        translations: Vec::new(),
    }
}

/// Build a [`ChapterStore`] for every chapter (including nested ones).
fn build_all_chapter_stores(
    chapters: &[Chapter],
    all_items: &[SiteItem],
    plain_text_map: &HashMap<String, String>,
) -> Vec<ChapterStore> {
    let all = get_all_chapters(chapters);
    all.iter()
        .copied()
        .enumerate()
        .map(|(idx, ch)| {
            let content = rendered_for(all_items, &ch.path);
            build_chapter_store(ch, &all, idx, content, all_items, plain_text_map)
        })
        .collect()
}

/// Flatten chapter stores (including nested children) for lookups.
fn flatten_chapter_stores(chapters: &[ChapterStore]) -> Vec<ChapterStore> {
    let mut out = Vec::new();
    for ch in chapters {
        out.push(ch.clone());
        out.extend(flatten_chapter_stores(&ch.children));
    }
    out
}

/// Prev/next anchor HTML for the chapter at `current`.
fn render_prev_next(chapters: &[Chapter], current: &Path) -> (String, String) {
    let all = get_all_chapters(chapters);
    let current_slug = chapter_slug(current);
    let current_idx = all
        .iter()
        .position(|ch| chapter_slug(&ch.path) == current_slug)
        .unwrap_or(0);

    let prev = (current_idx > 0)
        .then(|| {
            let p = all[current_idx - 1];
            format!("<a href=\"{}\">← {}</a>", chapter_url(&p.path), p.title)
        })
        .unwrap_or_default();

    let next = (current_idx + 1 < all.len())
        .then(|| {
            let n = all[current_idx + 1];
            format!("<a href=\"{}\">{} →</a>", chapter_url(&n.path), n.title)
        })
        .unwrap_or_default();

    (prev, next)
}

// ---------------------------------------------------------------------------
// Site store (shared by the single-language and i18n builds)
// ---------------------------------------------------------------------------

/// Output path of an item relative to its (language) root: the home page is
/// written to `index.html`, every other page mirrors its source path.
fn item_rel_out(item: &SiteItem, home_id: &str) -> PathBuf {
    let id = item.rel_path_str();
    if id == home_id {
        PathBuf::from("index.html")
    } else {
        PathBuf::from(format!("{}.html", id.replace("src/", "")))
    }
}

fn item_summary(item: &SiteItem, home_id: &str) -> ItemSummary {
    let url = item_rel_out(item, home_id).to_string_lossy().replace('\\', "/");
    ItemSummary {
        is_fallback: item.is_fallback,
        ..ItemSummary::new(item.rel_path_str(), url, item.meta.clone(), &item.text)
    }
}

/// Everything a site theme needs to render one (language) site.
struct SiteBuild<'a> {
    theme: &'a Theme,
    config: &'a SiteConfig,
    items: &'a [SiteItem],
    search_index: String,
    /// Languages of an i18n build (one entry, or empty, otherwise).
    languages: Vec<Language>,
    /// Directory the pages are written to (`output` or `output/<lang>`).
    out_dir: &'a Path,
    /// How many levels `out_dir` is below the output root (for `assets/`).
    out_depth: usize,
}

/// Render every item through the theme.
///
/// Each page gets a [`SiteStore`] with itself as `page` and every other item
/// in `items` — no item is singled out by folder; the page's `layout:` (or
/// `index` for the home page, else `[build] default_layout`) picks the
/// template.
fn render_site(b: &SiteBuild) -> Result<()> {
    let home = b.config.site.home_id();
    if !b.items.iter().any(|i| i.rel_path_str() == home) {
        eprintln!(
            "Warning: no home page '{home}' ({home}.md) in {}; index.html not written. \
             Add it or set `[site] home` in rendir.toml.",
            b.out_dir.display()
        );
    }

    let mut all: Vec<ItemSummary> = b.items.iter().map(|i| item_summary(i, home)).collect();
    all.sort_by(|a, b| a.id.cmp(&b.id));
    let tags = aggregate_tags(&all);

    for item in b.items {
        let id = item.rel_path_str();
        let rel_out = item_rel_out(item, home);
        let layout = match item.meta.get("layout").and_then(|l| l.as_str()) {
            Some(l) => l.to_string(),
            None if id == home => HOME_LAYOUT.to_string(),
            None => b.config.build.default_layout().to_string(),
        };
        let template = b.theme.layout(&layout).map_err(|e| anyhow!("{id}: {e}"))?;

        let root = relative_root(&rel_out);
        let assets = format!("{root}{}assets/", "../".repeat(b.out_depth));
        let store = SiteStore {
            site: b.config.site.clone(),
            params: b.config.params.clone(),
            page: Some(PageData {
                summary: item_summary(item, home),
                html: item.rendered.clone(),
            }),
            root: root.clone(),
            items: all.iter().filter(|s| s.id != id).cloned().collect(),
            tags: tags.clone(),
            // The index is large: only embed it where the layout uses it.
            search_index: if template.contains("search_index") {
                b.search_index.clone()
            } else {
                String::new()
            },
            languages: b.languages.clone(),
        };

        let hreflang = if b.languages.len() > 1 {
            let to_output_root = format!("{root}{}", "../".repeat(b.out_depth));
            generate_hreflang_tags(&b.languages, &b.config.site.base_url, &to_output_root)
        } else {
            String::new()
        };
        let env = PageEnv { root: &root, assets: &assets, hreflang: &hreflang };
        let rendered = render_theme_page(template, &store, &env);
        // Frontmatter is free-form: an absent `page.meta.*` key is normal.
        // Anything else that doesn't resolve is likely a typo.
        for missing in &rendered.missing {
            if missing.split(" ?? ").any(|p| p.starts_with("page.meta.")) {
                continue;
            }
            eprintln!("Warning: {id}: [[ {missing} ]] is not defined (layout '{layout}')");
        }

        let out_path = b.out_dir.join(&rel_out);
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        warn_if_small(&out_path, &rendered.html);
        fs::write(&out_path, &rendered.html)?;
        println!("Generated: {}", out_path.display());
    }
    Ok(())
}

/// Copy a theme's `assets/` folder to `<output>/assets/`.
fn copy_theme_assets(theme: &Theme, output: &Path) -> Result<()> {
    let Some(src) = &theme.assets_dir else {
        return Ok(());
    };
    let dest_root = output.join("assets");
    for entry in WalkDir::new(src) {
        let entry = entry?;
        let rel = entry.path().strip_prefix(src).unwrap_or(entry.path());
        let dest = dest_root.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&dest)?;
        } else {
            fs::copy(entry.path(), &dest)?;
        }
    }
    println!("Copied theme assets to {}", dest_root.display());
    Ok(())
}

/// The theme for site-level templates (`blog` or a custom path), if the
/// template source is one.
fn site_theme(source: Option<&TemplateSource>) -> Result<Option<Theme>> {
    Ok(match source {
        Some(TemplateSource::Builtin { name }) if is_blog_name(name) => Some(Theme::builtin_blog()),
        Some(TemplateSource::Custom { path }) => Some(Theme::from_path(path).map_err(|e| anyhow!(e))?),
        _ => None,
    })
}

// ---------------------------------------------------------------------------
// Single-language build
// ---------------------------------------------------------------------------

/// Shared, read-only state passed to the per-page renderer.
struct BuildContext<'a> {
    book_title: String,
    nav_tree: String,
    search_index: String,
    chapter_stores: Vec<ChapterStore>,
    summary: Option<&'a Summary>,
}

/// The book's `SUMMARY.md`: in the source folder (mdbook's layout), or else
/// next to `book.toml` — then its links (`./src/intro.md`) are rebased onto
/// the source folder so chapters match the scanned files.
fn load_summary(input: &Path, src_dir: &Path) -> Option<Summary> {
    let in_src = src_dir.join("SUMMARY.md");
    if in_src.exists() {
        return Summary::from_path(&in_src);
    }
    let in_root = input.join("SUMMARY.md");
    if src_dir == input || !in_root.exists() {
        return None;
    }
    let mut summary = Summary::from_path(&in_root)?;
    if let Ok(prefix) = src_dir.strip_prefix(input) {
        summary.strip_path_prefix(prefix);
    }
    Some(summary)
}

/// `<input>/book.toml`, if present and valid (used for mdbook's `src` only;
/// site metadata comes from [`SiteConfig`]).
fn load_book_toml(input: &Path) -> Option<BookToml> {
    let path = input.join("book.toml");
    path.exists().then(|| BookToml::from_path(&path)).flatten()
}

/// Resolve the source directory: a configured non-default `book.src`, else
/// `<input>/src`, else `<input>` itself.
fn resolve_src_dir(input: &Path, book_toml: Option<&BookToml>) -> PathBuf {
    let configured = book_toml
        .and_then(|b| {
            let src = b.book.src.as_str();
            (!src.is_empty() && src != "src").then(|| input.join(src))
        })
        .filter(|p| p.exists());

    configured.unwrap_or_else(|| {
        let default = input.join("src");
        if default.exists() {
            default
        } else {
            input.to_path_buf()
        }
    })
}

fn run_build(input: &Path, output: &Path, template: &Option<PathBuf>, offline: bool) -> Result<()> {
    let mut registry = ComponentRegistry::new();
    register_builtin_components(&mut registry);
    fs::create_dir_all(output)?;

    let source = template.as_deref().map(TemplateSource::resolve).transpose()?;

    let config = SiteConfig::load(input).map_err(|e| anyhow!(e))?;
    let book_toml = load_book_toml(input);
    let src_dir = resolve_src_dir(input, book_toml.as_ref());

    // Every template runs on Vue; ship it with the site (assets/rendir/).
    if source.is_some() {
        let vue = resolve_vue(config.build.vue_spec(), offline)?;
        runtime::write_runtime_assets(output, &vue)?;
    }

    let summary = load_summary(input, &src_dir);

    let languages = I18nBuilder::detect_languages(&src_dir);
    if languages.len() > 1 {
        return run_build_i18n(input, output, source.as_ref(), &languages, &config);
    }

    let book_title = config.title_or("Book");

    let (search_docs, all_items) = scan_markdown_dir(&src_dir, output, &registry, None)?;

    let plain_text_map: HashMap<String, String> = search_docs
        .iter()
        .map(|d| (d.id.clone(), d.content.clone()))
        .collect();

    let search_index = build_search_index(&search_docs);

    // Site themes (built-in `blog` or a custom theme): layouts + site store.
    if let Some(theme) = site_theme(source.as_ref())? {
        render_site(&SiteBuild {
            theme: &theme,
            config: &config,
            items: &all_items,
            search_index,
            languages: languages.clone(),
            out_dir: output,
            out_depth: 0,
        })?;
        for item in &all_items {
            copy_item_assets(item, &src_dir)?;
        }
        copy_theme_assets(&theme, output)?;
        write_rss_feed(output, &all_items, &book_title, &config)?;
        println!("Build completed successfully.");
        return Ok(());
    }

    let chapter_stores = summary
        .as_ref()
        .map(|s| build_all_chapter_stores(&s.chapters, &all_items, &plain_text_map))
        .unwrap_or_default();

    let ctx = BuildContext {
        book_title: book_title.clone(),
        nav_tree: summary.as_ref().map(|s| render_nav_tree(&s.chapters)).unwrap_or_default(),
        search_index,
        chapter_stores,
        summary: summary.as_ref(),
    };

    for item in &all_items {
        if let Some(parent) = item.output_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let html = match &source {
            Some(src) => finish_builtin_page(&render_page(src, item, &ctx)?, output, &item.output_path),
            None => render_html(&item.content_item()),
        };

        warn_if_small(&item.output_path, &html);
        fs::write(&item.output_path, &html)?;
        copy_item_assets(item, &src_dir)?;
        println!("Generated: {}", item.output_path.display());
    }

    write_root_index(output, summary.as_ref(), &book_title)?;
    write_rss_feed(output, &all_items, &book_title, &config)?;

    println!("Build completed successfully.");
    Ok(())
}

/// Render a single page with a non-site built-in template (mdbook, slideshow).
fn render_page(source: &TemplateSource, item: &SiteItem, ctx: &BuildContext) -> Result<String> {
    match source {
        TemplateSource::Builtin { name } => Ok(render_builtin_page(name, item, ctx)),
        // Custom paths are site themes, handled by `render_site`.
        TemplateSource::Custom { .. } => unreachable!("custom themes render via render_site"),
        TemplateSource::Registry { .. } => {
            unimplemented!("template registry lookup is not implemented yet")
        }
    }
}

fn render_builtin_page(name: &str, item: &SiteItem, ctx: &BuildContext) -> String {
    let rel = item.rel_path_str();

    if name == "mdbook" {
        return render_mdbook_page(&rel, item, ctx);
    }
    // Same renderer as the i18n build: it embeds the slides as store data.
    // (The generic string template left `{{STORE_DATA}}` unfilled.)
    if name.contains("slideshow") {
        return render_slideshow_vue(&item.content_item()).replace("{{HREFLANG_TAGS}}", "");
    }

    let Some(template) = get_builtin_template(name) else {
        return render_html(&item.content_item());
    };

    let content_item = ContentItem {
        metadata: build_chapter_metadata(item, ctx, &rel),
        rendered_content: Some(item.rendered.clone()),
        ..Default::default()
    };
    render_with_template(&content_item, name, template)
}

fn render_mdbook_page(rel: &str, item: &SiteItem, ctx: &BuildContext) -> String {
    let current = flatten_chapter_stores(&ctx.chapter_stores)
        .into_iter()
        .find(|ch| ch.url.contains(rel) || rel.ends_with(ch.url.trim_end_matches(".html")));

    match current {
        Some(current) => {
            render_mdbook_vue(&ctx.book_title, &ctx.chapter_stores, &current, &ctx.search_index)
        }
        None => render_with_template(
            &item.content_item(),
            "mdbook",
            get_builtin_template("mdbook").unwrap_or_default(),
        ),
    }
}

/// Metadata for a non-post built-in chapter page (mdbook/slideshow chrome).
fn build_chapter_metadata(item: &SiteItem, ctx: &BuildContext, rel: &str) -> HashMap<String, String> {
    let mut m = item.metadata.clone();
    let chapter_title = m
        .get("title")
        .cloned()
        .unwrap_or_else(|| item.file_stem.clone());

    m.insert("title".to_string(), ctx.book_title.clone());
    m.insert("content".to_string(), item.rendered.clone());
    m.insert("chapter_title".to_string(), chapter_title);
    m.insert("nav_tree".to_string(), ctx.nav_tree.clone());
    m.insert("search_index".to_string(), ctx.search_index.clone());

    let (prev, next) = ctx
        .summary
        .map(|s| render_prev_next(&s.chapters, Path::new(rel)))
        .unwrap_or_default();
    m.insert("prev_chapter".to_string(), prev);
    m.insert("next_chapter".to_string(), next);
    m
}

// ---------------------------------------------------------------------------
// Asset copying / RSS / index pages
// ---------------------------------------------------------------------------

/// Copy local assets and download remote ones next to a generated page.
fn copy_item_assets(item: &SiteItem, src_dir: &Path) -> Result<()> {
    let Some(parent) = item.output_path.parent() else {
        return Ok(());
    };

    for asset in &item.asset_references {
        if !asset.exists() {
            continue;
        }
        let relative = asset.strip_prefix(src_dir).unwrap_or(asset);
        let dest = parent.join(asset_dest(&item.rel_path, relative));
        if let Some(dp) = dest.parent() {
            fs::create_dir_all(dp).ok();
        }
        if !dest.exists() {
            if let Err(e) = fs::copy(asset, &dest) {
                eprintln!("Warning: Failed to copy asset '{}': {e}", asset.display());
            }
        }
    }

    for url in &item.remote_references {
        let dest = parent.join("remote_assets").join(get_remote_filename(url));
        if !dest.exists() {
            match download_remote_asset(url, &dest) {
                Ok(_) => println!("Downloaded remote asset: {url}"),
                Err(e) => eprintln!("Warning: Failed to download '{url}': {e}"),
            }
        }
    }

    Ok(())
}

/// Asset destination relative to the page: for a nested page, drop the leading
/// content component so the asset lands beside the page.
fn asset_dest(rel_path: &Path, relative_to_content: &Path) -> PathBuf {
    let nested = matches!(rel_path.parent(), Some(p) if p != Path::new(""));
    if !nested {
        return relative_to_content.to_path_buf();
    }
    let comps: Vec<_> = relative_to_content.components().collect();
    if comps.len() > 1 {
        PathBuf::from_iter(comps[1..].iter())
    } else {
        PathBuf::from_iter(comps.iter())
    }
}

/// Generate `feed.xml` from items carrying a `date` (newest first, max 20).
/// Links are absolute when `[site] base_url` is set (feed readers need that).
fn write_rss_feed(output: &Path, items: &[SiteItem], title: &str, config: &SiteConfig) -> Result<()> {
    let mut dated: Vec<&SiteItem> = items
        .iter()
        .filter(|i| i.metadata.contains_key("date"))
        .collect();
    if dated.is_empty() {
        return Ok(());
    }

    dated.sort_by(|a, b| {
        let date = |i: &SiteItem| i.metadata.get("date").cloned().unwrap_or_default();
        date(b).cmp(&date(a))
    });

    let site = &config.site;
    let base = site.base_url.as_str();
    if base.is_empty() {
        eprintln!(
            "Warning: [site] base_url is not set in rendir.toml; feed.xml links are relative, \
             which most feed readers cannot follow."
        );
    }
    let description = if site.description.is_empty() { "Rendir site" } else { &site.description };
    let mut feed = RssFeed::new(title, description, &absolute_url(base, ""));
    if !base.is_empty() {
        feed.self_url = Some(absolute_url(base, "feed.xml"));
    }
    if !site.language.is_empty() {
        feed.language = site.language.clone();
    }

    let home = site.home_id();
    for item in dated.into_iter().take(20) {
        let rel = item_rel_out(item, home).to_string_lossy().replace('\\', "/");
        let url = absolute_url(base, &rel);
        let date = item.metadata.get("date").cloned().unwrap_or_default();
        feed.add_item(RssItem {
            title: item.metadata.get("title").cloned().unwrap_or_default(),
            link: url.clone(),
            description: strip_html(&item.rendered),
            author: item.metadata.get("author").cloned(),
            pub_date: parse_date_to_rfc2822(&date),
            categories: split_tags(item.metadata.get("tags")),
            guid: url,
            content_html: Some(item.rendered.clone()),
        });
    }

    let path = output.join("feed.xml");
    feed.write_to_file(&path)?;
    println!("Generated: {}/feed.xml", output.display());
    Ok(())
}

/// Write a `<meta refresh>` redirect page.
fn write_redirect_index(
    path: &Path,
    lang: &str,
    title: &str,
    target: &str,
    link_text: &str,
) -> Result<()> {
    let html = format!(
        r#"<!DOCTYPE html>
<html lang="{lang}">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>{title}</title>
    <meta http-equiv="refresh" content="0; url='{target}'">
</head>
<body>
    <p>Redirecting to <a href="{target}">{link_text}</a>...</p>
</body>
</html>"#
    );
    fs::write(path, html)?;
    Ok(())
}

fn is_blog_name(name: &str) -> bool {
    name == "blog" || name == "blog/index"
}

/// Root `index.html` for an mdbook build: redirect to the first chapter.
/// (Site themes write the home page to `index.html` directly.)
fn write_root_index(output: &Path, summary: Option<&Summary>, book_title: &str) -> Result<()> {
    let index = output.join("index.html");

    if let Some(summary) = summary {
        let first = get_all_chapters(&summary.chapters)
            .into_iter()
            .next()
            .map(|c| chapter_slug(&c.path))
            .unwrap_or_else(|| "intro".to_string());
        write_redirect_index(&index, "en", book_title, &format!("{first}.html"), &first)?;
        println!("Generated: {}/index.html", output.display());
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Multi-language (i18n) build
// ---------------------------------------------------------------------------

fn run_build_i18n(
    input: &Path,
    output: &Path,
    source: Option<&TemplateSource>,
    languages: &[Language],
    config: &SiteConfig,
) -> Result<()> {
    let is_slideshow = source
        .and_then(TemplateSource::builtin_name)
        .is_some_and(|n| n.contains("slideshow"));

    let mut registry = ComponentRegistry::new();
    register_builtin_components(&mut registry);

    let mut i18n = I18nBuilder::new("en");
    if let Err(e) = i18n.build_index(input) {
        eprintln!("Warning: i18n index build failed: {e}");
    }

    let src_dir = resolve_src_dir(input, load_book_toml(input).as_ref());
    let book_title = config.title_or("Site");

    let theme = site_theme(source)?;

    for lang in languages {
        let lang_output = output.join(&lang.code);
        fs::create_dir_all(&lang_output)?;
        println!("Building {} ({}) site...", lang.name, lang.code);

        let lang_src_dir = src_dir.join(&lang.code);
        if !lang_src_dir.exists() {
            eprintln!(
                "Warning: Language directory '{}' does not exist, skipping",
                lang_src_dir.display()
            );
            continue;
        }

        let (mut search_docs, mut all_items) =
            scan_markdown_dir(&lang_src_dir, &lang_output, &registry, Some(&lang.code))?;

        merge_fallback_items(
            &src_dir,
            &lang_src_dir,
            &lang_output,
            &registry,
            &i18n,
            languages,
            lang,
            &mut search_docs,
            &mut all_items,
        )?;

        if let Some(theme) = &theme {
            render_site(&SiteBuild {
                theme,
                config,
                items: &all_items,
                search_index: build_search_index(&search_docs),
                languages: languages.to_vec(),
                out_dir: &lang_output,
                out_depth: 1,
            })?;
            continue;
        }

        for item in &all_items {
            if let Some(parent) = item.output_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let rel = item.output_path.strip_prefix(output).unwrap_or(&item.output_path);
            let hreflang_tags = generate_hreflang_tags(languages, &config.site.base_url, &relative_root(rel));
            let html = finish_builtin_page(
                &render_i18n_page(item, lang, is_slideshow, &hreflang_tags, &i18n),
                output,
                &item.output_path,
            );
            warn_if_small(&item.output_path, &html);
            fs::write(&item.output_path, &html)?;
            println!("Generated: {}", item.output_path.display());
        }

        if is_slideshow {
            write_slideshow_lang_index(&lang_output, lang, &book_title, &all_items)?;
        }
    }

    if let Some(theme) = &theme {
        copy_theme_assets(theme, output)?;
    }
    write_language_selector(output, &book_title, languages, is_slideshow)?;
    println!("i18n Build completed successfully.");
    Ok(())
}

/// Pull in pages missing from `lang` from other languages, marked as fallback.
#[allow(clippy::too_many_arguments)]
fn merge_fallback_items(
    src_dir: &Path,
    lang_src_dir: &Path,
    lang_output: &Path,
    registry: &ComponentRegistry,
    i18n: &I18nBuilder,
    languages: &[Language],
    lang: &Language,
    search_docs: &mut Vec<SearchDocument>,
    all_items: &mut Vec<SiteItem>,
) -> Result<()> {
    for fallback_lang in languages {
        let fallback_dir = src_dir.join(&fallback_lang.code);
        if !fallback_dir.exists() || fallback_dir == lang_src_dir {
            continue;
        }

        let existing: Vec<String> = all_items.iter().map(SiteItem::rel_path_str).collect();
        let (fb_docs, fb_items) =
            scan_markdown_dir(&fallback_dir, lang_output, registry, Some(&lang.code))?;

        for (mut doc, item) in fb_docs.into_iter().zip(fb_items) {
            let rel = item.rel_path_str();
            if existing.contains(&rel) {
                continue;
            }
            let Some((title, _content)) = i18n.get_fallback_content(&rel) else {
                continue;
            };

            doc.title = title.clone();
            search_docs.push(doc);

            let mut metadata = item.metadata.clone();
            metadata.insert("title".to_string(), title);
            all_items.push(SiteItem {
                metadata,
                is_fallback: true,
                ..item
            });
        }
    }
    Ok(())
}

/// Render a page of a non-theme i18n build (slideshow, or no template).
fn render_i18n_page(
    item: &SiteItem,
    lang: &Language,
    is_slideshow: bool,
    hreflang_tags: &str,
    i18n: &I18nBuilder,
) -> String {
    let rel = item.rel_path_str();
    if is_slideshow && rel == "presentation" {
        let content_item = ContentItem {
            metadata: item.metadata.clone(),
            rendered_content: Some(item.rendered.clone()),
            language: Some(lang.code.clone()),
            translations: i18n.get_translations(&rel),
            is_fallback: item.is_fallback,
            ..Default::default()
        };
        return render_slideshow_vue(&content_item).replace("{{HREFLANG_TAGS}}", hreflang_tags);
    }
    render_html(&item.content_item())
}

/// Per-language `index.html` redirect to the slideshow presentation.
fn write_slideshow_lang_index(
    lang_output: &Path,
    lang: &Language,
    book_title: &str,
    all_items: &[SiteItem],
) -> Result<()> {
    let should_write = all_items.iter().any(|i| i.rel_path_str() == "presentation");
    // Relative, so the site works under a sub-path (e.g. GitLab project pages).
    let target = "presentation.html".to_string();

    if should_write {
        write_redirect_index(
            &lang_output.join("index.html"),
            &lang.code,
            book_title,
            &target,
            &lang.name,
        )?;
        println!("Generated: {}/index.html", lang_output.display());
    }
    Ok(())
}

/// Root language-selector page listing every available language.
fn write_language_selector(
    output: &Path,
    book_title: &str,
    languages: &[Language],
    is_slideshow: bool,
) -> Result<()> {
    let list = languages
        .iter()
        .map(|l| {
            let href = if is_slideshow {
                format!("{}/presentation.html", l.code)
            } else {
                format!("{}/", l.code)
            };
            format!("<li><a href=\"{href}\">{}</a></li>", l.name)
        })
        .collect::<Vec<_>>()
        .join("\n        ");

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>{book_title}</title>
</head>
<body>
    <h1>{book_title}</h1>
    <p>Select your language:</p>
    <ul>
        {list}
    </ul>
</body>
</html>"#
    );

    fs::write(output.join("index.html"), html)?;
    println!("Generated: {}/index.html (language selector)", output.display());
    Ok(())
}

/// `<link rel="alternate" hreflang>` tags pointing at each language's home.
/// Absolute when `base_url` is set (what search engines want), otherwise
/// relative via `to_output_root` (the path from the page to the output root).
fn generate_hreflang_tags(languages: &[Language], base_url: &str, to_output_root: &str) -> String {
    languages
        .iter()
        .map(|lang| {
            let href = if base_url.is_empty() {
                format!("{to_output_root}{}/", lang.code)
            } else {
                absolute_url(base_url, &format!("{}/", lang.code))
            };
            format!(r#"<link rel="alternate" hreflang="{}" href="{href}">"#, lang.code)
        })
        .collect::<Vec<_>>()
        .join("\n    ")
}

// ---------------------------------------------------------------------------
// Single-file convert
// ---------------------------------------------------------------------------

fn convert_file(
    input: &Path,
    output: &Option<PathBuf>,
    template: &Option<PathBuf>,
    registry: &ComponentRegistry,
) -> Result<()> {
    let content = fs::read_to_string(input)
        .map_err(|e| anyhow!("Failed to read file {}: {e}", input.display()))?;
    let item = parse_markdown_with_path(&content, Some(registry), Some(input.to_path_buf()));

    let html = render_single(&item, template)?;

    match output {
        Some(path) => {
            // Templated pages run on Vue: ship the embedded copy next to the
            // page (single-file convert never touches the network for it).
            let html = if template.is_some() {
                let dir = path.parent().unwrap_or(Path::new(""));
                runtime::write_runtime_assets(dir, &VueBuild::embedded())?;
                runtime::set_vue_src(&html, &runtime::runtime_src(Path::new("page.html"), runtime::VUE_FILE))
            } else {
                html
            };
            fs::write(path, &html)?;
            copy_single_assets(path, &item)?;
        }
        // Printing to stdout: there is no folder for runtime files.
        None => println!(
            "{}",
            runtime::set_vue_src(&html, &runtime::unpkg_url(runtime::VUE_EMBEDDED_VERSION))
        ),
    }
    Ok(())
}

/// Render a single [`ContentItem`] following the same name → path → registry
/// resolution as a full build (with the convert-specific slideshow/blog cases).
fn render_single(item: &ContentItem, template: &Option<PathBuf>) -> Result<String> {
    let Some(template) = template else {
        return Ok(render_html(item));
    };
    let name = template.to_string_lossy();

    if name.contains("slideshow") {
        return Ok(render_slideshow_vue(item));
    }
    let theme = if is_blog_name(&name) {
        Some(Theme::builtin_blog())
    } else if get_builtin_template(&name).is_none() && template.exists() {
        Some(Theme::from_path(template).map_err(|e| anyhow!(e))?)
    } else {
        None
    };
    if let Some(theme) = theme {
        return render_single_with_theme(&theme, item);
    }
    if let Some(builtin) = get_builtin_template(&name) {
        return Ok(render_with_template(item, &name, builtin));
    }

    // TODO: template registry lookup (see TemplateSource::from_registry).
    unimplemented!("template registry lookup is not implemented yet")
}

/// Render one file through a theme: the page's `layout:` or the default
/// layout, with a store holding just this page and default site config.
fn render_single_with_theme(theme: &Theme, item: &ContentItem) -> Result<String> {
    let config = SiteConfig::default();
    let layout = item
        .meta
        .get("layout")
        .and_then(|l| l.as_str())
        .unwrap_or(config.build.default_layout());
    let template = theme.layout(layout).map_err(|e| anyhow!(e))?;
    let html = item.rendered_content.clone().unwrap_or_default();
    let store = SiteStore {
        site: config.site,
        params: config.params,
        page: Some(PageData {
            summary: ItemSummary::new("page".into(), String::new(), item.meta.clone(), &item.text),
            html,
        }),
        root: String::new(),
        items: Vec::new(),
        tags: Vec::new(),
        search_index: String::new(),
        languages: Vec::new(),
    };
    let env = PageEnv { root: "", assets: "assets/", hreflang: "" };
    Ok(render_theme_page(template, &store, &env).html)
}

fn copy_single_assets(output: &Path, item: &ContentItem) -> Result<()> {
    let Some(parent) = output.parent() else {
        return Ok(());
    };
    for img in &item.image_references {
        if img.exists() {
            let dest = parent.join(img.file_name().unwrap_or_default());
            fs::copy(img, dest)?;
        }
    }
    for url in &item.remote_references {
        let dest = parent.join("remote_assets").join(get_remote_filename(url));
        if !dest.exists() {
            match download_remote_asset(url, &dest) {
                Ok(_) => println!("Downloaded remote asset: {url}"),
                Err(e) => eprintln!("Warning: Failed to download '{url}': {e}"),
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Dev server (file watching + live reload)
// ---------------------------------------------------------------------------

/// Guess a Content-Type header value from a file extension.
fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "txt" => "text/plain; charset=utf-8",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// Minimal percent-decoding so URLs with `%20` etc. map to real file names.
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The live-reload polling script injected into served HTML pages.
fn live_reload_script(version: usize) -> String {
    format!(
        r#"<script>
            let lastVersion = {version};
            async function checkVersion() {{
                try {{
                    const res = await fetch('/__rendir_poll');
                    const v = parseInt(await res.text(), 10);
                    if (v !== lastVersion) {{
                        lastVersion = v;
                        location.reload();
                    }}
                }} catch(e) {{}}
            }}
            setInterval(checkVersion, 1000);
            </script>"#
    )
}

fn respond_html(request: tiny_http::Request, html: String) -> Result<()> {
    let header = Header::from_bytes(&b"Content-Type"[..], &b"text/html"[..])
        .map_err(|_| anyhow!("invalid content-type header"))?;
    request.respond(Response::from_string(html).with_header(header))?;
    Ok(())
}

fn respond_file(request: tiny_http::Request, path: &Path) -> Result<()> {
    let header = Header::from_bytes(&b"Content-Type"[..], content_type(path).as_bytes())
        .map_err(|_| anyhow!("invalid content-type header"))?;
    request.respond(Response::from_file(File::open(path)?).with_header(header))?;
    Ok(())
}

/// Serve a single request out of the static `root` directory.
fn handle_request(
    request: tiny_http::Request,
    root: &Path,
    version: &Arc<AtomicUsize>,
) -> Result<()> {
    let raw_url = request.url().to_string();
    let path_part = raw_url.split(['?', '#']).next().unwrap_or("/");
    let decoded = percent_decode(path_part);
    let trimmed = decoded.trim_start_matches('/');

    // Guard against path traversal.
    if trimmed.split('/').any(|seg| seg == "..") {
        let resp = Response::from_string("400 Bad Request").with_status_code(400);
        request.respond(resp)?;
        return Ok(());
    }

    // Live-reload polling endpoint.
    if trimmed == "__rendir_poll" {
        let resp = Response::from_string(version.load(Ordering::SeqCst).to_string())
            .with_header(Header::from_bytes(&b"Content-Type"[..], &b"text/plain"[..]).unwrap());
        request.respond(resp)?;
        return Ok(());
    }

    // Resolve the request to a file, allowing directory indexes and
    // extensionless routes (`/intro` -> `/intro.html`).
    let mut file_path = if trimmed.is_empty() {
        root.join("index.html")
    } else {
        root.join(trimmed)
    };
    if file_path.is_dir() {
        file_path = file_path.join("index.html");
    }
    if !file_path.exists() {
        file_path = file_path.with_extension("html");
    }

    if !file_path.exists() {
        let resp = Response::from_string("404 Not Found").with_status_code(404);
        request.respond(resp)?;
        return Ok(());
    }

    if content_type(&file_path).contains("html") {
        let html = live_reload_inject(fs::read_to_string(&file_path)?, version);
        respond_html(request, html)
    } else {
        respond_file(request, &file_path)
    }
}

/// Inject the live-reload script just before `</body>`.
fn live_reload_inject(html: String, version: &Arc<AtomicUsize>) -> String {
    let script = live_reload_script(version.load(Ordering::SeqCst));
    html.replacen("</body>", &format!("{script}\n</body>"), 1)
}

/// Decide whether a filesystem event should trigger a rebuild.
///
/// Ignores pure access events and events whose paths are all inside the output
/// directory (otherwise writing build output would loop forever).
fn event_is_relevant(res: &notify::Result<notify::Event>, output_abs: Option<&Path>) -> bool {
    let Ok(event) = res else {
        return false;
    };

    if matches!(event.kind, notify::EventKind::Access(_)) {
        return false;
    }

    if let Some(out) = output_abs
        && !event.paths.is_empty()
        && event.paths.iter().all(|p| {
            p.canonicalize()
                .map(|cp| cp.starts_with(out))
                .unwrap_or_else(|_| p.starts_with(out))
        })
    {
        return false;
    }

    true
}

/// Watch input/template, rebuild on change, and serve `output` over HTTP.
fn run_dev(input: &Path, output: &Path, template: &Option<PathBuf>, port: u16, offline: bool) -> Result<()> {
    let version = Arc::new(AtomicUsize::new(0));

    // Initial build (don't bail on failure — let the watcher recover).
    if run_build(input, output, template, offline).is_ok() {
        version.fetch_add(1, Ordering::SeqCst);
    }

    // Static file server on a background thread.
    let addr = format!("127.0.0.1:{port}");
    let server = Arc::new(
        Server::http(&addr).map_err(|e| anyhow!("Failed to start server on {addr}: {e}"))?,
    );
    println!("Dev server running at http://{addr}");

    {
        let server = Arc::clone(&server);
        let root = output.to_path_buf();
        let version = Arc::clone(&version);
        std::thread::spawn(move || {
            for request in server.incoming_requests() {
                if let Err(e) = handle_request(request, &root, &version) {
                    eprintln!("Request error: {e}");
                }
            }
        });
    }

    // File watcher.
    let (tx, rx) = channel();
    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = tx.send(res);
    })?;

    watcher.watch(input, RecursiveMode::Recursive)?;
    println!("Watching: {}", input.display());

    if let Some(tmpl) = template
        && tmpl.exists()
    {
        let mode = if tmpl.is_dir() {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        watcher.watch(tmpl, mode)?;
        println!("Watching: {}", tmpl.display());
    }

    let output_abs = output.canonicalize().ok();
    println!("Press Ctrl+C to stop.");

    while let Ok(first) = rx.recv() {
        let mut relevant = event_is_relevant(&first, output_abs.as_deref());

        // Debounce: drain events landing within a short window.
        std::thread::sleep(Duration::from_millis(200));
        while let Ok(res) = rx.try_recv() {
            relevant |= event_is_relevant(&res, output_abs.as_deref());
        }

        if !relevant {
            continue;
        }

        println!("Change detected, rebuilding...");
        match run_build(input, output, template, offline) {
            Ok(_) => {
                version.fetch_add(1, Ordering::SeqCst);
                println!("Rebuild complete.\n");
            }
            Err(e) => eprintln!("Rebuild failed: {e}\n"),
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

fn main() -> Result<()> {
    let cli = Cli::parse();

    let mut registry = ComponentRegistry::new();
    register_builtin_components(&mut registry);

    match &cli.command {
        Commands::Convert {
            input,
            output,
            template,
        } => convert_file(input, output, template, &registry),
        Commands::Build {
            input,
            output,
            template,
            offline,
        } => run_build(input, output, template, *offline),
        Commands::Dev {
            input,
            output,
            template,
            port,
            offline,
        } => run_dev(input, output, template, *port, *offline),
    }
}
