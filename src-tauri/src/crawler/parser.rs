use std::collections::HashSet;

use scraper::{Html, Selector};
use url::Url;

use crate::utils::url_utils::resolve_link;

/// Extracts unique, resolved HTTP(S) anchor links from an HTML document, preserving document order.
pub fn extract_links(base_url: &Url, html: &str) -> Vec<Url> {
    let document = Html::parse_document(html);
    let Ok(selector) = Selector::parse("a[href]") else {
        return Vec::new();
    };

    let mut seen = HashSet::new();
    let mut links = Vec::new();

    for element in document.select(&selector) {
        if let Some(href) = element.value().attr("href") {
            if let Some(resolved) = resolve_link(base_url, href) {
                if seen.insert(resolved.clone()) {
                    links.push(resolved);
                }
            }
        }
    }

    links
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_deduplicated_http_links_and_ignores_non_navigable_schemes() {
        let base = Url::parse("https://example.com/blog/post-1").unwrap();
        let html = r##"
            <html>
                <body>
                    <a href="/about">About</a>
                    <a href="post-2#comments">Next</a>
                    <a href="/about">Duplicate About</a>
                    <a href="mailto:test@example.com">Mail</a>
                    <a href="javascript:void(0)">JS</a>
                    <a href="#top">Top</a>
                    <a href="https://other.org/ref">External</a>
                </body>
            </html>
        "##;

        let links = extract_links(&base, html);
        let strings: Vec<&str> = links.iter().map(|u| u.as_str()).collect();
        assert_eq!(
            strings,
            vec![
                "https://example.com/about",
                "https://example.com/blog/post-2",
                "https://other.org/ref",
            ]
        );
    }
}
