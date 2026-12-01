use assert_cmd::Command;
use std::fs;
use std::process::Command as ProcessCommand;
use tempfile::TempDir;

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
    let result = Command::cargo_bin("rendir")
        .unwrap()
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

    let result = Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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

    // Check root index has links to all languages
    let root_content = fs::read_to_string(output_dir.join("index.html")).unwrap();
    assert!(root_content.contains("/en/"));
    assert!(root_content.contains("/de/"));
    assert!(root_content.contains("/fr/"));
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

    Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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
    Command::cargo_bin("rendir")
        .unwrap()
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_convert_help() {
    Command::cargo_bin("rendir")
        .unwrap()
        .arg("convert")
        .arg("--help")
        .assert()
        .success();
}

#[test]
fn test_build_help() {
    Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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

    Command::cargo_bin("rendir")
        .unwrap()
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
    Command::cargo_bin("rendir")
        .unwrap()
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
