use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::types::{Language, Translation};

pub struct I18nBuilder {
    default_language: String,
    languages: Vec<Language>,
    translation_index: HashMap<String, HashMap<String, TranslationEntry>>,
}

struct TranslationEntry {
    full_path: PathBuf,
    rel_path: PathBuf,
    title: String,
    exists: bool,
}

impl I18nBuilder {
    pub fn new(default_language: impl Into<String>) -> Self {
        Self {
            default_language: default_language.into(),
            languages: Vec::new(),
            translation_index: HashMap::new(),
        }
    }

    pub fn with_languages(mut self, languages: Vec<Language>) -> Self {
        self.languages = languages;
        self
    }

    pub fn detect_languages(input_dir: &Path) -> Vec<Language> {
        let mut languages = Vec::new();

        if !input_dir.is_dir() {
            return languages;
        }

        let entries = match std::fs::read_dir(input_dir) {
            Ok(e) => e,
            Err(_) => return languages,
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let code = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();

                // Only folders named like a language code count; ordinary
                // content folders (`posts/`, `projects/`) must not turn the
                // site into a multi-language build.
                if is_language_code(&code) {
                    let has_markdown = std::fs::read_dir(&path)
                        .ok()
                        .map(|entries| {
                            entries.flatten().any(|e| {
                                e.path().extension().map(|ext| ext == "md").unwrap_or(false)
                            })
                        })
                        .unwrap_or(false);

                    if has_markdown {
                        languages.push(Language {
                            code: code.clone(),
                            name: Language::native_name(&code),
                            is_default: code == "en",
                        });
                    }
                }
            }
        }

        if languages.is_empty() {
            languages.push(Language {
                code: "en".to_string(),
                name: "English".to_string(),
                is_default: true,
            });
        }

        for lang in &mut languages {
            if lang.code == "en" {
                lang.is_default = true;
            }
        }
        languages.sort_by(|a, b| a.code.cmp(&b.code));

        languages
    }

    pub fn build_index(&mut self, input_dir: &Path) -> Result<(), std::io::Error> {
        let languages = Self::detect_languages(input_dir);
        let lang_codes: Vec<String> = languages.iter().map(|l| l.code.clone()).collect();
        self.languages = languages;

        for code in &lang_codes {
            let lang_dir = input_dir.join(code);
            self.index_language_dir(&lang_dir, code)?;
        }

        Ok(())
    }

    fn index_language_dir(
        &mut self,
        lang_dir: &Path,
        lang_code: &str,
    ) -> Result<(), std::io::Error> {
        if !lang_dir.exists() {
            return Ok(());
        }

        for entry in WalkDir::new(lang_dir) {
            let entry = entry?;
            let path = entry.path();

            if path.is_file() && path.extension().map(|e| e == "md").unwrap_or(false) {
                // Get path relative to language dir (e.g., "about.md" from "/tmp/content/en/about.md")
                let rel_path = path.strip_prefix(lang_dir).unwrap_or(path).to_path_buf();

                let content = std::fs::read_to_string(path)?;
                let title = Self::extract_title_from_content(&content).unwrap_or_else(|| {
                    path.file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default()
                });

                // Key is path without extension, relative to content root (NOT including lang code)
                let key = rel_path
                    .to_string_lossy()
                    .replace(".md", "")
                    .replace('\\', "/");

                let entry = self.translation_index.entry(key).or_default();
                entry.insert(
                    lang_code.to_string(),
                    TranslationEntry {
                        full_path: path.to_path_buf(),
                        rel_path,
                        title,
                        exists: true,
                    },
                );
            }
        }

        Ok(())
    }

    pub fn get_translations(&self, content_path: &str) -> Vec<Translation> {
        let content_path_normalized = content_path.replace("\\", "/");

        let entries = match self.translation_index.get(&content_path_normalized) {
            Some(e) => e,
            None => return Vec::new(),
        };

        let mut translations = Vec::new();

        for lang in &self.languages {
            let entry = entries.get(&lang.code);

            if let Some(e) = entry {
                let url = format!(
                    "/{}/{}",
                    lang.code,
                    e.rel_path.to_string_lossy().replace(".md", "")
                );
                translations.push(Translation {
                    language: lang.code.clone(),
                    url,
                    title: e.title.clone(),
                    exists: e.exists,
                });
            } else {
                translations.push(Translation {
                    language: lang.code.clone(),
                    url: String::new(),
                    title: String::new(),
                    exists: false,
                });
            }
        }

        translations
    }

    pub fn get_fallback_content(&self, content_path: &str) -> Option<(String, String)> {
        let content_path_normalized = content_path.replace("\\", "/");

        let entries = self.translation_index.get(&content_path_normalized)?;

        if let Some(entry) = entries.get(&self.default_language) {
            let content = std::fs::read_to_string(&entry.full_path).ok()?;
            Some((entry.title.clone(), content))
        } else {
            None
        }
    }

    pub fn languages(&self) -> &[Language] {
        &self.languages
    }

    pub fn default_language(&self) -> &str {
        &self.default_language
    }

    fn extract_title_from_content(content: &str) -> Option<String> {
        // Try to extract title from frontmatter first
        if let Some(first_dash) = content.find("---") {
            let after_first = &content[first_dash + 3..];
            if let Some(second_dash) = after_first.find("---") {
                let frontmatter = &after_first[..second_dash];
                for line in frontmatter.lines() {
                    let line = line.trim();
                    if let Some(title) = line.strip_prefix("title:") {
                        let title = title.trim().trim_matches('"').trim_matches('\'');
                        if !title.is_empty() {
                            return Some(title.to_string());
                        }
                    }
                }
            }
        }

        // Fall back to first heading
        let after_frontmatter = if let Some(first_dash) = content.find("---") {
            let after_first = &content[first_dash + 3..];
            if let Some(second_dash) = after_first.find("---") {
                &after_first[second_dash + 3..]
            } else {
                content
            }
        } else {
            content
        };

        for line in after_frontmatter.lines() {
            let line = line.trim();
            if let Some(title) = line.strip_prefix("# ") {
                return Some(title.trim().to_string());
            }
        }
        None
    }
}

