use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use sha2::{Digest, Sha256};
use url::Url;

use crate::checks::{SeoCheck, SiteContext};
use crate::models::{Issue, IssueCategory, PageData, Severity};
use crate::utils::text::extract_visible_text;

const MIN_RECOMMENDED_WORDS: usize = 300;
const KEYWORD_STUFFING_MIN_WORDS: usize = 50;
const KEYWORD_STUFFING_MAX_RATIO: f64 = 0.05;
const WORDS_PER_MINUTE: usize = 200;
const TOP_KEYWORDS_LIMIT: usize = 10;

const STOP_WORDS: &[&str] = &[
    "the", "and", "for", "that", "with", "this", "from", "are", "was", "were", "have", "has",
    "not", "but", "you", "your", "can", "all", "our", "into", "على", "إلى", "عن", "هذا", "هذه",
    "التي", "الذي", "كان", "كانت", "مع", "كما",
];

#[derive(Debug, Default)]
pub struct ContentAnalysisCheck;

struct ContentStats {
    word_count: usize,
    reading_minutes: usize,
    sorted_terms: Vec<(String, usize)>,
}

impl ContentAnalysisCheck {
    fn is_analyzable(page: &PageData) -> Option<&str> {
        if !(200..300).contains(&page.status) {
            return None;
        }
        page.html.as_deref()
    }

    fn analyze_html(html: &str) -> ContentStats {
        let visible = extract_visible_text(html);
        let tokens: Vec<String> = visible
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(|w| w.to_lowercase())
            .collect();

        let word_count = tokens.len();
        let reading_minutes = if word_count == 0 {
            0
        } else {
            word_count.div_ceil(WORDS_PER_MINUTE)
        };

        let mut term_freq: HashMap<String, usize> = HashMap::new();
        for token in tokens {
            if token.chars().count() >= 3 && !STOP_WORDS.contains(&token.as_str()) {
                *term_freq.entry(token).or_insert(0) += 1;
            }
        }

        let mut sorted_terms: Vec<(String, usize)> = term_freq.into_iter().collect();
        sorted_terms.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        ContentStats {
            word_count,
            reading_minutes,
            sorted_terms,
        }
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        let digest = Sha256::digest(bytes);
        let mut hex = String::with_capacity(digest.len() * 2);
        for byte in digest.iter() {
            let _ = write!(hex, "{byte:02x}");
        }
        hex
    }
}

