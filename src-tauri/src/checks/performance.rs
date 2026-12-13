#[cfg(feature = "cwv-browser")]
use std::time::Duration;

#[cfg(feature = "cwv-browser")]
use chromiumoxide::cdp::js_protocol::runtime::EvaluateParams;
#[cfg(feature = "cwv-browser")]
use chromiumoxide::{Browser, BrowserConfig};
#[cfg(feature = "cwv-browser")]
use futures::StreamExt;
use scraper::{Html, Selector};
#[cfg(feature = "cwv-browser")]
use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::checks::{SeoCheck, SiteContext};
use crate::error::{AlphaError, Result};
use crate::models::{Issue, IssueCategory, PageData, Severity};

const PAGE_SIZE_MAX_BYTES: usize = 500 * 1024;
const MAX_REQUEST_COUNT: usize = 100;
#[cfg(feature = "cwv-browser")]
const MAX_CWV_PAGES: usize = 10;
const LCP_MAX_MS: f64 = 2500.0;
const CLS_MAX: f64 = 0.1;
const INP_MAX_MS: f64 = 200.0;

const SUBRESOURCE_SELECTOR: &str = concat!(
    "script[src], ",
    r#"link[rel~="stylesheet"][href], "#,
    "img[src], ",
    "iframe[src], ",
    "source[src], ",
    "video[src], ",
    "audio[src]"
);

#[cfg(feature = "cwv-browser")]
const CWV_MEASURE_JS: &str = r#"(async () => {
    let lcpMs = null;
    let cls = 0;
    let hasCls = false;
    let inpMs = null;

    try {
        const lcpEntries = performance.getEntriesByType('largest-contentful-paint');
        if (lcpEntries && lcpEntries.length > 0) {
            const last = lcpEntries[lcpEntries.length - 1];
            if (typeof last.startTime === 'number') {
                lcpMs = last.startTime;
            }
        }
    } catch (_) {}

    const observers = [];
    try {
        const lcpObs = new PerformanceObserver((list) => {
            const entries = list.getEntries();
            if (entries.length > 0) {
                const last = entries[entries.length - 1];
                if (typeof last.startTime === 'number') {
                    lcpMs = last.startTime;
                }
            }
        });
        lcpObs.observe({ type: 'largest-contentful-paint', buffered: true });
        observers.push(lcpObs);
    } catch (_) {}

    try {
        const clsObs = new PerformanceObserver((list) => {
            for (const entry of list.getEntries()) {
                if (!entry.hadRecentInput && typeof entry.value === 'number') {
                    cls += entry.value;
                    hasCls = true;
                }
            }
        });
        clsObs.observe({ type: 'layout-shift', buffered: true });
        observers.push(clsObs);
    } catch (_) {}

    try {
        const inpObs = new PerformanceObserver((list) => {
            for (const entry of list.getEntries()) {
                if (typeof entry.duration === 'number') {
                    inpMs = inpMs === null ? entry.duration : Math.max(inpMs, entry.duration);
                }
            }
        });
        inpObs.observe({ type: 'event', buffered: true, durationThreshold: 16 });
        observers.push(inpObs);
    } catch (_) {}

    await new Promise((resolve) => setTimeout(resolve, 150));

    for (const obs of observers) {
        try {
            obs.disconnect();
        } catch (_) {}
    }

    let requestCount = 1;
    try {
        requestCount = performance.getEntriesByType('resource').length + 1;
    } catch (_) {}

    return {
        lcpMs,
        cls: hasCls ? cls : 0,
        inpMs,
        requestCount
    };
})()"#;

#[derive(Debug, Default)]
pub struct PerformanceCheck;

