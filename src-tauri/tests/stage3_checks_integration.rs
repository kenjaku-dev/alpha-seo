use std::collections::HashSet;
use std::net::SocketAddr;

use alpha_seo_lib::models::CrawlConfig;
use alpha_seo_lib::orchestrator::run_audit;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use url::Url;

async fn spawn_stage3_server() -> (SocketAddr, tokio::task::JoinHandle<()>) {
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

                let shared_dup_body = "<p>Shared duplicate text across two separate pages for deterministic SHA256 hashing verification.</p>";

                let (status_line, content_type, body): (&str, &str, Vec<u8>) = match path {
                    "/robots.txt" => (
                        "HTTP/1.1 200 OK",
                        "text/plain",
                        format!("User-agent: *\nAllow: /\nSitemap: http://{}/sitemap.xml\n", addr)
                            .into_bytes(),
                    ),
                    "/sitemap.xml" => (
                        "HTTP/1.1 200 OK",
                        "application/xml",
                        format!(
                            r#"<?xml version="1.0" encoding="UTF-8"?>
                            <urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
                                <url><loc>http://{}/</loc></url>
                                <url><loc>http://{}/orphan</loc></url>
                            </urlset>"#,
                            addr, addr
                        )
                        .into_bytes(),
                    ),
                    "/" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        r#"<!doctype html><html><head>
                            <title>Alpha SEO Stage Three Audit Home Page</title>
                            <meta name="description" content="Home page exercising missing structured data, missing canonical, duplicate content, image checks, and internal link graph.">
                        </head><body>
                            <h1>Stage Three Root</h1>
                            <p>Shared duplicate text across two separate pages for deterministic SHA256 hashing verification.</p>
                            <img src="/huge.png">
                            <a href="/dup-copy">Dup</a>
                            <a href="/dup-copy-2">Dup 2</a>
                            <a href="/invalid-sd">Invalid SD</a>
                            <a href="/bad-canonicals">Bad Canonicals</a>
                            <a href="/heavy">Heavy</a>
                            <a href="/d1">Depth 1</a>
                        </body></html>"#
                            .as_bytes()
                            .to_vec(),
                    ),
                    "/dup-copy" | "/dup-copy-2" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        format!(
                            r#"<!doctype html><html><head>
                            <title>Duplicate Copy With Valid Organization Schema</title>
                            <meta name="description" content="This page has duplicate visible copy, valid Organization JSON-LD, empty alt image, and zero outgoing links.">
                            <link rel="canonical" href="http://{addr}{path}">
                            <script type="application/ld+json">{{"@context":"https://schema.org","@type":"Organization","name":"Alpha SEO","url":"http://{addr}/"}}</script>
                        </head><body>
                            <h1>Stage Three Root</h1>
                            {shared_dup_body}
                            <img src="/small.png" alt="" width="100" height="50">
                        </body></html>"#
                        )
                        .into_bytes(),
                    ),
                    "/invalid-sd" => {
                        let filler: String = (0..45).map(|i| format!("term{i}")).collect::<Vec<_>>().join(" ");
                        let stuffed = "alpha ".repeat(15);
                        (
                            "HTTP/1.1 200 OK",
                            "text/html; charset=utf-8",
                            format!(
                                r#"<!doctype html><html><head>
                                <title>Invalid Structured Data and Keyword Stuffing</title>
                                <meta name="description" content="Tests invalid JSON-LD, missing Article required fields, external canonical, and keyword stuffing detection.">
                                <link rel="canonical" href="https://external.example/canonical">
                                <script type="application/ld+json">{{ invalid json</script>
                                <script type="application/ld+json">{{"@context":"https://schema.org","@type":"Article","headline":"Incomplete Article"}}</script>
                            </head><body>
                                <h1>Structured Data Test</h1>
                                <p>{stuffed} {filler}</p>
                            </body></html>"#
                            )
                            .into_bytes(),
                        )
                    }
                    "/bad-canonicals" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        format!(
                            r#"<!doctype html><html><head>
                            <title>Multiple and Mismatched Canonicals Test Page</title>
                            <meta name="description" content="Tests MULTIPLE_CANONICALS and CANONICAL_MISMATCH on a page with two canonical link elements.">
                            <link rel="canonical" href="http://{addr}/other-1">
                            <link rel="canonical" href="http://{addr}/other-2">
                        </head><body><h1>Bad Canonicals</h1></body></html>"#
                        )
                        .into_bytes(),
                    ),
                    "/heavy" => {
                        let imgs = r#"<img src="/small.png" alt="ok" width="10" height="10">"#.repeat(105);
                        let padding = "word ".repeat(110_000); // > 500 KB HTML
                        (
                            "HTTP/1.1 200 OK",
                            "text/html; charset=utf-8",
                            format!(
                                r#"<!doctype html><html><head>
                                <title>Heavy HTML Page Exceeding Five Hundred KB</title>
                                <meta name="description" content="Tests PAGE_SIZE_LARGE over 500 KB and TOO_MANY_REQUESTS over 100 static subresources cleanly.">
                                <link rel="canonical" href="http://{addr}/heavy">
                            </head><body><h1>Heavy Page</h1>{imgs}<p>{padding}</p></body></html>"#
                            )
                            .into_bytes(),
                        )
                    }
                    "/orphan" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        format!(
                            r#"<!doctype html><html><head>
                            <title>Orphan Page Discovered Only via Sitemap XML</title>
                            <meta name="description" content="Orphan page with zero incoming internal links from any other crawled HTML page on the site.">
                            <link rel="canonical" href="http://{addr}/orphan">
                        </head><body><h1>Orphan</h1></body></html>"#
                        )
                        .into_bytes(),
                    ),
                    "/d1" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        format!(r#"<!doctype html><html><head><title>Depth One Navigation Page Title For Testing</title><meta name="description" content="Depth one page linking sequentially down to depth five to exercise DEEP_PAGE in internal link graph analysis."><link rel="canonical" href="http://{addr}/d1"></head><body><h1>D1</h1><a href="/d2">Next</a></body></html>"#).into_bytes(),
                    ),
                    "/d2" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        format!(r#"<!doctype html><html><head><title>Depth Two Navigation Page Title For Testing</title><meta name="description" content="Depth two page linking sequentially down to depth five to exercise DEEP_PAGE in internal link graph analysis."><link rel="canonical" href="http://{addr}/d2"></head><body><h1>D2</h1><a href="/d3">Next</a></body></html>"#).into_bytes(),
                    ),
                    "/d3" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        format!(r#"<!doctype html><html><head><title>Depth Three Navigation Page Title For Test</title><meta name="description" content="Depth three page linking sequentially down to depth five to exercise DEEP_PAGE in internal link graph analysis."><link rel="canonical" href="http://{addr}/d3"></head><body><h1>D3</h1><a href="/d4">Next</a></body></html>"#).into_bytes(),
                    ),
                    "/d4" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        format!(r#"<!doctype html><html><head><title>Depth Four Navigation Page Title For Testing</title><meta name="description" content="Depth four page linking sequentially down to depth five to exercise DEEP_PAGE in internal link graph analysis."><link rel="canonical" href="http://{addr}/d4"></head><body><h1>D4</h1><a href="/d5">Next</a></body></html>"#).into_bytes(),
                    ),
                    "/d5" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        format!(r#"<!doctype html><html><head><title>Depth Five Deep Page Title For Testing Check</title><meta name="description" content="Depth five page sitting more than four clicks from the root page to trigger DEEP_PAGE during internal link analysis."><link rel="canonical" href="http://{addr}/d5"></head><body><h1>D5</h1></body></html>"#).into_bytes(),
                    ),
                    "/huge.png" => ("HTTP/1.1 200 OK", "image/png", vec![0x89u8; 220 * 1024]),
                    "/small.png" => ("HTTP/1.1 200 OK", "image/png", vec![0x89u8; 1024]),
                    _ => ("HTTP/1.1 404 Not Found", "text/plain", b"Not Found".to_vec()),
                };

                let header = format!(
                    "{status_line}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(header.as_bytes()).await;
                if method != "HEAD" {
                    let _ = socket.write_all(&body).await;
                }
            });
        }
    });

    (addr, handle)
}

