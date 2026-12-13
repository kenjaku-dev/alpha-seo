use std::collections::HashMap;
use std::time::Duration;

use futures::stream::{self, StreamExt};
use reqwest::{header, Client};
use scraper::{Html, Selector};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::checks::{SeoCheck, SiteContext};
use crate::error::{AlphaError, Result};
use crate::models::{Issue, IssueCategory, PageData, Severity};
use crate::utils::url_utils::resolve_link;

const IMAGE_PROBE_CONCURRENCY: usize = 10;
const IMAGE_MAX_BYTES: u64 = 200 * 1024;
const MAX_FOUND_ON_PREVIEW: usize = 5;

#[derive(Debug, Default)]
pub struct ImagesAltCheck;

impl SeoCheck for ImagesAltCheck {
    fn name(&self) -> &'static str {
        "Images & Alt Attribute Analyzer"
    }

    fn category(&self) -> IssueCategory {
        IssueCategory::Technical
    }

    fn check_page(&self, page: &PageData, _ctx: &SiteContext<'_>) -> Vec<Issue> {
        if !(200..300).contains(&page.status) {
            return Vec::new();
        }
        let Some(html) = page.html.as_deref() else {
            return Vec::new();
        };

        let document = Html::parse_document(html);
        let Ok(img_selector) = Selector::parse("img") else {
            return Vec::new();
        };

        let mut issues = Vec::new();

        for img in document.select(&img_selector) {
            let src = img.value().attr("src").map(str::trim).unwrap_or("");

            match img.value().attr("alt") {
                None => {
                    issues.push(
                        Issue::new(
                            "IMAGE_ALT_MISSING",
                            Severity::Medium,
                            IssueCategory::Technical,
                            "Image missing alt attribute",
                            format!("An <img> element (src='{src}') has no alt attribute."),
                            "Add a descriptive alt attribute for accessibility and image SEO (or alt=\"\" if purely decorative).",
                            Some(page.url.clone()),
                            3,
                        )
                        .with_meta("src", src),
                    );
                }
                Some(alt) if alt.trim().is_empty() => {
                    issues.push(
                        Issue::new(
                            "IMAGE_ALT_EMPTY",
                            Severity::Info,
                            IssueCategory::Technical,
                            "Image has empty alt attribute",
                            format!("An <img> element (src='{src}') has an empty alt attribute."),
                            "Ensure empty alt=\"\" is intentional for decorative images; otherwise provide descriptive alt text.",
                            Some(page.url.clone()),
                            0,
                        )
                        .with_meta("src", src),
                    );
                }
                Some(_) => {}
            }

            let missing_width = img
                .value()
                .attr("width")
                .is_none_or(|v| v.trim().is_empty());
            let missing_height = img
                .value()
                .attr("height")
                .is_none_or(|v| v.trim().is_empty());

            if missing_width || missing_height {
                issues.push(
                    Issue::new(
                        "IMAGE_NO_DIMENSIONS",
                        Severity::Medium,
                        IssueCategory::Technical,
                        "Image missing explicit width or height",
                        format!(
                            "An <img> element (src='{src}') is missing explicit non-empty width and/or height attributes."
                        ),
                        "Specify both width and height attributes on <img> elements to prevent Cumulative Layout Shift (CLS).",
                        Some(page.url.clone()),
                        2,
                    )
                    .with_meta("src", src),
                );
            }
        }

        issues
    }
}

#[derive(Debug, Clone)]
pub struct ImageSizeChecker {
    client: Client,
}

impl ImageSizeChecker {
    pub fn new(timeout_secs: u64, user_agent: &str) -> Result<Self> {
        let client = Client::builder()
            .use_rustls_tls()
            .timeout(Duration::from_secs(timeout_secs.clamp(1, 120)))
            .user_agent(user_agent)
            .build()?;

        Ok(Self { client })
    }