impl SeoCheck for ContentAnalysisCheck {
    fn name(&self) -> &'static str {
        "Content & Keyword Analyzer"
    }

    fn category(&self) -> IssueCategory {
        IssueCategory::Content
    }

    fn check_page(&self, page: &PageData, _ctx: &SiteContext<'_>) -> Vec<Issue> {
        let Some(html) = Self::is_analyzable(page) else {
            return Vec::new();
        };

        let stats = Self::analyze_html(html);
        let mut issues = Vec::new();

        issues.push(
            Issue::new(
                "WORD_COUNT",
                Severity::Info,
                IssueCategory::Content,
                "Page word count",
                format!("Page contains {} visible word(s).", stats.word_count),
                "Ensure word count matches search intent and topic depth.",
                Some(page.url.clone()),
                0,
            )
            .with_meta("wordCount", stats.word_count.to_string()),
        );

        issues.push(
            Issue::new(
                "READING_TIME",
                Severity::Info,
                IssueCategory::Content,
                "Estimated reading time",
                format!(
                    "Estimated reading time is {} minute(s) at {WORDS_PER_MINUTE} WPM.",
                    stats.reading_minutes
                ),
                "Break long reads into clear sections with descriptive subheadings.",
                Some(page.url.clone()),
                0,
            )
            .with_meta("readingTimeMinutes", stats.reading_minutes.to_string()),
        );

        if stats.word_count < MIN_RECOMMENDED_WORDS {
            issues.push(
                Issue::new(
                    "THIN_CONTENT",
                    Severity::Medium,
                    IssueCategory::Content,
                    "Thin page content",
                    format!(
                        "Page has {} words (minimum recommended is {MIN_RECOMMENDED_WORDS}).",
                        stats.word_count
                    ),
                    "Expand the page with substantive, original content covering the target topic.",
                    Some(page.url.clone()),
                    3,
                )
                .with_meta("wordCount", stats.word_count.to_string()),
            );
        }

        let top_str = stats
            .sorted_terms
            .iter()
            .take(TOP_KEYWORDS_LIMIT)
            .map(|(word, count)| format!("{word} ({count})"))
            .collect::<Vec<_>>()
            .join(", ");

        issues.push(
            Issue::new(
                "TOP_KEYWORDS",
                Severity::Info,
                IssueCategory::Content,
                "Top page keywords",
                if top_str.is_empty() {
                    "No significant non-stopword keywords detected.".to_string()
                } else {
                    format!("Top keywords: {top_str}")
                },
                "Verify top keywords align with the page's target search queries.",
                Some(page.url.clone()),
                0,
            )
            .with_meta("topKeywords", top_str),
        );

        if stats.word_count >= KEYWORD_STUFFING_MIN_WORDS {
            if let Some((kw, count)) = stats.sorted_terms.first() {
                let ratio = *count as f64 / stats.word_count as f64;
                if ratio > KEYWORD_STUFFING_MAX_RATIO {
                    let pct = ratio * 100.0;
                    issues.push(
                        Issue::new(
                            "KEYWORD_STUFFING",
                            Severity::Medium,
                            IssueCategory::Content,
                            "Potential keyword stuffing detected",
                            format!(
                                "Keyword '{kw}' appears {count} times ({pct:.1}% of {} words, exceeding 5.0%).",
                                stats.word_count
                            ),
                            "Reduce repetitive keyword usage and write natural, varied copy.",
                            Some(page.url.clone()),
                            3,
                        )
                        .with_meta("keyword", kw.clone())
                        .with_meta("densityPercent", format!("{pct:.1}")),
                    );
                }
            }
        }

        issues
    }

    fn check_site(&self, ctx: &SiteContext<'_>) -> Vec<Issue> {
        let mut by_hash: BTreeMap<String, Vec<Url>> = BTreeMap::new();

        for page in ctx.pages {
            let Some(html) = Self::is_analyzable(page) else {
                continue;
            };
            let visible = extract_visible_text(html);
            if visible.is_empty() {
                continue;
            }
            let hash = Self::sha256_hex(visible.to_lowercase().as_bytes());
            by_hash.entry(hash).or_default().push(page.url.clone());
        }

        let mut issues = Vec::new();
        for (hash, urls) in by_hash {
            let count = urls.len();
            if count > 1 {
                for url in urls {
                    issues.push(
                        Issue::new(
                            "DUPLICATE_CONTENT",
                            Severity::High,
                            IssueCategory::Content,
                            "Duplicate page content detected",
                            format!(
                                "Page shares identical visible text (SHA-256 {hash}) with {count} crawled pages."
                            ),
                            "Consolidate duplicate pages with canonical tags, 301 redirects, or unique content.",
                            Some(url),
                            4,
                        )
                        .with_meta("sha256", hash.clone())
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
            response_time_ms: 15,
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
    fn flags_thin_content_under_300_words() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let html = "<html><body><p>Short introduction paragraph with only a few words.</p></body></html>";
        let pages = vec![make_page("https://example.com/", 200, Some(html))];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = ContentAnalysisCheck.check_page(&pages[0], &ctx);
        let thin = issues.iter().find(|i| i.code == "THIN_CONTENT").unwrap();
        assert_eq!(thin.severity, Severity::Medium);
        assert_eq!(thin.impact_weight, 3);
        assert_eq!(thin.metadata.get("wordCount").map(String::as_str), Some("8"));
    }

    #[test]
    fn healthy_350_plus_word_content_has_no_thin_or_stuffing_issues() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();

        // Build 360 distinct-ish words with no single keyword exceeding 5%.
        let mut words = Vec::with_capacity(360);
        for i in 0..360 {
            words.push(format!("topic{}", i % 30));
        }
        let body = words.join(" ");
        let html = format!("<html><body><article>{body}</article></body></html>");

        let pages = vec![make_page("https://example.com/article", 200, Some(&html))];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = ContentAnalysisCheck.check_page(&pages[0], &ctx);
        assert!(!issues.iter().any(|i| i.code == "THIN_CONTENT"));
        assert!(!issues.iter().any(|i| i.code == "KEYWORD_STUFFING"));

        let wc = issues.iter().find(|i| i.code == "WORD_COUNT").unwrap();
        assert_eq!(wc.metadata.get("wordCount").map(String::as_str), Some("360"));
    }

    #[test]
    fn detects_keyword_stuffing_above_five_percent_on_50_plus_words() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();

        // 60 words total; "widgets" appears 6 times -> 10.0% (> 5%).
        let mut words: Vec<String> = (0..54).map(|i| format!("term{i}")).collect();
        for _ in 0..6 {
            words.push("Widgets".to_string());
        }
        let html = format!("<html><body><p>{}</p></body></html>", words.join(" "));

        let pages = vec![make_page("https://example.com/widgets", 200, Some(&html))];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = ContentAnalysisCheck.check_page(&pages[0], &ctx);
        let stuffing = issues
            .iter()
            .find(|i| i.code == "KEYWORD_STUFFING")
            .unwrap();
        assert_eq!(stuffing.severity, Severity::Medium);
        assert_eq!(stuffing.impact_weight, 3);
        assert_eq!(
            stuffing.metadata.get("keyword").map(String::as_str),
            Some("widgets")
        );
        assert_eq!(
            stuffing.metadata.get("densityPercent").map(String::as_str),
            Some("10.0")
        );
    }

    #[test]
    fn emits_top_keywords_excluding_stopwords_and_reading_time() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();

        // 201 words -> ceil(201 / 200) = 2 reading minutes.
        // Include many stopwords ("the", "and", "على", "هذا") that must be excluded.
        let mut words = vec![
            "the", "and", "the", "and", "the", "على", "هذا", "على", "rust", "rust", "rust",
            "alpha", "alpha", "bravo",
        ]
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
        for i in 0..187 {
            words.push(format!("filler{i}"));
        }
        let html = format!("<html><body><main>{}</main></body></html>", words.join(" "));

        let pages = vec![make_page("https://example.com/guide", 200, Some(&html))];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = ContentAnalysisCheck.check_page(&pages[0], &ctx);
        let rt = issues.iter().find(|i| i.code == "READING_TIME").unwrap();
        assert_eq!(
            rt.metadata.get("readingTimeMinutes").map(String::as_str),
            Some("2")
        );

        let top = issues.iter().find(|i| i.code == "TOP_KEYWORDS").unwrap();
        let top_val = top.metadata.get("topKeywords").unwrap();
        assert!(top_val.starts_with("rust (3), alpha (2), "));
        assert!(!top_val.contains("the ("));
        assert!(!top_val.contains("على ("));
        assert!(!top_val.contains("هذا ("));
    }

    #[test]
    fn detects_sha256_duplicate_content_including_arabic() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();

        let html_a = "<html><head><title>Page A</title></head><body><h1>تحليل محركات البحث</h1><p>Alpha SEO audit report</p></body></html>";
        let html_b = "<html><head><title>Page B</title></head><body><h1>تحليل محركات البحث</h1><p>alpha seo audit report</p></body></html>";
        let html_c = "<html><body><p>Completely unique content on page C.</p></body></html>";

        let pages = vec![
            make_page("https://example.com/a", 200, Some(html_a)),
            make_page("https://example.com/b", 200, Some(html_b)),
            make_page("https://example.com/c", 200, Some(html_c)),
        ];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = ContentAnalysisCheck.check_site(&ctx);
        let dups: Vec<_> = issues
            .iter()
            .filter(|i| i.code == "DUPLICATE_CONTENT")
            .collect();
        assert_eq!(dups.len(), 2);
        for dup in &dups {
            assert_eq!(dup.severity, Severity::High);
            assert_eq!(dup.impact_weight, 4);
            assert_eq!(
                dup.metadata.get("duplicateCount").map(String::as_str),
                Some("2")
            );
            assert_eq!(dup.metadata.get("sha256").map(String::len), Some(64));
        }
        assert_eq!(dups[0].metadata.get("sha256"), dups[1].metadata.get("sha256"));
    }
}
