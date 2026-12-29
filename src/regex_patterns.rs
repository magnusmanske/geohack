use regex::Regex;
use std::sync::LazyLock;

/// Regex for fixing language codes - extracts the language prefix
pub static RE_FIX_LANGUAGE_CODE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([\-a-z]+)").expect("Invalid regex pattern"));

/// Regex for sanitizing HTML - removes script tags
pub static RE_SANITIZE_HTML: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<script.+</script>").expect("Invalid regex pattern"));

/// Regex for making links - checks for special characters
pub static RE_MAKE_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[^0-9A-Za-z_.:;@$!*(),/\\-]").expect("Invalid regex pattern"));

/// Regex for extracting pagename from referrer URL
pub static RE_INIT_FROM_QUERY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"https?://[^/]+/?(?:wiki/|w/index.php\?.*?title=)([^&?#{}\[\]]+)")
        .expect("Invalid regex pattern")
});

/// Regex for replacing Wikipedia language links in HTML
pub static RE_WIKIPEDIA_LANG_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#" href="(https?:)//([a-z\-]+)?\.wikipedia\.org/wiki/[^"]*"#)
        .expect("Invalid regex pattern")
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fix_language_code_regex() {
        let capture = |text: &str| {
            RE_FIX_LANGUAGE_CODE
                .captures(text)
                .and_then(|caps| caps.get(1))
                .map(|m| m.as_str().to_string())
        };
        assert_eq!(capture("en").as_deref(), Some("en"));
        assert_eq!(capture("de-de").as_deref(), Some("de-de"));
        assert_eq!(capture("zh-min-nan").as_deref(), Some("zh-min-nan"));
        assert_eq!(capture("123"), None);
    }

    #[test]
    fn test_sanitize_html_regex() {
        assert_eq!(
            RE_SANITIZE_HTML.replace_all("a<script>alert(1)</script>b", ""),
            "ab"
        );
        assert_eq!(RE_SANITIZE_HTML.replace_all("safe", ""), "safe");
        // Case-sensitive and greedy, matching the original pattern
        assert_eq!(
            RE_SANITIZE_HTML.replace_all("<SCRIPT>x</SCRIPT>", ""),
            "<SCRIPT>x</SCRIPT>"
        );
        assert_eq!(
            RE_SANITIZE_HTML.replace_all("<script>1</script>mid<script>2</script>", ""),
            ""
        );
    }

    #[test]
    fn test_make_link_regex() {
        assert!(!RE_MAKE_LINK.is_match("40.7_N_-74.0_W"));
        assert!(!RE_MAKE_LINK.is_match("a:b;c@d$e!f*g(h)i,j/k\\l-m"));
        for special in [" ", "{", "}", "%", "+", "é"] {
            assert!(RE_MAKE_LINK.is_match(special), "special: {special}");
        }
    }

    #[test]
    fn test_init_from_query_regex() {
        let capture = |text: &str| {
            RE_INIT_FROM_QUERY
                .captures(text)
                .and_then(|caps| caps.get(1))
                .map(|m| m.as_str().to_string())
        };
        assert_eq!(
            capture("https://en.wikipedia.org/wiki/New_York_City").as_deref(),
            Some("New_York_City")
        );
        assert_eq!(
            capture("http://de.wikipedia.org/w/index.php?title=Test_Page&oldid=123").as_deref(),
            Some("Test_Page")
        );
        assert_eq!(
            capture("https://en.wikipedia.org/wiki/Page?foo=bar").as_deref(),
            Some("Page")
        );
        assert_eq!(capture("https://example.com/foo"), None);
        assert_eq!(
            capture("https://en.wikipedia.org/w/index.php?action=edit"),
            None
        );
    }

    #[test]
    fn test_wikipedia_lang_link_regex() {
        let caps = RE_WIKIPEDIA_LANG_LINK
            .captures(r#"<a href="https://de.wikipedia.org/wiki/Foo">"#)
            .unwrap();
        assert_eq!(caps.get(1).unwrap().as_str(), "https:");
        assert_eq!(caps.get(2).unwrap().as_str(), "de");

        let caps_zh = RE_WIKIPEDIA_LANG_LINK
            .captures(r#"<a href="http://zh-min-nan.wikipedia.org/wiki/Bar">"#)
            .unwrap();
        assert_eq!(caps_zh.get(2).unwrap().as_str(), "zh-min-nan");

        assert!(
            RE_WIKIPEDIA_LANG_LINK
                .captures(r#"<a href="https://example.com/wiki/Foo">"#)
                .is_none()
        );
    }
}