impl SeoCheck for PerformanceCheck {
    fn name(&self) -> &'static str {
        "Page Performance Analyzer"
    }

    fn category(&self) -> IssueCategory {
        IssueCategory::Performance
    }

    fn check_page(&self, page: &PageData, ctx: &SiteContext<'_>) -> Vec<Issue> {
        if !(200..300).contains(&page.status) {
            return Vec::new();
        }
        let Some(html) = page.html.as_deref() else {
            return Vec::new();
        };

        let mut issues = vec![Issue::new(
            "TTFB_MS",
            Severity::Info,
            IssueCategory::Performance,
            "Time to First Byte (TTFB) measurement",
            format!("Server responded in {} ms.", page.response_time_ms),
            "Keep TTFB under 600 ms via caching, CDN edge delivery, or backend query optimization.",
            Some(page.url.clone()),
            0,
        )
        .with_meta("ttfbMs", page.response_time_ms.to_string())];

        if page.content_length_bytes > PAGE_SIZE_MAX_BYTES {
            issues.push(
                Issue::new(
                    "PAGE_SIZE_LARGE",
                    Severity::Medium,
                    IssueCategory::Performance,
                    "HTML document size exceeds 500 KB",
                    format!(
                        "HTML response size is {} bytes (recommended maximum is {PAGE_SIZE_MAX_BYTES} bytes).",
                        page.content_length_bytes
                    ),
                    "Minify HTML, inline scripts, and inline styles, and ensure gzip/brotli compression is enabled.",
                    Some(page.url.clone()),
                    3,
                )
                .with_meta("sizeBytes", page.content_length_bytes.to_string()),
            );
        }

        if !ctx.config.enable_performance_check {
            let count = estimate_html_request_count(html);
            if count > MAX_REQUEST_COUNT {
                issues.push(
                    Issue::new(
                        "TOO_MANY_REQUESTS",
                        Severity::Medium,
                        IssueCategory::Performance,
                        "Too many static subresource requests",
                        format!(
                            "Estimated {count} HTTP requests from HTML subresources (threshold is {MAX_REQUEST_COUNT})."
                        ),
                        "Bundle or defer non-critical scripts/stylesheets and lazy-load offscreen media.",
                        Some(page.url.clone()),
                        3,
                    )
                    .with_meta("requestCount", count.to_string()),
                );
            }
        }

        issues
    }
}

