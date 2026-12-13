use chrono::Utc;
use rayon::prelude::*;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::checks::broken_links::BrokenLinksChecker;
use crate::checks::canonicals::CanonicalsCheck;
use crate::checks::content_analysis::ContentAnalysisCheck;
use crate::checks::headings::HeadingsCheck;
use crate::checks::images_alt::{ImageSizeChecker, ImagesAltCheck};
use crate::checks::internal_links::InternalLinksCheck;
use crate::checks::performance::{PerformanceCheck, PerformanceCwvChecker};
use crate::checks::robots_sitemap::RobotsSitemapCheck;
use crate::checks::structured_data::StructuredDataCheck;
use crate::checks::title_meta::TitleMetaCheck;
use crate::checks::{SeoCheck, SiteContext};
use crate::crawler::{CrawlProgress, Crawler};
use crate::error::Result;
use crate::models::{CrawlConfig, Issue, SeoReport};
use crate::report::aggregator;
use crate::utils::url_utils::normalize_url;

/// Runs a full crawl followed by all deterministic SEO checks (parallelized via `rayon`),
/// optional local headless Chromium Core Web Vitals measurement, and prioritized report generation.
pub async fn run_audit<F>(
    scan_id: String,
    root_url: &Url,
    config: CrawlConfig,
    cancel: CancellationToken,
    on_progress: F,
) -> Result<SeoReport>
where
    F: Fn(CrawlProgress) + Send + Sync,
{
    let started_at = Utc::now();
    let sanitized = config.sanitized();
    let normalized_root = normalize_url(root_url);

    let crawler = Crawler::new(sanitized.clone())?;
    let crawl_result = crawler
        .crawl(&normalized_root, cancel.clone(), on_progress)
        .await?;

    let ctx = SiteContext {
        root_url: &normalized_root,
        pages: &crawl_result.pages,
        robots_txt: crawl_result.robots_txt.as_deref(),
        robots_status: crawl_result.robots_status,
        sitemap_xml: crawl_result.sitemap_xml.as_deref(),
        sitemap_urls: &crawl_result.sitemap_urls,
        config: &sanitized,
    };

    let checks: Vec<Box<dyn SeoCheck>> = vec![
        Box::new(TitleMetaCheck),
        Box::new(HeadingsCheck),
        Box::new(RobotsSitemapCheck),
        Box::new(StructuredDataCheck),
        Box::new(ContentAnalysisCheck),
        Box::new(InternalLinksCheck),
        Box::new(CanonicalsCheck),
        Box::new(ImagesAltCheck),
        Box::new(PerformanceCheck),
    ];

    let mut issues: Vec<Issue> = checks
        .par_iter()
        .flat_map(|check| {
            let mut found: Vec<Issue> = crawl_result
                .pages
                .par_iter()
                .flat_map(|page| check.check_page(page, &ctx))
                .collect();
            found.extend(check.check_site(&ctx));
            found
        })
        .collect();

    let broken_checker = BrokenLinksChecker::new(sanitized.timeout_secs, &sanitized.user_agent)?;
    let image_size_checker = ImageSizeChecker::new(sanitized.timeout_secs, &sanitized.user_agent)?;

    let (broken_res, image_size_issues) = tokio::try_join!(
        broken_checker.check(
            &normalized_root,
            &crawl_result.pages,
            sanitized.check_external_links,
            cancel.clone(),
        ),
        image_size_checker.check(&crawl_result.pages, cancel.clone()),
    )?;

    issues.extend(broken_res.issues);
    issues.extend(image_size_issues);

    if sanitized.enable_performance_check {
        let cwv_issues = PerformanceCwvChecker::measure_pages(
            &crawl_result.pages,
            sanitized.timeout_secs,
            cancel,
        )
        .await?;
        issues.extend(cwv_issues);
    }

    let completed_at = Utc::now();
    Ok(aggregator::build_report(
        scan_id,
        normalized_root,
        sanitized,
        started_at,
        completed_at,
        &crawl_result,
        issues,
    ))
}
