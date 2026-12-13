use askama::Template;

use crate::error::{AlphaError, Result};
use crate::models::{Issue, IssueCategory, PageSummary, SeoReport, Severity};

struct HtmlIssueView {
    severity_class: &'static str,
    severity_label: &'static str,
    category_label: &'static str,
    title: String,
    code: String,
    url: String,
    message: String,
    recommendation: String,
    priority_score: u32,
}

impl From<&Issue> for HtmlIssueView {
    fn from(issue: &Issue) -> Self {
        Self {
            severity_class: match issue.severity {
                Severity::Critical => "sev-critical",
                Severity::High => "sev-high",
                Severity::Medium => "sev-medium",
                Severity::Low => "sev-low",
                Severity::Info => "sev-info",
            },
            severity_label: match issue.severity {
                Severity::Critical => "Critical",
                Severity::High => "High",
                Severity::Medium => "Medium",
                Severity::Low => "Low",
                Severity::Info => "Info",
            },
            category_label: match issue.category {
                IssueCategory::Technical => "Technical",
                IssueCategory::Content => "Content",
                IssueCategory::Performance => "Performance",
                IssueCategory::Links => "Links",
            },
            title: issue.title.clone(),
            code: issue.code.clone(),
            url: issue.url.as_ref().map(|u| u.to_string()).unwrap_or_default(),
            message: issue.message.clone(),
            recommendation: issue.recommendation.clone(),
            priority_score: issue.priority_score,
        }
    }
}

struct HtmlPageView {
    url: String,
    status: u16,
    depth: u8,
    response_time_ms: u64,
    size_kb: usize,
    outgoing_links_count: usize,
}

impl From<&PageSummary> for HtmlPageView {
    fn from(page: &PageSummary) -> Self {
        Self {
            url: page.url.to_string(),
            status: page.status,
            depth: page.depth,
            response_time_ms: page.response_time_ms,
            size_kb: page.content_length_bytes / 1024,
            outgoing_links_count: page.outgoing_links_count,
        }
    }
}

#[derive(Template)]
#[template(path = "report.html")]
struct ReportHtmlTemplate {
    root_url: String,
    generated_at: String,
    duration_ms: u64,
    health_score: u8,
    total_pages: usize,
    total_issues: usize,
    critical_count: usize,
    high_count: usize,
    medium_count: usize,
    low_count: usize,
    info_count: usize,
    top_issues: Vec<HtmlIssueView>,
    issues: Vec<HtmlIssueView>,
    pages: Vec<HtmlPageView>,
}

/// Renders an `SeoReport` as a self-contained, printable Dark Mode HTML document via Askama.
pub fn render_html(report: &SeoReport) -> Result<String> {
    let tpl = ReportHtmlTemplate {
        root_url: report.root_url.to_string(),
        generated_at: report.completed_at.to_rfc3339(),
        duration_ms: report.summary.duration_ms,
        health_score: report.summary.health_score,
        total_pages: report.summary.total_pages,
        total_issues: report.summary.total_issues,
        critical_count: report.summary.critical_count,
        high_count: report.summary.high_count,
        medium_count: report.summary.medium_count,
        low_count: report.summary.low_count,
        info_count: report.summary.info_count,
        top_issues: report
            .summary
            .top_issues
            .iter()
            .map(HtmlIssueView::from)
            .collect(),
        issues: report.issues.iter().map(HtmlIssueView::from).collect(),
        pages: report.pages.iter().map(HtmlPageView::from).collect(),
    };

    tpl.render()
        .map_err(|err| AlphaError::Internal(format!("HTML template render failed: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crawler::CrawlResult;
    use crate::models::CrawlConfig;
    use crate::report::aggregator::build_report;
    use chrono::Utc;
    use url::Url;

    #[test]
    fn renders_printable_html_and_escapes_untrusted_markup() {
        let root = Url::parse("https://example.com/").unwrap();
        let now = Utc::now();
        let crawl = CrawlResult {
            pages: Vec::new(),
            robots_txt: None,
            robots_status: None,
            sitemap_xml: None,
            sitemap_urls: Vec::new(),
        };
        let issues = vec![Issue::new(
            "TITLE_MISSING",
            Severity::Critical,
            IssueCategory::Technical,
            "Missing <script>alert(1)</script> title",
            "Unsafe <img src=x onerror=alert(1)> payload",
            "Add safe <title>",
            Some(root.clone()),
            5,
        )];

        let report = build_report(
            "scan-html".to_string(),
            root,
            CrawlConfig::default(),
            now,
            now,
            &crawl,
            issues,
        );

        let html = render_html(&report).unwrap();
        assert!(html.contains("<!doctype html>"));
        assert!(html.contains("@media print"));
        assert!(html.contains("SEO Health Score"));
        assert!(html.contains("TITLE_MISSING"));
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    }
}
