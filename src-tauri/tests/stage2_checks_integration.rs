use std::collections::HashSet;
use std::net::SocketAddr;

use alpha_seo_lib::models::CrawlConfig;
use alpha_seo_lib::orchestrator::run_audit;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use url::Url;

const FIXTURE_MISSING_TITLE: &str = include_str!("fixtures/missing_title.html");
const FIXTURE_DUPLICATE_HEADINGS: &str = include_str!("fixtures/duplicate_headings.html");
const FIXTURE_LONG_META: &str = include_str!("fixtures/long_meta_and_links.html");

async fn spawn_fixture_server() -> (SocketAddr, tokio::task::JoinHandle<()>) {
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

                let (status_line, content_type, extra_headers, body) = match path {
                    "/robots.txt" => (
                        "HTTP/1.1 200 OK",
                        "text/plain",
                        String::new(),
                        format!("User-agent: *\nAllow: /\nSitemap: http://{}/sitemap.xml\n", addr),
                    ),
                    "/sitemap.xml" => (
                        "HTTP/1.1 200 OK",
                        "application/xml",
                        String::new(),
                        format!(
                            r#"<?xml version="1.0" encoding="UTF-8"?>
                            <urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
                                <url><loc>http://{}/</loc></url>
                            </urlset>"#,
                            addr
                        ),
                    ),
                    "/" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        FIXTURE_MISSING_TITLE.to_string(),
                    ),
                    "/duplicate-page" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        FIXTURE_DUPLICATE_HEADINGS.to_string(),
                    ),
                    "/long-meta" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        FIXTURE_LONG_META.to_string(),
                    ),
                    "/broken-404" => (
                        "HTTP/1.1 404 Not Found",
                        "text/plain",
                        String::new(),
                        "Not Found".to_string(),
                    ),
                    "/broken-410" => (
                        "HTTP/1.1 410 Gone",
                        "text/plain",
                        String::new(),
                        "Gone".to_string(),
                    ),
                    "/server-error" => (
                        "HTTP/1.1 500 Internal Server Error",
                        "text/plain",
                        String::new(),
                        "Server Error".to_string(),
                    ),
                    "/redirect-1" => (
                        "HTTP/1.1 302 Found",
                        "text/plain",
                        format!("Location: http://{}/redirect-2\r\n", addr),
                        String::new(),
                    ),
                    "/redirect-2" => (
                        "HTTP/1.1 302 Found",
                        "text/plain",
                        format!("Location: http://{}/redirect-3\r\n", addr),
                        String::new(),
                    ),
                    "/redirect-3" => (
                        "HTTP/1.1 302 Found",
                        "text/plain",
                        format!("Location: http://{}/redirect-4\r\n", addr),
                        String::new(),
                    ),
                    "/redirect-4" => (
                        "HTTP/1.1 302 Found",
                        "text/plain",
                        format!("Location: http://{}/redirect-final\r\n", addr),
                        String::new(),
                    ),
                    "/redirect-final" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        r#"<!doctype html><html><head><title>Redirect Destination Page Title Here</title><meta name="description" content="This destination page has a valid unique meta description exceeding seventy characters cleanly."></head><body><h1>Destination</h1></body></html>"#.to_string(),
                    ),
                    _ => (
                        "HTTP/1.1 404 Not Found",
                        "text/plain",
                        String::new(),
                        "Not Found".to_string(),
                    ),
                };

                let resp_body = if method == "HEAD" { "" } else { &body };
                let resp = format!(
                    "{status_line}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{extra_headers}Connection: close\r\n\r\n{resp_body}",
                    body.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
            });
        }
    });

    (addr, handle)
}

#[tokio::test]
async fn stage2_audit_detects_all_core_check_issues_from_fixtures() {
    let (addr, server_handle) = spawn_fixture_server().await;
    let root = Url::parse(&format!("http://{}/", addr)).unwrap();

    let config = CrawlConfig {
        max_pages: 25,
        max_depth: 5,
        concurrency: 3,
        ..CrawlConfig::default()
    };

    let report = run_audit(
        "test-scan".to_string(),
        &root,
        config,
        CancellationToken::new(),
        |_| {},
    )
    .await
    .unwrap();

    let codes: HashSet<&str> = report.issues.iter().map(|i| i.code.as_str()).collect();
    for expected in [
        "TITLE_MISSING",
        "TITLE_DUPLICATE",
        "META_DESCRIPTION_MISSING",
        "META_DESCRIPTION_TOO_SHORT",
        "META_DESCRIPTION_TOO_LONG",
        "H1_MISSING",
        "H1_MULTIPLE",
        "HEADING_SKIP",
        "HEADING_EMPTY",
        "HEADING_TOO_LONG",
        "HEADING_STRUCTURE_REPORT",
        "BROKEN_INTERNAL_LINK",
        "SERVER_ERROR_LINK",
        "REDIRECT_CHAIN_TOO_LONG",
        "SITEMAP_URL_COUNT",
    ] {
        assert!(
            codes.contains(expected),
            "Expected issue code '{expected}' in {codes:?}"
        );
    }

    assert_eq!(report.summary.total_issues, report.issues.len());
    let counted = report.summary.critical_count
        + report.summary.high_count
        + report.summary.medium_count
        + report.summary.low_count
        + report.summary.info_count;
    assert_eq!(counted, report.summary.total_issues);

    server_handle.abort();
}
