use chrono::{DateTime, Utc};
use url::Url;

use crate::crawler::CrawlResult;
use crate::models::{
    CrawlConfig, Issue, IssueCategory, PageSummary, ReportSummary, SeoReport, Severity,
};
use crate::report::prioritizer;

/// Aggregates crawl results and SEO issues into a prioritized `SeoReport` with Executive Summary.
pub fn build_report(
    scan_id: String,
    root_url: Url,
    config: CrawlConfig,
    started_at: DateTime<Utc>,
    completed_at: DateTime<Utc>,
    crawl_result: &CrawlResult,
    mut issues: Vec<Issue>,
) -> SeoReport {
    prioritizer::prioritize_issues(&mut issues);

    let duration_ms = (completed_at - started_at).num_milliseconds().max(0) as u64;
    let pages: Vec<PageSummary> = crawl_result.pages.iter().map(PageSummary::from).collect();
    let summary = summarize(&pages, &issues, duration_ms);

    SeoReport {
        scan_id,
        root_url,
        config,
        started_at,
        completed_at,
        summary,
        issues,
        pages,
        robots_txt_present: crawl_result.robots_txt.is_some(),
        sitemap_urls_found: crawl_result.sitemap_urls.len(),
    }
}

fn summarize(pages: &[PageSummary], issues: &[Issue], duration_ms: u64) -> ReportSummary {
    let mut summary = ReportSummary {
        total_pages: pages.len(),
        total_issues: issues.len(),
        duration_ms,
        ..ReportSummary::default()
    };

    for issue in issues {
        match issue.severity {
            Severity::Critical => summary.critical_count += 1,
            Severity::High => summary.high_count += 1,
            Severity::Medium => summary.medium_count += 1,
            Severity::Low => summary.low_count += 1,
            Severity::Info => summary.info_count += 1,
        }
        match issue.category {
            IssueCategory::Technical => summary.technical_count += 1,
            IssueCategory::Content => summary.content_count += 1,
            IssueCategory::Performance => summary.performance_count += 1,
            IssueCategory::Links => summary.links_count += 1,
        }
    }

    let penalty = summary
        .critical_count
        .saturating_mul(10)
        .saturating_add(summary.high_count.saturating_mul(5))
        .saturating_add(summary.medium_count.saturating_mul(2))
        .saturating_add(summary.low_count);
    summary.health_score = 100usize.saturating_sub(penalty).min(100) as u8;
    summary.top_issues = prioritizer::top_priority_issues(issues, 5);

    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crawler::CrawlResult;

    #[test]
    fn aggregates_severity_category_health_score_and_top_issues() {
        let root = Url::parse("https://example.com/").unwrap();
        let now = Utc::now();
        let crawl = CrawlResult {
            pages: Vec::new(),
            robots_txt: Some("User-agent: *\nAllow: /\n".to_string()),
            robots_status: Some(200),
            sitemap_xml: None,
            sitemap_urls: vec![root.clone()],
        };
        let issues = vec![
            Issue::new(
                "TITLE_MISSING",
                Severity::Critical,
                IssueCategory::Technical,
                "Missing title",
                "Missing",
                "Fix",
                Some(root.clone()),
                5,
            ),
            Issue::new(
                "THIN_CONTENT",
                Severity::Medium,
                IssueCategory::Content,
                "Thin content",
                "Short",
                "Expand",
                Some(root.clone()),
                3,
            ),
            Issue::new(
                "NO_OUTGOING_LINKS",
                Severity::Low,
                IssueCategory::Links,
                "Dead end",
                "No links",
                "Link",
                Some(root.clone()),
                2,
            ),
            Issue::new(
                "TTFB_MS",
                Severity::Info,
                IssueCategory::Performance,
                "TTFB",
                "50ms",
                "OK",
                Some(root.clone()),
                0,
            ),
        ];

        let report = build_report(
            "s1".to_string(),
            root,
            CrawlConfig::default(),
            now,
            now,
            &crawl,
            issues,
        );

        assert_eq!(report.summary.critical_count, 1);
        assert_eq!(report.summary.medium_count, 1);
        assert_eq!(report.summary.low_count, 1);
        assert_eq!(report.summary.info_count, 1);
        assert_eq!(report.summary.technical_count, 1);
        assert_eq!(report.summary.content_count, 1);
        assert_eq!(report.summary.links_count, 1);
        assert_eq!(report.summary.performance_count, 1);
        // 100 - (1*10 + 0*5 + 1*2 + 1) = 87
        assert_eq!(report.summary.health_score, 87);
        assert_eq!(report.summary.top_issues.len(), 3);
        assert_eq!(report.summary.top_issues[0].code, "TITLE_MISSING");
        assert!(report.robots_txt_present);
        assert_eq!(report.sitemap_urls_found, 1);
    }
}
