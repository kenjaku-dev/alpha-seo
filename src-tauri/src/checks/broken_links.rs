use std::collections::{HashMap, HashSet};
use std::time::Duration;

use futures::stream::{self, StreamExt};
use reqwest::{header, redirect::Policy, Client};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::error::{AlphaError, Result};
use crate::models::{Issue, IssueCategory, PageData, Severity};
use crate::utils::url_utils::{is_same_host, normalize_url};

const LINK_CHECK_CONCURRENCY: usize = 10;
const MAX_REDIRECT_CHAIN_ALLOWED: u8 = 3;
const MAX_REDIRECT_HOPS_PROBE: u8 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkStatus {
    Ok(u16),
    Broken(u16),
    ServerError(u16),
    Timeout,
    RedirectChainTooLong { hops: u8, final_url: Url },
    ConnectionError(String),
}

#[derive(Debug, Clone, Default)]
pub struct BrokenLinksResult {
    pub statuses: HashMap<Url, LinkStatus>,
    pub issues: Vec<Issue>,
}

#[derive(Debug, Clone)]
pub struct BrokenLinksChecker {
    client: Client,
}

impl BrokenLinksChecker {
    pub fn new(timeout_secs: u64, user_agent: &str) -> Result<Self> {
        let client = Client::builder()
            .use_rustls_tls()
            .timeout(Duration::from_secs(timeout_secs.clamp(1, 120)))
            .user_agent(user_agent)
            .redirect(Policy::none())
            .build()?;

        Ok(Self { client })
    }

    pub async fn check(
        &self,
        root_url: &Url,
        pages: &[PageData],
        check_external: bool,
        cancel: CancellationToken,
    ) -> Result<BrokenLinksResult> {
        if cancel.is_cancelled() {
            return Err(AlphaError::ScanCancelled);
        }

        let normalized_root = normalize_url(root_url);

        // Index already-crawled pages to avoid redundant network probes for internal URLs.
        let mut known_pages: HashMap<Url, LinkStatus> = HashMap::new();
        for page in pages {
            let status = if page.redirect_count > MAX_REDIRECT_CHAIN_ALLOWED {
                LinkStatus::RedirectChainTooLong {
                    hops: page.redirect_count,
                    final_url: page.final_url.clone(),
                }
            } else if page.status == 404 || page.status == 410 {
                LinkStatus::Broken(page.status)
            } else if (500..=599).contains(&page.status) {
                LinkStatus::ServerError(page.status)
            } else {
                LinkStatus::Ok(page.status)
            };
            known_pages.insert(normalize_url(&page.url), status);
        }

        let mut unique_targets: HashSet<Url> = HashSet::new();
        let mut sources_by_target: HashMap<Url, Vec<Url>> = HashMap::new();

        for page in pages {
            for raw_link in &page.outgoing_links {
                let target = normalize_url(raw_link);
                let internal = is_same_host(&normalized_root, &target);
                if !internal && !check_external {
                    continue;
                }
                unique_targets.insert(target.clone());
                let entry = sources_by_target.entry(target).or_default();
                if !entry.contains(&page.url) {
                    entry.push(page.url.clone());
                }
            }
        }

        let mut statuses: HashMap<Url, LinkStatus> = HashMap::new();
        let mut to_probe: Vec<Url> = Vec::new();

        for target in unique_targets {
            if let Some(known) = known_pages.get(&target) {
                statuses.insert(target, known.clone());
            } else {
                to_probe.push(target);
            }
        }

        if !to_probe.is_empty() {
            let client = self.client.clone();
            let probe_stream = stream::iter(to_probe.into_iter().map(move |target| {
                let c = client.clone();
                async move {
                    let status = probe_url(&c, &target).await;
                    (target, status)
                }
            }))
            .buffer_unordered(LINK_CHECK_CONCURRENCY);

            let probed = tokio::select! {
                _ = cancel.cancelled() => return Err(AlphaError::ScanCancelled),
                results = probe_stream.collect::<Vec<_>>() => results,
            };

            for (target, status) in probed {
                statuses.insert(target, status);
            }
        }

        let mut issues = Vec::new();
        for (target, status) in &statuses {
            let sources = sources_by_target
                .get(target)
                .map(|v| v.as_slice())
                .unwrap_or(&[]);
            if let Some(issue) = build_link_issue(&normalized_root, target, status, sources) {
                issues.push(issue);
            }
        }

        Ok(BrokenLinksResult { statuses, issues })
    }
}