/// Whether a folder name looks like a language code: two lowercase letters,
/// optionally followed by a region/script subtag (`en`, `cs`, `pt-BR`,
/// `zh-Hant`).
pub fn is_language_code(name: &str) -> bool {
    let (lang, region) = match name.split_once('-') {
        Some((l, r)) => (l, Some(r)),
        None => (name, None),
    };
    lang.len() == 2
        && lang.chars().all(|c| c.is_ascii_lowercase())
        && region.is_none_or(|r| (2..=4).contains(&r.len()) && r.chars().all(|c| c.is_ascii_alphanumeric()))
}

impl Language {
    pub fn native_name(code: &str) -> String {
        match code {
            "en" => "English",
            "de" => "Deutsch",
            "cs" => "Čeština",
            "zh" => "中文",
            "fr" => "Français",
            "es" => "Español",
            "ja" => "日本語",
            "ko" => "한국어",
            "ru" => "Русский",
            "pt" => "Português",
            "it" => "Italiano",
            "pl" => "Polski",
            "nl" => "Nederlands",
            "sv" => "Svenska",
            "da" => "Dansk",
            "fi" => "Suomi",
            "no" => "Norsk",
            "tr" => "Türkçe",
            "el" => "Ελληνικά",
            "he" => "עברית",
            "ar" => "العربية",
            "hi" => "हिन्दी",
            "th" => "ไทย",
            "vi" => "Tiếng Việt",
            "id" => "Bahasa Indonesia",
            "ms" => "Bahasa Melayu",
            "uk" => "Українська",
            "bg" => "Български",
            "hr" => "Hrvatski",
            "sk" => "Slovenčina",
            "sl" => "Slovenščina",
            "ro" => "Română",
            _ => code,
        }
        .to_string()
    }
}

