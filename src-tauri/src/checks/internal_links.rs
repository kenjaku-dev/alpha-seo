use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use url::Url;

use crate::checks::{SeoCheck, SiteContext};
use crate::models::{Issue, IssueCategory, PageData, Severity};
use crate::utils::url_utils::{is_same_host, normalize_url};

const DEEP_PAGE_THRESHOLD: usize = 4;
const MOST_LINKED_LIMIT: usize = 10;

#[derive(Debug, Default)]
pub struct InternalLinksCheck;

impl InternalLinksCheck {
    fn is_html_2xx(page: &PageData) -> bool {
        (200..300).contains(&page.status) && page.html.is_some()
    }
}

impl SeoCheck for InternalLinksCheck {
    fn name(&self) -> &'static str {
        "Internal Link Graph Analyzer"
    }

    fn category(&self) -> IssueCategory {
        IssueCategory::Links
    }

    fn check_site(&self, ctx: &SiteContext<'_>) -> Vec<Issue> {
        if ctx.pages.is_empty() {
            return Vec::new();
        }

        // Map normalized URLs (and final redirected URLs) to canonical crawled page URLs.
        let mut canonical_map: HashMap<Url, Url> = HashMap::new();
        let mut crawled_pages: Vec<(Url, &PageData)> = Vec::new();
        let mut crawled_set: HashSet<Url> = HashSet::new();

        for page in ctx.pages {
            let norm_url = normalize_url(&page.url);
            if crawled_set.insert(norm_url.clone()) {
                canonical_map.insert(norm_url.clone(), norm_url.clone());
                crawled_pages.push((norm_url, page));
            }
        }

        for (norm_url, page) in &crawled_pages {
            let norm_final = normalize_url(&page.final_url);
            if norm_final != *norm_url {
                canonical_map
                    .entry(norm_final)
                    .or_insert_with(|| norm_url.clone());
            }
        }

        let root_norm = canonical_map
            .get(&normalize_url(ctx.root_url))
            .cloned()
            .unwrap_or_else(|| normalize_url(ctx.root_url));

        // Build directed adjacency list of unique internal targets within crawled_set (no self-links).
        let mut outgoing: HashMap<Url, Vec<Url>> = HashMap::new();
        for (source_url, page) in &crawled_pages {
            let mut seen_targets: HashSet<Url> = HashSet::new();
            let mut targets: Vec<Url> = Vec::new();

            for raw_link in &page.outgoing_links {
                let norm_link = normalize_url(raw_link);
                if !is_same_host(ctx.root_url, &norm_link) {
                    continue;
                }
                let Some(target) = canonical_map.get(&norm_link) else {
                    continue;
                };
                if target == source_url {
                    continue;
                }
                if seen_targets.insert(target.clone()) {
                    targets.push(target.clone());
                }
            }

            outgoing.insert(source_url.clone(), targets);
        }

        // Count distinct crawled pages linking to each crawled page.
        let mut incoming_count: HashMap<Url, usize> = crawled_pages
            .iter()
            .map(|(url, _)| (url.clone(), 0))
            .collect();

        for targets in outgoing.values() {
            for target in targets {
                *incoming_count.entry(target.clone()).or_insert(0) += 1;
            }
        }

        // Run BFS from root_norm over outgoing to compute click depth.
        let mut click_depth: HashMap<Url, usize> = HashMap::new();
        if crawled_set.contains(&root_norm) {
            let mut queue: VecDeque<(Url, usize)> = VecDeque::new();
            click_depth.insert(root_norm.clone(), 0);
            queue.push_back((root_norm.clone(), 0));

            while let Some((current, depth)) = queue.pop_front() {
                if let Some(neighbors) = outgoing.get(&current) {
                    for next in neighbors {
                        if !click_depth.contains_key(next) {
                            click_depth.insert(next.clone(), depth + 1);
                            queue.push_back((next.clone(), depth + 1));
                        }
                    }
                }
            }
        }

        let mut issues = Vec::new();
        let mut depth_distribution: BTreeMap<usize, usize> = BTreeMap::new();

        for (page_url, page) in &crawled_pages {
            let incoming = incoming_count.get(page_url).copied().unwrap_or(0);
            if *page_url != root_norm {
                if incoming == 0 {
                    issues.push(Issue::new(
                        "ORPHAN_PAGE",
                        Severity::High,
                        IssueCategory::Links,
                        "Orphan page detected",
                        "Page has zero incoming internal links from other crawled pages.",
                        "Add contextual internal links from relevant parent or navigation pages.",
                        Some(page.url.clone()),
                        4,
                    ));
                } else if incoming == 1 {
                    issues.push(Issue::new(
                        "LOW_INTERNAL_LINKS",
                        Severity::Medium,
                        IssueCategory::Links,
                        "Low internal link count",
                        "Page receives only 1 incoming internal link from other crawled pages.",
                        "Increase internal linking from related articles, hubs, or navigation.",
                        Some(page.url.clone()),
                        2,
                    ));
                }
            }

            let depth = click_depth
                .get(page_url)
                .copied()
                .unwrap_or(page.depth as usize);
            *depth_distribution.entry(depth).or_insert(0) += 1;

            if depth > DEEP_PAGE_THRESHOLD {
                issues.push(
                    Issue::new(
                        "DEEP_PAGE",
                        Severity::Medium,
                        IssueCategory::Links,
                        "Deep page click depth",
                        format!(
                            "Page is {depth} clicks away from the root URL (recommended maximum is {DEEP_PAGE_THRESHOLD})."
                        ),
                        "Surface important deep pages closer to the homepage via hubs or navigation.",
                        Some(page.url.clone()),
                        3,
                    )
                    .with_meta("depth", depth.to_string()),
                );
            }

            let has_outgoing = outgoing
                .get(page_url)
                .is_some_and(|targets| !targets.is_empty());
            if Self::is_html_2xx(page) && !has_outgoing {
                issues.push(Issue::new(
                    "NO_OUTGOING_LINKS",
                    Severity::Low,
                    IssueCategory::Links,
                    "Dead-end page with no outgoing internal links",
                    "HTML page has zero outgoing internal links to other pages on the site.",
                    "Add relevant internal links to guide visitors and distribute link equity.",
                    Some(page.url.clone()),
                    2,
                ));
            }
        }

        let mut ranked: Vec<(&Url, usize)> = incoming_count
            .iter()
            .map(|(url, &count)| (url, count))
            .collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.as_str().cmp(b.0.as_str())));

        let top_pages = ranked
            .iter()
            .take(MOST_LINKED_LIMIT)
            .map(|(url, count)| format!("{url} ({count})"))
            .collect::<Vec<_>>()
            .join(", ");

        issues.push(
            Issue::new(
                "MOST_LINKED_PAGES",
                Severity::Info,
                IssueCategory::Links,
                "Most internally linked pages",
                format!("Top internally linked pages: {top_pages}"),
                "Verify that your highest-priority pages receive the strongest internal linking.",
                None,
                0,
            )
            .with_meta("topPages", top_pages),
        );

        let distribution = depth_distribution
            .iter()
            .map(|(depth, count)| format!("depth {depth}: {count}"))
            .collect::<Vec<_>>()
            .join(", ");

        issues.push(
            Issue::new(
                "LINK_DEPTH_DISTRIBUTION",
                Severity::Info,
                IssueCategory::Links,
                "Click depth distribution",
                format!("Internal link click depth distribution: {distribution}"),
                "Keep key content within 3–4 clicks of the root URL.",
                None,
                0,
            )
            .with_meta("distribution", distribution),
        );

        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::CrawlConfig;
    use chrono::Utc;
    use url::Url;

    fn make_page(url_str: &str, depth: u8, links: Vec<&str>) -> PageData {
        let url = Url::parse(url_str).unwrap();
        PageData {
            url: url.clone(),
            final_url: url,
            status: 200,
            content_type: Some("text/html; charset=utf-8".to_string()),
            html: Some("<html><body><p>Page</p></body></html>".to_string()),
            response_time_ms: 10,
            content_length_bytes: 40,
            redirect_count: 0,
            fetched_at: Utc::now(),
            depth,
            outgoing_links: links.into_iter().map(|s| Url::parse(s).unwrap()).collect(),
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
    fn detects_orphan_low_internal_links_and_dead_end_pages() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();

        // root -> /a, /b; /a -> /b (plus self-link and external link); /b -> no internal links; /orphan -> no incoming
        let pages = vec![
            make_page(
                "https://example.com/",
                0,
                vec!["https://example.com/a", "https://example.com/b"],
            ),
            make_page(
                "https://example.com/a",
                1,
                vec![
                    "https://example.com/a",
                    "https://example.com/b",
                    "https://external.org/out",
                ],
            ),
            make_page("https://example.com/b", 1, vec!["https://external.org/ref"]),
            make_page("https://example.com/orphan", 1, vec!["https://example.com/"]),
        ];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = InternalLinksCheck.check_site(&ctx);

        let orphans: Vec<_> = issues.iter().filter(|i| i.code == "ORPHAN_PAGE").collect();
        assert_eq!(orphans.len(), 1);
        assert_eq!(orphans[0].severity, Severity::High);
        assert_eq!(orphans[0].impact_weight, 4);
        assert_eq!(
            orphans[0].url.as_ref().map(Url::as_str),
            Some("https://example.com/orphan")
        );

        // /a receives 1 incoming link (from root); /b receives 2 (from root & /a); root is excluded.
        let low: Vec<_> = issues
            .iter()
            .filter(|i| i.code == "LOW_INTERNAL_LINKS")
            .collect();
        assert_eq!(low.len(), 1);
        assert_eq!(low[0].severity, Severity::Medium);
        assert_eq!(low[0].impact_weight, 2);
        assert_eq!(
            low[0].url.as_ref().map(Url::as_str),
            Some("https://example.com/a")
        );

        // /b has 0 internal outgoing links (only external link).
        let dead_ends: Vec<_> = issues
            .iter()
            .filter(|i| i.code == "NO_OUTGOING_LINKS")
            .collect();
        assert_eq!(dead_ends.len(), 1);
        assert_eq!(dead_ends[0].severity, Severity::Low);
        assert_eq!(dead_ends[0].impact_weight, 2);
        assert_eq!(
            dead_ends[0].url.as_ref().map(Url::as_str),
            Some("https://example.com/b")
        );
    }

    #[test]
    fn detects_deep_page_and_computes_most_linked_and_depth_distribution() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();

        // Chain: / (0) -> /d1 (1) -> /d2 (2) -> /d3 (3) -> /d4 (4) -> /d5 (5, deep!)
        // Also /d2 and /d3 link back to /d1 so /d1 has 3 incoming links.
        let pages = vec![
            make_page("https://example.com/", 0, vec!["https://example.com/d1"]),
            make_page("https://example.com/d1", 1, vec!["https://example.com/d2"]),
            make_page(
                "https://example.com/d2",
                2,
                vec!["https://example.com/d3", "https://example.com/d1"],
            ),
            make_page(
                "https://example.com/d3",
                3,
                vec!["https://example.com/d4", "https://example.com/d1"],
            ),
            make_page("https://example.com/d4", 4, vec!["https://example.com/d5"]),
            make_page("https://example.com/d5", 5, vec!["https://example.com/"]),
        ];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = InternalLinksCheck.check_site(&ctx);

        let deep: Vec<_> = issues.iter().filter(|i| i.code == "DEEP_PAGE").collect();
        assert_eq!(deep.len(), 1);
        assert_eq!(deep[0].severity, Severity::Medium);
        assert_eq!(deep[0].impact_weight, 3);
        assert_eq!(
            deep[0].url.as_ref().map(Url::as_str),
            Some("https://example.com/d5")
        );
        assert_eq!(deep[0].metadata.get("depth").map(String::as_str), Some("5"));

        let most_linked = issues
            .iter()
            .find(|i| i.code == "MOST_LINKED_PAGES")
            .unwrap();
        assert_eq!(most_linked.severity, Severity::Info);
        assert_eq!(most_linked.impact_weight, 0);
        let top_pages = most_linked.metadata.get("topPages").unwrap();
        assert!(top_pages.starts_with("https://example.com/d1 (3)"));

        let dist = issues
            .iter()
            .find(|i| i.code == "LINK_DEPTH_DISTRIBUTION")
            .unwrap();
        assert_eq!(dist.severity, Severity::Info);
        assert_eq!(dist.impact_weight, 0);
        assert_eq!(
            dist.metadata.get("distribution").map(String::as_str),
            Some("depth 0: 1, depth 1: 1, depth 2: 1, depth 3: 1, depth 4: 1, depth 5: 1")
        );
    }

    #[test]
    fn resolves_redirected_final_url_and_ignores_self_links() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();

        let mut target_page = make_page("https://example.com/old", 1, vec!["https://example.com/old"]);
        target_page.final_url = Url::parse("https://example.com/new").unwrap();
        target_page.redirect_count = 1;

        let pages = vec![
            make_page("https://example.com/", 0, vec!["https://example.com/new"]),
            target_page,
        ];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = InternalLinksCheck.check_site(&ctx);
        // /old is reached via its redirected final_url /new, so it is NOT an orphan.
        assert!(!issues.iter().any(|i| i.code == "ORPHAN_PAGE"));
        // Self-link on /old is ignored, so it is flagged as NO_OUTGOING_LINKS.
        assert!(issues.iter().any(|i| {
            i.code == "NO_OUTGOING_LINKS"
                && i.url.as_ref().map(Url::as_str) == Some("https://example.com/old")
        }));
    }
}