    pub async fn check(
        &self,
        pages: &[PageData],
        cancel: CancellationToken,
    ) -> Result<Vec<Issue>> {
        if cancel.is_cancelled() {
            return Err(AlphaError::ScanCancelled);
        }

        let sources_by_image = collect_unique_images(pages);
        if sources_by_image.is_empty() {
            return Ok(Vec::new());
        }

        let client = self.client.clone();
        let probe_stream = stream::iter(sources_by_image.into_iter().map(move |(img_url, sources)| {
            let c = client.clone();
            async move {
                let size = probe_image_size(&c, &img_url).await;
                (img_url, sources, size)
            }
        }))
        .buffer_unordered(IMAGE_PROBE_CONCURRENCY);

        let probed = tokio::select! {
            _ = cancel.cancelled() => return Err(AlphaError::ScanCancelled),
            results = probe_stream.collect::<Vec<_>>() => results,
        };

        let mut issues = Vec::new();
        for (img_url, sources, size_opt) in probed {
            let Some(size) = size_opt else {
                continue;
            };
            if size > IMAGE_MAX_BYTES {
                let preview = sources
                    .iter()
                    .take(MAX_FOUND_ON_PREVIEW)
                    .map(Url::as_str)
                    .collect::<Vec<_>>()
                    .join(", ");

                issues.push(
                    Issue::new(
                        "IMAGE_TOO_LARGE",
                        Severity::Medium,
                        IssueCategory::Performance,
                        "Image file size exceeds 200 KB",
                        format!(
                            "Image '{img_url}' is {size} bytes (recommended maximum is {IMAGE_MAX_BYTES} bytes)."
                        ),
                        "Compress the image, resize it to display dimensions, or convert to WebP/AVIF.",
                        Some(img_url),
                        3,
                    )
                    .with_meta("sizeBytes", size.to_string())
                    .with_meta("foundOn", preview),
                );
            }
        }

        Ok(issues)
    }
}

fn collect_unique_images(pages: &[PageData]) -> HashMap<Url, Vec<Url>> {
    let mut sources_by_image: HashMap<Url, Vec<Url>> = HashMap::new();
    let Ok(img_selector) = Selector::parse("img[src]") else {
        return sources_by_image;
    };

    for page in pages {
        if !(200..300).contains(&page.status) {
            continue;
        }
        let Some(html) = page.html.as_deref() else {
            continue;
        };

        let document = Html::parse_document(html);
        for img in document.select(&img_selector) {
            let Some(raw_src) = img.value().attr("src") else {
                continue;
            };
            let Some(resolved) = resolve_link(&page.final_url, raw_src) else {
                continue;
            };

            let entry = sources_by_image.entry(resolved).or_default();
            if !entry.contains(&page.url) {
                entry.push(page.url.clone());
            }
        }
    }

    sources_by_image
}

async fn probe_image_size(client: &Client, url: &Url) -> Option<u64> {
    let head_resp = client.head(url.clone()).send().await;
    match head_resp {
        Ok(resp) => {
            let code = resp.status().as_u16();
            if matches!(code, 400 | 403 | 405 | 501) {
                return fetch_size_via_get(client, url).await;
            }
            if !resp.status().is_success() {
                return None;
            }
            if let Some(len) = parse_content_length(resp.headers()) {
                return Some(len);
            }
            fetch_size_via_get(client, url).await
        }
        Err(_) => None,
    }
}

