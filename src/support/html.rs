use std::collections::HashSet;

use ammonia::{Builder, UrlRelative};

/// Reduces third-party HTML to formatting markup that is safe to output unescaped.
pub fn sanitize(html: &str) -> String {
    Builder::default()
        .url_schemes(HashSet::from(["http", "https", "mailto"]))
        .url_relative(UrlRelative::Deny)
        .link_rel(Some("noopener noreferrer nofollow"))
        // Entry content is read inside the reader, so its links must not replace it
        .set_tag_attribute_value("a", "target", "_blank")
        .clean(html)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::sanitize;

    #[test]
    fn scripts_handlers_and_script_links_are_removed() {
        let clean = sanitize(
            r#"<p onclick="steal()">Hi <script>alert(1)</script><a href="javascript:alert(1)">x</a><img src="x" onerror="alert(1)"></p>"#,
        );

        assert!(!clean.contains("script"));
        assert!(!clean.contains("onclick"));
        assert!(!clean.contains("onerror"));
        assert!(!clean.contains("javascript:"));
        assert!(clean.contains("<p>Hi "));
    }

    #[test]
    fn formatting_and_absolute_links_are_kept() {
        let clean = sanitize(r#"<h2>Fixed</h2><ul><li><a href="https://example.com/a">docs</a></li></ul>"#);

        assert!(clean.contains("<h2>Fixed</h2>"));
        assert!(clean.contains(r#"href="https://example.com/a""#));
        assert!(clean.contains("noopener"));
        assert!(clean.contains(r#"target="_blank""#));
    }
}
