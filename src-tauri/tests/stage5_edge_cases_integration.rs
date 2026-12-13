use std::collections::HashSet;
use std::net::SocketAddr;
use std::time::Duration;

use alpha_seo_lib::error::AlphaError;
use alpha_seo_lib::models::{CrawlConfig, ExportFormat};
use alpha_seo_lib::orchestrator::run_audit;
use alpha_seo_lib::report::export_to_string;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use url::Url;

#[derive(Clone, Copy)]
enum ServerMode {
    MissingRobotsAndSitemap,
    MalformedSitemap,
    Head405AndLoop,
    ArabicUnicode,
    SlowMidCrawl,
}

async fn spawn_edge_server(mode: ServerMode) -> (SocketAddr, tokio::task::JoinHandle<()>) {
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

                let (status_line, content_type, extra_headers, body) = match (mode, path) {
                    (ServerMode::MissingRobotsAndSitemap, "/robots.txt")
                    | (ServerMode::MissingRobotsAndSitemap, "/sitemap.xml") => (
                        "HTTP/1.1 404 Not Found",
                        "text/plain",
                        String::new(),
                        "Not Found".to_string(),
                    ),
                    (ServerMode::MissingRobotsAndSitemap, "/") => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        format!(
                            r#"<!doctype html><html><head>
                                <title>Clean Root Page Title For Missing Robots Test</title>
                                <meta name="description" content="Valid meta description exceeding seventy characters so only ROBOTS_MISSING and SITEMAP_MISSING are verified cleanly.">
                                <link rel="canonical" href="http://{addr}/">
                            </head><body><h1>Home</h1><a href="/page-2">Page 2</a></body></html>"#
                        ),
                    ),
                    (ServerMode::MissingRobotsAndSitemap, "/page-2") => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        format!(
                            r#"<!doctype html><html><head>
                                <title>Second Page Title For Missing Robots Test</title>
                                <meta name="description" content="Second page valid meta description exceeding seventy characters cleanly during crawl test.">
                                <link rel="canonical" href="http://{addr}/page-2">
                            </head><body><h1>Page Two</h1><a href="/">Home</a></body></html>"#
                        ),
                    ),

                    (ServerMode::MalformedSitemap, "/robots.txt") => (
                        "HTTP/1.1 200 OK",
                        "text/plain",
                        String::new(),
                        format!("User-agent: *\nAllow: /\nSitemap: http://{addr}/sitemap.xml\n"),
                    ),
                    (ServerMode::MalformedSitemap, "/sitemap.xml") => (
                        "HTTP/1.1 200 OK",
                        "application/xml",
                        String::new(),
                        "<urlset><url><loc>unclosed".to_string(),
                    ),
                    (ServerMode::MalformedSitemap, "/") => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        "<!doctype html><html><body><h1>Malformed Sitemap Site</h1></body></html>"
                            .to_string(),
                    ),

                    (ServerMode::Head405AndLoop, "/robots.txt") => (
                        "HTTP/1.1 200 OK",
                        "text/plain",
                        String::new(),
                        "User-agent: *\nAllow: /\n".to_string(),
                    ),
                    (ServerMode::Head405AndLoop, "/sitemap.xml") => (
                        "HTTP/1.1 404 Not Found",
                        "text/plain",
                        String::new(),
                        String::new(),
                    ),
                    (ServerMode::Head405AndLoop, "/") => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        r#"<!doctype html><html><head><title>Head 405 and Infinite Loop Root Page Title</title><meta name="description" content="Root page linking to a HEAD-rejecting endpoint and an infinite redirect loop for verification."></head><body><h1>Root</h1><a href="/head-only-get">GET Only</a><a href="/loop-a">Loop</a></body></html>"#.to_string(),
                    ),
                    (ServerMode::Head405AndLoop, "/head-only-get") if method == "HEAD" => (
                        "HTTP/1.1 405 Method Not Allowed",
                        "text/plain",
                        String::new(),
                        String::new(),
                    ),
                    (ServerMode::Head405AndLoop, "/head-only-get") => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        "<!doctype html><html><body><h1>GET OK</h1></body></html>".to_string(),
                    ),
                    (ServerMode::Head405AndLoop, "/loop-a") => (
                        "HTTP/1.1 302 Found",
                        "text/plain",
                        format!("Location: http://{addr}/loop-b\r\n"),
                        String::new(),
                    ),
                    (ServerMode::Head405AndLoop, "/loop-b") => (
                        "HTTP/1.1 302 Found",
                        "text/plain",
                        format!("Location: http://{addr}/loop-a\r\n"),
                        String::new(),
                    ),

                    (ServerMode::ArabicUnicode, "/robots.txt") => (
                        "HTTP/1.1 200 OK",
                        "text/plain",
                        String::new(),
                        "User-agent: *\nAllow: /\n".to_string(),
                    ),
                    (ServerMode::ArabicUnicode, "/sitemap.xml") => (
                        "HTTP/1.1 404 Not Found",
                        "text/plain",
                        String::new(),
                        String::new(),
                    ),
                    (ServerMode::ArabicUnicode, "/") => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        format!(
                            r#"<!doctype html><html lang="ar"><head>
                                <meta charset="utf-8">
                                <title>دليل تحسين محركات البحث للمواقع العربية الحديثة</title>
                                <meta name="description" content="مقال شامل يشرح خطوات تحسين محركات البحث التقنية وفحص الروابط والعناوين والبيانات المنظمة بدقة عالية.">
                                <link rel="canonical" href="http://{addr}/">
                            </head><body>
                                <h1>تحسين محركات البحث التقني</h1>
                                <h2>بنية العناوين والمحتوى العربي</h2>
                                <p>أداة ألفا سيو تفحص الصفحات العربية محليا بالكامل دون أي ذكاء اصطناعي أو واجهات خارجية مدفوعة.</p>
                            </body></html>"#
                        ),
                    ),

                    (ServerMode::SlowMidCrawl, "/robots.txt") => (
                        "HTTP/1.1 200 OK",
                        "text/plain",
                        String::new(),
                        "User-agent: *\nAllow: /\n".to_string(),
                    ),
                    (ServerMode::SlowMidCrawl, "/sitemap.xml") => (
                        "HTTP/1.1 404 Not Found",
                        "text/plain",
                        String::new(),
                        String::new(),
                    ),
                    (ServerMode::SlowMidCrawl, "/") => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        r#"<!doctype html><html><body><h1>Start</h1><a href="/slow-page">Slow</a></body></html>"#.to_string(),
                    ),
                    (ServerMode::SlowMidCrawl, "/slow-page") => {
                        tokio::time::sleep(Duration::from_secs(3)).await;
                        (
                            "HTTP/1.1 200 OK",
                            "text/html; charset=utf-8",
                            String::new(),
                            "<!doctype html><html><body><h1>Slow</h1></body></html>".to_string(),
                        )
                    }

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
async fn handles_missing_robots_and_missing_sitemap_gracefully() {
    let (addr, server_handle) = spawn_edge_server(ServerMode::MissingRobotsAndSitemap).await;
    let root = Url::parse(&format!("http://{}/", addr)).unwrap();

    let report = run_audit(
        "edge-missing-robots".to_string(),
        &root,
        CrawlConfig::default(),
        CancellationToken::new(),
        |_| {},
    )
    .await
    .unwrap();

    let codes: HashSet<&str> = report.issues.iter().map(|i| i.code.as_str()).collect();
    assert!(codes.contains("ROBOTS_MISSING"));
    assert!(codes.contains("SITEMAP_MISSING"));
    assert_eq!(report.pages.len(), 2);

    server_handle.abort();
}

