use std::collections::HashMap;

use scraper::{Html, Selector};
use url::Url;

use crate::checks::{SeoCheck, SiteContext};
use crate::models::{Issue, IssueCategory, PageData, Severity};
use crate::utils::text::clean_whitespace;

const TITLE_MIN_CHARS: usize = 30;
const TITLE_MAX_CHARS: usize = 60;
const META_DESC_MIN_CHARS: usize = 70;
const META_DESC_MAX_CHARS: usize = 160;

#[derive(Debug, Default)]
pub struct TitleMetaCheck;

impl TitleMetaCheck {
    fn extract_title_and_description(html: &str) -> (Option<String>, Option<String>) {
        let document = Html::parse_document(html);

        let title = Selector::parse("title")
            .ok()
            .and_then(|sel| document.select(&sel).next())
            .map(|el| clean_whitespace(&el.text().collect::<Vec<_>>().join(" ")))
            .filter(|s| !s.is_empty());

        let description = Selector::parse("meta[name]")
            .ok()
            .and_then(|sel| {
                document.select(&sel).find(|el| {
                    el.value()
                        .attr("name")
                        .is_some_and(|n| n.trim().eq_ignore_ascii_case("description"))
                })
            })
            .and_then(|el| el.value().attr("content"))
            .map(clean_whitespace)
            .filter(|s| !s.is_empty());

        (title, description)
    }

    fn is_analyzable(page: &PageData) -> Option<&str> {
        if !(200..300).contains(&page.status) {
            return None;
        }
        page.html.as_deref()
    }
}

