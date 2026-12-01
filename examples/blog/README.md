# Blog Example

This example demonstrates Rendir's blog template functionality.

## Structure

```
content/
├── index.md                      # Home page → index.html
└── posts/
    ├── 2024-01-15-welcome.md     # First post
    ├── 2024-02-01-getting-started-rust.md
    ├── 2024-02-15-building-web-apis.md
    └── 2024-03-01-understanding-ownership.md
```

## Architecture

```
Markdown → Rust: parse → Vue Store JSON → Vue SPA renders UI
```

Rust processes Markdown and outputs a **Vue Store** (JSON data structure) embedded in the HTML. Vue.js handles all rendering, filtering, and interactivity.

## Vue Store Data Structure

Rust provides this JSON to the Vue SPA via `<script id="store-data">`:

### SiteStore (Landing Page)

```javascript
{
  site: { title: "Rendir Blog", description: "...", base_url: "", author: "", language: "" },
  params: {},
  page: { id: "index", url: "index.html", meta: { title: "..." }, html: "<h1>...</h1>", ... },
  items: [
    {
      id: "posts/2024-01-15-welcome",
      url: "posts/2024-01-15-welcome.html",
      meta: { title: "Welcome to My Blog", date: "2024-01-15", author: "Jane Doe", tags: "intro, welcome" },
      tags: ["intro", "welcome"],
      excerpt: "First ~150 characters of the post, or its description…",
      words: 230
    }
    // ... every other item
  ],
  tags: [
    { name: "rust", count: 3 },
    { name: "programming", count: 5 }
  ]
}
```

See the main README for the full description. Site title and description come
from [`content/rendir.toml`](content/rendir.toml).

## Frontmatter Fields

Any frontmatter is passed to the template as `meta`, with its YAML types. The
built-in blog template uses:

| Field | Type | Description |
|-------|------|-------------|
| `title` | string | Post title (falls back to the file path) |
| `date` | date | Publication date (YYYY-MM-DD). Items **with** a date are listed as posts, newest first |
| `author` | string | Author name, shown if present |
| `tags` | string or list | Comma-separated tags or YAML array |
| `description` | string | Used as the excerpt; otherwise the start of the text is used |

## Tags Syntax

Tags can be YAML array or comma-separated string:

```yaml
---
title: "My Post"
tags: ["rust", "web", "tutorial"]
---
```

```yaml
---
title: "My Post"
tags: rust, web, tutorial
---
```

## Using the Blog Template

### Build entire blog:

```bash
cargo run -p rendir -- build \
  --input examples/blog/content/ \
  --output /tmp/blog/ \
  --template blog
```

### Convert single post:

```bash
cargo run -p rendir -- convert \
  --input content/posts/2024-01-15-welcome.md \
  --output output/post.html \
  --template blog
```

## Vue SPA Features

The home page (`index` layout) is a Vue.js SPA with:

- **Search** - Full-text search over all pages
- **Tag filtering** - Click tags to filter posts
- **Recent posts** - Sidebar listing of latest posts

Post pages (`post` layout) are filled in at build time, so they read fine
without JavaScript; Vue adds tags and previous/next links.

## Customizing the Theme

Copy `rendir-core/src/templates/blog/` to your own folder and build with
`--template my-theme`:

```
my-theme/
├── index.html      # layout "index" (home page)
├── post.html       # layout "post" (default for other pages)
└── assets/         # optional, copied to <output>/assets/
```

Add more layouts (`page.html`, `project.html`, …) and pick them per page with
`layout:` in frontmatter. See "Themes and Layouts" and "Build-Time
Placeholders" in the main README.

### Required Data Embed

To use the page's data from Vue, embed the store:

```html
<script id="store-data" type="application/json">[[ rendir.store ]]</script>
```

### Vue Store Access

```javascript
const store = JSON.parse(
  document.getElementById('store-data').textContent
);

// The current page, and every other item with its full frontmatter in `meta`
console.log(store.page.meta.title);
store.items
  .filter(item => item.meta.date)
  .forEach(item => console.log(item.meta.title, store.root + item.url, item.excerpt));
```

## WASM Compatibility

The blog works in WASM. When served from a WASM module:
- All filtering and navigation works client-side
- No server required