#[tokio::test]
async fn stage3_audit_runs_all_advanced_checks_on_local_site() {
    let (addr, server_handle) = spawn_stage3_server().await;
    let root = Url::parse(&format!("http://{}/", addr)).unwrap();

    let config = CrawlConfig {
        max_pages: 30,
        max_depth: 6,
        concurrency: 4,
        enable_performance_check: false,
        ..CrawlConfig::default()
    };

    let report = run_audit(
        "stage3-test".to_string(),
        &root,
        config,
        CancellationToken::new(),
        |_| {},
    )
    .await
    .unwrap();

    let codes: HashSet<&str> = report.issues.iter().map(|i| i.code.as_str()).collect();
    for expected in [
        // Structured Data
        "NO_STRUCTURED_DATA",
        "INVALID_JSON_LD",
        "MISSING_REQUIRED_FIELD",
        "SCHEMA_TYPES_FOUND",
        // Content Analysis
        "THIN_CONTENT",
        "DUPLICATE_CONTENT",
        "KEYWORD_STUFFING",
        "WORD_COUNT",
        "TOP_KEYWORDS",
        "READING_TIME",
        // Internal Links
        "ORPHAN_PAGE",
        "LOW_INTERNAL_LINKS",
        "DEEP_PAGE",
        "NO_OUTGOING_LINKS",
        "MOST_LINKED_PAGES",
        "LINK_DEPTH_DISTRIBUTION",
        // Canonicals
        "CANONICAL_MISSING",
        "CANONICAL_MISMATCH",
        "CANONICAL_EXTERNAL",
        "MULTIPLE_CANONICALS",
        // Images
        "IMAGE_ALT_MISSING",
        "IMAGE_ALT_EMPTY",
        "IMAGE_NO_DIMENSIONS",
        "IMAGE_TOO_LARGE",
        // Performance
        "TTFB_MS",
        "PAGE_SIZE_LARGE",
        "TOO_MANY_REQUESTS",
    ] {
        assert!(
            codes.contains(expected),
            "Expected issue code '{expected}' in {codes:?}"
        );
    }

    assert_eq!(report.summary.total_issues, report.issues.len());
    server_handle.abort();
}

#[tokio::test]
async fn stage3_cwv_flag_handles_missing_chromium_gracefully() {
    let (addr, server_handle) = spawn_stage3_server().await;
    let root = Url::parse(&format!("http://{}/", addr)).unwrap();

    let config = CrawlConfig {
        max_pages: 1,
        max_depth: 0,
        use_sitemap: false,
        enable_performance_check: true,
        ..CrawlConfig::default()
    };

    let report = run_audit(
        "stage3-cwv-test".to_string(),
        &root,
        config,
        CancellationToken::new(),
        |_| {},
    )
    .await
    .unwrap();

    let codes: HashSet<&str> = report.issues.iter().map(|i| i.code.as_str()).collect();
    assert!(
        codes.contains("CWV_BROWSER_UNAVAILABLE") || codes.contains("TTFB_MS"),
        "Expected graceful CWV fallback or browser metrics, got {codes:?}"
    );

    server_handle.abort();
}