fn parse_content_length(headers: &header::HeaderMap) -> Option<u64> {
    headers
        .get(header::CONTENT_LENGTH)
        .and_then(|val| val.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
}

async fn fetch_size_via_get(client: &Client, url: &Url) -> Option<u64> {
    let resp = client.get(url.clone()).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    Some(bytes.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::CrawlConfig;
    use chrono::Utc;
    use std::net::SocketAddr;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn make_page(url_str: &str, html: Option<&str>, status: u16) -> PageData {
        let url = Url::parse(url_str).unwrap();
        let body = html.map(str::to_string);
        let len = body.as_ref().map_or(0, String::len);
        PageData {
            url: url.clone(),
            final_url: url,
            status,
            content_type: Some("text/html".to_string()),
            html: body,
            response_time_ms: 10,
            content_length_bytes: len,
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
    fn detects_missing_alt_empty_alt_and_missing_dimensions() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let html = r#"<html><body>
            <img src="/a.png" width="100" height="100">
            <img src="/b.png" alt="   " width="100">
            <img src="/c.png" alt="Valid alt">
            <img src="/d.png" alt="Valid" width="" height="50">
        </body></html>"#;
        let pages = vec![make_page("https://example.com/page", Some(html), 200)];
        let ctx = make_ctx(&root, &pages, &cfg);

        let issues = ImagesAltCheck.check_page(&pages[0], &ctx);

        let missing_alt = issues
            .iter()
            .find(|i| i.code == "IMAGE_ALT_MISSING")
            .unwrap();
        assert_eq!(missing_alt.severity, Severity::Medium);
        assert_eq!(missing_alt.impact_weight, 3);
        assert_eq!(
            missing_alt.metadata.get("src").map(String::as_str),
            Some("/a.png")
        );

        let empty_alt = issues.iter().find(|i| i.code == "IMAGE_ALT_EMPTY").unwrap();
        assert_eq!(empty_alt.severity, Severity::Info);
        assert_eq!(empty_alt.impact_weight, 0);
        assert_eq!(
            empty_alt.metadata.get("src").map(String::as_str),
            Some("/b.png")
        );

        let no_dims: Vec<_> = issues
            .iter()
            .filter(|i| i.code == "IMAGE_NO_DIMENSIONS")
            .collect();
        assert_eq!(no_dims.len(), 3);
        assert!(no_dims
            .iter()
            .all(|i| i.severity == Severity::Medium && i.impact_weight == 2));
    }

    #[test]
    fn clean_img_and_non_2xx_pages_emit_no_issues() {
        let root = Url::parse("https://example.com/").unwrap();
        let cfg = CrawlConfig::default();
        let clean_html = r#"<html><body>
            <img src="/hero.webp" alt="Product hero" width="800" height="600">
        </body></html>"#;
        let bad_html = r#"<html><body><img src="/bad.png"></body></html>"#;

        let pages = vec![
            make_page("https://example.com/clean", Some(clean_html), 200),
            make_page("https://example.com/not-found", Some(bad_html), 404),
        ];
        let ctx = make_ctx(&root, &pages, &cfg);

        assert!(ImagesAltCheck.check_page(&pages[0], &ctx).is_empty());
        assert!(ImagesAltCheck.check_page(&pages[1], &ctx).is_empty());
    }

    async fn spawn_image_server() -> (SocketAddr, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let Ok(n) = socket.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let mut parts = req.lines().next().unwrap_or("").split_whitespace();
                    let method = parts.next().unwrap_or("GET");
                    let path = parts.next().unwrap_or("/");

                    match path {
                        "/large.png" => {
                            let body_len = 200 * 1024 + 1;
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {body_len}\r\nConnection: close\r\n\r\n"
                            );
                            let _ = socket.write_all(resp.as_bytes()).await;
                            if method != "HEAD" {
                                let payload = vec![b'a'; body_len];
                                let _ = socket.write_all(&payload).await;
                            }
                        }
                        "/small.png" => {
                            let body_len = 200 * 1024;
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {body_len}\r\nConnection: close\r\n\r\n"
                            );
                            let _ = socket.write_all(resp.as_bytes()).await;
                            if method != "HEAD" {
                                let payload = vec![b'b'; body_len];
                                let _ = socket.write_all(&payload).await;
                            }
                        }
                        "/head-405-large.png" if method == "HEAD" => {
                            let resp = "HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                            let _ = socket.write_all(resp.as_bytes()).await;
                        }
                        "/head-405-large.png" => {
                            let body_len = 205 * 1024;
                            let resp = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {body_len}\r\nConnection: close\r\n\r\n"
                            );
                            let _ = socket.write_all(resp.as_bytes()).await;
                            let payload = vec![b'c'; body_len];
                            let _ = socket.write_all(&payload).await;
                        }
                        _ => {
                            let resp =
                                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                            let _ = socket.write_all(resp.as_bytes()).await;
                        }
                    }
                });
            }
        });

        (addr, handle)
    }

    #[tokio::test]
    async fn probes_image_sizes_and_respects_cancellation() {
        let (addr, server_handle) = spawn_image_server().await;
        let html = r#"<html><body>
            <img src="/large.png" alt="large" width="100" height="100">
            <img src="/small.png" alt="small" width="100" height="100">
            <img src="/head-405-large.png" alt="fallback" width="100" height="100">
        </body></html>"#;

        let page_url = format!("http://{addr}/gallery");
        let page = make_page(&page_url, Some(html), 200);

        let checker = ImageSizeChecker::new(5, "AlphaSEO-Test/0.1").unwrap();
        let issues = checker
            .check(std::slice::from_ref(&page), CancellationToken::new())
            .await
            .unwrap();

        assert_eq!(issues.len(), 2);
        assert!(issues.iter().all(|i| {
            i.code == "IMAGE_TOO_LARGE"
                && i.severity == Severity::Medium
                && i.category == IssueCategory::Performance
                && i.impact_weight == 3
        }));

        let large_issue = issues
            .iter()
            .find(|i| {
                i.url
                    .as_ref()
                    .is_some_and(|u| u.path() == "/large.png")
            })
            .unwrap();
        assert_eq!(
            large_issue.metadata.get("sizeBytes").map(String::as_str),
            Some((200 * 1024 + 1).to_string().as_str())
        );
        assert_eq!(
            large_issue.metadata.get("foundOn").map(String::as_str),
            Some(page_url.as_str())
        );

        let fallback_issue = issues
            .iter()
            .find(|i| {
                i.url
                    .as_ref()
                    .is_some_and(|u| u.path() == "/head-405-large.png")
            })
            .unwrap();
        assert_eq!(
            fallback_issue.metadata.get("sizeBytes").map(String::as_str),
            Some((205 * 1024).to_string().as_str())
        );

        let token = CancellationToken::new();
        token.cancel();
        let err = checker.check(&[page], token).await.unwrap_err();
        assert!(matches!(err, AlphaError::ScanCancelled));

        server_handle.abort();
    }
}
