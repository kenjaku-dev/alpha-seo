use crate::error::{AlphaError, Result};
use crate::models::SeoReport;

/// Serializes an `SeoReport` to pretty-printed JSON.
pub fn render_json(report: &SeoReport) -> Result<String> {
    serde_json::to_string_pretty(report)
        .map_err(|err| AlphaError::Internal(format!("JSON serialization failed: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crawler::CrawlResult;
    use crate::models::{CrawlConfig, Issue, IssueCategory, Severity};
    use crate::report::aggregator::build_report;
    use chrono::Utc;
    use url::Url;

    #[test]
    fn json_export_round_trips_seo_report() {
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
            "ROBOTS_MISSING",
            Severity::High,
            IssueCategory::Technical,
            "Missing robots.txt",
            "Missing",
            "Create robots.txt",
            Some(root.clone()),
            4,
        )];

        let report = build_report(
            "scan-json".to_string(),
            root,
            CrawlConfig::default(),
            now,
            now,
            &crawl,
            issues,
        );

        let json = render_json(&report).unwrap();
        let decoded: SeoReport = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.scan_id, "scan-json");
        assert_eq!(decoded.summary.total_issues, 1);
        assert_eq!(decoded.issues[0].code, "ROBOTS_MISSING");
    }
}
