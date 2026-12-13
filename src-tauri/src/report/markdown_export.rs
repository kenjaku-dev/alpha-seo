use std::fmt::Write;

use crate::models::{Issue, IssueCategory, SeoReport, Severity};

/// Renders an `SeoReport` as GitHub-Flavored Markdown suitable for Git commits or PR reviews.
pub fn render_markdown(report: &SeoReport) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Alpha SEO Audit Report");
    let _ = writeln!(out);
    let _ = writeln!(out, "- **Target URL:** {}", report.root_url);
    let _ = writeln!(out, "- **Scan ID:** `{}`", report.scan_id);
    let _ = writeln!(out, "- **Generated At:** {}", report.completed_at.to_rfc3339());
    let _ = writeln!(out, "- **Duration:** {} ms", report.summary.duration_ms);
    let _ = writeln!(out, "- **Health Score:** {}/100", report.summary.health_score);
    let _ = writeln!(out);

    let _ = writeln!(out, "## Executive Summary");
    let _ = writeln!(out);
    let _ = writeln!(out, "| Metric | Count |");
    let _ = writeln!(out, "| :--- | ---: |");
    let _ = writeln!(out, "| Pages Crawled | {} |", report.summary.total_pages);
    let _ = writeln!(out, "| Total Findings | {} |", report.summary.total_issues);
    let _ = writeln!(out, "| Critical | {} |", report.summary.critical_count);
    let _ = writeln!(out, "| High | {} |", report.summary.high_count);
    let _ = writeln!(out, "| Medium | {} |", report.summary.medium_count);
    let _ = writeln!(out, "| Low | {} |", report.summary.low_count);
    let _ = writeln!(out, "| Info | {} |", report.summary.info_count);
    let _ = writeln!(out);

    let _ = writeln!(out, "### Top Priority Issues");
    let _ = writeln!(out);
    if report.summary.top_issues.is_empty() {
        let _ = writeln!(out, "_No actionable issues found._");
    } else {
        for (idx, issue) in report.summary.top_issues.iter().enumerate() {
            let url_display = issue
                .url
                .as_ref()
                .map(|u| u.as_str())
                .unwrap_or("Site-wide");
            let _ = writeln!(
                out,
                "{}. **[{}]** `{}` — {} (`{}`) · Priority {}",
                idx + 1,
                severity_label(issue.severity),
                issue.code,
                issue.title,
                url_display,
                issue.priority_score
            );
        }
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Detailed Findings");
    let _ = writeln!(out);
    for (category, heading) in [
        (IssueCategory::Technical, "Technical"),
        (IssueCategory::Content, "Content"),
        (IssueCategory::Performance, "Performance"),
        (IssueCategory::Links, "Links"),
    ] {
        let cat_issues: Vec<&Issue> = report
            .issues
            .iter()
            .filter(|i| i.category == category)
            .collect();
        if cat_issues.is_empty() {
            continue;
        }
        let _ = writeln!(out, "### {heading} ({})", cat_issues.len());
        let _ = writeln!(out);
        for issue in cat_issues {
            let url_display = issue
                .url
                .as_ref()
                .map(|u| u.as_str())
                .unwrap_or("Site-wide");
            let _ = writeln!(
                out,
                "- **[{} · Priority {}]** `{}` — {}  ",
                severity_label(issue.severity),
                issue.priority_score,
                issue.code,
                issue.title
            );
            let _ = writeln!(out, "  - **URL:** {url_display}");
            let _ = writeln!(out, "  - **Details:** {}", issue.message);
            let _ = writeln!(out, "  - **Recommendation:** {}", issue.recommendation);
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "## Crawled Pages ({})", report.pages.len());
    let _ = writeln!(out);
    let _ = writeln!(out, "| URL | Status | Depth | Time (ms) | Size (KB) | Outgoing Links |");
    let _ = writeln!(out, "| :--- | ---: | ---: | ---: | ---: | ---: |");
    for page in &report.pages {
        let escaped_url = escape_table_cell(page.url.as_str());
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} |",
            escaped_url,
            page.status,
            page.depth,
            page.response_time_ms,
            page.content_length_bytes / 1024,
            page.outgoing_links_count
        );
    }

    out
}

fn severity_label(sev: Severity) -> &'static str {
    match sev {
        Severity::Critical => "Critical",
        Severity::High => "High",
        Severity::Medium => "Medium",
        Severity::Low => "Low",
        Severity::Info => "Info",
    }
}

fn escape_table_cell(raw: &str) -> String {
    raw.replace('|', "\\|")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crawler::CrawlResult;
    use crate::models::{CrawlConfig, PageData};
    use crate::report::aggregator::build_report;
    use chrono::Utc;
    use url::Url;

    #[test]
    fn renders_markdown_report_and_escapes_pipes_in_urls() {
        let root = Url::parse("https://example.com/").unwrap();
        let weird = Url::parse("https://example.com/search?q=a%7Cb").unwrap();
        let now = Utc::now();
        let crawl = CrawlResult {
            pages: vec![PageData {
                url: weird.clone(),
                final_url: weird,
                status: 200,
                content_type: Some("text/html".to_string()),
                html: Some("<html></html>".to_string()),
                response_time_ms: 15,
                content_length_bytes: 2048,
                redirect_count: 0,
                fetched_at: now,
                depth: 0,
                outgoing_links: Vec::new(),
            }],
            robots_txt: None,
            robots_status: None,
            sitemap_xml: None,
            sitemap_urls: Vec::new(),
        };
        let issues = vec![Issue::new(
            "TITLE_MISSING",
            Severity::Critical,
            IssueCategory::Technical,
            "Missing title",
            "No title tag",
            "Add <title>",
            Some(root.clone()),
            5,
        )];

        let report = build_report(
            "scan-md".to_string(),
            root,
            CrawlConfig::default(),
            now,
            now,
            &crawl,
            issues,
        );

        let md = render_markdown(&report);
        assert!(md.contains("# Alpha SEO Audit Report"));
        assert!(md.contains("## Executive Summary"));
        assert!(md.contains("### Top Priority Issues"));
        assert!(md.contains("### Technical (1)"));
        assert!(md.contains("`TITLE_MISSING`"));
        assert!(!md.contains("| https://example.com/search?q=a|b |"));
    }
}