impl SeoCheck for TitleMetaCheck {
    fn name(&self) -> &'static str {
        "Title & Meta Analyzer"
    }

    fn category(&self) -> IssueCategory {
        IssueCategory::Technical
    }

    fn check_page(&self, page: &PageData, _ctx: &SiteContext<'_>) -> Vec<Issue> {
        let Some(html) = Self::is_analyzable(page) else {
            return Vec::new();
        };

        let (title, description) = Self::extract_title_and_description(html);
        let mut issues = Vec::new();

        match title {
            None => {
                issues.push(Issue::new(
                    "TITLE_MISSING",
                    Severity::Critical,
                    IssueCategory::Technical,
                    "Missing <title> tag",
                    "The page does not contain a non-empty <title> element.",
                    "Add a unique, descriptive <title> between 30 and 60 characters.",
                    Some(page.url.clone()),
                    5,
                ));
            }
            Some(t) => {
                let len = t.chars().count();
                if len < TITLE_MIN_CHARS {
                    issues.push(
                        Issue::new(
                            "TITLE_TOO_SHORT",
                            Severity::High,
                            IssueCategory::Technical,
                            "Title tag too short",
                            format!("Title is {len} characters (minimum recommended is {TITLE_MIN_CHARS})."),
                            "Expand the <title> to 30–60 characters with primary keywords and context.",
                            Some(page.url.clone()),
                            4,
                        )
                        .with_meta("length", len.to_string()),
                    );
                } else if len > TITLE_MAX_CHARS {
                    issues.push(
                        Issue::new(
                            "TITLE_TOO_LONG",
                            Severity::Medium,
                            IssueCategory::Technical,
                            "Title tag too long",
                            format!("Title is {len} characters (maximum recommended is {TITLE_MAX_CHARS})."),
                            "Shorten the <title> to 60 characters or fewer to avoid SERP truncation.",
                            Some(page.url.clone()),
                            3,
                        )
                        .with_meta("length", len.to_string()),
                    );
                }
            }
        }

        match description {
            None => {
                issues.push(Issue::new(
                    "META_DESCRIPTION_MISSING",
                    Severity::High,
                    IssueCategory::Technical,
                    "Missing meta description",
                    "The page is missing a non-empty <meta name=\"description\"> tag.",
                    "Write a compelling meta description between 70 and 160 characters.",
                    Some(page.url.clone()),
                    4,
                ));
            }
            Some(desc) => {
                let len = desc.chars().count();
                if len < META_DESC_MIN_CHARS {
                    issues.push(
                        Issue::new(
                            "META_DESCRIPTION_TOO_SHORT",
                            Severity::Medium,
                            IssueCategory::Technical,
                            "Meta description too short",
                            format!(
                                "Meta description is {len} characters (minimum recommended is {META_DESC_MIN_CHARS})."
                            ),
                            "Expand the meta description to 70–160 characters to better summarize page value.",
                            Some(page.url.clone()),
                            3,
                        )
                        .with_meta("length", len.to_string()),
                    );
                } else if len > META_DESC_MAX_CHARS {
                    issues.push(
                        Issue::new(
                            "META_DESCRIPTION_TOO_LONG",
                            Severity::Medium,
                            IssueCategory::Technical,
                            "Meta description too long",
                            format!(
                                "Meta description is {len} characters (maximum recommended is {META_DESC_MAX_CHARS})."
                            ),
                            "Trim the meta description to 160 characters or fewer so it fits search snippets.",
                            Some(page.url.clone()),
                            2,
                        )
                        .with_meta("length", len.to_string()),
                    );
                }
            }
        }

        issues
    }

    fn check_site(&self, ctx: &SiteContext<'_>) -> Vec<Issue> {
        let mut titles_map: HashMap<String, Vec<Url>> = HashMap::new();
        let mut descriptions_map: HashMap<String, Vec<Url>> = HashMap::new();

        for page in ctx.pages {
            let Some(html) = Self::is_analyzable(page) else {
                continue;
            };
            let (title, description) = Self::extract_title_and_description(html);

            if let Some(t) = title {
                titles_map
                    .entry(t.to_lowercase())
                    .or_default()
                    .push(page.url.clone());
            }
            if let Some(d) = description {
                descriptions_map
                    .entry(d.to_lowercase())
                    .or_default()
                    .push(page.url.clone());
            }
        }

        let mut issues = Vec::new();

        for urls in titles_map.into_values() {
            if urls.len() > 1 {
                let count = urls.len();
                for url in urls {
                    issues.push(
                        Issue::new(
                            "TITLE_DUPLICATE",
                            Severity::High,
                            IssueCategory::Technical,
                            "Duplicate <title> tag",
                            format!("This <title> is shared across {count} pages."),
                            "Give each indexable page a distinct, descriptive <title>.",
                            Some(url),
                            4,
                        )
                        .with_meta("duplicateCount", count.to_string()),
                    );
                }
            }
        }

        for urls in descriptions_map.into_values() {
            if urls.len() > 1 {
                let count = urls.len();
                for url in urls {
                    issues.push(
                        Issue::new(
                            "META_DESCRIPTION_DUPLICATE",
                            Severity::High,
                            IssueCategory::Technical,
                            "Duplicate meta description",
                            format!("This meta description is shared across {count} pages."),
                            "Write a unique meta description tailored to each page.",
                            Some(url),
                            3,
                        )
                        .with_meta("duplicateCount", count.to_string()),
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

    fn make_page(url_str: &str, status: u16, html: Option<&str>) -> PageData {
        let url = Url::parse(url_str).unwrap();
        PageData {
            url: url.clone(),
            final_url: url,
            status,
            content_type: Some("text/html; charset=utf-8".to_string()),
            html: html.map(|s| s.to_string()),
            response_time_ms: 10,
            content_length_bytes: html.map(|s| s.len()).unwrap_or(0),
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
    fn flags_missing_title_and_missing_meta_description() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let pages = vec![make_page(
            "https://example.com/",
            200,
            Some("<html><head></head><body><h1>Hello</h1></body></html>"),
        )];
        let ctx = make_ctx(&root, &pages, &cfg);
        let issues = TitleMetaCheck.check_page(&pages[0], &ctx);

        let title_issue = issues.iter().find(|i| i.code == "TITLE_MISSING").unwrap();
        assert_eq!(title_issue.severity, Severity::Critical);

        let meta_issue = issues
            .iter()
            .find(|i| i.code == "META_DESCRIPTION_MISSING")
            .unwrap();
        assert_eq!(meta_issue.severity, Severity::High);
    }

    #[test]
    fn flags_short_title_using_unicode_character_count_and_short_meta() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        // 20 Arabic chars (< 30 chars, even though > 30 UTF-8 bytes!)
        let html = r#"<html><head>
            <title>عنوان قصير للاختبار</title>
            <meta name="DESCRIPTION" content="وصف قصير جدا لا يتجاوز سبعين حرفا">
        </head><body></body></html>"#;
        let pages = vec![make_page("https://example.com/", 200, Some(html))];
        let ctx = make_ctx(&root, &pages, &cfg);
        let issues = TitleMetaCheck.check_page(&pages[0], &ctx);

        assert!(issues
            .iter()
            .any(|i| i.code == "TITLE_TOO_SHORT" && i.severity == Severity::High));
        assert!(issues
            .iter()
            .any(|i| i.code == "META_DESCRIPTION_TOO_SHORT" && i.severity == Severity::Medium));
    }

    #[test]
    fn flags_long_title_and_long_meta_description() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let long_title = "A".repeat(65);
        let long_desc = "B".repeat(165);
        let html = format!(
            r#"<html><head><title>{long_title}</title><meta name="description" content="{long_desc}"></head></html>"#
        );
        let pages = vec![make_page("https://example.com/", 200, Some(&html))];
        let ctx = make_ctx(&root, &pages, &cfg);
        let issues = TitleMetaCheck.check_page(&pages[0], &ctx);

        assert!(issues
            .iter()
            .any(|i| i.code == "TITLE_TOO_LONG" && i.severity == Severity::Medium));
        assert!(issues
            .iter()
            .any(|i| i.code == "META_DESCRIPTION_TOO_LONG" && i.severity == Severity::Medium));
    }

    #[test]
    fn detects_duplicate_titles_and_descriptions_across_pages() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let dup_title = "Alpha SEO Consistent Product Page Title";
        let dup_desc = "This is a clean unique description exceeding seventy characters so only duplication is flagged by the check.";
        let html_a = format!(
            r#"<html><head><title>  {dup_title} </title><meta name="description" content="{dup_desc}"></head></html>"#
        );
        let html_b = format!(
            r#"<html><head><title>{}</title><meta name="description" content="{dup_desc}"></head></html>"#,
            dup_title.to_lowercase()
        );
        let pages = vec![
            make_page("https://example.com/a", 200, Some(&html_a)),
            make_page("https://example.com/b", 200, Some(&html_b)),
        ];
        let ctx = make_ctx(&root, &pages, &cfg);
        let issues = TitleMetaCheck.check_site(&ctx);

        let dup_titles: Vec<_> = issues
            .iter()
            .filter(|i| i.code == "TITLE_DUPLICATE")
            .collect();
        let dup_descs: Vec<_> = issues
            .iter()
            .filter(|i| i.code == "META_DESCRIPTION_DUPLICATE")
            .collect();
        assert_eq!(dup_titles.len(), 2);
        assert_eq!(dup_descs.len(), 2);
    }

    #[test]
    fn clean_page_and_non_2xx_pages_produce_zero_issues() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let valid_title = "Well Crafted Page Title Between 30 and 60 Chars"; // 47 chars
        let valid_desc = "This meta description is carefully written to sit comfortably between seventy and one hundred sixty characters for optimal search snippets."; // 138 chars
        let html = format!(
            r#"<html><head><title>{valid_title}</title><meta name="description" content="{valid_desc}"></head></html>"#
        );
        let pages = vec![
            make_page("https://example.com/ok", 200, Some(&html)),
            make_page("https://example.com/missing", 404, Some("<html></html>")),
            make_page("https://example.com/bin", 200, None),
        ];
        let ctx = make_ctx(&root, &pages, &cfg);
        assert!(TitleMetaCheck.check_page(&pages[0], &ctx).is_empty());
        assert!(TitleMetaCheck.check_page(&pages[1], &ctx).is_empty());
        assert!(TitleMetaCheck.check_page(&pages[2], &ctx).is_empty());
        assert!(TitleMetaCheck.check_site(&ctx).is_empty());
    }
}
