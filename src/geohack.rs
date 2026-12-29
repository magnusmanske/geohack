/**
 * Copyright 2006 by <Magnus Manske> <magnusmanske@googlemail.com>
 * Released under GPL
 * Converted to Rust 2005 by <Magnus Manske> <magnusmanske@googlemail.com>
 */
use crate::map_sources::MapSources;
use crate::min_sec_result::MinSecResult;
use crate::query_parameters::QueryParameters;
use crate::regex_patterns::{
    RE_FIX_LANGUAGE_CODE, RE_INIT_FROM_QUERY, RE_MAKE_LINK, RE_SANITIZE_HTML,
    RE_WIKIPEDIA_LANG_LINK,
};
use aho_corasick::AhoCorasick;
use anyhow::{Result, anyhow};
use std::collections::HashMap;
use std::fmt::Write;
use std::ops::Range;
use std::sync::LazyLock;
use wikimisc::{escape, title};

/// Fixups applied to every fetched MediaWiki page. Only the patterns are
/// static; the `href` replacement depends on the request language.
static PAGE_FIXUPS: LazyLock<AhoCorasick> = LazyLock::new(|| {
    AhoCorasick::new([
        r#" href="/w"#,
        r#" role="navigation""#,
        r#" class="portlet""#,
    ])
    .expect("PAGE_FIXUPS patterns are valid")
});

/// Logo URLs for the supported globes, parsed once from the bundled JSON.
static LOGO_URLS: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/logos.json")).expect("Invalid JSON in logos.json")
});

/// Main GeoHack application struct
#[derive(Debug, Clone)]
pub struct GeoHack {
    lang: String,
    params: String,
    pagename: String,
    title: String,
    map_sources: MapSources,
    region_name: Option<String>,
    globe: String,
    nlzoom: String,
    page_content: String,
    actions: String,
    languages: String,
}

impl Default for GeoHack {
    fn default() -> Self {
        Self::new()
    }
}

impl GeoHack {
    /// Create a new GeoHack instance
    pub fn new() -> Self {
        GeoHack {
            lang: "en".to_string(),
            params: String::new(),
            pagename: String::new(),
            title: String::new(),
            map_sources: MapSources::default(),
            region_name: None,
            globe: String::new(),
            nlzoom: String::new(),
            page_content: String::new(),
            actions: String::new(),
            languages: String::new(),
        }
    }

    pub fn lang(&self) -> &str {
        &self.lang
    }

    pub fn globe(&self) -> &str {
        &self.globe
    }