async fn probe_url(client: &Client, url: &Url) -> LinkStatus {
    let mut current_url = url.clone();
    let mut hops: u8 = 0;

    loop {
        let head_res = client.head(current_url.clone()).send().await;
        let response = match head_res {
            Ok(resp) => {
                let code = resp.status().as_u16();
                if matches!(code, 400 | 403 | 405 | 501) {
                    match client.get(current_url.clone()).send().await {
                        Ok(get_resp) => get_resp,
                        Err(err) => return map_reqwest_error(err),
                    }
                } else {
                    resp
                }
            }
            Err(err) => return map_reqwest_error(err),
        };

        let status_code = response.status().as_u16();
        if response.status().is_redirection() {
            if let Some(loc) = response.headers().get(header::LOCATION) {
                if let Ok(loc_str) = loc.to_str() {
                    if let Ok(next_url) = current_url.join(loc_str.trim()) {
                        if matches!(next_url.scheme(), "http" | "https") {
                            current_url = normalize_url(&next_url);
                            hops = hops.saturating_add(1);
                            if hops >= MAX_REDIRECT_HOPS_PROBE {
                                return LinkStatus::RedirectChainTooLong {
                                    hops,
                                    final_url: current_url,
                                };
                            }
                            continue;
                        }
                    }
                }
            }
        }

        if hops > MAX_REDIRECT_CHAIN_ALLOWED {
            return LinkStatus::RedirectChainTooLong {
                hops,
                final_url: current_url,
            };
        }

        if status_code == 404 || status_code == 410 {
            return LinkStatus::Broken(status_code);
        }

        if (500..=599).contains(&status_code) {
            return LinkStatus::ServerError(status_code);
        }

        return LinkStatus::Ok(status_code);
    }
}

fn map_reqwest_error(err: reqwest::Error) -> LinkStatus {
    if err.is_timeout() {
        LinkStatus::Timeout
    } else {
        LinkStatus::ConnectionError(err.to_string())
    }
}

