use assert_cmd::Command;
use std::fs;
use std::process::Command as ProcessCommand;
use tempfile::TempDir;

/// The rendir binary, never downloading Vue (tests must not need the network).
fn rendir_cmd() -> Command {
    let mut cmd = Command::cargo_bin("rendir").unwrap();
    cmd.env("RENDIR_OFFLINE", "1");
    cmd
}

#[test]
#[ignore]
fn test_build_rust_lang_book() {
    let temp_dir = TempDir::new().unwrap();
    let temp_path = temp_dir.path().to_path_buf();
    let book_dir = temp_path.join("book");
    let output_dir = temp_path.join("output");

    println!("\n\n===== TEST OUTPUT LOCATION =====");
    println!("Output dir: {}", output_dir.display());
    println!("Temp dir will NOT be deleted: {}", temp_path.display());
    println!("==============================\n\n");

    // Keep temp_dir alive to prevent deletion
    std::mem::forget(temp_dir);

    println!("Cloning rust-lang/book...");
    let clone_result = ProcessCommand::new("git")
        .args([
            "clone",
            "--depth",
            "1",
            "https://github.com/rust-lang/book",
            book_dir.to_str().unwrap(),
        ])
        .output();

    match clone_result {
        Ok(output) if output.status.success() => {}
        _ => {
            println!("Skipping test: failed to clone rust-lang/book");
            return;
        }
    }

    println!("Building rust-lang/book with rendir...");
    let result = rendir_cmd()
        .arg("build")
        .arg("--input")
        .arg(&book_dir)
        .arg("--output")
        .arg(&output_dir)
        .arg("--template")
        .arg("mdbook")
        .output();

    let output = match result {
        Ok(output) => output,
        Err(e) => {
            panic!("Failed to run build command: {}", e);
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    if !output.status.success() {
        eprintln!("Build failed. stderr: {}", stderr);
    }
    println!("Build output: {}", stdout);

    assert!(output.status.success(), "Failed to build rust-lang/book");
    assert!(
        output_dir.join("index.html").exists(),
        "index.html not generated"
    );
}

#[test]
#[ignore]
fn test_build_mdbook_documentation() {
    let temp_dir = TempDir::new().unwrap();
    let temp_path = temp_dir.path().to_path_buf();
    let mdbook_dir = temp_path.join("mdbook");
    let output_dir = temp_path.join("output");

    println!("\n\n===== TEST OUTPUT LOCATION =====");
    println!("Output dir: {}", output_dir.display());
    println!("Temp dir will NOT be deleted: {}", temp_path.display());
    println!("==============================\n\n");

    // Keep temp_dir alive to prevent deletion
    std::mem::forget(temp_dir);

    println!("Cloning rust-lang/mdBook...");
    let clone_result = ProcessCommand::new("git")
        .args([
            "clone",
            "--depth",
            "1",
            "https://github.com/rust-lang/mdBook",
            mdbook_dir.to_str().unwrap(),
        ])
        .output();

    match clone_result {
        Ok(output) if output.status.success() => {}
        _ => {
            println!("Skipping test: failed to clone rust-lang/mdBook");
            return;
        }
    }

    let guide_dir = mdbook_dir.join("guide");
    if !guide_dir.exists() {
        println!("Skipping test: mdBook guide directory not found");
        return;
    }

    println!("guide/ dir contents:");
    for entry in std::fs::read_dir(&guide_dir).unwrap() {
        println!("  {:?}", entry.unwrap().path());
    }

    let result = rendir_cmd()
        .arg("build")
        .arg("--input")
        .arg(&guide_dir)
        .arg("--output")
        .arg(&output_dir)
        .arg("--template")
        .arg("mdbook")
        .output();

    let output = match result {
        Ok(output) => output,
        Err(e) => {
            panic!("Failed to run build command: {}", e);
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    // Debug: list output directory contents
    if output_dir.exists() {
        println!("Output directory exists, contents:");
        for entry in std::fs::read_dir(&output_dir).unwrap() {
            println!("  {:?}", entry.unwrap().path());
        }
    } else {
        println!("Output directory does not exist");
    }

    println!("Build stdout: {}", stdout);
    if !output.status.success() {
        eprintln!("Build failed. stderr: {}", stderr);
    }

    assert!(
        output.status.success(),
        "Failed to build mdBook documentation"
    );

    // mdBook outputs to src/ subdirectory when building guide
    let src_output_dir = output_dir.join("src");
    let has_html = src_output_dir.exists()
        && std::fs::read_dir(&src_output_dir).unwrap().any(|e| {
            let path = e.unwrap().path();
            path.is_file() && path.extension().map_or(false, |ext| ext == "html")
        });

    assert!(has_html, "No HTML files generated in output/src/");

    // Check for specific expected files
    assert!(
        src_output_dir.join("README.html").exists() || src_output_dir.join("SUMMARY.html").exists(),
        "Expected README.html or SUMMARY.html not found"
    );
}

#[test]
fn test_i18n_build_with_fallback() {
    let temp_dir = TempDir::new().unwrap();
    let content_dir = temp_dir.path().join("content");
    let output_dir = temp_dir.path().join("output");

    // Create en/ and cs/ directories
    let en_dir = content_dir.join("en");
    let cs_dir = content_dir.join("cs");
    fs::create_dir_all(&en_dir).unwrap();
    fs::create_dir_all(&cs_dir).unwrap();

    // English has index.md and about.md
    fs::write(
        en_dir.join("index.md"),
        r#"---
title: "Welcome"
---
# Welcome to the Site
"#,
    )
    .unwrap();
    fs::write(
        en_dir.join("about.md"),
        r#"---
title: "About Us"
---
# About Us
"#,
    )
    .unwrap();

    // Czech only has index.md (about.md is missing - should fallback)
    fs::write(
        cs_dir.join("index.md"),
        r#"---
title: "Vítejte"
---
# Vítejte na stránkách
"#,
    )
    .unwrap();

    rendir_cmd()
        .arg("build")
        .arg("--input")
        .arg(&content_dir)
        .arg("--output")
        .arg(&output_dir)
        .arg("--template")
        .arg("blog")
        .assert()
        .success();

    // Check that root index.html exists (language selector page)
    assert!(output_dir.join("index.html").exists());
    let root_content = fs::read_to_string(output_dir.join("index.html")).unwrap();
    assert!(root_content.contains("Select your language"));

    // Check en/ directory exists
    assert!(output_dir.join("en").is_dir());
    assert!(output_dir.join("en").join("index.html").exists());
    assert!(output_dir.join("en").join("about.html").exists());

    // Check cs/ directory exists
    assert!(output_dir.join("cs").is_dir());
    assert!(output_dir.join("cs").join("index.html").exists());

    // cs/about.html should exist (fallback from English)
    assert!(output_dir.join("cs").join("about.html").exists());
    let cs_about = fs::read_to_string(output_dir.join("cs").join("about.html")).unwrap();
    // Should contain fallback content (English "About Us")
    assert!(cs_about.contains("About Us"));
}

#[test]
fn test_i18n_build_detects_all_languages() {
    let temp_dir = TempDir::new().unwrap();
    let content_dir = temp_dir.path().join("content");
    let output_dir = temp_dir.path().join("output");

    // Create en/, de/, fr/ directories
    for lang in &["en", "de", "fr"] {
        let lang_dir = content_dir.join(lang);
        fs::create_dir_all(&lang_dir).unwrap();
        fs::write(
            lang_dir.join("index.md"),
            &format!("---\ntitle: \"Home - {}\"\n---\n# {}", lang, lang),
        )
        .unwrap();
    }

    rendir_cmd()
        .arg("build")
        .arg("--input")
        .arg(&content_dir)
        .arg("--output")
        .arg(&output_dir)
        .arg("--template")
        .arg("blog")
        .assert()
        .success();

    // All language directories should exist
    assert!(output_dir.join("en").is_dir());
    assert!(output_dir.join("de").is_dir());
    assert!(output_dir.join("fr").is_dir());

    // Check root index has (relative) links to all languages
    let root_content = fs::read_to_string(output_dir.join("index.html")).unwrap();
    assert!(root_content.contains(r#"href="en/""#));
    assert!(root_content.contains(r#"href="de/""#));
    assert!(root_content.contains(r#"href="fr/""#));
}

#[test]
fn test_i18n_blog_landing_page() {
    let temp_dir = TempDir::new().unwrap();
    let content_dir = temp_dir.path().join("content");
    let output_dir = temp_dir.path().join("output");

    // Create en/ and de/ with landing pages
    let en_dir = content_dir.join("en");
    let de_dir = content_dir.join("de");
    fs::create_dir_all(&en_dir).unwrap();
    fs::create_dir_all(&de_dir).unwrap();

    fs::write(
        en_dir.join("index.md"),
        r#"---
title: "My Blog"
---
# Welcome
"#,
    )
    .unwrap();
    fs::write(
        de_dir.join("index.md"),
        r#"---
title: "Mein Blog"
---
# German Content
"#,
    )
    .unwrap();

    rendir_cmd()
        .arg("build")
        .arg("--input")
        .arg(&content_dir)
        .arg("--output")
        .arg(&output_dir)
        .arg("--template")
        .arg("blog")
        .assert()
        .success();

    // Should create en/index.html
    assert!(output_dir.join("en").join("index.html").exists());
    assert!(output_dir.join("de").join("index.html").exists());

    // Check that hreflang tags are present
    let en_index = fs::read_to_string(output_dir.join("en").join("index.html")).unwrap();
    assert!(en_index.contains("hreflang"));

    // Check German landing has German title
    let de_index = fs::read_to_string(output_dir.join("de").join("index.html")).unwrap();
    // Title is rendered via Vue, so check for the title tag content
    assert!(de_index.contains("<title>Mein Blog</title>") || de_index.contains("Mein Blog"));
}

#[test]
fn test_convert_single_file() {
    let temp_dir = TempDir::new().unwrap();
    let input_path = temp_dir.path().join("input.md");
    let output_path = temp_dir.path().join("output.html");

    fs::write(
        &input_path,
        r#"---
title: "Test Post"
---

# Hello World

This is a test.
"#,
    )
    .unwrap();

    rendir_cmd()
        .arg("convert")
        .arg("--input")
        .arg(&input_path)
        .arg("--output")
        .arg(&output_path)
        .assert()
        .success();

    assert!(output_path.exists());
    let content = fs::read_to_string(&output_path).unwrap();
    assert!(content.contains("Hello World"));
    assert!(content.contains("Test Post"));
}

#[test]
fn test_convert_with_template() {
    let temp_dir = TempDir::new().unwrap();
    let input_path = temp_dir.path().join("input.md");
    let output_path = temp_dir.path().join("output.html");

    fs::write(
        &input_path,
        r#"---
title: "Test Post"
---

# Hello World
"#,
    )
    .unwrap();

    rendir_cmd()
        .arg("convert")
        .arg("--input")
        .arg(&input_path)
        .arg("--output")
        .arg(&output_path)
        .arg("--template")
        .arg("slideshow")
        .assert()
        .success();

    assert!(output_path.exists());
}

#[test]
fn test_convert_nonexistent_input() {
    let temp_dir = TempDir::new().unwrap();
    let output_path = temp_dir.path().join("output.html");

    rendir_cmd()
        .arg("convert")
        .arg("--input")
        .arg("/nonexistent/input.md")
        .arg("--output")
        .arg(&output_path)
        .assert()
        .failure();
}

#[test]
fn test_build_blog_directory() {
    let temp_dir = TempDir::new().unwrap();
    let content_dir = temp_dir.path().join("content");
    let output_dir = temp_dir.path().join("output");
    fs::create_dir(&content_dir).unwrap();
    fs::create_dir(&output_dir).unwrap();

    fs::write(
        content_dir.join("index.md"),
        r#"---
title: "Test Blog"
template: blog-landing
---

# Welcome
"#,
    )
    .unwrap();

    rendir_cmd()
        .arg("build")
        .arg("--input")
        .arg(&content_dir)
        .arg("--output")
        .arg(&output_dir)
        .arg("--template")
        .arg("blog")
        .assert()
        .success();

    assert!(output_dir.join("index.html").exists());
}

#[test]
fn test_build_nonexistent_directory() {
    let temp_dir = TempDir::new().unwrap();
    let output_dir = temp_dir.path().join("output");

    rendir_cmd()
        .arg("build")
        .arg("--input")
        .arg("/nonexistent/content")
        .arg("--output")
        .arg(&output_dir)
        .assert()
        .failure();
}

#[test]
fn test_help_flag() {
    rendir_cmd()
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_convert_help() {
    rendir_cmd()
        .arg("convert")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_build_help() {
    rendir_cmd()
        .arg("build")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_build_copies_local_images() {
    let temp_dir = TempDir::new().unwrap();
    let content_dir = temp_dir.path().join("content");
    let output_dir = temp_dir.path().join("output");
    fs::create_dir(&content_dir).unwrap();

    let images_dir = content_dir.join("images");
    fs::create_dir(&images_dir).unwrap();

    fs::write(
        content_dir.join("index.md"),
        r#"---
title: "Test Page"
---

# Test

![Logo](images/logo.png)

Some text with ![Icon](images/icon.png) inline.
"#,
    )
    .unwrap();

    fs::write(images_dir.join("logo.png"), "PNG_DATA").unwrap();
    fs::write(images_dir.join("icon.png"), "PNG_DATA").unwrap();

    rendir_cmd()
        .arg("build")
        .arg("--input")
        .arg(&content_dir)
        .arg("--output")
        .arg(&output_dir)
        .assert()
        .success();

    assert!(output_dir.join("index.html").exists());
    assert!(output_dir.join("images").is_dir());
    assert!(output_dir.join("images").join("logo.png").exists());
    assert!(output_dir.join("images").join("icon.png").exists());
}

#[test]
fn test_build_copies_local_files_from_links() {
    let temp_dir = TempDir::new().unwrap();
    let content_dir = temp_dir.path().join("content");
    let output_dir = temp_dir.path().join("output");
    fs::create_dir(&content_dir).unwrap();

    let docs_dir = content_dir.join("docs");
    fs::create_dir(&docs_dir).unwrap();

    fs::write(
        content_dir.join("index.md"),
        r#"---
title: "Test Page"
---

# Test

[Download Guide](docs/guide.pdf)
"#,
    )
    .unwrap();

    fs::write(docs_dir.join("guide.pdf"), "PDF_DATA").unwrap();

    rendir_cmd()
        .arg("build")
        .arg("--input")
        .arg(&content_dir)
        .arg("--output")
        .arg(&output_dir)
        .assert()
        .success();

    assert!(output_dir.join("index.html").exists());
}

#[test]
fn test_build_ignores_external_urls() {
    let temp_dir = TempDir::new().unwrap();
    let content_dir = temp_dir.path().join("content");
    let output_dir = temp_dir.path().join("output");
    fs::create_dir(&content_dir).unwrap();

    fs::write(
        content_dir.join("index.md"),
        r#"---
title: "Test Page"
---

# Test

![External Image](https://example.com/image.png)

[External Link](https://example.com/page.html)
"#,
    )
    .unwrap();

    rendir_cmd()
        .arg("build")
        .arg("--input")
        .arg(&content_dir)
        .arg("--output")
        .arg(&output_dir)
        .assert()
        .success();

    assert!(output_dir.join("index.html").exists());
}

#[test]
fn test_convert_copies_local_images() {
    let temp_dir = TempDir::new().unwrap();
    let input_path = temp_dir.path().join("input.md");
    let output_path = temp_dir.path().join("output.html");
    let images_dir = temp_dir.path().join("images");
    fs::create_dir(&images_dir).unwrap();

    fs::write(
        &input_path,
        r#"---
title: "Test Post"
---

# Hello World

![Logo](images/logo.png)
"#,
    )
    .unwrap();

    fs::write(images_dir.join("logo.png"), "PNG_DATA").unwrap();

    rendir_cmd()
        .arg("convert")
        .arg("--input")
        .arg(&input_path)
        .arg("--output")
        .arg(&output_path)
        .assert()
        .success();

    assert!(output_path.exists());
    assert!(
        output_path
            .parent()
            .unwrap()
            .join("images")
            .join("logo.png")
            .exists()
    );
}

#[test]
fn test_build_with_nested_subdirectory_images() {
    let temp_dir = TempDir::new().unwrap();
    let content_dir = temp_dir.path().join("content");
    let output_dir = temp_dir.path().join("output");
    fs::create_dir(&content_dir).unwrap();

    let chapter_dir = content_dir.join("chapter1");
    fs::create_dir(&chapter_dir).unwrap();
    let images_dir = chapter_dir.join("images");
    fs::create_dir(&images_dir).unwrap();

    fs::write(
        chapter_dir.join("index.md"),
        r#"---
title: "Chapter 1"
---

# Chapter One

![Diagram](images/diagram.png)
"#,
    )
    .unwrap();

    fs::write(images_dir.join("diagram.png"), "PNG_DATA").unwrap();

    rendir_cmd()
        .arg("build")
        .arg("--input")
        .arg(&content_dir)
        .arg("--output")
        .arg(&output_dir)
        .assert()
        .success();

    assert!(output_dir.join("chapter1").join("index.html").exists());
    assert!(
        output_dir
            .join("chapter1")
            .join("images")
            .join("diagram.png")
            .exists()
    );
}

#[test]
fn test_build_creates_remote_assets_directory() {
    let temp_dir = TempDir::new().unwrap();
    let content_dir = temp_dir.path().join("content");
    let output_dir = temp_dir.path().join("output");
    fs::create_dir(&content_dir).unwrap();

    fs::write(
        content_dir.join("index.md"),
        r#"---
title: "Test Page"
---

# Test

![Remote Image](https://example.com/image.png)
"#,
    )
    .unwrap();

    rendir_cmd()
        .arg("build")
        .arg("--input")
        .arg(&content_dir)
        .arg("--output")
        .arg(&output_dir)
        .assert()
        .success();

    assert!(output_dir.join("index.html").exists());
}

#[test]
fn test_parse_markdown_extracts_remote_references() {
    use rendir_core::markdown::parse_markdown_with_path;
    use std::path::PathBuf;

    let content = r#"---
title: Test
---

# Hello

![Remote Logo](https://example.com/logo.png)

Some text.
"#;
    let item = parse_markdown_with_path(content, None, Some(PathBuf::from("/project/page.md")));
    assert!(!item.remote_references.is_empty());
    assert!(
        item.remote_references
            .contains(&"https://example.com/logo.png".to_string())
    );
}

#[test]
fn test_parse_markdown_separates_local_and_remote() {
    use rendir_core::markdown::parse_markdown_with_path;
    use std::path::PathBuf;

    let content = r#"---
title: Test
---

# Hello

![Remote](https://example.com/remote.png)
![Local](images/local.png)
"#;
    let item = parse_markdown_with_path(content, None, Some(PathBuf::from("/project/page.md")));
    assert!(!item.remote_references.is_empty());
    assert!(item.image_references.len() >= 1);
}

/// Extract and parse the `STORE_DATA` JSON embedded in a generated page.
fn embedded_store(html: &str) -> serde_json::Value {
    let start_tag = r#"<script id="store-data" type="application/json">"#;
    let start = html.find(start_tag).expect("store-data script") + start_tag.len();
    let end = start + html[start..].find("</script>").expect("end of store-data");
    serde_json::from_str(&html[start..end]).expect("valid store JSON")
}

#[test]
fn test_blog_site_store_is_data_driven() {
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("content");
    let output = temp_dir.path().join("output");
    fs::create_dir_all(content.join("posts")).unwrap();
    fs::create_dir_all(content.join("projects")).unwrap();

    fs::write(
        content.join("rendir.toml"),
        "[site]\ntitle = \"hahihula\"\ndescription = \"Maker\"\n\n[params]\nsince = 2008\n",
    )
    .unwrap();
    // book.toml must not override rendir.toml
    fs::write(content.join("book.toml"), "[book]\ntitle = \"Book\"\n").unwrap();
    fs::write(
        content.join("index.md"),
        "---\ntitle: Home\n---\nIntro <b>text</b> </script> end\n",
    )
    .unwrap();
    fs::write(
        content.join("posts/hello.md"),
        "---\ntitle: Hello\ndate: 2026-11-22\ntags: meta, rust\n---\nPoint it at a directory. Watch out for </script> tags.\n",
    )
    .unwrap();
    fs::write(
        content.join("projects/thing.md"),
        "---\ntitle: Thing\ntype: project\nweight: 2\ndescription: A thing.\n---\nBody\n",
    )
    .unwrap();

    rendir_cmd()
        .args(["build", "--input"])
        .arg(&content)
        .arg("--output")
        .arg(&output)
        .args(["--template", "blog"])
        .assert()
        .success();

    let landing = fs::read_to_string(output.join("index.html")).unwrap();
    assert!(landing.contains("<title>Home</title>"), "page title fills <title>");
    let store = embedded_store(&landing);

    assert_eq!(store["site"]["title"], "hahihula");
    assert_eq!(store["site"]["description"], "Maker");
    assert_eq!(store["params"]["since"], 2008);
    assert_eq!(store["page"]["meta"]["title"], "Home");
    assert!(store["page"]["html"].as_str().unwrap().contains("<b>text</b>"));
    // Raw `</script>` in content must not terminate the store script early.
    assert!(store["page"]["html"].as_str().unwrap().contains("</script> end"));

    // Items are not filtered by folder; sorted by id.
    let items = store["items"].as_array().unwrap();
    let ids: Vec<_> = items.iter().map(|i| i["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["posts/hello", "projects/thing"]);

    let hello = &items[0];
    assert_eq!(hello["url"], "posts/hello.html");
    assert_eq!(hello["tags"], serde_json::json!(["meta", "rust"]));
    assert!(hello["excerpt"].as_str().unwrap().starts_with("Point it at a directory."));

    let thing = &items[1];
    assert_eq!(thing["meta"]["weight"], 2, "frontmatter keeps its types");
    assert_eq!(thing["meta"]["type"], "project");
    assert_eq!(thing["excerpt"], "A thing.");
}

fn build_site(content: &std::path::Path, output: &std::path::Path, template: &std::path::Path) -> assert_cmd::assert::Assert {
    rendir_cmd()
        .args(["build", "--input"])
        .arg(content)
        .arg("--output")
        .arg(output)
        .arg("--template")
        .arg(template)
        .assert()
}

#[test]
fn test_custom_theme_layouts_home_and_assets() {
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("content");
    let theme = temp_dir.path().join("theme");
    let output = temp_dir.path().join("output");
    fs::create_dir_all(content.join("posts")).unwrap();
    fs::create_dir_all(theme.join("assets/css")).unwrap();

    fs::write(
        content.join("rendir.toml"),
        "[site]\ntitle = \"T & Co\"\nhome = \"landing\"\n\n[build]\ndefault_layout = \"article\"\n\n[params]\nos = \"Espressif\"\n",
    )
    .unwrap();
    fs::write(content.join("landing.md"), "---\ntitle: Home\n---\nWelcome\n").unwrap();
    fs::write(content.join("about.md"), "---\ntitle: About\nlayout: page\n---\nMe\n").unwrap();
    fs::write(content.join("posts/a.md"), "---\ntitle: <A>\ndate: 2026-01-01\n---\nBody of a\n").unwrap();

    fs::write(
        theme.join("index.html"),
        "<title>[[ site.title ]]</title>home:[[ page.meta.title ]] os:[[ params.os ]] css:[[ assets ]]css/site.css\n<script id=\"store-data\" type=\"application/json\">[[ rendir.store ]]</script>",
    )
    .unwrap();
    fs::write(
        theme.join("article.html"),
        "<h1>[[ page.meta.title ]]</h1>[[ page.html | raw ]]<a href=\"[[ root ]]index.html\">home</a> css:[[ assets ]]css/site.css [[ page.nope ]]\n<script id=\"store-data\" type=\"application/json\">[[ rendir.store ]]</script>",
    )
    .unwrap();
    fs::write(theme.join("page.html"), "page:[[ page.meta.title ]] js: a[[0]]").unwrap();
    fs::write(theme.join("assets/css/site.css"), "body{}").unwrap();

    let assert = build_site(&content, &output, &theme).success();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).to_string();
    assert!(stderr.contains("[[ page.nope ]] is not defined"), "warns about unknown paths: {stderr}");

    // Home page (`[site] home`) goes to index.html, nothing at landing.html.
    let home = fs::read_to_string(output.join("index.html")).unwrap();
    assert!(!output.join("landing.html").exists());
    assert!(home.contains("<title>T &amp; Co</title>"), "{home}");
    assert!(home.contains("home:Home os:Espressif css:assets/css/site.css"), "{home}");
    let store = embedded_store(&home);
    assert_eq!(store["page"]["id"], "landing");
    assert_eq!(store["page"]["url"], "index.html");
    assert_eq!(store["root"], "");
    assert_eq!(store["search_index"], "", "index only embedded where the layout mentions it");

    // Default layout from [build], nested page gets relative root/assets.
    let post = fs::read_to_string(output.join("posts/a.html")).unwrap();
    assert!(post.contains("<h1>&lt;A&gt;</h1><p>Body of a</p>"), "{post}");
    assert!(post.contains("href=\"../index.html\""), "{post}");
    assert!(post.contains("css:../assets/css/site.css"), "{post}");
    let post_store = embedded_store(&post);
    assert_eq!(post_store["page"]["id"], "posts/a");
    assert_eq!(post_store["root"], "../");
    let ids: Vec<_> = post_store["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["about", "landing"], "every item except the page itself");
    let landing = post_store["items"].as_array().unwrap().iter().find(|i| i["id"] == "landing").unwrap();
    assert_eq!(landing["url"], "index.html", "links to the home page point at index.html");

    // `layout:` in frontmatter wins; non-placeholder `[[` survives.
    let about = fs::read_to_string(output.join("about.html")).unwrap();
    assert_eq!(about, "page:About js: a[[0]]");

    // Theme assets copied.
    assert_eq!(fs::read_to_string(output.join("assets/css/site.css")).unwrap(), "body{}");
}

#[test]
fn test_missing_layout_fails_the_build() {
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("content");
    let theme = temp_dir.path().join("theme");
    fs::create_dir_all(&content).unwrap();
    fs::create_dir_all(&theme).unwrap();
    fs::write(content.join("index.md"), "---\ntitle: Home\n---\nx\n").unwrap();
    fs::write(content.join("about.md"), "---\nlayout: gallery\n---\nx\n").unwrap();
    fs::write(theme.join("index.html"), "[[ page.html | raw ]]").unwrap();

    let assert = build_site(&content, &temp_dir.path().join("out"), &theme).failure();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).to_string();
    assert!(stderr.contains("layout 'gallery' not found"), "{stderr}");
    assert!(stderr.contains("available: index"), "{stderr}");
}

#[test]
fn test_search_index_embedded_only_where_used() {
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("content");
    let theme = temp_dir.path().join("theme");
    let output = temp_dir.path().join("out");
    fs::create_dir_all(&content).unwrap();
    fs::create_dir_all(&theme).unwrap();
    fs::write(content.join("index.md"), "Home\n").unwrap();
    fs::write(content.join("other.md"), "Other\n").unwrap();
    let store_tag = "<script id=\"store-data\" type=\"application/json\">[[ rendir.store ]]</script>";
    fs::write(theme.join("index.html"), format!("{store_tag}<script>/* uses store.search_index */</script>")).unwrap();
    fs::write(theme.join("post.html"), store_tag).unwrap();

    build_site(&content, &output, &theme).success();
    let home = embedded_store(&fs::read_to_string(output.join("index.html")).unwrap());
    let other = embedded_store(&fs::read_to_string(output.join("other.html")).unwrap());
    assert_ne!(home["search_index"], "");
    assert_eq!(other["search_index"], "");
}

/// Minimal blog content for runtime tests.
fn write_min_blog(content: &std::path::Path, rendir_toml: &str) {
    fs::create_dir_all(content.join("posts")).unwrap();
    fs::write(content.join("rendir.toml"), rendir_toml).unwrap();
    fs::write(content.join("index.md"), "---\ntitle: Home\n---\nHi\n").unwrap();
    fs::write(content.join("posts/a.md"), "---\ntitle: A\ndate: 2026-01-01\n---\nA\n").unwrap();
}

/// Serve `body` for every request on a local port; returns the URL.
fn serve_once_forever(status: &'static str, body: &'static str) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/vue.global.prod.js", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    url
}

fn embedded_vue() -> String {
    fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../rendir-core/src/templates/vendor/vue.global.prod.js"),
    )
    .unwrap()
}

/// Every generated file under `dir`, as text (binary files skipped).
fn all_text_files(dir: &std::path::Path) -> Vec<(std::path::PathBuf, String)> {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| fs::read_to_string(e.path()).ok().map(|t| (e.path().to_path_buf(), t)))
        .collect()
}

#[test]
fn test_offline_build_ships_embedded_vue_and_no_cdn() {
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("content");
    let output = temp_dir.path().join("out");
    write_min_blog(&content, "[site]\ntitle = \"x\"\n");

    rendir_cmd()
        .args(["build", "--offline", "-t", "blog", "-i"])
        .arg(&content)
        .arg("-o")
        .arg(&output)
        .assert()
        .success();

    assert_eq!(fs::read_to_string(output.join("assets/rendir/vue.js")).unwrap(), embedded_vue());
    assert!(output.join("assets/rendir/search.js").exists());

    let home = fs::read_to_string(output.join("index.html")).unwrap();
    assert!(home.contains(r#"<script src="assets/rendir/vue.js"></script>"#), "{home}");
    assert!(home.contains(r#"<script src="assets/rendir/search.js"></script>"#));
    let post = fs::read_to_string(output.join("posts/a.html")).unwrap();
    assert!(post.contains(r#"<script src="../assets/rendir/vue.js"></script>"#), "{post}");

    for (path, text) in all_text_files(&output) {
        if path.ends_with("vue.js") {
            continue;
        }
        assert!(!text.contains("unpkg.com"), "CDN reference in {}", path.display());
        assert!(!text.contains("{{RENDIR_VUE_SRC}}"), "unresolved placeholder in {}", path.display());
    }
}

#[test]
fn test_fresh_vue_downloaded_from_mirror() {
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("content");
    let output = temp_dir.path().join("out");
    write_min_blog(&content, "[build]\nvue = \"3\"\n");
    let url = serve_once_forever("200 OK", "/**\n* vue v3.9.1\n**/var Vue=function(){}();");

    let assert = Command::cargo_bin("rendir")
        .unwrap()
        .env("RENDIR_VUE_URL", &url)
        .args(["build", "-t", "blog", "-i"])
        .arg(&content)
        .arg("-o")
        .arg(&output)
        .assert()
        .success();
    let stdout = String::from_utf8_lossy(&assert.get_output().stdout).to_string();
    assert!(stdout.contains("Vue 3.9.1 (downloaded from"), "{stdout}");
    assert!(fs::read_to_string(output.join("assets/rendir/vue.js")).unwrap().contains("vue v3.9.1"));
}

#[test]
fn test_vue_falls_back_to_embedded_when_download_is_unusable() {
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("content");
    write_min_blog(&content, "");

    // Wrong major, an error page, and an unreachable host all fall back.
    let wrong_major = serve_once_forever("200 OK", "/** vue v4.0.0 **/var Vue=1");
    let not_found = serve_once_forever("404 Not Found", "nope");
    for url in [wrong_major, not_found, "http://127.0.0.1:9/vue.js".to_string()] {
        let output = temp_dir.path().join(format!("out-{}", url.len()));
        let assert = Command::cargo_bin("rendir")
            .unwrap()
            .env("RENDIR_VUE_URL", &url)
            .args(["build", "-t", "blog", "-i"])
            .arg(&content)
            .arg("-o")
            .arg(&output)
            .assert()
            .success();
        let stderr = String::from_utf8_lossy(&assert.get_output().stderr).to_string();
        assert!(stderr.contains("could not download Vue"), "{url}: {stderr}");
        assert!(stderr.contains("using the embedded Vue"), "{url}: {stderr}");
        assert_eq!(fs::read_to_string(output.join("assets/rendir/vue.js")).unwrap(), embedded_vue());
    }
}

#[test]
fn test_offline_fails_when_embedded_vue_does_not_match() {
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("content");
    write_min_blog(&content, "[build]\nvue = \"4\"\n");
    let assert = rendir_cmd()
        .args(["build", "-t", "blog", "-i"])
        .arg(&content)
        .arg("-o")
        .arg(temp_dir.path().join("out"))
        .assert()
        .failure();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).to_string();
    assert!(stderr.contains("does not satisfy [build] vue = \"4\""), "{stderr}");
}

#[test]
fn test_mdbook_pages_use_local_vue() {
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("book");
    let output = temp_dir.path().join("out");
    fs::create_dir_all(content.join("src/part")).unwrap();
    fs::write(content.join("book.toml"), "[book]\ntitle = \"B\"\n").unwrap();
    fs::write(content.join("src/SUMMARY.md"), "# Summary\n\n- [Intro](intro.md)\n- [Deep](part/deep.md)\n").unwrap();
    fs::write(content.join("src/intro.md"), "# Intro\n").unwrap();
    fs::write(content.join("src/part/deep.md"), "# Deep\n").unwrap();

    rendir_cmd()
        .args(["build", "-t", "mdbook", "-i"])
        .arg(&content)
        .arg("-o")
        .arg(&output)
        .assert()
        .success();

    let intro = fs::read_to_string(output.join("intro.html")).unwrap();
    assert!(intro.contains(r#"<script src="assets/rendir/vue.js"></script>"#));
    let deep = fs::read_to_string(output.join("part/deep.html")).unwrap();
    assert!(deep.contains(r#"<script src="../assets/rendir/vue.js"></script>"#));
    assert!(output.join("assets/rendir/vue.js").exists());
}

#[test]
fn test_rss_links_are_absolute_with_base_url() {
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("content");
    let output = temp_dir.path().join("out");
    write_min_blog(
        &content,
        "[site]\ntitle = \"x\"\nbase_url = \"https://example.gitlab.io/sub\"\nlanguage = \"cs\"\n",
    );
    let assert = rendir_cmd()
        .args(["build", "-t", "blog", "-i"])
        .arg(&content)
        .arg("-o")
        .arg(&output)
        .assert()
        .success();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).to_string();
    assert!(!stderr.contains("base_url is not set"), "{stderr}");

    let feed = fs::read_to_string(output.join("feed.xml")).unwrap();
    assert!(feed.contains("<link>https://example.gitlab.io/sub/</link>"), "{feed}");
    assert!(feed.contains("<link>https://example.gitlab.io/sub/posts/a.html</link>"), "{feed}");
    assert!(feed.contains("<guid>https://example.gitlab.io/sub/posts/a.html</guid>"), "{feed}");
    assert!(feed.contains(r#"<atom:link href="https://example.gitlab.io/sub/feed.xml" rel="self""#), "{feed}");
    assert!(feed.contains("<language>cs</language>"), "{feed}");
}

#[test]
fn test_rss_without_base_url_warns() {
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("content");
    write_min_blog(&content, "");
    let assert = rendir_cmd()
        .args(["build", "-t", "blog", "-i"])
        .arg(&content)
        .arg("-o")
        .arg(temp_dir.path().join("out"))
        .assert()
        .success();
    let stderr = String::from_utf8_lossy(&assert.get_output().stderr).to_string();
    assert!(stderr.contains("base_url is not set"), "{stderr}");
}

#[test]
fn test_single_language_slideshow_embeds_slides() {
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("content");
    let output = temp_dir.path().join("out");
    fs::create_dir_all(&content).unwrap();
    fs::write(
        content.join("presentation.md"),
        "---\ntitle: My Talk\n---\n<Slide title=\"One\" type=\"full\">\nFirst\n</Slide>\n",
    )
    .unwrap();

    rendir_cmd()
        .args(["build", "-t", "slideshow", "-i"])
        .arg(&content)
        .arg("-o")
        .arg(&output)
        .assert()
        .success();

    let html = fs::read_to_string(output.join("presentation.html")).unwrap();
    for placeholder in ["{{STORE_DATA}}", "{{HREFLANG_TAGS}}", "{{RENDIR_VUE_SRC}}", "<title v-bind:title=\"title\">{{ title }}"] {
        assert!(!html.contains(placeholder), "unfilled {placeholder}");
    }
    assert!(html.contains("<title v-bind:title=\"title\">My Talk</title>"));
    let store = embedded_store(&html);
    assert_eq!(store["title"], "My Talk");
    assert!(!store["slides"].as_array().unwrap().is_empty());
}

#[test]
fn test_mdbook_summary_next_to_book_toml() {
    // Layout used by examples/mdbook: SUMMARY.md beside book.toml, links into src/.
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("book");
    let output = temp_dir.path().join("out");
    fs::create_dir_all(content.join("text")).unwrap();
    fs::write(content.join("book.toml"), "[book]\ntitle = \"B\"\nsrc = \"text\"\n").unwrap();
    fs::write(content.join("SUMMARY.md"), "# Summary\n\n- [Intro](./text/intro.md)\n- [Two](text/two.md)\n").unwrap();
    fs::write(content.join("text/intro.md"), "# Intro\n\nHello\n").unwrap();
    fs::write(content.join("text/two.md"), "# Two\n").unwrap();

    rendir_cmd()
        .args(["build", "-t", "mdbook", "-i"])
        .arg(&content)
        .arg("-o")
        .arg(&output)
        .assert()
        .success();

    let index = fs::read_to_string(output.join("index.html")).unwrap();
    assert!(index.contains("url='intro.html'"), "redirects to the first chapter: {index}");
    let intro = fs::read_to_string(output.join("intro.html")).unwrap();
    assert!(intro.contains("<title>Intro · B</title>"), "chapter title in <title>");
    let store = embedded_store(&intro);
    assert_eq!(store["current_chapter"]["url"], "intro.html");
    assert!(store["current_chapter"]["content"].as_str().unwrap().contains("Hello"));
    assert_eq!(store["chapters"].as_array().unwrap().len(), 2);
}

#[test]
fn test_i18n_links_work_under_a_subpath() {
    let temp_dir = TempDir::new().unwrap();
    let content = temp_dir.path().join("content");
    let output = temp_dir.path().join("out");
    for lang in ["en", "de"] {
        fs::create_dir_all(content.join(lang).join("posts")).unwrap();
        fs::write(content.join(lang).join("index.md"), "---\ntitle: Home\n---\nx\n").unwrap();
        fs::write(content.join(lang).join("posts/a.md"), "---\ntitle: A\n---\nx\n").unwrap();
    }
    rendir_cmd()
        .args(["build", "-t", "blog", "-i"])
        .arg(&content)
        .arg("-o")
        .arg(&output)
        .assert()
        .success();

    let post = fs::read_to_string(output.join("en/posts/a.html")).unwrap();
    assert!(post.contains(r#"<link rel="alternate" hreflang="de" href="../../de/">"#), "{post}");
    let home = fs::read_to_string(output.join("de/index.html")).unwrap();
    assert!(home.contains(r#"<link rel="alternate" hreflang="en" href="../en/">"#), "{home}");
    assert!(home.contains(r#"src="../assets/rendir/vue.js""#));
}
