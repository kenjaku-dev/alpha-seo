use scraper::{Html, Selector};

use crate::checks::{SeoCheck, SiteContext};
use crate::models::{Issue, IssueCategory, PageData, Severity};
use crate::utils::url_utils::{is_same_host, normalize_url, resolve_link};

#[derive(Debug, Default)]
pub struct CanonicalsCheck;

impl CanonicalsCheck {
    fn extract_canonical_hrefs(html: &str) -> Vec<String> {
        let document = Html::parse_document(html);
        let Ok(selector) = Selector::parse("link[rel]") else {
            return Vec::new();
        };

        document
            .select(&selector)
            .filter(|el| {
                el.value().attr("rel").is_some_and(|rel| {
                    rel.split_whitespace()
                        .any(|token| token.eq_ignore_ascii_case("canonical"))
                })
            })
            .filter_map(|el| {
                el.value()
                    .attr("href")
                    .map(str::trim)
                    .filter(|href| !href.is_empty())
                    .map(str::to_string)
            })
            .collect()
    }
}

impl SeoCheck for CanonicalsCheck {
    fn name(&self) -> &'static str {
        "Canonical Tag Validator"
    }

    fn category(&self) -> IssueCategory {
        IssueCategory::Technical
    }

    fn check_page(&self, page: &PageData, ctx: &SiteContext<'_>) -> Vec<Issue> {
        if !(200..300).contains(&page.status) {
            return Vec::new();
        }
        let Some(html) = page.html.as_deref() else {
            return Vec::new();
        };

        let canonicals = Self::extract_canonical_hrefs(html);
        if canonicals.is_empty() {
            return vec![Issue::new(
                "CANONICAL_MISSING",
                Severity::Medium,
                IssueCategory::Technical,
                "Missing canonical link tag",
                "The page does not specify a <link rel=\"canonical\"> element.",
                "Add a self-referencing <link rel=\"canonical\" href=\"...\"> in the <head> to prevent duplicate content issues.",
                Some(page.url.clone()),
                3,
            )];
        }

        let mut issues = Vec::new();

        if canonicals.len() > 1 {
            issues.push(
                Issue::new(
                    "MULTIPLE_CANONICALS",
                    Severity::High,
                    IssueCategory::Technical,
                    "Multiple canonical link tags",
                    format!(
                        "Found {} <link rel=\"canonical\"> tags on the page.",
                        canonicals.len()
                    ),
                    "Keep exactly one <link rel=\"canonical\"> tag in the document <head>.",
                    Some(page.url.clone()),
                    4,
                )
                .with_meta("count", canonicals.len().to_string()),
            );
        }

        if let Some(primary_href) = canonicals.first() {
            let normalized_page = normalize_url(&page.final_url);

            match resolve_link(&page.final_url, primary_href) {
                Some(resolved) => {
                    if !is_same_host(ctx.root_url, &resolved) {
                        issues.push(
                            Issue::new(
                                "CANONICAL_EXTERNAL",
                                Severity::Medium,
                                IssueCategory::Technical,
                                "Canonical points to external host",
                                format!("Canonical URL '{resolved}' points to a different host than the crawled site."),
                                "Confirm that cross-domain canonicalization is intentional; otherwise point the canonical tag to the preferred URL on your own domain.",
                                Some(page.url.clone()),
                                3,
                            )
                            .with_meta("canonical", resolved.to_string()),
                        );
                    } else if resolved != normalized_page {
                        issues.push(
                            Issue::new(
                                "CANONICAL_MISMATCH",
                                Severity::Critical,
                                IssueCategory::Technical,
                                "Canonical URL does not match page URL",
                                format!(
                                    "Canonical URL '{resolved}' differs from the page URL '{normalized_page}'."
                                ),
                                "Update the canonical tag to self-reference the preferred URL or avoid indexing/linking non-canonical variants.",
                                Some(page.url.clone()),
                                4,
                            )
                            .with_meta("canonical", resolved.to_string())
                            .with_meta("pageUrl", normalized_page.to_string()),
                        );
                    }
                }
                None => {
                    issues.push(
                        Issue::new(
                            "CANONICAL_MISMATCH",
                            Severity::Critical,
                            IssueCategory::Technical,
                            "Invalid canonical URL",
                            format!("Canonical href '{primary_href}' could not be resolved to a valid HTTP(S) URL."),
                            "Provide a valid absolute HTTP(S) URL in the <link rel=\"canonical\"> href attribute.",
                            Some(page.url.clone()),
                            4,
                        )
                        .with_meta("canonical", primary_href.clone())
                        .with_meta("pageUrl", normalized_page.to_string()),
                    );
                }
            }
        }

        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{CrawlConfig, Severity};
    use chrono::Utc;
    use url::Url;

    fn make_page(url_str: &str, html: &str) -> PageData {
        let url = Url::parse(url_str).unwrap();
        PageData {
            url: url.clone(),
            final_url: url,
            status: 200,
            content_type: Some("text/html".to_string()),
            html: Some(html.to_string()),
            response_time_ms: 8,
            content_length_bytes: html.len(),
            redirect_count: 0,
            fetched_at: Utc::now(),
            depth: 0,
            outgoing_links: Vec::new(),
        }
    }

    fn make_ctx<'a>(root: &'a Url, pages: &'a [PageData], cfg: &'a CrawlConfig) -> SiteContext<'a> {
        SiteContext {
            root_url: root,
            pages,
            robots_txt: None,
            robots_status: None,
            sitemap_xml: None,
            sitemap_urls: &[],
            config: cfg,
        }
    }

    #[test]
    fn clean_self_referencing_canonical_emits_no_issues() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let html = r#"<html><head>
            <link rel="alternate CANONICAL" href="https://example.com/about#top">
        </head></html>"#;
        let pages = vec![make_page("https://example.com/about", html)];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = CanonicalsCheck.check_page(&pages[0], &ctx);
        assert!(issues.is_empty());
    }

    #[test]
    fn flags_missing_canonical() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let html = r#"<html><head><title>No Canonical</title></head></html>"#;
        let pages = vec![make_page("https://example.com/about", html)];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = CanonicalsCheck.check_page(&pages[0], &ctx);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "CANONICAL_MISSING");
        assert_eq!(issues[0].severity, Severity::Medium);
        assert_eq!(issues[0].impact_weight, 3);
    }

    #[test]
    fn flags_multiple_canonicals() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let html = r#"<html><head>
            <link rel="canonical" href="https://example.com/about">
            <link rel="canonical" href="https://example.com/about-v2">
        </head></html>"#;
        let pages = vec![make_page("https://example.com/about", html)];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = CanonicalsCheck.check_page(&pages[0], &ctx);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "MULTIPLE_CANONICALS");
        assert_eq!(issues[0].severity, Severity::High);
        assert_eq!(issues[0].impact_weight, 4);
        assert_eq!(issues[0].metadata.get("count").map(String::as_str), Some("2"));
    }

    #[test]
    fn flags_canonical_mismatch_and_invalid_canonical() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();

        let html_mismatch = r#"<html><head>
            <link rel="canonical" href="/preferred">
        </head></html>"#;
        let pages_mismatch = vec![make_page("https://example.com/duplicate", html_mismatch)];
        let ctx_mismatch = make_ctx(&root, &pages_mismatch, &cfg);

        let issues = CanonicalsCheck.check_page(&pages_mismatch[0], &ctx_mismatch);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "CANONICAL_MISMATCH");
        assert_eq!(issues[0].severity, Severity::Critical);
        assert_eq!(issues[0].impact_weight, 4);
        assert_eq!(
            issues[0].metadata.get("canonical").map(String::as_str),
            Some("https://example.com/preferred")
        );
        assert_eq!(
            issues[0].metadata.get("pageUrl").map(String::as_str),
            Some("https://example.com/duplicate")
        );

        let html_invalid = r#"<html><head>
            <link rel="canonical" href="javascript:void(0)">
        </head></html>"#;
        let pages_invalid = vec![make_page("https://example.com/bad", html_invalid)];
        let ctx_invalid = make_ctx(&root, &pages_invalid, &cfg);
        let invalid_issues = CanonicalsCheck.check_page(&pages_invalid[0], &ctx_invalid);
        assert_eq!(invalid_issues.len(), 1);
        assert_eq!(invalid_issues[0].code, "CANONICAL_MISMATCH");
        assert_eq!(invalid_issues[0].severity, Severity::Critical);
    }

    #[test]
    fn flags_external_canonical() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let html = r#"<html><head>
            <link rel="canonical" href="https://syndicated.otherdomain.org/post">
        </head></html>"#;
        let pages = vec![make_page("https://example.com/post", html)];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = CanonicalsCheck.check_page(&pages[0], &ctx);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "CANONICAL_EXTERNAL");
        assert_eq!(issues[0].severity, Severity::Medium);
        assert_eq!(issues[0].impact_weight, 3);
        assert_eq!(
            issues[0].metadata.get("canonical").map(String::as_str),
            Some("https://syndicated.otherdomain.org/post")
        );
    }
}