use walkdir::WalkDir;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_codes() {
        for ok in ["en", "cs", "pt-BR", "zh-Hant", "en-US"] {
            assert!(is_language_code(ok), "{ok}");
        }
        for not in ["posts", "projects", "img", "EN", "e", "en-", "en-toolong", ".git", ""] {
            assert!(!is_language_code(not), "{not}");
        }
    }

    #[test]
    fn content_folders_are_not_languages() {
        // Regression: any two folders with markdown triggered an i18n build.
        let dir = tempfile::tempdir().unwrap();
        for sub in ["posts", "projects"] {
            std::fs::create_dir(dir.path().join(sub)).unwrap();
            std::fs::write(dir.path().join(sub).join("a.md"), "x").unwrap();
        }
        let langs = I18nBuilder::detect_languages(dir.path());
        assert_eq!(langs.len(), 1);
        assert_eq!(langs[0].code, "en");
    }

    #[test]
    fn test_language_native_names() {
        assert_eq!(Language::native_name("en"), "English");
        assert_eq!(Language::native_name("de"), "Deutsch");
        assert_eq!(Language::native_name("cs"), "Čeština");
        assert_eq!(Language::native_name("zh"), "中文");
    }

    #[test]
    fn test_build_index_and_get_translations() {
        let temp = tempfile::tempdir().unwrap();

        // Create en/ and de/ directories with files
        let en_dir = temp.path().join("en");
        let de_dir = temp.path().join("de");
        std::fs::create_dir(&en_dir).unwrap();
        std::fs::create_dir(&de_dir).unwrap();

        // en/ has index.md and about.md
        std::fs::write(en_dir.join("index.md"), "---\ntitle: Welcome\n---\n# Hello").unwrap();
        std::fs::write(
            en_dir.join("about.md"),
            "---\ntitle: About Us\n---\n# About",
        )
        .unwrap();

        // de/ only has index.md (about.md missing - will fallback)
        std::fs::write(
            de_dir.join("index.md"),
            "---\ntitle: Willkommen\n---\n# Hallo",
        )
        .unwrap();

        // Build the index
        let mut builder = I18nBuilder::new("en");
        builder.build_index(temp.path()).unwrap();

        // Check languages detected
        assert_eq!(builder.languages().len(), 2);

        // Check translations for "index" (key is without extension)
        let translations = builder.get_translations("index");
        assert_eq!(translations.len(), 2);

        // English translation
        let en_trans = translations.iter().find(|t| t.language == "en").unwrap();
        assert!(en_trans.exists);
        assert_eq!(en_trans.title, "Welcome");

        // German translation
        let de_trans = translations.iter().find(|t| t.language == "de").unwrap();
        assert!(de_trans.exists);
        assert_eq!(de_trans.title, "Willkommen");

        // Check translations for "about" (only exists in English)
        let about_translations = builder.get_translations("about");
        assert_eq!(about_translations.len(), 2);

        let en_about = about_translations
            .iter()
            .find(|t| t.language == "en")
            .unwrap();
        assert!(en_about.exists);
        assert_eq!(en_about.title, "About Us");

        let de_about = about_translations
            .iter()
            .find(|t| t.language == "de")
            .unwrap();
        assert!(!de_about.exists); // German doesn't exist, should be marked
    }

    #[test]
    fn test_fallback_content() {
        let temp = tempfile::tempdir().unwrap();

        let en_dir = temp.path().join("en");
        let cs_dir = temp.path().join("cs");
        std::fs::create_dir(&en_dir).unwrap();
        std::fs::create_dir(&cs_dir).unwrap();

        std::fs::write(
            en_dir.join("about.md"),
            "---\ntitle: About\n---\n# About Content",
        )
        .unwrap();
        // cs/ has no about.md - should fallback to en/

        let mut builder = I18nBuilder::new("en");
        builder.build_index(temp.path()).unwrap();

        // about.md doesn't exist in cs/, so fallback should return English content
        // Key is without extension
        let fallback = builder.get_fallback_content("about");
        assert!(fallback.is_some());
        let (title, content) = fallback.unwrap();
        assert_eq!(title, "About");
        assert!(content.contains("# About Content"));
    }

    #[test]
    fn test_no_fallback_for_non_existent_page() {
        let temp = tempfile::tempdir().unwrap();

        let en_dir = temp.path().join("en");
        std::fs::create_dir(&en_dir).unwrap();
        std::fs::write(en_dir.join("index.md"), "# Index").unwrap();

        let mut builder = I18nBuilder::new("en");
        builder.build_index(temp.path()).unwrap();

        // This page doesn't exist at all (key is without extension)
        let fallback = builder.get_fallback_content("nonexistent");
        assert!(fallback.is_none());
    }

    #[test]
    fn test_nested_paths_in_translations() {
        let temp = tempfile::tempdir().unwrap();

        let en_dir = temp.path().join("en");
        let de_dir = temp.path().join("de");
        std::fs::create_dir_all(&en_dir.join("posts")).unwrap();
        std::fs::create_dir_all(&de_dir.join("posts")).unwrap();

        // Need .md files directly in the language dir for detection
        std::fs::write(en_dir.join("index.md"), "---\ntitle: Home\n---\n# Home").unwrap();
        std::fs::write(
            de_dir.join("index.md"),
            "---\ntitle: Startseite\n---\n# Startseite",
        )
        .unwrap();

        std::fs::write(
            en_dir.join("posts").join("intro.md"),
            "---\ntitle: Intro\n---\n# Intro",
        )
        .unwrap();
        std::fs::write(
            de_dir.join("posts").join("intro.md"),
            "---\ntitle: Einleitung\n---\n# Einleitung",
        )
        .unwrap();

        let mut builder = I18nBuilder::new("en");
        builder.build_index(temp.path()).unwrap();

        assert_eq!(builder.languages().len(), 2);

        let translations = builder.get_translations("posts/intro");
        assert_eq!(translations.len(), 2);

        let en_trans = translations.iter().find(|t| t.language == "en").unwrap();
        assert!(en_trans.exists);
        assert_eq!(en_trans.title, "Intro");

        let de_trans = translations.iter().find(|t| t.language == "de").unwrap();
        assert!(de_trans.exists);
        assert_eq!(de_trans.title, "Einleitung");
    }

    #[test]
    fn test_detect_languages() {
        let temp = tempfile::tempdir().unwrap();

        // Create directories with no .md files (should be ignored)
        let empty_dir = temp.path().join("empty");
        std::fs::create_dir(&empty_dir).unwrap();

        let en_dir = temp.path().join("en");
        std::fs::create_dir(&en_dir).unwrap();
        std::fs::write(en_dir.join("index.md"), "# Index").unwrap();

        let de_dir = temp.path().join("de");
        std::fs::create_dir(&de_dir).unwrap();
        std::fs::write(de_dir.join("index.md"), "# Index").unwrap();

        let languages = I18nBuilder::detect_languages(temp.path());

        assert_eq!(languages.len(), 2);
        let lang_codes: Vec<&str> = languages.iter().map(|l| l.code.as_str()).collect();
        assert!(lang_codes.contains(&"en"));
        assert!(lang_codes.contains(&"de"));
    }

    #[test]
    fn test_detect_languages_ignores_empty_dirs() {
        let temp = tempfile::tempdir().unwrap();

        // Empty directory (no .md files) should be ignored
        let empty_dir = temp.path().join("empty");
        std::fs::create_dir(&empty_dir).unwrap();

        // Directory with only .txt file should be ignored
        let txt_dir = temp.path().join("txt_only");
        std::fs::create_dir(&txt_dir).unwrap();
        std::fs::write(txt_dir.join("readme.txt"), "Just text").unwrap();

        // Directory with .md file should be detected
        let en_dir = temp.path().join("en");
        std::fs::create_dir(&en_dir).unwrap();
        std::fs::write(en_dir.join("index.md"), "# Index").unwrap();

        let languages = I18nBuilder::detect_languages(temp.path());

        assert_eq!(languages.len(), 1);
        assert_eq!(languages[0].code, "en");
    }

    #[test]
    fn test_fallback_content_returns_title_from_frontmatter() {
        let temp = tempfile::tempdir().unwrap();

        let en_dir = temp.path().join("en");
        std::fs::create_dir(&en_dir).unwrap();

        std::fs::write(
            en_dir.join("about.md"),
            "---\ntitle: My Custom Title\n---\n# About Content",
        )
        .unwrap();

        let mut builder = I18nBuilder::new("en");
        builder.build_index(temp.path()).unwrap();

        let fallback = builder.get_fallback_content("about");
        assert!(fallback.is_some());
        let (title, _) = fallback.unwrap();
        assert_eq!(title, "My Custom Title");
    }

    #[test]
    fn test_english_is_default_language() {
        let temp = tempfile::tempdir().unwrap();

        let en_dir = temp.path().join("en");
        let de_dir = temp.path().join("de");
        let fr_dir = temp.path().join("fr");
        std::fs::create_dir(&en_dir).unwrap();
        std::fs::create_dir(&de_dir).unwrap();
        std::fs::create_dir(&fr_dir).unwrap();

        std::fs::write(en_dir.join("index.md"), "# Index").unwrap();
        std::fs::write(de_dir.join("index.md"), "# Index").unwrap();
        std::fs::write(fr_dir.join("index.md"), "# Index").unwrap();

        let languages = I18nBuilder::detect_languages(temp.path());

        // English should be marked as default
        let en_lang = languages.iter().find(|l| l.code == "en").unwrap();
        assert!(en_lang.is_default);

        // Others should not be default
        let de_lang = languages.iter().find(|l| l.code == "de").unwrap();
        assert!(!de_lang.is_default);
    }
}