fn estimate_html_request_count(html: &str) -> usize {
    let Ok(selector) = Selector::parse(SUBRESOURCE_SELECTOR) else {
        return 1;
    };
    let document = Html::parse_document(html);
    document.select(&selector).count().saturating_add(1)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CwvMetrics {
    pub lcp_ms: Option<f64>,
    pub cls: Option<f64>,
    pub inp_ms: Option<f64>,
    pub request_count: usize,
}

pub fn evaluate_cwv_metrics(url: &Url, metrics: &CwvMetrics) -> Vec<Issue> {
    let mut issues = Vec::new();

    if let Some(lcp) = metrics.lcp_ms.filter(|v| v.is_finite() && *v > LCP_MAX_MS) {
        issues.push(
            Issue::new(
                "LCP_SLOW",
                Severity::High,
                IssueCategory::Performance,
                "Slow Largest Contentful Paint (LCP)",
                format!(
                    "Measured LCP is {:.0} ms (recommended threshold is {LCP_MAX_MS:.0} ms).",
                    lcp
                ),
                "Preload the LCP image/font, optimize server TTFB, and remove render-blocking CSS/JS.",
                Some(url.clone()),
                4,
            )
            .with_meta("lcpMs", format!("{lcp:.0}")),
        );
    }

    if let Some(cls) = metrics.cls.filter(|v| v.is_finite() && *v > CLS_MAX) {
        issues.push(
            Issue::new(
                "CLS_HIGH",
                Severity::Medium,
                IssueCategory::Performance,
                "High Cumulative Layout Shift (CLS)",
                format!(
                    "Measured CLS is {:.3} (recommended threshold is {CLS_MAX:.3}).",
                    cls
                ),
                "Set explicit dimensions on images/embeds and reserve space for dynamic banners or ads.",
                Some(url.clone()),
                3,
            )
            .with_meta("cls", format!("{cls:.3}")),
        );
    }

    if let Some(inp) = metrics.inp_ms.filter(|v| v.is_finite() && *v > INP_MAX_MS) {
        issues.push(
            Issue::new(
                "INP_SLOW",
                Severity::Medium,
                IssueCategory::Performance,
                "Slow Interaction to Next Paint (INP)",
                format!(
                    "Measured INP is {:.0} ms (recommended threshold is {INP_MAX_MS:.0} ms).",
                    inp
                ),
                "Break up long main-thread JavaScript tasks and reduce heavy event handler work.",
                Some(url.clone()),
                3,
            )
            .with_meta("inpMs", format!("{inp:.0}")),
        );
    }

    if metrics.request_count > MAX_REQUEST_COUNT {
        issues.push(
            Issue::new(
                "TOO_MANY_REQUESTS",
                Severity::Medium,
                IssueCategory::Performance,
                "Too many page resource requests",
                format!(
                    "Page loaded {} resource requests (threshold is {MAX_REQUEST_COUNT}).",
                    metrics.request_count
                ),
                "Consolidate assets, remove unused third-party scripts, and lazy-load below-the-fold media.",
                Some(url.clone()),
                3,
            )
            .with_meta("requestCount", metrics.request_count.to_string()),
        );
    }

    issues
}

#[cfg(feature = "cwv-browser")]
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCwvPayload {
    lcp_ms: Option<f64>,
    cls: Option<f64>,
    inp_ms: Option<f64>,
    request_count: usize,
}

#[derive(Debug, Default)]
pub struct PerformanceCwvChecker;

impl PerformanceCwvChecker {
    #[cfg(feature = "cwv-browser")]
    pub async fn measure_pages(
        pages: &[PageData],
        timeout_secs: u64,
        cancel: CancellationToken,
    ) -> Result<Vec<Issue>> {
        if cancel.is_cancelled() {
            return Err(AlphaError::ScanCancelled);
        }

        let targets: Vec<&PageData> = pages
            .iter()
            .filter(|p| (200..300).contains(&p.status) && p.html.is_some())
            .take(MAX_CWV_PAGES)
            .collect();

        if targets.is_empty() {
            return Ok(Vec::new());
        }

        let browser_config = BrowserConfig::builder()
            .build()
            .map_err(AlphaError::Internal)?;

        let launch_res = tokio::select! {
            _ = cancel.cancelled() => return Err(AlphaError::ScanCancelled),
            res = Browser::launch(browser_config) => res,
        };

        let (mut browser, mut handler) = match launch_res {
            Ok(pair) => pair,
            Err(err) => {
                return Ok(vec![Issue::new(
                    "CWV_BROWSER_UNAVAILABLE",
                    Severity::Info,
                    IssueCategory::Performance,
                    "Headless Chromium unavailable",
                    format!(
                        "Skipped Core Web Vitals browser measurement because Chromium could not be launched: {err}"
                    ),
                    "Install Chromium or Chrome locally to enable real LCP/CLS/INP measurement.",
                    None,
                    0,
                )]);
            }
        };

        let handler_task = tokio::spawn(async move {
            while let Some(event) = handler.next().await {
                if event.is_err() {
                    break;
                }
            }
        });

        let page_timeout = Duration::from_secs(timeout_secs.clamp(1, 120));
        let mut issues = Vec::new();

        for page_data in targets {
            if cancel.is_cancelled() {
                let _ = browser.close().await;
                handler_task.abort();
                return Err(AlphaError::ScanCancelled);
            }

            let measured = tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = browser.close().await;
                    handler_task.abort();
                    return Err(AlphaError::ScanCancelled);
                }
                res = tokio::time::timeout(
                    page_timeout,
                    measure_single_page(&browser, &page_data.final_url),
                ) => res,
            };

            if let Ok(Ok(metrics)) = measured {
                issues.extend(evaluate_cwv_metrics(&page_data.url, &metrics));
            }
        }

        let _ = browser.close().await;
        handler_task.abort();

        Ok(issues)
    }

    #[cfg(not(feature = "cwv-browser"))]
    pub async fn measure_pages(
        pages: &[PageData],
        _timeout_secs: u64,
        cancel: CancellationToken,
    ) -> Result<Vec<Issue>> {
        if cancel.is_cancelled() {
            return Err(AlphaError::ScanCancelled);
        }
        let has_targets = pages
            .iter()
            .any(|p| (200..300).contains(&p.status) && p.html.is_some());
        if !has_targets {
            return Ok(Vec::new());
        }
        Ok(vec![Issue::new(
            "CWV_BROWSER_UNAVAILABLE",
            Severity::Info,
            IssueCategory::Performance,
            "Headless Chromium CWV support not compiled in",
            "This build uses the lightweight default profile without embedded Chromium CDP support.",
            "Rebuild with `--features cwv-browser` and ensure Chromium/Chrome is installed locally to measure LCP/CLS/INP.",
            None,
            0,
        )])
    }
}