#[tokio::test]
async fn handles_malformed_sitemap_xml_gracefully() {
    let (addr, server_handle) = spawn_edge_server(ServerMode::MalformedSitemap).await;
    let root = Url::parse(&format!("http://{}/", addr)).unwrap();

    let report = run_audit(
        "edge-bad-sitemap".to_string(),
        &root,
        CrawlConfig::default(),
        CancellationToken::new(),
        |_| {},
    )
    .await
    .unwrap();

    assert!(report.issues.iter().any(|i| i.code == "SITEMAP_INVALID_XML"));
    server_handle.abort();
}

#[tokio::test]
async fn handles_head_405_fallback_and_infinite_redirect_loop() {
    let (addr, server_handle) = spawn_edge_server(ServerMode::Head405AndLoop).await;
    let root = Url::parse(&format!("http://{}/", addr)).unwrap();

    let report = run_audit(
        "edge-head-loop".to_string(),
        &root,
        CrawlConfig {
            max_pages: 10,
            max_depth: 2,
            ..CrawlConfig::default()
        },
        CancellationToken::new(),
        |_| {},
    )
    .await
    .unwrap();

    let broken_head_only = report
        .issues
        .iter()
        .any(|i| i.code == "BROKEN_INTERNAL_LINK" && i.url.as_ref().is_some_and(|u| u.path() == "/head-only-get"));
    assert!(!broken_head_only, "405 HEAD should fall back cleanly to 200 GET");

    assert!(
        report.issues.iter().any(|i| i.code == "REDIRECT_CHAIN_TOO_LONG"),
        "Infinite loop should terminate cleanly and report REDIRECT_CHAIN_TOO_LONG"
    );

    server_handle.abort();
}

