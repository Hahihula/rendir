//! Build-time placeholders: `[[ path ]]`.
//!
//! Templates are mostly rendered client-side by Vue (`{{ }}` is Vue's). For
//! the cases where that is impractical — `<title>`, meta tags, the post body
//! for readers without JS — rendir substitutes `[[ … ]]` at build time from
//! the same data the page's store holds.
//!
//! * `[[ page.meta.title ]]` — dotted path into the context; HTML-escaped.
//! * `[[ page.html | raw ]]` — inserted as-is.
//! * `[[ page.meta.title ?? site.title ]]` — first alternative that is set
//!   and non-empty.
//! * `[[ rendir.store ]]` — everything under `rendir.` is pre-rendered by
//!   rendir (JSON, `<script>` tags) and always inserted as-is.
//!
//! Values: strings as text, numbers/booleans formatted, lists of scalars
//! joined with `, `; objects and `null` render empty. Unknown paths render
//! empty and are reported. Text between `[[` and `]]` that is not a valid
//! path is left untouched, and substitution is a single pass (inserted
//! values are never re-scanned).

use serde_json::Value;

/// Result of rendering a template.
#[derive(Debug, Default, PartialEq)]
pub struct Rendered {
    pub html: String,
    /// Paths that did not resolve (deduplicated, in order of appearance).
    pub missing: Vec<String>,
}

/// Substitute every `[[ … ]]` placeholder in `template` from `ctx`.
pub fn render(template: &str, ctx: &Value) -> Rendered {
    let mut out = Rendered {
        html: String::with_capacity(template.len()),
        missing: Vec::new(),
    };
    let mut rest = template;

    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else { break };
        let inner = &after[..end];

        match parse(inner) {
            Some((paths, raw)) => {
                out.html.push_str(&rest[..start]);
                let found: Vec<(&str, &Value)> =
                    paths.iter().filter_map(|p| lookup(ctx, p).map(|v| (*p, v))).collect();
                // First non-empty alternative, else the first that exists.
                match found.iter().find(|(_, v)| !is_empty(v)).or(found.first()) {
                    Some((path, value)) => {
                        let raw = raw || *path == "rendir" || path.starts_with("rendir.");
                        out.html.push_str(&format_value(value, raw));
                    }
                    None => {
                        let expr = paths.join(" ?? ");
                        if !out.missing.contains(&expr) {
                            out.missing.push(expr);
                        }
                    }
                }
                rest = &after[end + 2..];
            }
            None => {
                // Not a placeholder: emit `[[` literally and keep scanning
                // after it (so `a[[0]]` in JS survives).
                out.html.push_str(&rest[..start + 2]);
                rest = after;
            }
        }
    }
    out.html.push_str(rest);
    out
}

/// Parse `  a.b ?? c.d | raw  ` → (["a.b", "c.d"], raw).
fn parse(inner: &str) -> Option<(Vec<&str>, bool)> {
    let (expr, filter) = match inner.split_once('|') {
        Some((p, f)) => (p, Some(f.trim())),
        None => (inner, None),
    };
    let raw = match filter {
        None => false,
        Some("raw") => true,
        Some(_) => return None,
    };
    let paths: Vec<&str> = expr.split("??").map(str::trim).collect();
    paths.iter().all(|p| is_path(p)).then_some((paths, raw))
}

fn is_path(path: &str) -> bool {
    let valid_segment = |s: &str| {
        !s.is_empty()
            && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            && !s.starts_with('-')
    };
    let first_is_ident = path.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    first_is_ident && path.split('.').all(valid_segment)
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        _ => false,
    }
}

fn lookup<'a>(ctx: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(ctx, |value, segment| match value {
        Value::Object(map) => map.get(segment),
        Value::Array(list) => segment.parse::<usize>().ok().and_then(|i| list.get(i)),
        _ => None,
    })
}

fn format_value(value: &Value, raw: bool) -> String {
    let text = |s: &str| if raw { s.to_string() } else { crate::render::html_escape(s) };
    match value {
        Value::String(s) => text(s),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Array(items) => items
            .iter()
            .filter(|v| !v.is_object() && !v.is_array() && !v.is_null())
            .map(|v| format_value(v, raw))
            .collect::<Vec<_>>()
            .join(", "),
        Value::Object(_) | Value::Null => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ctx() -> Value {
        json!({
            "site": { "title": "A & B" },
            "page": {
                "meta": { "title": "<Hi>", "weight": 3, "draft": false, "nested": { "x": 1 } },
                "tags": ["rust", "<vue>"],
                "html": "<p>body</p>"
            },
            "rendir": { "store": "{\"a\":\"<\\/x>\"}" }
        })
    }

    #[test]
    fn escapes_by_default() {
        assert_eq!(render("<title>[[ page.meta.title ]] · [[site.title]]</title>", &ctx()).html,
            "<title>&lt;Hi&gt; · A &amp; B</title>");
    }

    #[test]
    fn raw_filter_and_rendir_namespace_are_unescaped() {
        let r = render("[[ page.html | raw ]][[ page.html ]][[ rendir.store ]]", &ctx());
        assert_eq!(r.html, "<p>body</p>&lt;p&gt;body&lt;/p&gt;{\"a\":\"<\\/x>\"}");
    }

    #[test]
    fn formats_scalars_lists_and_objects() {
        let r = render("[[page.meta.weight]] [[page.meta.draft]] [[page.tags]] [[page.meta.nested]]|", &ctx());
        assert_eq!(r.html, "3 false rust, &lt;vue&gt; |");
    }

    #[test]
    fn indexes_arrays() {
        assert_eq!(render("[[ page.tags.0 ]]", &ctx()).html, "rust");
    }

    #[test]
    fn missing_paths_render_empty_and_are_reported_once() {
        let r = render("a[[ page.nope ]]b[[ page.nope ]]c[[ x ]]", &ctx());
        assert_eq!(r.html, "abc");
        assert_eq!(r.missing, ["page.nope", "x"]);
    }

    #[test]
    fn fallback_takes_first_non_empty() {
        let ctx = json!({ "a": "", "b": "B", "c": "C" });
        assert_eq!(render("[[ nope ?? a ?? b ?? c ]]", &ctx).html, "B");
        assert_eq!(render("[[ nope ?? a ]]", &ctx).html, "");
        let r = render("[[ x ?? y ]]", &ctx);
        assert_eq!((r.html.as_str(), r.missing), ("", vec!["x ?? y".to_string()]));
    }

    #[test]
    fn non_placeholders_are_left_alone() {
        let src = "const m = a[[0]]; x[[ i + 1 ]]; [[ page.title | upper ]] {{ vue.expr }} [[ unterminated";
        let r = render(src, &ctx());
        assert_eq!(r.html, src);
        assert!(r.missing.is_empty());
    }

    #[test]
    fn single_pass_does_not_rescan_values() {
        let ctx = json!({ "a": "[[ b ]]", "b": "no" });
        assert_eq!(render("[[ a | raw ]]", &ctx).html, "[[ b ]]");
    }
}
