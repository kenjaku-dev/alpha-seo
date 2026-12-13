use scraper::{Html, Selector};

use crate::checks::{SeoCheck, SiteContext};
use crate::models::{Issue, IssueCategory, PageData, Severity};
use crate::utils::text::clean_whitespace;

const HEADING_MAX_CHARS: usize = 70;

#[derive(Debug, Default)]
pub struct HeadingsCheck;

impl HeadingsCheck {
    fn heading_level(tag: &str) -> Option<u8> {
        match tag.to_ascii_lowercase().as_str() {
            "h1" => Some(1),
            "h2" => Some(2),
            "h3" => Some(3),
            "h4" => Some(4),
            "h5" => Some(5),
            "h6" => Some(6),
            _ => None,
        }
    }
}

impl SeoCheck for HeadingsCheck {
    fn name(&self) -> &'static str {
        "Headings H1-H6 Analyzer"
    }

    fn category(&self) -> IssueCategory {
        IssueCategory::Technical
    }

    fn check_page(&self, page: &PageData, _ctx: &SiteContext<'_>) -> Vec<Issue> {
        if !(200..300).contains(&page.status) {
            return Vec::new();
        }
        let Some(html) = page.html.as_deref() else {
            return Vec::new();
        };

        let document = Html::parse_document(html);
        let Ok(selector) = Selector::parse("h1, h2, h3, h4, h5, h6") else {
            return Vec::new();
        };

        let mut issues = Vec::new();
        let mut h1_count: usize = 0;
        let mut prev_level: Option<u8> = None;
        let mut outline_entries: Vec<String> = Vec::new();

        for el in document.select(&selector) {
            let Some(level) = Self::heading_level(el.value().name()) else {
                continue;
            };
            let text = clean_whitespace(&el.text().collect::<Vec<_>>().join(" "));

            if level == 1 {
                h1_count += 1;
            }

            if text.is_empty() {
                issues.push(
                    Issue::new(
                        "HEADING_EMPTY",
                        Severity::Medium,
                        IssueCategory::Technical,
                        "Empty heading tag",
                        format!("Found an empty <h{level}> element."),
                        "Remove empty heading elements or provide meaningful heading text.",
                        Some(page.url.clone()),
                        3,
                    )
                    .with_meta("level", format!("H{level}")),
                );
                outline_entries.push(format!("H{level}: (empty)"));
            } else {
                let char_len = text.chars().count();
                if char_len > HEADING_MAX_CHARS {
                    issues.push(
                        Issue::new(
                            "HEADING_TOO_LONG",
                            Severity::Low,
                            IssueCategory::Technical,
                            "Heading tag too long",
                            format!(
                                "<h{level}> is {char_len} characters (maximum recommended is {HEADING_MAX_CHARS})."
                            ),
                            "Keep headings concise (under 70 characters) for readability and scannability.",
                            Some(page.url.clone()),
                            2,
                        )
                        .with_meta("level", format!("H{level}"))
                        .with_meta("length", char_len.to_string()),
                    );
                }
                outline_entries.push(format!("H{level}: {text}"));
            }

            if let Some(prev) = prev_level {
                if level > prev + 1 {
                    issues.push(
                        Issue::new(
                            "HEADING_SKIP",
                            Severity::Medium,
                            IssueCategory::Technical,
                            "Skipped heading level",
                            format!("Heading hierarchy jumped from <h{prev}> directly to <h{level}>."),
                            "Use sequential heading levels (e.g., H1 -> H2 -> H3) without skipping levels.",
                            Some(page.url.clone()),
                            3,
                        )
                        .with_meta("from", format!("H{prev}"))
                        .with_meta("to", format!("H{level}")),
                    );
                }
            }

            prev_level = Some(level);
        }

        if h1_count == 0 {
            issues.push(Issue::new(
                "H1_MISSING",
                Severity::Critical,
                IssueCategory::Technical,
                "Missing <h1> heading",
                "The page does not have an <h1> element.",
                "Add a single descriptive <h1> heading summarizing the primary topic of the page.",
                Some(page.url.clone()),
                5,
            ));
        } else if h1_count > 1 {
            issues.push(
                Issue::new(
                    "H1_MULTIPLE",
                    Severity::High,
                    IssueCategory::Technical,
                    "Multiple <h1> headings",
                    format!("Found {h1_count} <h1> elements on the page."),
                    "Use a single <h1> for the main page title and demote secondary titles to <h2>.",
                    Some(page.url.clone()),
                    4,
                )
                .with_meta("h1Count", h1_count.to_string()),
            );
        }

        if !outline_entries.is_empty() {
            let count = outline_entries.len();
            issues.push(
                Issue::new(
                    "HEADING_STRUCTURE_REPORT",
                    Severity::Info,
                    IssueCategory::Technical,
                    "Heading structure outline",
                    format!("Page contains {count} heading(s) across H1–H6."),
                    "Review the heading outline to confirm logical document structure.",
                    Some(page.url.clone()),
                    0,
                )
                .with_meta("headingCount", count.to_string())
                .with_meta("outline", outline_entries.join(" | ")),
            );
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

    fn make_page(html: &str) -> PageData {
        let url = Url::parse("https://example.com/page").unwrap();
        PageData {
            url: url.clone(),
            final_url: url,
            status: 200,
            content_type: Some("text/html".to_string()),
            html: Some(html.to_string()),
            response_time_ms: 5,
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
    fn flags_missing_h1() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let pages = vec![make_page("<html><body><h2>Only Subheading</h2></body></html>")];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = HeadingsCheck.check_page(&pages[0], &ctx);
        let missing = issues.iter().find(|i| i.code == "H1_MISSING").unwrap();
        assert_eq!(missing.severity, Severity::Critical);
    }

    #[test]
    fn flags_multiple_h1_skip_empty_and_too_long_headings() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let long_heading = "X".repeat(75);
        let html = format!(
            r#"<html><body>
                <h1>Primary</h1>
                <h1>Secondary</h1>
                <h3>Skipped H2</h3>
                <h2>   </h2>
                <h2>{long_heading}</h2>
            </body></html>"#
        );
        let pages = vec![make_page(&html)];
        let ctx = make_ctx(&root, &pages, &cfg);
        let issues = HeadingsCheck.check_page(&pages[0], &ctx);

        let mult = issues.iter().find(|i| i.code == "H1_MULTIPLE").unwrap();
        assert_eq!(mult.severity, Severity::High);
        assert_eq!(mult.metadata.get("h1Count").map(String::as_str), Some("2"));

        assert!(issues
            .iter()
            .any(|i| i.code == "HEADING_SKIP" && i.severity == Severity::Medium));
        assert!(issues
            .iter()
            .any(|i| i.code == "HEADING_EMPTY" && i.severity == Severity::Medium));
        assert!(issues
            .iter()
            .any(|i| i.code == "HEADING_TOO_LONG" && i.severity == Severity::Low));

        let report = issues
            .iter()
            .find(|i| i.code == "HEADING_STRUCTURE_REPORT")
            .unwrap();
        assert_eq!(report.severity, Severity::Info);
        assert_eq!(
            report.metadata.get("headingCount").map(String::as_str),
            Some("5")
        );
        assert!(report
            .metadata
            .get("outline")
            .is_some_and(|o| o.contains("H1: Primary") && o.contains("H3: Skipped H2")));
    }

    #[test]
    fn healthy_hierarchy_including_step_back_up_emits_only_structure_report() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let html = r#"<html><body>
            <h1>Main Title</h1>
            <h2>Section A</h2>
            <h3>Subsection A1</h3>
            <h2>Section B</h2>
        </body></html>"#;
        let pages = vec![make_page(html)];
        let ctx = make_ctx(&root, &pages, &cfg);
        let issues = HeadingsCheck.check_page(&pages[0], &ctx);

        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "HEADING_STRUCTURE_REPORT");
    }
}
