pub mod broken_links;
pub mod canonicals;
pub mod content_analysis;
pub mod headings;
pub mod images_alt;
pub mod internal_links;
pub mod performance;
pub mod robots_sitemap;
pub mod structured_data;
pub mod title_meta;

use url::Url;

use crate::models::{CrawlConfig, Issue, IssueCategory, PageData};

/// Shared read-only context passed to site-wide SEO checks.
pub struct SiteContext<'a> {
    pub root_url: &'a Url,
    pub pages: &'a [PageData],
    pub robots_txt: Option<&'a str>,
    pub robots_status: Option<u16>,
    pub sitemap_xml: Option<&'a str>,
    pub sitemap_urls: &'a [Url],
    pub config: &'a CrawlConfig,
}

/// Deterministic seam implemented by every SEO check module in Stages 2 and 3.
pub trait SeoCheck: Send + Sync {
    fn name(&self) -> &'static str;
    fn category(&self) -> IssueCategory;

    fn check_page(&self, _page: &PageData, _ctx: &SiteContext<'_>) -> Vec<Issue> {
        Vec::new()
    }

    fn check_site(&self, _ctx: &SiteContext<'_>) -> Vec<Issue> {
        Vec::new()
    }
}
