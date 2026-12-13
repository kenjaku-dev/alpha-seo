pub mod fetcher;
pub mod parser;
pub mod queue;
pub mod robots;

use futures::stream::{self, StreamExt};
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};
use url::Url;

use crate::error::{AlphaError, Result};
use crate::models::{CrawlConfig, PageData};
use crate::utils::url_utils::{is_same_host, normalize_url};

use self::fetcher::HttpFetcher;
use self::queue::CrawlQueue;
use self::robots::{parse_sitemap_xml, RobotsPolicy, SitemapParseResult};

#[derive(Debug, Clone)]
pub struct CrawlProgress {
    pub crawled: usize,
    pub discovered: usize,
    pub max_pages: usize,
    pub current_url: String,
    pub status: u16,
    pub depth: u8,
}

#[derive(Debug, Clone)]
pub struct CrawlResult {
    pub pages: Vec<PageData>,
    pub robots_txt: Option<String>,
    pub robots_status: Option<u16>,
    pub sitemap_xml: Option<String>,
    pub sitemap_urls: Vec<Url>,
}

/// Deep module orchestrating polite, bounded BFS crawling for a single site.
#[derive(Debug, Clone)]
pub struct Crawler {
    config: CrawlConfig,
    fetcher: HttpFetcher,
}

impl Crawler {
    pub fn new(config: CrawlConfig) -> Result<Self> {
        let sanitized = config.sanitized();
        let fetcher = HttpFetcher::new(sanitized.timeout_secs, &sanitized.user_agent)?;
        Ok(Self {
            config: sanitized,
            fetcher,
        })
    }

    pub async fn crawl<F>(
        &self,
        root_url: &Url,
        cancel: CancellationToken,
        on_progress: F,
    ) -> Result<CrawlResult>
    where
        F: Fn(CrawlProgress) + Send + Sync,
    {
        if cancel.is_cancelled() {
            return Err(AlphaError::ScanCancelled);
        }

        let normalized_root = normalize_url(root_url);
        let (robots_status, robots_txt, policy) = self.load_robots(&normalized_root, &cancel).await?;

        let (sitemap_xml, sitemap_urls) = if self.config.use_sitemap {
            self.load_sitemaps(&normalized_root, policy.as_ref(), &cancel)
                .await?
        } else {
            (None, Vec::new())
        };

        let mut queue = CrawlQueue::new(self.config.max_pages, self.config.max_depth);
        let root_allowed = !self.config.respect_robots_txt
            || policy
                .as_ref()
                .map(|p| p.is_allowed(path_and_query(&normalized_root).as_str()))
                .unwrap_or(true);

        if root_allowed {
            queue.push(normalized_root.clone(), 0);
        } else {
            debug!("Root URL disallowed by robots.txt: {}", normalized_root);
        }

        for sm_url in &sitemap_urls {
            if is_same_host(&normalized_root, sm_url) && self.is_allowed_by_policy(policy.as_ref(), sm_url) {
                queue.push(sm_url.clone(), 1);
            }
        }

        let mut pages = Vec::new();

        while !queue.is_empty() && pages.len() < self.config.max_pages {
            if cancel.is_cancelled() {
                return Err(AlphaError::ScanCancelled);
            }

            let remaining = self.config.max_pages - pages.len();
            let batch_size = self.config.concurrency.min(remaining);
            let mut batch = Vec::with_capacity(batch_size);

            for _ in 0..batch_size {
                if let Some(item) = queue.pop() {
                    batch.push(item);
                } else {
                    break;
                }
            }

            if batch.is_empty() {
                break;
            }

            let fetch_stream = stream::iter(batch.into_iter().map(|(url, depth)| {
                let fetcher = self.fetcher.clone();
                async move {
                    let result = fetcher.fetch_page(&url, depth).await;
                    (url, depth, result)
                }
            }))
            .buffer_unordered(self.config.concurrency);

            let fetched_batch = tokio::select! {
                _ = cancel.cancelled() => return Err(AlphaError::ScanCancelled),
                results = fetch_stream.collect::<Vec<_>>() => results,
            };

            for (requested_url, depth, outcome) in fetched_batch {
                if cancel.is_cancelled() {
                    return Err(AlphaError::ScanCancelled);
                }

                match outcome {
                    Ok(page) => {
                        for link in &page.outgoing_links {
                            if is_same_host(&normalized_root, link)
                                && self.is_allowed_by_policy(policy.as_ref(), link)
                            {
                                queue.push(link.clone(), depth.saturating_add(1));
                            }
                        }

                        let progress_url = page.url.to_string();
                        let status = page.status;
                        pages.push(page);

                        on_progress(CrawlProgress {
                            crawled: pages.len(),
                            discovered: queue.seen_count(),
                            max_pages: self.config.max_pages,
                            current_url: progress_url,
                            status,
                            depth,
                        });
                    }
                    Err(err) => {
                        warn!("Failed fetching {}: {}", requested_url, err);
                    }
                }
            }
        }

        Ok(CrawlResult {
            pages,
            robots_txt,
            robots_status,
            sitemap_xml,
            sitemap_urls,
        })
    }