fn build_link_issue(
    root_url: &Url,
    target: &Url,
    status: &LinkStatus,
    sources: &[Url],
) -> Option<Issue> {
    let internal = is_same_host(root_url, target);
    let found_on_preview = sources
        .iter()
        .take(5)
        .map(Url::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    let source_count = sources.len().to_string();

    let mut issue = match status {
        LinkStatus::Ok(_) => return None,
        LinkStatus::Broken(code) => {
            if internal {
                Issue::new(
                    "BROKEN_INTERNAL_LINK",
                    Severity::Critical,
                    IssueCategory::Links,
                    "Broken internal link",
                    format!("Internal link '{target}' returned HTTP {code}."),
                    "Update or remove the broken internal link, or restore/redirect the target page.",
                    Some(target.clone()),
                    5,
                )
            } else {
                Issue::new(
                    "BROKEN_EXTERNAL_LINK",
                    Severity::High,
                    IssueCategory::Links,
                    "Broken external link",
                    format!("External link '{target}' returned HTTP {code}."),
                    "Replace the dead external reference with an active URL or remove the link.",
                    Some(target.clone()),
                    3,
                )
            }
            .with_meta("httpStatus", code.to_string())
        }
        LinkStatus::ServerError(code) => Issue::new(
            "SERVER_ERROR_LINK",
            Severity::High,
            IssueCategory::Links,
            "Link returns server error (5xx)",
            format!("Linked URL '{target}' responded with HTTP {code}."),
            "Investigate server errors on the destination endpoint or update the link.",
            Some(target.clone()),
            4,
        )
        .with_meta("httpStatus", code.to_string()),
        LinkStatus::Timeout => Issue::new(
            "TIMEOUT_LINK",
            Severity::Medium,
            IssueCategory::Links,
            "Linked URL timed out",
            format!("Request to '{target}' exceeded the configured timeout."),
            "Verify destination availability and response latency, or remove unreliable links.",
            Some(target.clone()),
            3,
        ),
        LinkStatus::RedirectChainTooLong { hops, final_url } => Issue::new(
            "REDIRECT_CHAIN_TOO_LONG",
            Severity::Medium,
            IssueCategory::Links,
            "Redirect chain too long",
            format!(
                "URL '{target}' redirects {hops} times (limit is {MAX_REDIRECT_CHAIN_ALLOWED}) before reaching '{final_url}'."
            ),
            "Point links directly to the final destination URL to reduce latency and crawl budget waste.",
            Some(target.clone()),
            2,
        )
        .with_meta("hops", hops.to_string())
        .with_meta("finalUrl", final_url.to_string()),
        LinkStatus::ConnectionError(detail) => Issue::new(
            "BROKEN_EXTERNAL_LINK",
            Severity::Medium,
            IssueCategory::Links,
            "Unreachable linked URL",
            format!("Failed to connect to '{target}': {detail}"),
            "Check the URL domain and TLS/network availability, or remove the broken link.",
            Some(target.clone()),
            2,
        ),
    };

    if !found_on_preview.is_empty() {
        issue = issue
            .with_meta("foundOn", found_on_preview)
            .with_meta("sourceCount", source_count);
    }

    Some(issue)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AlphaError;
    use crate::models::Severity;
    use chrono::Utc;
    use std::net::SocketAddr;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_link_server() -> (SocketAddr, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let dedup_hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = Arc::clone(&dedup_hits);

        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let hits = Arc::clone(&hits_clone);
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

                    if path == "/slow" {
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                        return;
                    }

                    if path == "/dedup-404" {
                        hits.fetch_add(1, Ordering::SeqCst);
                    }

                    let (status_line, extra_headers, body) = match path {
                        "/ok" => ("HTTP/1.1 200 OK", String::new(), "ok".to_string()),
                        "/broken-404" | "/dedup-404" => (
                            "HTTP/1.1 404 Not Found",
                            String::new(),
                            "not found".to_string(),
                        ),
                        "/ext-410" => ("HTTP/1.1 410 Gone", String::new(), "gone".to_string()),
                        "/server-500" => (
                            "HTTP/1.1 500 Internal Server Error",
                            String::new(),
                            "err".to_string(),
                        ),
                        "/head-405" if method == "HEAD" => (
                            "HTTP/1.1 405 Method Not Allowed",
                            String::new(),
                            String::new(),
                        ),
                        "/head-405" => ("HTTP/1.1 200 OK", String::new(), "ok".to_string()),
                        "/r1" => (
                            "HTTP/1.1 302 Found",
                            format!("Location: http://{}/r2\r\n", addr),
                            String::new(),
                        ),
                        "/r2" => (
                            "HTTP/1.1 302 Found",
                            format!("Location: http://{}/r3\r\n", addr),
                            String::new(),
                        ),
                        "/r3" => (
                            "HTTP/1.1 302 Found",
                            format!("Location: http://{}/r4\r\n", addr),
                            String::new(),
                        ),
                        "/r4" => (
                            "HTTP/1.1 302 Found",
                            format!("Location: http://{}/ok\r\n", addr),
                            String::new(),
                        ),
                        _ => ("HTTP/1.1 404 Not Found", String::new(), String::new()),
                    };

                    let resp_body = if method == "HEAD" { "" } else { &body };
                    let resp = format!(
                        "{status_line}\r\nContent-Length: {}\r\n{extra_headers}Connection: close\r\n\r\n{resp_body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                });
            }
        });

        (addr, dedup_hits, handle)
    }

    fn make_page(url_str: &str, links: Vec<Url>) -> PageData {
        let url = Url::parse(url_str).unwrap();
        PageData {
            url: url.clone(),
            final_url: url,
            status: 200,
            content_type: Some("text/html".to_string()),
            html: Some("<html></html>".to_string()),
            response_time_ms: 5,
            content_length_bytes: 13,
            redirect_count: 0,
            fetched_at: Utc::now(),
            depth: 0,
            outgoing_links: links,
        }
    }

    #[tokio::test]
    async fn detects_broken_server_error_head_fallback_redirects_timeout_and_dedup() {
        let (addr, dedup_hits, server_handle) = spawn_link_server().await;
        let root = Url::parse(&format!("http://{}/", addr)).unwrap();

        let page1 = make_page(
            &format!("http://{}/", addr),
            vec![
                Url::parse(&format!("http://{}/ok", addr)).unwrap(),
                Url::parse(&format!("http://{}/broken-404", addr)).unwrap(),
                Url::parse(&format!("http://localhost:{}/ext-410", addr.port())).unwrap(),
                Url::parse(&format!("http://{}/server-500", addr)).unwrap(),
                Url::parse(&format!("http://{}/head-405", addr)).unwrap(),
                Url::parse(&format!("http://{}/r1", addr)).unwrap(),
                Url::parse(&format!("http://{}/slow", addr)).unwrap(),
                Url::parse(&format!("http://{}/dedup-404", addr)).unwrap(),
            ],
        );
        let page2 = make_page(
            &format!("http://{}/second", addr),
            vec![Url::parse(&format!("http://{}/dedup-404", addr)).unwrap()],
        );

        let checker = BrokenLinksChecker::new(1, "AlphaSEO-Test/0.1").unwrap();
        let res = checker
            .check(&root, &[page1, page2], true, CancellationToken::new())
            .await
            .unwrap();

        assert_eq!(dedup_hits.load(Ordering::SeqCst), 1);
        assert_eq!(
            res.statuses
                .get(&Url::parse(&format!("http://{}/head-405", addr)).unwrap()),
            Some(&LinkStatus::Ok(200))
        );
        assert_eq!(
            res.statuses
                .get(&Url::parse(&format!("http://{}/slow", addr)).unwrap()),
            Some(&LinkStatus::Timeout)
        );

        assert!(res
            .issues
            .iter()
            .any(|i| i.code == "BROKEN_INTERNAL_LINK" && i.severity == Severity::Critical));
        assert!(res
            .issues
            .iter()
            .any(|i| i.code == "BROKEN_EXTERNAL_LINK" && i.severity == Severity::High));
        assert!(res
            .issues
            .iter()
            .any(|i| i.code == "SERVER_ERROR_LINK" && i.severity == Severity::High));
        assert!(res
            .issues
            .iter()
            .any(|i| i.code == "REDIRECT_CHAIN_TOO_LONG" && i.severity == Severity::Medium));
        assert!(res
            .issues
            .iter()
            .any(|i| i.code == "TIMEOUT_LINK" && i.severity == Severity::Medium));

        server_handle.abort();
    }

    #[tokio::test]
    async fn skips_external_links_when_disabled_and_respects_cancellation() {
        let (addr, _, server_handle) = spawn_link_server().await;
        let root = Url::parse(&format!("http://{}/", addr)).unwrap();
        let ext_url = Url::parse(&format!("http://localhost:{}/ext-410", addr.port())).unwrap();
        let page = make_page(&format!("http://{}/", addr), vec![ext_url.clone()]);

        let checker = BrokenLinksChecker::new(1, "AlphaSEO-Test/0.1").unwrap();
        let res = checker
            .check(&root, std::slice::from_ref(&page), false, CancellationToken::new())
            .await
            .unwrap();
        assert!(!res.statuses.contains_key(&ext_url));
        assert!(res.issues.is_empty());

        let token = CancellationToken::new();
        token.cancel();
        let err = checker.check(&root, &[page], true, token).await.unwrap_err();
        assert!(matches!(err, AlphaError::ScanCancelled));

        server_handle.abort();
    }
}