    /// Logo URLs for different celestial bodies
    fn logo_urls() -> &'static HashMap<String, String> {
        &LOGO_URLS
    }

    fn sanitize_html(html: &str) -> String {
        RE_SANITIZE_HTML
            .replace_all(&html.replace("\\'", "'"), "")
            .to_string()
    }

    /// Fix language code
    pub fn fix_language_code(lang: &str, default: &str) -> String {
        let lang = lang.trim().to_lowercase();
        RE_FIX_LANGUAGE_CODE
            .captures(&lang)
            .and_then(|captures| captures.get(1))
            .map_or_else(|| default.to_string(), |m| m.as_str().to_string())
    }

    /// Get a div section from HTML
    pub fn get_div_section(html: &str, node_id: &str, begin: usize) -> String {
        const DIV_OPEN: &str = "<div";
        const DIV_CLOSE: &str = "</div>";

        let search_str = format!("<div id=\"{}\"", node_id);
        if let Some(begin_pos) = html[begin..].find(&search_str) {
            let begin = begin + begin_pos;
            let mut end = begin;
            let mut start = begin;

            loop {
                let next_end = html[end + DIV_CLOSE.len()..].find(DIV_CLOSE);
                let next_start = html[start + DIV_OPEN.len()..].find(DIV_OPEN);

                match (next_end, next_start) {
                    (Some(e), Some(s)) => {
                        end = end + DIV_CLOSE.len() + e;
                        start = start + DIV_OPEN.len() + s;
                        if start >= end {
                            break;
                        }
                    }
                    (Some(e), None) => {
                        end = end + DIV_CLOSE.len() + e;
                        break;
                    }
                    _ => return String::new(),
                }
            }

            html[begin..end + DIV_CLOSE.len()].to_string()
        } else {
            String::new()
        }
    }

    /// Make a link for language switching
    pub fn make_link(lang: &str, params: &str, pagename: &str) -> String {
        let mut query = if !pagename.is_empty() {
            format!("&pagename={}", pagename)
        } else {
            String::new()
        };

        // TODO params match characters: %+
        let path = if !RE_MAKE_LINK.is_match(params) {
            // Short url
            format!("/{}/{}", lang, params)
        } else {
            query.push_str(&format!("&language={}&params={}", lang, params));
            "/geohack".to_string()
        };

        if !query.is_empty() {
            format!("{}?{}", path, &query[1..])
        } else {
            path
        }
    }

    pub fn init_from_query(&mut self, query: &QueryParameters) -> Result<()> {
        let lang = Self::sanitize_html(query.language().unwrap_or("en"));
        let params = Self::sanitize_html(query.params());
        self.lang = Self::fix_language_code(&lang, "");
        // escape::html escapes quotes as well as &<>, because these values
        // also end up inside href="..." attributes in the template.
        self.params = escape::html(&params).into_owned();

        if self.params.is_empty() {
            return Err(anyhow!(
                "No parameters given (&params= is empty or missing)"
            ));
        }

        // Using REFERER as a last resort for pagename
        let referer = query.http_referrer().unwrap_or_default();
        let default_pagename = RE_INIT_FROM_QUERY
            .captures(referer)
            .and_then(|captures| captures.get(1))
            .map(|capture| {
                urlencoding::decode(capture.as_str())
                    .unwrap_or_default()
                    .to_string()
            })
            .unwrap_or_default();

        let pagename = Self::sanitize_html(query.pagename().unwrap_or(&default_pagename));

        // The default title is derived from the *unescaped* pagename, like the
        // original PHP; deriving it from self.pagename would double-escape
        let title = Self::sanitize_html(query.title().unwrap_or(&title::to_display(&pagename)));

        self.pagename = escape::html(&pagename).into_owned();
        self.title = escape::html(&title).into_owned();

        // Initialize Map Sources
        self.map_sources = MapSources::new(&self.params, &self.language_with_fallback())?;

        self.detect_region_zoom_globe();
        Ok(())
    }

    pub fn language_with_fallback(&self) -> String {
        const FALLBACK_LANGUAGE: &str = "en";
        let lang = self.lang.trim().to_ascii_lowercase();
        if lang.is_empty() {
            FALLBACK_LANGUAGE.to_string()
        } else {
            // For sub-language codes like "de-DE", fall back to parent language "de"
            // since sub-language Wikipedia sites typically don't exist
            lang.split('-')
                .next()
                .unwrap_or(FALLBACK_LANGUAGE)
                .to_string()
        }
    }

    /// Detect region from parameters
    fn detect_region_zoom_globe(&mut self) {
        for v in self.map_sources.p().pieces() {
            if let Some(end) = v.strip_prefix("region:") {
                self.region_name = Self::process_region_name(end);
            } else if let Some(end) = v.strip_prefix("globe:") {
                self.globe = end.to_lowercase();
            } else if let Some(end) = v.strip_prefix("zoom:") {
                self.nlzoom = end.to_lowercase();
            }
        }
    }

    fn build_title(&self) -> String {
        if !self.title.is_empty() {
            format!("GeoHack - {}", self.title)
        } else if !self.pagename.is_empty() {
            format!("GeoHack - {}", title::to_display(&self.pagename))
        } else {
            let lat = MinSecResult::new(self.map_sources.p().latdeg());
            let lon = MinSecResult::new(self.map_sources.p().londeg());
            format!("GeoHack ({}; {})", lat.deg(), lon.deg())
        }
    }

    fn logo_url(&self) -> &str {
        let logo_urls = Self::logo_urls();
        logo_urls
            .get(&self.globe)
            .or_else(|| logo_urls.get(""))
            .map_or("", String::as_str)
    }

    /// Build the output HTML
    pub fn build_output(&mut self) -> String {
        let mytitle = self.build_title();
        let logo_url = self.logo_url();

        // Build HTML output
        let mut html = String::new();
        let _ = write!(
            html,
            r#"<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.0 Transitional//EN" "http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd">
<html xmlns="http://www.w3.org/1999/xhtml"><head>
<title>{}</title>
<meta http-equiv="content-type" content="text/html; charset=utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex" />
<link rel="shortcut icon" href="/geohack/siteicon.png" />
<link rel="stylesheet" type="text/css" media="screen" href="./main.css" />
<script type="text/javascript" src="//{}.wikipedia.org/w/index.php?title=MediaWiki:GeoHack.js&amp;action=raw&amp;ctype=text/javascript"></script>
</head>
<body class="mediawiki skin-modern">
<div id="mw_header"><h1 id="firstHeading">{}</h1></div>

    <div id="mw_main" style="margin-top:2em;">

<div id="mw_contentwrapper"><div id="mw_content">"#,
            mytitle, self.lang, mytitle
        );

        // Add zoom warning if needed
        if !self.nlzoom.is_empty() {
            html.push_str(
                r#"
<div class="mw-topboxes">
    <div class="zoom_error usermessage" style="background:#c00; color:white;">
Waarschuwing:
 op deze pagina word de verouderde parameter "zoom" gebruikt, in plaats
 daarvan zou "scale" of "dim" gebruikt moeten worden
     </div>
 </div>"#,
            );
        }

        // Add main content
        html.push_str(&self.page_content);

        html.push_str(
            r#"
</div></div>

<div id="mw_portlets">"#,
        );

        // Add logo
        let _ = write!(
            html,
            r#"
<div class="portlet">
<div style="background:#000 url({}) center/contain no-repeat; height:150px;"></div>
</div>"#,
            logo_url
        );

        html.push_str(&self.actions);

        // Add languages section placeholder
        html.push_str(
            r#"
<!-- languages -->
    "#,
        );

        html.push_str(&self.languages);

        // Add footer
        html.push_str(r#"
<div class="portlet">
    <h5>GeoHack</h5>
    <div class="pBody">
        <ul>
            <li><a href="https://www.mediawiki.org/wiki/GeoHack">Documentation</a></li>
<!--            <li><a href="https://bitbucket.org/abbe98/geohack/issues">Bug tracker</a></li>
            <li><a href="https://bitbucket.org/magnusmanske/geohack">Source Code</a>)</li>-->
        </ul>
        <p style="text-align:center;"><a href="https://tools.wmflabs.org/"><img class="wmcs-logo" border="0" alt="Powered by Wikimedia Cloud Services" src="https://upload.wikimedia.org/wikipedia/commons/5/5a/Wikimedia_Cloud_Services_logo_with_text.svg" width="110" /></a></p>
    </div>
</div>
    <!-- actions -->
    "#);

        html.push_str(
            r#"
</div><!-- mw_portlets -->

</div>
</body>
</html>
"#,
        );

        html
    }

    /// Set page content from template
    pub fn set_page_content(&mut self, content: &str) {
        // `page_content` is deliberately not set here: `process` overwrites it
        // before `build_output` reads it, so storing the (large) intermediate
        // page would only buy an extra copy.
        let (page, actions, languages) = self.process_wikipedia_page(content);
        self.actions = actions;
        self.languages = languages;
        self.map_sources.set_thetext(page);
    }

    /// Process the template and build final output
    pub fn process(&mut self) -> Result<String> {
        // Build the map sources output. The `{nztm*}` placeholders are part of
        // the replacement map, so no extra pass over the page is needed here.
        let mut content = self.map_sources.build_output(&self.pagename, &self.title)?;

        // Handle localized services
        if let Some(region) = &self.region_name {
            let locmaps = Self::get_div_section(&content, &format!("GEOTEMPLATE-{region}"), 0);
            let locinsert = Self::get_div_section(&content, "GEOTEMPLATE-LOCAL", 0);

            if !locmaps.is_empty() && !locinsert.is_empty() {
                content = content.replace(&locmaps, "");
                content = content.replace(&locinsert, &locmaps);
                let regions_div = Self::get_div_section(&content, "GEOTEMPLATE-REGIONS", 0);
                content = content.replace(&regions_div, "");
            }
        }

        self.page_content = content;
        Ok(self.build_output())
    }

    /// Turn the fetched MediaWiki page into (body content, actions, languages).
    fn process_wikipedia_page(&self, content: &str) -> (String, String, String) {
        // One pass instead of three chained `String::replace` calls over the
        // whole (~200 kB) page.
        let mut page = PAGE_FIXUPS.replace_all(
            content,
            &[
                format!(r#" href="//{}.wikipedia.org/w"#, self.lang),
                String::new(),
                String::new(),
            ],
        );

        let actions_section = Self::get_div_section(&page, "p-cactions", 0);
        let actions = actions_section.replace(r#"id="p-cactions""#, "");

        let lang_section = Self::get_div_section(&page, "p-lang", 0);
        let languages = RE_WIKIPEDIA_LANG_LINK
            .replace_all(&lang_section, |caps: &regex::Captures| {
                let lang_match = caps.get(2).map_or("", |m| m.as_str());
                format!(
                    r#" href="{}""#,
                    Self::make_link(lang_match, &self.params, &self.pagename)
                )
            })
            .to_string();

        page = Self::remove_edit_links(&page);

        // Keep only the body content, in place: no further copy of the page.
        let content_range = Self::content_range(&page);
        page.truncate(content_range.end);
        page.drain(..content_range.start);

        (page, actions, languages)
    }

    /// Strip `<span class="editsection">…</span>` blocks.
    fn remove_edit_links(page: &str) -> String {
        const EDIT_OPEN: &str = r#"<span class="editsection""#;
        const EDIT_CLOSE: &str = "</span>";

        let mut result = String::with_capacity(page.len());
        let mut search_from = 0;

        while let Some(start) = page[search_from..].find(EDIT_OPEN) {
            let abs_start = search_from + start;
            result.push_str(&page[search_from..abs_start]);

            if let Some(end) = page[abs_start..].find(EDIT_CLOSE) {
                search_from = abs_start + end + EDIT_CLOSE.len();
            } else {
                // No closing tag — keep rest as-is
                search_from = abs_start;
                break;
            }
        }

        result.push_str(&page[search_from..]);
        result
    }

    /// Byte range of the article body within a rendered MediaWiki page.
    fn content_range(page: &str) -> Range<usize> {
        const COMMENT_MARKERS: [(&str, &str); 2] = [
            ("<!-- start content -->", "<!-- end content -->"),
            ("<!-- bodytext -->", "<!-- /bodytext -->"),
        ];
        const CONTENT_DIV: &str = r#"<div id="mw-content-text"#;
        const TAIL_MARKERS: [&str; 3] = [
            r#"<div class="printfooter"#,
            r#"<div id="catlinks"#,
            r#"<div id="column-one"#,
        ];

        // Older skins delimit the body with HTML comments.
        for (open, close) in COMMENT_MARKERS {
            if let Some(pos) = page.find(open) {
                let start = pos + open.len();
                return start..Self::find_first_from(page, start, &[close]);
            }
        }

        // Modern MediaWiki has no such comments: start at the content div and
        // stop before the printfooter / catlinks / sidebar that follow it.
        if let Some(pos) = page.find(CONTENT_DIV) {
            // Without a closing `>` the original kept the whole page.
            let start = page[pos..].find('>').map_or(0, |p| pos + p + 1);
            return start..Self::find_first_from(page, start, &TAIL_MARKERS);
        }

        0..page.len()
    }

    /// Position of the first `markers` entry found at or after `from`, in
    /// marker order; the end of `page` if none matches.
    fn find_first_from(page: &str, from: usize, markers: &[&str]) -> usize {
        markers
            .iter()
            .find_map(|marker| page[from..].find(marker))
            .map_or(page.len(), |pos| from + pos)
    }

    fn process_region_name(end: &str) -> Option<String> {
        let end = end.trim();
        if end.is_empty() {
            return None;
        }
        // Find the earliest delimiter (either '-' or '_') to truncate at
        let truncate_at = [end.find('-'), end.find('_')]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(end.len());
        let region = end[..truncate_at].to_uppercase();
        if region.is_empty() {
            None
        } else {
            Some(region)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::templates::Templates;

    use super::*;

    #[test]
    fn test_content_range_comment_markers() {
        for page in [
            "head<!-- start content -->BODY<!-- end content -->tail",
            "head<!-- bodytext -->BODY<!-- /bodytext -->tail",
        ] {
            assert_eq!(&page[GeoHack::content_range(page)], "BODY");
        }
    }

    /// An opening marker without its closing counterpart keeps everything
    /// after it, as the original did.
    #[test]
    fn test_content_range_unterminated_marker() {
        let page = "head<!-- start content -->BODY";
        assert_eq!(&page[GeoHack::content_range(page)], "BODY");
    }

    #[test]
    fn test_content_range_modern_mediawiki() {
        for tail in [
            r#"<div class="printfooter">x</div>"#,
            r#"<div id="catlinks">x</div>"#,
            r#"<div id="column-one">x</div>"#,
        ] {
            let page = format!(r#"head<div id="mw-content-text" dir="ltr">BODY{tail}"#);
            assert_eq!(&page[GeoHack::content_range(&page)], "BODY");
        }
    }

    /// No recognised marker at all: the page is used unchanged.
    #[test]
    fn test_content_range_falls_back_to_whole_page() {
        let page = "<p>no markers here</p>";
        assert_eq!(&page[GeoHack::content_range(page)], page);
    }

    #[test]
    fn test_remove_edit_links() {
        assert_eq!(
            GeoHack::remove_edit_links(
                r##"<h2>T<span class="editsection">[<a href="#">edit</a></span></h2>"##
            ),
            "<h2>T</h2>"
        );
        // Unterminated span: the remainder is kept verbatim
        assert_eq!(
            GeoHack::remove_edit_links(r#"a<span class="editsection">b"#),
            r#"a<span class="editsection">b"#
        );
    }

    #[test]
    fn test_fix_language_code() {
        assert_eq!(GeoHack::fix_language_code("en-US", "en"), "en-us");
        assert_eq!(GeoHack::fix_language_code("de", "en"), "de");
        assert_eq!(GeoHack::fix_language_code("123", "en"), "en");
    }

    #[test]
    fn test_language_with_fallback() {
        let mut geohack = GeoHack::new();

        // Simple language code should stay as-is
        geohack.lang = "de".to_string();
        assert_eq!(geohack.language_with_fallback(), "de");

        // Sub-language code should fall back to parent language
        geohack.lang = "de-DE".to_string();
        assert_eq!(geohack.language_with_fallback(), "de");

        geohack.lang = "en-US".to_string();
        assert_eq!(geohack.language_with_fallback(), "en");

        // Empty language should fall back to "en"
        geohack.lang = "".to_string();
        assert_eq!(geohack.language_with_fallback(), "en");
    }

    #[test]
    fn test_make_link() {
        let link = GeoHack::make_link("en", "40.7_N_74.0_W", "Test_Page");
        assert_eq!(link, "/en/40.7_N_74.0_W?pagename=Test_Page");
    }

    #[test]
    fn test_logo_urls() {
        let logo_urls = GeoHack::logo_urls();
        assert!(logo_urls.contains_key("earth"));
        assert!(logo_urls.contains_key("mars"));
        assert!(logo_urls.contains_key("moon"));
        // Parsed once, not per GeoHack instance
        assert!(std::ptr::eq(logo_urls, GeoHack::logo_urls()));
    }

    #[test]
    fn test_detect_region() {
        let mut geohack = GeoHack::new();
        geohack.map_sources = MapSources::new("40_N_74_W_region:US-NY_globe:mars", "en").unwrap();
        geohack.detect_region_zoom_globe();
        assert_eq!(geohack.region_name, Some("US".to_string()));
        assert_eq!(geohack.globe, "mars");
    }

    #[test]
    fn test_logo_urls_contains_neptune() {
        let logo_urls = GeoHack::logo_urls();
        assert!(logo_urls.contains_key("earth"));
        assert!(logo_urls.contains_key("mars"));
        assert!(logo_urls.contains_key("moon"));
        assert_eq!(
            logo_urls.get("neptune").unwrap(),
            "//upload.wikimedia.org/wikipedia/commons/thumb/0/06/Neptune.jpg/250px-Neptune.jpg"
        );
    }

    /// Wikimedia rejects hotlinked thumbnails whose width is not one of the
    /// standard steps (<https://w.wiki/GHai>), so any other width silently
    /// renders as an empty black box in the sidebar.
    #[test]
    fn test_logo_urls_use_standard_thumbnail_widths() {
        const STANDARD_WIDTHS: [&str; 11] = [
            "20", "40", "60", "120", "250", "330", "500", "960", "1280", "1920", "3840",
        ];
        for (globe, url) in GeoHack::logo_urls() {
            if !url.contains("upload.wikimedia.org/wikipedia/commons/thumb/") {
                continue;
            }
            let width = url
                .rsplit_once('/')
                .and_then(|(_, file)| file.split_once("px-"))
                .map(|(width, _)| width.to_string())
                .unwrap_or_default();
            assert!(
                STANDARD_WIDTHS.contains(&width.as_str()),
                "non-standard thumbnail width {width:?} for globe {globe:?}"
            );
        }
    }

    #[test]
    fn test_quotes_escaped_in_user_input() {
        // Double quotes must be escaped: params/pagename/title end up inside
        // href="..." attributes, where a raw quote allows attribute injection
        let mut geohack = GeoHack::new();
        let query = QueryParameters::new_for_test(
            "40_N_74_W_region:XX\"",
            Some(r#"x" onmouseover="alert(1)"#),
        );
        geohack.init_from_query(&query).unwrap();
        assert!(!geohack.params.contains('"'));
        assert!(geohack.params.contains("&quot;"));
        assert!(!geohack.title.contains('"'));
        assert!(geohack.title.contains("&quot;"));
    }

    #[test]
    fn test_default_title_not_double_escaped() {
        let mut geohack = GeoHack::new();
        let mut query = QueryParameters::new_for_test("40_N_74_W", None);
        query.set_http_referrer(Some(
            "https://en.wikipedia.org/wiki/Tom_%26_Jerry".to_string(),
        ));
        geohack.init_from_query(&query).unwrap();
        assert_eq!(geohack.pagename, "Tom_&amp;_Jerry");
        // The default title derives from the raw pagename, escaped exactly once
        assert_eq!(geohack.title, "Tom &amp; Jerry");
    }

    #[test]
    fn test_get_div_section_simple_and_nested() {
        let html = r#"<div id="x">a</div><div>b</div>"#;
        assert_eq!(
            GeoHack::get_div_section(html, "x", 0),
            r#"<div id="x">a</div>"#
        );

        let nested = r#"<div id="x"><div>inner</div>tail</div>after"#;
        assert_eq!(
            GeoHack::get_div_section(nested, "x", 0),
            r#"<div id="x"><div>inner</div>tail</div>"#
        );
    }

    #[test]
    fn test_get_div_section_missing_id_or_unterminated() {
        assert_eq!(
            GeoHack::get_div_section(r#"<div id="y">a</div>"#, "x", 0),
            ""
        );
        assert_eq!(GeoHack::get_div_section(r#"<div id="x">a"#, "x", 0), "");
    }

    #[test]
    fn test_make_link_long_params() {
        // Characters outside the short-URL set force the /geohack form
        assert_eq!(
            GeoHack::make_link("de", "40 N 74 W", ""),
            "/geohack?language=de&params=40 N 74 W"
        );
        assert_eq!(
            GeoHack::make_link("de", "40 N 74 W", "Test_Page"),
            "/geohack?pagename=Test_Page&language=de&params=40 N 74 W"
        );
    }

    #[test]
    fn test_build_title_variants() {
        let mut geohack = GeoHack::new();
        geohack.title = "Foo".to_string();
        assert_eq!(geohack.build_title(), "GeoHack - Foo");

        geohack.title.clear();
        geohack.pagename = "Test_Page".to_string();
        assert_eq!(geohack.build_title(), "GeoHack - Test Page");

        geohack.pagename.clear();
        geohack.map_sources = MapSources::new("40.5_N_74.25_W", "en").unwrap();
        assert_eq!(geohack.build_title(), "GeoHack (40.5; -74.25)");
    }

    #[test]
    fn test_sanitize_html_removes_script_and_unescapes_apostrophe() {
        assert_eq!(
            GeoHack::sanitize_html("<script>alert('x')</script>safe"),
            "safe"
        );
        assert_eq!(GeoHack::sanitize_html(r"it\'s"), "it's");
        assert_eq!(GeoHack::sanitize_html("plain"), "plain");
    }

    #[test]
    fn test_init_from_query_rejects_empty_and_invalid_params() {
        let mut geohack = GeoHack::new();
        let empty = QueryParameters::new_for_test("", None);
        let empty_err = geohack.init_from_query(&empty).unwrap_err();
        assert_eq!(
            empty_err.to_string(),
            "No parameters given (&params= is empty or missing)"
        );

        let invalid = QueryParameters::new_for_test("not coordinates", None);
        let invalid_err = geohack.init_from_query(&invalid).unwrap_err();
        assert_eq!(invalid_err.to_string(), "Unrecognized format");
    }

    #[test]
    fn test_init_from_query_pagename_from_index_php_referrer() {
        let mut geohack = GeoHack::new();
        let mut query = QueryParameters::new_for_test("40_N_74_W", None);
        query.set_http_referrer(Some(
            "https://en.wikipedia.org/w/index.php?title=Some_Page&oldid=1".to_string(),
        ));
        geohack.init_from_query(&query).unwrap();
        assert_eq!(geohack.pagename, "Some_Page");
        assert_eq!(geohack.title, "Some Page");
    }

    #[test]
    fn test_init_from_query_unmatched_referrer_leaves_pagename_empty() {
        let mut geohack = GeoHack::new();
        let mut query = QueryParameters::new_for_test("40_N_74_W", None);
        query.set_http_referrer(Some("https://example.com/not-a-wiki-page".to_string()));
        geohack.init_from_query(&query).unwrap();
        assert_eq!(geohack.pagename, "");
        assert_eq!(geohack.title, "");
    }

    #[test]
    fn test_detect_region_zoom_globe_all_attributes() {
        let mut geohack = GeoHack::new();
        geohack.map_sources =
            MapSources::new("40_N_74_W_region:US-NY_zoom:12_globe:Mars", "en").unwrap();
        geohack.detect_region_zoom_globe();
        assert_eq!(geohack.region_name.as_deref(), Some("US"));
        assert_eq!(geohack.globe, "mars");
        assert_eq!(geohack.nlzoom, "12");
    }

    #[test]
    fn test_logo_url_known_and_unknown_globe() {
        let mut geohack = GeoHack::new();
        geohack.globe = "mars".to_string();
        let mars = geohack.logo_url().to_string();
        assert!(!mars.is_empty());

        geohack.globe = "unknown-globe".to_string();
        let fallback = GeoHack::logo_urls().get("");
        assert_eq!(geohack.logo_url(), fallback.map_or("", String::as_str));
    }

    // The tests below (test_#) are all examples from the original testcases.html
    // The template HTML and the expected output are cached.
    // The expected output has been validated manually against the original geohack.php output.

    async fn run_geohack(query: QueryParameters) -> Result<String> {
        let templates = Templates::default();
        templates.seed_test_cases().await?;
        let mut geohack = GeoHack::new();
        geohack.init_from_query(&query)?;
        let language = geohack.lang().trim().to_ascii_lowercase();
        let globe = geohack.globe().trim().to_ascii_lowercase();
        let template_content = templates.load(&language, &globe, &query, false).await?;
        geohack.set_page_content(&template_content);
        geohack.process()
    }

    #[tokio::test]
    async fn test_multibyte_region_does_not_panic() {
        // A multi-byte UTF-8 region code used to panic (byte slicing), which
        // back then (panic = 'abort') took down the whole process
        let query = QueryParameters::new_for_test("40_N_74_W_region:x\u{e9}", None);
        let html = run_geohack(query).await.unwrap();
        assert!(!html.is_empty());
    }

    #[tokio::test]
    async fn test_1() {
        // geohack.php?params=40.71_N_-74.00_E_type:city&amp;title=New+York+City
        let query =
            QueryParameters::new_for_test("40.71_N_-74.00_E_type:city", Some("New York City"));
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_1.html", html).unwrap();
        let expected = include_str!("../test_data/test_1.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_2() {
        // geohack.php?params=35_18_S_149_08_E_type:country&amp;title=Australia
        let query =
            QueryParameters::new_for_test("35_18_S_149_08_E_type:country", Some("Australia"));
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_2.html", html).unwrap();
        let expected = include_str!("../test_data/test_2.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_3() {
        // geohack.php?params=33_26_S_70_40_W_type:country&amp;title=Chile
        let query = QueryParameters::new_for_test("33_26_S_70_40_W_type:country", Some("Chile"));
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_3.html", html).unwrap();
        let expected = include_str!("../test_data/test_3.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_4() {
        // geohack.php?params=64_44_N_177_30_E_type:city_source:enwiki&title=Anadyr+%28Easternmost+city+of+Russia%29
        let query = QueryParameters::new_for_test(
            "64_44_N_177_30_E_type:city_source:enwiki",
            Some("Anadyr (Easternmost city of Russia)"),
        );
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_4.html", html).unwrap();
        let expected = include_str!("../test_data/test_4.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_5() {
        // geohack.php?params=37.883333_N_-4.766667_E_&title=C%C3%B3rdoba%2C+Spain
        let query =
            QueryParameters::new_for_test("37.883333_N_-4.766667_E_", Some("Córdoba, Spain"));
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_5.html", html).unwrap();
        let expected = include_str!("../test_data/test_5.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_6() {
        // geohack.php?params=-37.783333_N_175.283333_E_&title=Hamilton%2C+New+Zealand
        let query = QueryParameters::new_for_test(
            "-37.783333_N_175.283333_E_",
            Some("Hamilton, New Zealand"),
        );
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_6.html", html).unwrap();
        let expected = include_str!("../test_data/test_6.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_7() {
        // geohack.php?params=10.70_S_335.25_E_globe:Venus&title=Venera+8
        let query = QueryParameters::new_for_test("10.70_S_335.25_E_globe:Venus", Some("Venera 8"));
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_7.html", html).unwrap();
        let expected = include_str!("../test_data/test_7.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_8() {
        // geohack.php?params=9.3_S_322_W_globe:Mars&title=Dawes+Crater%2C+Sinus+Sabaeus+quadrangle
        let query = QueryParameters::new_for_test(
            "9.3_S_322_W_globe:Mars",
            Some("Dawes Crater, Sinus Sabaeus quadrangle"),
        );
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_8.html", html).unwrap();
        let expected = include_str!("../test_data/test_8.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_9() {
        // geohack.php?params=13_19_N_169_9_W_globe:Moon&title=Apollo+11+landing
        let query =
            QueryParameters::new_for_test("13_19_N_169_9_W_globe:Moon", Some("Apollo 11 landing"));
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_9.html", html).unwrap();
        let expected = include_str!("../test_data/test_9.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_10() {
        // geohack.php?params=46.9_S_17.5_W_globe:ganymede_dim:2988&title=Dardanus+Sulcus+Crater
        let query = QueryParameters::new_for_test(
            "46.9_S_17.5_W_globe:ganymede_dim:2988",
            Some("Dardanus Sulcus Crater"),
        );
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_10.html", html).unwrap();
        let expected = include_str!("../test_data/test_10.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_11() {
        // geohack.php?params=38.89767_N_-77.03655_E_type:landmark_region:US&title=The+White+House
        let query = QueryParameters::new_for_test(
            "38.89767_N_-77.03655_E_type:landmark_region:US",
            Some("The White House"),
        );
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_11.html", html).unwrap();
        let expected = include_str!("../test_data/test_11.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_12() {
        // geohack.php?params=51_30_28_N_0_07_41_W_type:city(7000000)_region:GB-LND&title=London
        let query = QueryParameters::new_for_test(
            "51_30_28_N_0_07_41_W_type:city(7000000)_region:GB-LND",
            Some("London"),
        );
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_12.html", html).unwrap();
        let expected = include_str!("../test_data/test_12.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_13() {
        // geohack.php?params=35_41_N_139_46_E_type:city_region:JP-13&title=Tokyo
        let query =
            QueryParameters::new_for_test("35_41_N_139_46_E_type:city_region:JP-13", Some("Tokyo"));
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_13.html", html).unwrap();
        let expected = include_str!("../test_data/test_13.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_14() {
        // geohack.php?params=55_45_8_N_37_37_56_E_region:RU_type:city(10,462,424)&title=Moscow
        let query = QueryParameters::new_for_test(
            "55_45_8_N_37_37_56_E_region:RU_type:city(10,462,424)",
            Some("Moscow"),
        );
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_14.html", html).unwrap();
        let expected = include_str!("../test_data/test_14.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_15() {
        // geohack.php?params=35_S_149_E_type:city_region:AU-ACT_source:enwiki&title=Canberra
        let query = QueryParameters::new_for_test(
            "35_S_149_E_type:city_region:AU-ACT_source:enwiki",
            Some("Canberra"),
        );
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_15.html", html).unwrap();
        let expected = include_str!("../test_data/test_15.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_16() {
        // geohack.php?params=61_10_N_23_52_E_type:city(14000)_region:FI-LS&title=Akaa+%28Finland%29
        let query = QueryParameters::new_for_test(
            "61_10_N_23_52_E_type:city(14000)_region:FI-LS",
            Some("Akaa (Finland)"),
        );
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_16.html", html).unwrap();
        let expected = include_str!("../test_data/test_16.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_17() {
        // geohack.php?params=46_10_N_8_7_E_type:city(127)_region:CH-VS_source:enwiki&title=Zwischbergen+%28Switzerland%29
        let query = QueryParameters::new_for_test(
            "46_10_N_8_7_E_type:city(127)_region:CH-VS_source:enwiki",
            Some("Zwischbergen (Switzerland)"),
        );
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_17.html", html).unwrap();
        let expected = include_str!("../test_data/test_17.html");
        assert_eq!(html.trim(), expected.trim());
    }

    #[tokio::test]
    async fn test_18() {
        // geohack.php?params=36_51_S_174_47_E_type:city_region:NZ_source:enwiki&title=Auckland
        let query = QueryParameters::new_for_test(
            "36_51_S_174_47_E_type:city_region:NZ_source:enwiki",
            Some("Auckland"),
        );
        let html = run_geohack(query).await.unwrap();
        // std::fs::write("test_data/test_18.html", html).unwrap();
        let expected = include_str!("../test_data/test_18.html");
        assert_eq!(html.trim(), expected.trim());
    }
}