    async fn load_robots(
        &self,
        root_url: &Url,
        cancel: &CancellationToken,
    ) -> Result<(Option<u16>, Option<String>, Option<RobotsPolicy>)> {
        let Ok(robots_url) = root_url.join("/robots.txt") else {
            return Ok((None, None, None));
        };

        let fetched = tokio::select! {
            _ = cancel.cancelled() => return Err(AlphaError::ScanCancelled),
            res = self.fetcher.fetch_raw_text(&robots_url) => res,
        };

        match fetched {
            Ok((status, Some(body))) if (200..300).contains(&status) => {
                let policy = RobotsPolicy::parse(&body, "alphaseo");
                Ok((Some(status), Some(body), Some(policy)))
            }
            Ok((status, _)) => Ok((Some(status), None, None)),
            Err(err) => {
                debug!("Failed to fetch robots.txt: {}", err);
                Ok((None, None, None))
            }
        }
    }

    async fn load_sitemaps(
        &self,
        root_url: &Url,
        policy: Option<&RobotsPolicy>,
        cancel: &CancellationToken,
    ) -> Result<(Option<String>, Vec<Url>)> {
        let mut candidate_sitemaps: Vec<Url> = Vec::new();
        if let Some(p) = policy {
            for sm in p.sitemaps() {
                if let Ok(parsed) = root_url.join(sm.trim()) {
                    if is_same_host(root_url, &parsed) && !candidate_sitemaps.contains(&parsed) {
                        candidate_sitemaps.push(parsed);
                    }
                }
            }
        }
        if candidate_sitemaps.is_empty() {
            if let Ok(default_sm) = root_url.join("/sitemap.xml") {
                candidate_sitemaps.push(default_sm);
            }
        }

        let mut primary_xml: Option<String> = None;
        let mut collected_urls: Vec<Url> = Vec::new();
        let mut child_sitemaps: Vec<Url> = Vec::new();

        for sm_url in candidate_sitemaps {
            if cancel.is_cancelled() {
                return Err(AlphaError::ScanCancelled);
            }
            let fetched = tokio::select! {
                _ = cancel.cancelled() => return Err(AlphaError::ScanCancelled),
                res = self.fetcher.fetch_raw_text(&sm_url) => res,
            };

            if let Ok((status, Some(xml))) = fetched {
                if !(200..300).contains(&status) {
                    continue;
                }
                if primary_xml.is_none() {
                    primary_xml = Some(xml.clone());
                }
                match parse_sitemap_xml(&xml) {
                    Ok(SitemapParseResult::UrlSet(entries)) => {
                        for entry in entries {
                            if let Ok(u) = Url::parse(&entry) {
                                collected_urls.push(normalize_url(&u));
                            }
                        }
                    }
                    Ok(SitemapParseResult::SitemapIndex(children)) => {
                        for child in children.into_iter().take(10) {
                            if let Ok(u) = sm_url.join(child.trim()) {
                                if is_same_host(root_url, &u) && child_sitemaps.len() < 10 {
                                    child_sitemaps.push(u);
                                }
                            }
                        }
                    }
                    Err(err) => debug!("Invalid sitemap XML at {}: {}", sm_url, err),
                }
            }
        }

        for child_url in child_sitemaps {
            if cancel.is_cancelled() {
                return Err(AlphaError::ScanCancelled);
            }
            let fetched = tokio::select! {
                _ = cancel.cancelled() => return Err(AlphaError::ScanCancelled),
                res = self.fetcher.fetch_raw_text(&child_url) => res,
            };
            if let Ok((status, Some(xml))) = fetched {
                if (200..300).contains(&status) {
                    if let Ok(SitemapParseResult::UrlSet(entries)) = parse_sitemap_xml(&xml) {
                        for entry in entries {
                            if let Ok(u) = Url::parse(&entry) {
                                collected_urls.push(normalize_url(&u));
                            }
                        }
                    }
                }
            }
        }

        Ok((primary_xml, collected_urls))
    }

    fn is_allowed_by_policy(&self, policy: Option<&RobotsPolicy>, url: &Url) -> bool {
        if !self.config.respect_robots_txt {
            return true;
        }
        let Some(p) = policy else {
            return true;
        };
        p.is_allowed(&path_and_query(url))
    }
}

fn path_and_query(url: &Url) -> String {
    match url.query() {
        Some(q) => format!("{}?{}", url.path(), q),
        None => url.path().to_string(),
    }
}