#[cfg(feature = "cwv-browser")]
async fn measure_single_page(browser: &Browser, url: &Url) -> Result<CwvMetrics> {
    let page = browser
        .new_page(url.as_str())
        .await
        .map_err(|err| AlphaError::Internal(err.to_string()))?;

    let eval_res = async {
        let params = EvaluateParams::builder()
            .expression(CWV_MEASURE_JS)
            .await_promise(true)
            .return_by_value(true)
            .build()
            .map_err(|err| AlphaError::Internal(err.to_string()))?;

        let result = page
            .evaluate_expression(params)
            .await
            .map_err(|err| AlphaError::Internal(err.to_string()))?;

        let payload: RawCwvPayload = result
            .into_value()
            .map_err(|err| AlphaError::Internal(err.to_string()))?;

        Ok(CwvMetrics {
            lcp_ms: payload.lcp_ms,
            cls: payload.cls,
            inp_ms: payload.inp_ms,
            request_count: payload.request_count,
        })
    }
    .await;

    let _ = page.close().await;
    eval_res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::CrawlConfig;
    use chrono::Utc;
    use std::fmt::Write;

    fn make_page(
        html: Option<&str>,
        status: u16,
        response_time_ms: u64,
        content_length_bytes: usize,
    ) -> PageData {
        let url = Url::parse("https://example.com/page").unwrap();
        PageData {
            url: url.clone(),
            final_url: url,
            status,
            content_type: Some("text/html".to_string()),
            html: html.map(str::to_string),
            response_time_ms,
            content_length_bytes,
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
    fn emits_ttfb_and_page_size_large_and_skips_non_2xx() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let large_page = make_page(Some("<html><body>hi</body></html>"), 200, 320, 500 * 1024 + 1);
        let not_found = make_page(Some("<html></html>"), 404, 150, 600 * 1024);
        let pages = vec![large_page, not_found];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = PerformanceCheck.check_page(&pages[0], &ctx);
        let ttfb = issues.iter().find(|i| i.code == "TTFB_MS").unwrap();
        assert_eq!(ttfb.severity, Severity::Info);
        assert_eq!(ttfb.impact_weight, 0);
        assert_eq!(ttfb.metadata.get("ttfbMs").map(String::as_str), Some("320"));

        let large = issues.iter().find(|i| i.code == "PAGE_SIZE_LARGE").unwrap();
        assert_eq!(large.severity, Severity::Medium);
        assert_eq!(large.impact_weight, 3);
        assert_eq!(
            large.metadata.get("sizeBytes").map(String::as_str),
            Some((500 * 1024 + 1).to_string().as_str())
        );

        assert!(PerformanceCheck.check_page(&pages[1], &ctx).is_empty());
    }

    #[test]
    fn estimates_html_request_count_only_when_cwv_browser_check_disabled() {
        let root = Url::parse("https://example.com/").unwrap();
        let mut html = String::from("<html><head>");
        for idx in 0..100 {
            let _ = write!(html, r#"<script src="/s{idx}.js"></script>"#);
        }
        html.push_str("</head><body></body></html>");

        let page = make_page(Some(&html), 200, 40, html.len());
        let pages = vec![page];

        let cfg_disabled = CrawlConfig {
            enable_performance_check: false,
            ..CrawlConfig::default()
        };
        let ctx_disabled = make_ctx(&root, &pages, &cfg_disabled);
        let issues_disabled = PerformanceCheck.check_page(&pages[0], &ctx_disabled);
        let req_issue = issues_disabled
            .iter()
            .find(|i| i.code == "TOO_MANY_REQUESTS")
            .unwrap();
        assert_eq!(req_issue.severity, Severity::Medium);
        assert_eq!(req_issue.impact_weight, 3);
        assert_eq!(
            req_issue.metadata.get("requestCount").map(String::as_str),
            Some("101")
        );

        let cfg_enabled = CrawlConfig {
            enable_performance_check: true,
            ..CrawlConfig::default()
        };
        let ctx_enabled = make_ctx(&root, &pages, &cfg_enabled);
        let issues_enabled = PerformanceCheck.check_page(&pages[0], &ctx_enabled);
        assert!(!issues_enabled
            .iter()
            .any(|i| i.code == "TOO_MANY_REQUESTS"));
    }

    #[test]
    fn evaluate_cwv_metrics_flags_all_thresholds_and_passes_healthy() {
        let url = Url::parse("https://example.com/").unwrap();

        let bad = CwvMetrics {
            lcp_ms: Some(3120.4),
            cls: Some(0.245),
            inp_ms: Some(250.0),
            request_count: 105,
        };
        let issues = evaluate_cwv_metrics(&url, &bad);
        assert_eq!(issues.len(), 4);

        let lcp = issues.iter().find(|i| i.code == "LCP_SLOW").unwrap();
        assert_eq!(lcp.severity, Severity::High);
        assert_eq!(lcp.impact_weight, 4);
        assert_eq!(lcp.metadata.get("lcpMs").map(String::as_str), Some("3120"));

        let cls = issues.iter().find(|i| i.code == "CLS_HIGH").unwrap();
        assert_eq!(cls.severity, Severity::Medium);
        assert_eq!(cls.impact_weight, 3);
        assert_eq!(cls.metadata.get("cls").map(String::as_str), Some("0.245"));

        let inp = issues.iter().find(|i| i.code == "INP_SLOW").unwrap();
        assert_eq!(inp.severity, Severity::Medium);
        assert_eq!(inp.impact_weight, 3);
        assert_eq!(inp.metadata.get("inpMs").map(String::as_str), Some("250"));

        let reqs = issues
            .iter()
            .find(|i| i.code == "TOO_MANY_REQUESTS")
            .unwrap();
        assert_eq!(reqs.severity, Severity::Medium);
        assert_eq!(reqs.impact_weight, 3);
        assert_eq!(
            reqs.metadata.get("requestCount").map(String::as_str),
            Some("105")
        );

        let healthy = CwvMetrics {
            lcp_ms: Some(2500.0),
            cls: Some(0.1),
            inp_ms: Some(200.0),
            request_count: 100,
        };
        assert!(evaluate_cwv_metrics(&url, &healthy).is_empty());
    }

    #[tokio::test]
    async fn cwv_measure_pages_respects_cancellation() {
        let page = make_page(Some("<html></html>"), 200, 10, 13);
        let token = CancellationToken::new();
        token.cancel();

        let err = PerformanceCwvChecker::measure_pages(&[page], 10, token)
            .await
            .unwrap_err();
        assert!(matches!(err, AlphaError::ScanCancelled));
    }
}