#[tokio::test]
async fn handles_arabic_unicode_content_and_exports_cleanly() {
    let (addr, server_handle) = spawn_edge_server(ServerMode::ArabicUnicode).await;
    let root = Url::parse(&format!("http://{}/", addr)).unwrap();

    let report = run_audit(
        "edge-arabic".to_string(),
        &root,
        CrawlConfig::default(),
        CancellationToken::new(),
        |_| {},
    )
    .await
    .unwrap();

    assert!(!report.issues.iter().any(|i| {
        matches!(
            i.code.as_str(),
            "TITLE_MISSING" | "TITLE_TOO_SHORT" | "TITLE_TOO_LONG" | "META_DESCRIPTION_MISSING" | "META_DESCRIPTION_TOO_SHORT"
        )
    }));

    let wc = report
        .issues
        .iter()
        .find(|i| i.code == "WORD_COUNT")
        .and_then(|i| i.metadata.get("wordCount"))
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    assert!(wc >= 15);

    let html = export_to_string(&report, ExportFormat::Html).unwrap();
    let md = export_to_string(&report, ExportFormat::Markdown).unwrap();
    let json = export_to_string(&report, ExportFormat::Json).unwrap();
    assert!(html.contains("<!doctype html>"));
    assert!(md.contains("# Alpha SEO Audit Report"));
    assert!(json.contains("edge-arabic"));

    server_handle.abort();
}

#[tokio::test]
async fn handles_mid_crawl_cancellation_cleanly() {
    let (addr, server_handle) = spawn_edge_server(ServerMode::SlowMidCrawl).await;
    let root = Url::parse(&format!("http://{}/", addr)).unwrap();
    let token = CancellationToken::new();
    let cancel_trigger = token.clone();

    let err = run_audit(
        "edge-cancel".to_string(),
        &root,
        CrawlConfig {
            max_pages: 10,
            max_depth: 2,
            concurrency: 1,
            ..CrawlConfig::default()
        },
        token,
        move |progress| {
            if progress.crawled >= 1 {
                cancel_trigger.cancel();
            }
        },
    )
    .await
    .unwrap_err();

    assert!(matches!(err, AlphaError::ScanCancelled));
    server_handle.abort();
}
