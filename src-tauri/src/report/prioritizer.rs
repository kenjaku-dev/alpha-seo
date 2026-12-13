use crate::models::{Issue, Severity};

/// Maps each canonical Alpha SEO issue code to its deterministic impact weight.
pub fn impact_weight_for_code(code: &str) -> Option<u32> {
    match code {
        // Impact 5 (Critical structural / indexability / broken internal navigation)
        "TITLE_MISSING" | "H1_MISSING" | "BROKEN_INTERNAL_LINK" | "ROBOTS_BLOCKS_ALL" => Some(5),

        // Impact 4 (High SEO impact)
        "TITLE_TOO_SHORT"
        | "TITLE_DUPLICATE"
        | "META_DESCRIPTION_MISSING"
        | "H1_MULTIPLE"
        | "ROBOTS_MISSING"
        | "SITEMAP_INVALID_XML"
        | "SERVER_ERROR_LINK"
        | "INVALID_JSON_LD"
        | "DUPLICATE_CONTENT"
        | "ORPHAN_PAGE"
        | "CANONICAL_MISMATCH"
        | "MULTIPLE_CANONICALS"
        | "LCP_SLOW" => Some(4),

        // Impact 3 (Medium SEO / UX / CWV impact)
        "TITLE_TOO_LONG"
        | "META_DESCRIPTION_TOO_SHORT"
        | "HEADING_SKIP"
        | "HEADING_EMPTY"
        | "ROBOTS_BLOCKS_CSS_JS"
        | "SITEMAP_MISSING"
        | "SITEMAP_EMPTY"
        | "BROKEN_EXTERNAL_LINK"
        | "TIMEOUT_LINK"
        | "MISSING_REQUIRED_FIELD"
        | "THIN_CONTENT"
        | "KEYWORD_STUFFING"
        | "DEEP_PAGE"
        | "CANONICAL_MISSING"
        | "CANONICAL_EXTERNAL"
        | "IMAGE_ALT_MISSING"
        | "IMAGE_TOO_LARGE"
        | "PAGE_SIZE_LARGE"
        | "TOO_MANY_REQUESTS"
        | "CLS_HIGH"
        | "INP_SLOW" => Some(3),

        // Impact 2 (Lower-severity hygiene & structural hints)
        "META_DESCRIPTION_TOO_LONG"
        | "HEADING_TOO_LONG"
        | "REDIRECT_CHAIN_TOO_LONG"
        | "NO_STRUCTURED_DATA"
        | "LOW_INTERNAL_LINKS"
        | "NO_OUTGOING_LINKS"
        | "IMAGE_NO_DIMENSIONS" => Some(2),

        // Impact 0 (Informational reports & telemetry)
        "HEADING_STRUCTURE_REPORT"
        | "SITEMAP_URL_COUNT"
        | "SCHEMA_TYPES_FOUND"
        | "WORD_COUNT"
        | "TOP_KEYWORDS"
        | "READING_TIME"
        | "MOST_LINKED_PAGES"
        | "LINK_DEPTH_DISTRIBUTION"
        | "IMAGE_ALT_EMPTY"
        | "TTFB_MS"
        | "CWV_BROWSER_UNAVAILABLE" => Some(0),

        _ => None,
    }
}

/// Recomputes `priority_score = severity.weight() * impact_weight` and sorts issues
/// from highest priority to lowest.
pub fn prioritize_issues(issues: &mut [Issue]) {
    for issue in issues.iter_mut() {
        if let Some(weight) = impact_weight_for_code(&issue.code) {
            issue.impact_weight = weight;
        }
        issue.priority_score = issue.severity.weight().saturating_mul(issue.impact_weight);
    }

    issues.sort_by(|a, b| {
        b.priority_score
            .cmp(&a.priority_score)
            .then_with(|| b.severity.cmp(&a.severity))
            .then_with(|| a.code.cmp(&b.code))
            .then_with(|| {
                let a_url = a.url.as_ref().map(|u| u.as_str()).unwrap_or("");
                let b_url = b.url.as_ref().map(|u| u.as_str()).unwrap_or("");
                a_url.cmp(b_url)
            })
    });
}

/// Returns up to `limit` top-priority actionable issues (excluding `Severity::Info`).
pub fn top_priority_issues(issues: &[Issue], limit: usize) -> Vec<Issue> {
    issues
        .iter()
        .filter(|issue| issue.severity != Severity::Info)
        .take(limit)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::IssueCategory;
    use url::Url;

    #[test]
    fn prioritizes_using_severity_times_impact_and_excludes_info_from_top_list() {
        let url = Url::parse("https://example.com/").unwrap();
        let mut issues = vec![
            Issue::new(
                "TTFB_MS",
                Severity::Info,
                IssueCategory::Performance,
                "TTFB",
                "120 ms",
                "Monitor",
                Some(url.clone()),
                0,
            ),
            Issue::new(
                "HEADING_TOO_LONG",
                Severity::Low,
                IssueCategory::Technical,
                "Heading long",
                "Long",
                "Shorten",
                Some(url.clone()),
                2,
            ),
            Issue::new(
                "TITLE_MISSING",
                Severity::Critical,
                IssueCategory::Technical,
                "Missing title",
                "No title",
                "Add title",
                Some(url.clone()),
                1, // deliberately stale to verify weight normalization
            ),
            Issue::new(
                "META_DESCRIPTION_MISSING",
                Severity::High,
                IssueCategory::Technical,
                "Missing description",
                "No desc",
                "Add desc",
                Some(url),
                4,
            ),
        ];

        prioritize_issues(&mut issues);

        assert_eq!(issues[0].code, "TITLE_MISSING");
        assert_eq!(issues[0].priority_score, 20); // Critical(4) * Impact(5)
        assert_eq!(issues[1].code, "META_DESCRIPTION_MISSING");
        assert_eq!(issues[1].priority_score, 12); // High(3) * Impact(4)
        assert_eq!(issues[2].code, "HEADING_TOO_LONG");
        assert_eq!(issues[2].priority_score, 2); // Low(1) * Impact(2)
        assert_eq!(issues[3].code, "TTFB_MS");
        assert_eq!(issues[3].priority_score, 0);

        let top = top_priority_issues(&issues, 5);
        assert_eq!(top.len(), 3);
        assert!(top.iter().all(|i| i.severity != Severity::Info));
    }
}
