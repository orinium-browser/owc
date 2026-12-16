//! Small HTML helpers: escaping, links and template replacement.

/// The shared page frame. Change the site layout in the template file, not in
/// Rust code.
pub const BASE_TEMPLATE: &str = include_str!("../../../site/templates/base.html");

/// Escape text for use in HTML content and attribute values.
pub fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(character),
        }
    }
    out
}

/// Normalise a base path to `""` or `"/prefix"`.
pub fn normalize_base(base: &str) -> String {
    let trimmed = base.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        String::new()
    } else if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    }
}

/// Build an absolute path that includes the base path.
///
/// `base` must already be normalised with [`normalize_base`]. The result is
/// escaped, so it is safe to put in an attribute value.
pub fn link(base: &str, path: &str) -> String {
    escape(&format!("{base}/{}", path.trim_start_matches('/')))
}

/// Fill a template with values.
///
/// Every `{{name}}` in `template` is replaced with the value that has the same
/// name in `values`. Values are inserted as-is and are not parsed for
/// placeholders.
///
/// # Panics
///
/// Panics when the template has a placeholder without a value or an unclosed
/// `{{`. A bad template fails the site build.
pub fn render(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            panic!("unclosed placeholder in template");
        };
        let name = &after[..end];
        let Some((_, value)) = values.iter().find(|(key, _)| *key == name) else {
            panic!("unknown template placeholder: {{{{{name}}}}}");
        };
        out.push_str(value);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_markup() {
        assert_eq!(
            escape(r#"a & b < c > "d" 'e'"#),
            "a &amp; b &lt; c &gt; &quot;d&quot; &#39;e&#39;"
        );
    }

    #[test]
    fn normalises_bases() {
        assert_eq!(normalize_base("/"), "");
        assert_eq!(normalize_base(""), "");
        assert_eq!(normalize_base("/owc/"), "/owc");
        assert_eq!(normalize_base("owc"), "/owc");
    }

    #[test]
    fn builds_links_with_the_base() {
        assert_eq!(
            link("/owc", "css/properties/display/"),
            "/owc/css/properties/display/"
        );
        assert_eq!(
            link("", "/data/css/properties.json"),
            "/data/css/properties.json"
        );
        assert_eq!(link("", "a&b/"), "/a&amp;b/");
    }

    #[test]
    fn renders_template_placeholders() {
        let out = render(
            "<h1>{{title}}</h1><p>{{body}}</p>",
            &[("title", "OWC"), ("body", "<b>text</b> {{title}}")],
        );
        assert_eq!(out, "<h1>OWC</h1><p><b>text</b> {{title}}</p>");
    }

    #[test]
    #[should_panic(expected = "unknown template placeholder: {{missing}}")]
    fn rejects_unknown_placeholders() {
        render("<p>{{missing}}</p>", &[]);
    }

    #[test]
    fn base_template_has_all_page_placeholders() {
        for name in [
            "title",
            "description",
            "stylesheet",
            "site_script",
            "home",
            "search",
            "nav",
            "sidebar",
            "related",
            "body",
        ] {
            assert!(
                BASE_TEMPLATE.contains(&format!("{{{{{name}}}}}")),
                "base.html must contain {{{{{name}}}}}"
            );
        }
    }
}
