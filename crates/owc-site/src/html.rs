//! Small HTML helpers: escaping, links and the shared page frame.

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

/// Wrap page content in the shared document frame.
///
/// The navigation has one link per namespace, so a new namespace appears
/// without a code change here.
pub fn page(
    base: &str,
    namespaces: &[String],
    title: &str,
    description: &str,
    body: &str,
) -> String {
    let nav: String = namespaces
        .iter()
        .map(|name| {
            format!(
                "        <a href=\"{}\">{}</a>\n",
                link(base, &format!("{name}/")),
                escape(&name.to_uppercase())
            )
        })
        .collect();

    format!(
        r#"<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>{title}</title>
    <meta name="description" content="{description}" />
    <link rel="stylesheet" href="{stylesheet}" />
  </head>
  <body>
    <header class="site-header">
      <a class="brand" href="{home}">OWC</a>
      <span class="brand-name">Orinium Web Compatibility</span>
      <nav class="site-nav">
{nav}      </nav>
    </header>
    <main>
{body}    </main>
    <footer class="site-footer">
      <p>Compatibility data for the Orinium browser engine. Data comes from the generated OWC dataset.</p>
    </footer>
  </body>
</html>
"#,
        title = escape(title),
        description = escape(description),
        stylesheet = link(base, "styles.css"),
        home = link(base, ""),
    )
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
}
