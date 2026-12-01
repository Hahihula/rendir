# Mirror Notice

This repository is a mirror of the primary repository hosted on GitLab: [https://gitlab.com/hahihula/rendir](https://gitlab.com/hahihula/rendir).
All development and contributions happen on the GitLab repository. Please submit issues and pull requests there.

## Original README

# Rendir

<div align="center">
<img src="./rendir_logo.png" height="300" />
</div>

<div align="center">

[![Live Demo](https://img.shields.io/badge/GitLab%20Pages-Live%20Demo-FFC61B?style=for-the-badge&logo=gitlab)](https://hahihula.gitlab.io/rendir)

</div>

## Why Rendir?

The name Rendir comes from the two things it does best: rendering and directories.

Point Rendir at a directory of Markdown files and it renders a complete, fast, interactive static site — no configuration ceremonies, no plugin ecosystems to navigate, no server to maintain. Just content in, site out.

The name also borrows from the Spanish *rendir* — meaning *to yield* or *to produce*. Which is exactly the relationship Rendir has with your content: you write, it yields.

Under the hood, Rendir is powered by Rust for parsing and build performance, and Vue.js for client-side reactivity — but you don't need to care about any of that. You just need a directory of Markdown files and somewhere to deploy HTML.

**Ren. Dir. Done.**

---

Rendir is a flexible static site generator written in Rust that converts Markdown content into static websites. It uses a **Vue SPA architecture** — Rust parses and provides data as JSON, and Vue.js handles all rendering and interactivity on the client side. A built-in **dev server with live reload** accelerates the development workflow.

## Architecture

```
Markdown → Rust: parse Markdown + components → Vue Store JSON → Vue SPA renders UI
```

Rust processes Markdown and outputs a **Vue Store** (JSON) embedded in the HTML. Vue.js reads this data and handles all rendering, filtering, and interactivity. This keeps the Rust side simple (data processing only) and the client side reactive.

## Templates

Rendir comes with three built-in templates, each using the Vue SPA approach:

| Template | CLI Name | Description |
|----------|----------|-------------|
| **Blog** | `blog` | Blog landing with post cards, tag filtering, search |
| **Slideshow** | `slideshow` | Presentation slides with keyboard/touch nav, presenter view |
| **mdbook** | `mdbook` | Book/documentation with sidebar, prev/next, search |

All templates embed store data via `<script id="store-data" type="application/json">{{STORE_DATA}}</script>` and render with Vue 3.

## Features

- 📝 Markdown parsing with extended syntax
- 🧩 Custom component system (Alert, YouTube, Tabs, Slide, Search, etc.)
- 🖼️ **Vue SPA templates** — Blog, Slideshow, mdbook
- 🔍 **Full-text search** — Inverted index built at build time, searched client-side
- ⚡ **Dev server with live reload** — File watching + auto-rebuild + browser refresh
- 🌐 **Internationalization (i18n)** — Multi-language support with automatic fallback
- 🌐 WebAssembly compatibility
- 📂 Directory-based content organization
- 🔌 Extensible architecture with component registry

## Use in CI

Most sites don't need a Rust toolchain: build them with the published image
`hahihula/rendir` (Docker Hub, tags `X.Y.Z`, `X.Y`, `latest`). Pin a version —
built sites still get a current Vue, which rendir downloads at build time.

**GitLab** — the CI/CD component (here deploying to GitLab Pages):

```yaml
include:
  - component: $CI_SERVER_FQDN/hahihula/rendir/build@v0.2.0
    inputs:
      job_name: pages        # "pages" + output "public" => GitLab Pages
      template: blog         # or a theme folder, e.g. themes/mine
      input: content
      output: public

pages:                       # optional: extend the job, e.g. deploy only from the default branch
  rules:
    - if: $CI_COMMIT_BRANCH == $CI_DEFAULT_BRANCH
```

Inputs: `job_name`, `stage`, `input`, `output`, `template`, `version`,
`image`, `offline`, `args` (see `templates/build.yml`).

**GitHub** — the [rendir action](https://github.com/Hahihula/rendir-action):

```yaml
- uses: actions/checkout@v4
- uses: Hahihula/rendir-action@v0.2.0
  with:
    input: content
    output: public
    template: blog
```

**Anywhere with Docker:**

```bash
docker run --rm -v "$PWD:/site" -w /site hahihula/rendir:0.2.0 \
  build --input content --output public --template blog
```

## Installation

### From Source

```bash
# Clone the repository
git clone https://gitlab.com/hahihula/rendir.git
cd rendir

# Build the project
cargo build --release

# Install the CLI tool (optional)
cargo install --path rendir
```

## Usage

### CLI Tool

The CLI provides three main commands: `convert` for single files, `build` for site generation, and `dev` for development with live reload.

#### Build a Blog

```bash
cargo run -p rendir -- build \
  --input examples/blog/content/ \
  --output /tmp/blog/ \
  --template blog
```

#### Build a Slideshow

```bash
cargo run -p rendir -- build \
  --input examples/slideshow/content/ \
  --output /tmp/slideshow/ \
  --template slideshow
```

#### Build an mdbook Project

```bash
cargo run -p rendir -- build \
  --input examples/mdbook/content/ \
  --output /tmp/mdbook/ \
  --template mdbook
```

#### Convert a Single File

```bash
# Basic conversion
rendir convert --input example.md --output example.html

# Using a template
rendir convert --input example.md --output example.html --template slideshow
```

#### Development Server with Live Reload

The `dev` command starts a development server with automatic rebuilding and live reload:

```bash
cargo run -p rendir -- dev \
  --input examples/blog/content/ \
  --output /tmp/blog/ \
  --template blog
```

**Features:**
- **File watching** — watches both input directory and template directory for changes
- **Auto-rebuild** — rebuilds the site when source files change
- **Live reload** — browser automatically refreshes when rebuild completes
- **Debounced** — 200ms debounce prevents rapid rebuilds during batch edits

The server serves on `http://localhost:3000` by default. After each rebuild, a version counter increments and all open browser tabs poll this counter — when it changes, the page reloads automatically.

`build` and `dev` download a fresh Vue once per run (see [Vue Runtime](#vue-runtime-no-cdn-at-view-time)); add `--offline` to use the copy embedded in rendir instead.

### Custom Components

Rendir supports two syntaxes for custom components:

#### HTML-like Syntax

```markdown
<Alert type="info" title="Information">
This is an informational alert.
</Alert>
```

#### Special Markdown Syntax

```markdown
:::alert{type="warning" title="Warning"}
This is a warning alert.
:::
```

### Built-in Components

| Component | Syntax | Description |
|-----------|--------|-------------|
| Alert | `<Alert type="info">...</Alert>` | Callout boxes (info, warning, error) |
| YouTube | `<YouTube id="dQw4w9WgXcQ" />` | Embed YouTube videos |
| Tabs | `<Tabs>## Tab\nContent</Tabs>` | Tabbed content |
| Slide | `<Slide title="..." type="full">...</Slide>` | Slideshow slides |
| Search | `<Search placeholder="..." />` | Search interface |

#### Alert

```markdown
<Alert type="info" title="Information">
This is an informational alert.
</Alert>
```

Types: `info`, `warning`, `error`

#### YouTube

```markdown
<YouTube id="dQw4w9WgXcQ" />
```

#### Tabs

```markdown
<Tabs>
## Tab 1
Content for tab 1

## Tab 2
Content for tab 2

## Tab 3
Content for tab 3
</Tabs>
```

### Frontmatter

You can add metadata to your Markdown files using YAML frontmatter:

```markdown
---
title: My Page Title
author: Jane Smith
date: 2024-01-15
tags: [rust, static-site, markdown]
---

# Content starts here
```

Frontmatter values keep their YAML types (strings, numbers, booleans, lists,
nested maps) and are available to templates as `page.meta` / `item.meta`.
`layout:` picks the theme layout (see below); every other key is yours.

### Site Configuration

Put a `rendir.toml` in the input directory:

```toml
[site]
title = "My site"
description = "What it is about"
base_url = "https://example.gitlab.io/"
author = "me"
language = "en"
home = "index"            # id of the page written to index.html (default: index)

[build]
default_layout = "post"   # layout for pages without `layout:` (default: post)

[params]   # free-form; passed to templates untouched as `params`
links = [{ label = "GitHub", url = "https://github.com/me" }]
```

Unknown keys in `[site]` and `[build]` are an error (to catch typos) —
anything custom belongs in `[params]`. A broken `rendir.toml` fails the build.
Without a `rendir.toml`, the title, description, authors and language are read
from an mdbook `book.toml` if there is one.

`base_url` is the site's public address. It makes the links in `feed.xml`
absolute (feed readers need that; the build warns when it is missing) and the
`hreflang` alternates of multi-language sites. Everything else rendir writes
uses relative links, so a site works at any sub-path (e.g. GitLab project
pages).

### RSS Feed

Every item with a `date` goes into `<output>/feed.xml` (newest 20), with the
site title, description and `language`, an `atom:link rel="self"` and the
full post HTML in `content:encoded`.

### Themes and Layouts

`--template blog` uses the built-in blog theme; `--template path/to/theme`
uses your own. A theme is a folder of layouts:

```
my-theme/
├── index.html     # layout "index" — the home page's default
├── post.html      # layout "post"  — default for every other page
├── page.html      # any other name, chosen per page with `layout: page`
└── assets/        # copied as-is to <output>/assets/
```

(A single `.html` file also works: every layout is that file.)

Which layout renders a page is data, not folder structure:

1. the page's frontmatter `layout:`, else
2. `index` for the home page (`[site] home`, default `index.md`), else
3. `[build] default_layout` (default `post`).

A missing layout fails the build with the list of available ones. The home
page is written straight to `index.html` (no redirect page); every other page
mirrors its source path (`posts/hello.md` → `posts/hello.html`).

### Build-Time Placeholders `[[ … ]]`

Pages are mostly rendered by Vue (`{{ }}` stays Vue's). Where that is
impractical — `<title>`, meta tags, the post body for readers without JS —
rendir fills `[[ … ]]` at build time, from the same data as the page's store:

| Placeholder | Inserts |
|-------------|---------|
| `[[ page.meta.title ]]` | a value by dotted path, HTML-escaped |
| `[[ page.html \| raw ]]` | as-is, unescaped |
| `[[ page.meta.title ?? site.title ]]` | the first non-empty alternative |
| `[[ rendir.store ]]` | the page's store JSON (everything under `rendir.` is inserted as-is) |
| `[[ rendir.search_js ]]`, `[[ rendir.language_selector_js ]]` | shared client scripts |
| `[[ rendir.hreflang ]]` | `<link rel="alternate" hreflang>` tags (i18n builds) |
| `[[ root ]]` | relative path to the site root, e.g. `../` |
| `[[ assets ]]` | relative path to `assets/`, e.g. `../assets/` |

Available roots: `site`, `params`, `page` (with `meta`, `html`, `tags`,
`excerpt`, …), `root`, `assets`, `rendir`. Lists render comma-separated;
objects render empty. Unknown paths render empty and print a warning (except
`page.meta.*`: frontmatter is free-form, so an absent key is normal).
Anything that isn't a valid path (e.g. `a[[0]]` in JavaScript) is left alone,
and substitution is a single pass.

### Vue Store Data

Each template receives its data via an embedded JSON script tag:

```html
<script id="store-data" type="application/json">[[ rendir.store ]]</script>
```

Vue parses this and uses it as reactive store data.

#### SlideshowStore

```javascript
{
  title: "Presentation Title",
  slides: [
    { id: 0, type: "full", title: "Slide", content: "<p>HTML</p>", notes: "", images: [] }
  ],
  current_slide_index: 0,
  images: {}
}
```

#### SiteStore (every page of a site theme)

Rendir is data driven: it does not decide what a "post", "project" or "page"
is. Every markdown file becomes an item carrying its **full frontmatter,
typed, exactly as written** in `meta`, and the template decides what to show
(the built-in blog template lists every item with a `date`, newest first).

```javascript
{
  site: { title, description, base_url, author, language, home },  // [site] from rendir.toml
  params: { ... },          // [params] from rendir.toml, untouched
  page: {                   // the page being rendered
    id, url, meta, tags, excerpt, words,
    html: "<p>...</p>"      // its rendered body
  },
  root: "../",              // from this page to the site root; links are root + item.url
  items: [                  // every item except `page`, sorted by id
    {
      id: "posts/hello",            // path without .md
      url: "posts/hello.html",
      meta: { title: "Hello", date: "2024-01-15", draft: false, hero: { art: "chip" } },
      tags: ["rust", "intro"],      // meta.tags normalised (list or comma string)
      excerpt: "...",               // meta.description, else first ~150 chars of text
      words: 312
    }
  ],
  tags: [{ name: "rust", count: 3 }],   // over all items, most used first
  search_index: "{...}",    // search index (doc ids = item ids); only embedded
                            // into layouts that mention `search_index`
  languages: [              // Available languages for i18n
    { code: "en", name: "English", is_default: true },
    { code: "de", name: "Deutsch", is_default: false }
  ]
}
```

#### MdBookStore

```javascript
{
  title: "Book Title",
  chapters: [{ title, url, content, level, children, prev_chapter, next_chapter }],
  current_chapter: { title, url, content, ... },
  search_index: "{...}"  // JSON-serialized search index
}
```

## Vue Runtime (No CDN at View Time)

Built sites are meant to be "launch and forget": a static site left alone for
years should keep working. So Vue is never loaded from a CDN by the visitor's
browser — it is shipped with the site:

```
<output>/assets/rendir/
├── vue.js                  # Vue global production build
├── search.js               # rendir's client-side search
└── language-selector.js
```

Themes include them with `[[ rendir.vue ]]`, `[[ rendir.search_js ]]` and
`[[ rendir.language_selector_js ]]` (each becomes a `<script src>` with the
right relative path for the page).

Which Vue gets shipped is decided **at build time**:

1. rendir downloads the latest build matching `[build] vue` (default `"3"`,
   i.e. the newest 3.x; `"3.5"` or an exact `"3.5.46"` also work) — a rendir
   binary baked into a CI or Docker image may be years old, so the site still
   gets a current Vue.
2. If that fails (no network, timeout, bad response), the Vue build
   **embedded in rendir** is used, with a warning naming its version — as
   long as it satisfies `[build] vue`; otherwise the build fails.
3. `--offline` (or `RENDIR_OFFLINE=1`) skips the download and always uses the
   embedded copy, for reproducible builds.

`RENDIR_VUE_URL` overrides the download URL (e.g. an internal mirror). The
embedded version and its checksum are recorded in
`rendir-core/src/templates/vendor/README.md`.

## Full-Text Search

Rendir builds a **full-text search index** at build time:

1. **Rust** parses all documents, builds an inverted index (`BuiltSearchIndex`)
2. **Index** is serialized to JSON and embedded in the store's `search_index` field
3. **Client side** — a shared `ClientSearchIndex` class (in `templates/shared/search.js`) performs ranked search with:
   - Exact word matches (+1.0)
   - Title matches (+2.0)
   - Content matches (+1.0)
   - Snippet extraction with context

Both **blog** and **mdbook** templates use this same shared search component.

## Internationalization (i18n)

Rendir supports multi-language sites with automatic language detection and fallback.

> **Note:** mdbook i18n works differently and is not yet supported. Only **blog** and **slideshow** templates support multi-language sites.

### How It Works

1. **Language Detection** — Languages are automatically detected from subdirectories (e.g., `en/`, `de/`, `cs/`, `zh/`)
2. **Directory Structure** — Each language has its own subdirectory with markdown files
3. **Automatic Fallback** — If a page doesn't exist in a language, content falls back to the default language
4. **hreflang Tags** — SEO-friendly hreflang meta tags are automatically generated

### Directory Structure

```
content/
├── en/
│   ├── index.md
│   ├── about.md
│   └── posts/
│       └── getting-started.md
├── de/
│   ├── index.md
│   ├── about.md
│   └── posts/
│       └── getting-started.md
├── cs/                     # Czech - about.md missing, falls back to en/
│   ├── index.md
│   └── posts/
│       └── rust-history.md
└── zh/                     # Chinese - posts/ missing entirely, falls back to en/
    ├── index.md
    └── about.md
```

### Building i18n Sites

The build command automatically detects i18n structure:

```bash
cargo run -p rendir -- build \
  --input examples/i18n/content/ \
  --output /tmp/i18n-site/ \
  --template blog
```

This generates:

```
output/
├── index.html              # Language selector page
├── en/
│   ├── index.html
│   ├── about.html
│   └── posts/
├── de/
│   └── ...
├── cs/                     # Falls back to en/ for missing pages
│   └── ...
└── zh/                     # Falls back to en/ for missing pages
    └── ...
```

### Fallback Behavior

| Scenario | Behavior |
|----------|----------|
| Page exists in language | Uses that translation |
| Page missing in language | Falls back to default language content |
| Page missing in all languages | Page not generated |

### Language Selector Component

The blog template includes a Vue 3 `LanguageSelector` component that:
- Auto-hides when only one language exists
- Shows a dropdown with all available languages
- Works on **any page** - clicking a language switches to the **same page** in another language
- Uses native language names (e.g., "Deutsch" not "German")
- Automatically determines the current page path and generates language-switched URLs

For example, if you're on `/en/posts/getting-started.html`:
- Clicking "Deutsch" takes you to `/de/posts/getting-started.html`
- Clicking "Čeština" takes you to `/cs/posts/getting-started.html`

### Language Codes

Supported language codes with native names:

| Code | Native Name |
|------|-------------|
| en | English |
| de | Deutsch |
| cs | Čeština |
| zh | 中文 |
| fr | Français |
| es | Español |
| ja | 日本語 |
| ko | 한국어 |
| ru | Русский |
| ... | (and many more) |

## WebAssembly Usage

For browser usage, you can use the WASM build:

```html
<!DOCTYPE html>
<html>
<head>
    <title>Rendir WASM Demo</title>
</head>
<body>
    <div id="output"></div>

    <script type="module">
        import init, { Rendir } from './rendir_wasm.js';

        async function run() {
            await init();
            const rendir = new Rendir();

            const markdown = `
# Hello from Rendir

This is rendered using WebAssembly!

<Alert type="info" title="WebAssembly">
  Rendir is running directly in your browser via WASM.
</Alert>
            `;

            const html = rendir.render_markdown(markdown);
            document.getElementById('output').innerHTML = html;
        }

        run();
    </script>
</body>
</html>
```

## Project Structure

```
rendir/
├── rendir-core/      # Core library (parsing, rendering, components)
│   └── src/
│       ├── lib.rs           # Exports, tests
│       ├── markdown.rs      # Markdown parsing
│       ├── render.rs        # Template rendering + Vue store serialization
│       ├── search.rs        # Full-text search index builder
│       ├── types.rs         # Core types + Vue Store types
│       ├── vue.rs           # Vue component support
│       ├── mdbook.rs        # mdbook project parsing
│       ├── i18n.rs          # Internationalization support
│       ├── components/      # Component registry + builtins
│       └── templates/       # Built-in HTML templates
│           ├── blog/        # Blog Vue SPA templates
│           ├── slideshow/   # Slideshow Vue SPA templates
│           ├── mdbook/      # mdbook Vue SPA template
│           └── shared/      # Shared components (search.js, language-selector.js)
├── rendir/       # CLI application
├── rendir-wasm/      # WASM bindings
└── examples/            # Example projects
    ├── blog/            # Blog example
    ├── slideshow/       # Slideshow example
    ├── mdbook/          # mdbook ingestion example
    ├── search/          # Search functionality example
    └── i18n/            # Multi-language site example
```

## Development

### Prerequisites

- **Rust nightly** (required for `edition = "2024"`)
- wasm-pack (for WASM development)

### Building

```bash
# Build everything
cargo build

# Build WASM package
cd rendir-wasm
wasm-pack build --target web
cp ./demo/index.html ./dist/
cp ./pkg/* ./dist/
```
than just serve the `./dist/` folder

### Running Tests

```bash
cargo test
```

### Examples

Each template has a working example in `examples/`:

```bash
# Blog
cargo run -p rendir -- build -i examples/blog/content -o /tmp/blog -t blog

# Blog with live reload
cargo run -p rendir -- dev -i examples/blog/content -o /tmp/blog -t blog

# Slideshow
cargo run -p rendir -- build -i examples/slideshow/content -o /tmp/slideshow -t slideshow

# mdbook
cargo run -p rendir -- build -i examples/mdbook/content -o /tmp/mdbook -t mdbook

# Multi-language (i18n) - blog and slideshow templates
cargo run -p rendir -- build -i examples/i18n/content -o /tmp/i18n -t blog
```

## License

This project is licensed under the MIT License - see the LICENSE file for details.
