use crate::checks::{SeoCheck, SiteContext};
use crate::crawler::robots::{parse_sitemap_xml, RobotsPolicy, SitemapParseResult};
use crate::models::{Issue, IssueCategory, Severity};

const SAMPLE_ASSET_PATHS: &[&str] = &[
    "/style.css",
    "/css/app.css",
    "/app.js",
    "/js/app.js",
    "/assets/main.css",
    "/assets/main.js",
];

#[derive(Debug, Default)]
pub struct RobotsSitemapCheck;

impl SeoCheck for RobotsSitemapCheck {
    fn name(&self) -> &'static str {
        "robots.txt & sitemap.xml Validator"
    }

    fn category(&self) -> IssueCategory {
        IssueCategory::Technical
    }

    fn check_site(&self, ctx: &SiteContext<'_>) -> Vec<Issue> {
        let mut issues = Vec::new();
        let robots_url = ctx.root_url.join("/robots.txt").ok();
        let sitemap_url = ctx.root_url.join("/sitemap.xml").ok();

        match ctx.robots_txt {
            None => {
                issues.push(Issue::new(
                    "ROBOTS_MISSING",
                    Severity::High,
                    IssueCategory::Technical,
                    "Missing robots.txt",
                    "No accessible /robots.txt file was found on the site.",
                    "Publish a /robots.txt file specifying crawl directives and your Sitemap URL.",
                    robots_url,
                    4,
                ));
            }
            Some(raw) => {
                let policy = RobotsPolicy::parse(raw, "alphaseo");
                if !policy.is_allowed("/") && !policy.is_allowed("/sample-page") {
                    issues.push(Issue::new(
                        "ROBOTS_BLOCKS_ALL",
                        Severity::Critical,
                        IssueCategory::Technical,
                        "robots.txt blocks all crawling",
                        "robots.txt contains a blanket Disallow rule blocking the entire site.",
                        "Remove `Disallow: /` for general crawlers unless the site is intentionally private.",
                        robots_url,
                        5,
                    ));
                } else if let Some(blocked) = SAMPLE_ASSET_PATHS
                    .iter()
                    .copied()
                    .find(|path| !policy.is_allowed(path))
                {
                    issues.push(
                        Issue::new(
                            "ROBOTS_BLOCKS_CSS_JS",
                            Severity::Medium,
                            IssueCategory::Technical,
                            "robots.txt blocks CSS or JS resources",
                            format!("robots.txt blocks rendering assets such as '{blocked}'."),
                            "Allow search engines to crawl CSS and JavaScript assets for accurate page rendering.",
                            robots_url,
                            3,
                        )
                        .with_meta("blockedExample", blocked),
                    );
                }
            }
        }

        match ctx.sitemap_xml {
            None => {
                issues.push(Issue::new(
                    "SITEMAP_MISSING",
                    Severity::Medium,
                    IssueCategory::Technical,
                    "Missing sitemap.xml",
                    "No accessible XML sitemap was found via robots.txt or /sitemap.xml.",
                    "Generate a valid XML sitemap and reference it in robots.txt.",
                    sitemap_url,
                    3,
                ));
            }
            Some(xml) => match parse_sitemap_xml(xml) {
                Err(err) => {
                    issues.push(
                        Issue::new(
                            "SITEMAP_INVALID_XML",
                            Severity::High,
                            IssueCategory::Technical,
                            "Invalid sitemap.xml",
                            format!("Failed to parse XML sitemap: {err}"),
                            "Fix XML syntax errors and ensure a valid <urlset> or <sitemapindex> root.",
                            sitemap_url,
                            4,
                        )
                        .with_meta("parseError", err.to_string()),
                    );
                }
                Ok(parsed) => {
                    let url_count = if !ctx.sitemap_urls.is_empty() {
                        ctx.sitemap_urls.len()
                    } else if let SitemapParseResult::UrlSet(ref entries) = parsed {
                        entries.len()
                    } else {
                        0
                    };

                    if url_count == 0 {
                        issues.push(Issue::new(
                            "SITEMAP_EMPTY",
                            Severity::Medium,
                            IssueCategory::Technical,
                            "Empty sitemap.xml",
                            "The XML sitemap is valid but contains zero URLs.",
                            "Populate the sitemap with canonical, indexable URLs.",
                            sitemap_url,
                            3,
                        ));
                    } else {
                        issues.push(
                            Issue::new(
                                "SITEMAP_URL_COUNT",
                                Severity::Info,
                                IssueCategory::Technical,
                                "Sitemap URL count",
                                format!("XML sitemap contains {url_count} URL(s)."),
                                "Keep the sitemap updated as pages are added or removed.",
                                sitemap_url,
                                0,
                            )
                            .with_meta("urlCount", url_count.to_string()),
                        );
                    }
                }
            },
        }

        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{CrawlConfig, Severity};
    use url::Url;

    fn make_ctx<'a>(
        root: &'a Url,
        cfg: &'a CrawlConfig,
        robots_txt: Option<&'a str>,
        sitemap_xml: Option<&'a str>,
        sitemap_urls: &'a [Url],
    ) -> SiteContext<'a> {
        SiteContext {
            root_url: root,
            pages: &[],
            robots_txt,
            robots_status: robots_txt.map(|_| 200),
            sitemap_xml,
            sitemap_urls,
            config: cfg,
        }
    }

    #[test]
    fn flags_missing_robots_and_missing_sitemap() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let ctx = make_ctx(&root, &cfg, None, None, &[]);

        let issues = RobotsSitemapCheck.check_site(&ctx);
        assert!(issues
            .iter()
            .any(|i| i.code == "ROBOTS_MISSING" && i.severity == Severity::High));
        assert!(issues
            .iter()
            .any(|i| i.code == "SITEMAP_MISSING" && i.severity == Severity::Medium));
    }

    #[test]
    fn flags_robots_blocking_all_and_invalid_sitemap_xml() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let robots = "User-agent: *\nDisallow: /\n";
        let bad_xml = "<urlset><url><loc>broken";
        let ctx = make_ctx(&root, &cfg, Some(robots), Some(bad_xml), &[]);

        let issues = RobotsSitemapCheck.check_site(&ctx);
        assert!(issues
            .iter()
            .any(|i| i.code == "ROBOTS_BLOCKS_ALL" && i.severity == Severity::Critical));
        assert!(!issues.iter().any(|i| i.code == "ROBOTS_BLOCKS_CSS_JS"));
        assert!(issues
            .iter()
            .any(|i| i.code == "SITEMAP_INVALID_XML" && i.severity == Severity::High));
    }

    #[test]
    fn flags_robots_blocking_css_or_js_and_empty_sitemap() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let robots = "User-agent: *\nDisallow: /assets/\nDisallow: /*.js$\n";
        let empty_xml = r#"<?xml version="1.0" encoding="UTF-8"?><urlset></urlset>"#;
        let ctx = make_ctx(&root, &cfg, Some(robots), Some(empty_xml), &[]);

        let issues = RobotsSitemapCheck.check_site(&ctx);
        assert!(issues
            .iter()
            .any(|i| i.code == "ROBOTS_BLOCKS_CSS_JS" && i.severity == Severity::Medium));
        assert!(issues
            .iter()
            .any(|i| i.code == "SITEMAP_EMPTY" && i.severity == Severity::Medium));
    }

    #[test]
    fn healthy_robots_and_sitemap_emit_only_sitemap_url_count() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let robots = "User-agent: *\nDisallow: /admin/\nSitemap: https://example.com/sitemap.xml\n";
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
            <urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
                <url><loc>https://example.com/</loc></url>
                <url><loc>https://example.com/about</loc></url>
            </urlset>"#;
        let urls = vec![
            Url::parse("https://example.com/").unwrap(),
            Url::parse("https://example.com/about").unwrap(),
        ];
        let ctx = make_ctx(&root, &cfg, Some(robots), Some(xml), &urls);

        let issues = RobotsSitemapCheck.check_site(&ctx);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].code, "SITEMAP_URL_COUNT");
        assert_eq!(issues[0].severity, Severity::Info);
        assert_eq!(
            issues[0].metadata.get("urlCount").map(String::as_str),
            Some("2")
        );
    }
}
