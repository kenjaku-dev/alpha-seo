use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use alpha_seo_lib::crawler::Crawler;
use alpha_seo_lib::error::AlphaError;
use alpha_seo_lib::models::CrawlConfig;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use url::Url;

async fn spawn_test_server() -> (SocketAddr, tokio::task::JoinHandle<()>) {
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
                let path = req
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/");

                let (status_line, content_type, extra_headers, body) = match path {
                    "/robots.txt" => (
                        "HTTP/1.1 200 OK",
                        "text/plain",
                        String::new(),
                        format!(
                            "User-agent: *\nDisallow: /private\nSitemap: http://{}/sitemap.xml\n",
                            addr
                        ),
                    ),
                    "/sitemap.xml" => (
                        "HTTP/1.1 200 OK",
                        "application/xml",
                        String::new(),
                        format!(
                            r#"<?xml version="1.0" encoding="UTF-8"?>
                            <urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
                                <url><loc>http://{}/from-sitemap</loc></url>
                            </urlset>"#,
                            addr
                        ),
                    ),
                    "/" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        r#"<!doctype html><html><body>
                            <a href="/about">About</a>
                            <a href="/private">Private</a>
                            <a href="https://external.example/page">External</a>
                        </body></html>"#
                            .to_string(),
                    ),
                    "/about" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        r#"<!doctype html><html><body><a href="/deep">Deep</a></body></html>"#
                            .to_string(),
                    ),
                    "/deep" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        r#"<!doctype html><html><body><a href="/too-deep">Too Deep</a></body></html>"#
                            .to_string(),
                    ),
                    "/too-deep" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        "<!doctype html><html><body>Too deep</body></html>".to_string(),
                    ),
                    "/from-sitemap" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        "<!doctype html><html><body>From sitemap</body></html>".to_string(),
                    ),
                    "/private" => (
                        "HTTP/1.1 200 OK",
                        "text/html; charset=utf-8",
                        String::new(),
                        "<!doctype html><html><body>Secret</body></html>".to_string(),
                    ),
                    "/redirect-start" => (
                        "HTTP/1.1 302 Found",
                        "text/plain",
                        format!("Location: http://{}/about\r\n", addr),
                        String::new(),
                    ),
                    _ => (
                        "HTTP/1.1 404 Not Found",
                        "text/plain",
                        String::new(),
                        "Not Found".to_string(),
                    ),
                };

                let response = format!(
                    "{status_line}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{extra_headers}Connection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });

    (addr, handle)
}

#[tokio::test]
async fn crawl_respects_robots_depth_sitemap_and_host_bounds() {
    let (addr, server_handle) = spawn_test_server().await;
    let root = Url::parse(&format!("http://{}/", addr)).unwrap();

    let config = CrawlConfig {
        max_pages: 20,
        max_depth: 2,
        respect_robots_txt: true,
        use_sitemap: true,
        concurrency: 2,
        ..CrawlConfig::default()
    };

    let crawler = Crawler::new(config).unwrap();
    let progress_calls = Arc::new(AtomicUsize::new(0));
    let progress_counter = Arc::clone(&progress_calls);

    let result = crawler
        .crawl(&root, CancellationToken::new(), move |_| {
            progress_counter.fetch_add(1, Ordering::SeqCst);
        })
        .await
        .unwrap();

    let visited_paths: HashSet<String> = result
        .pages
        .iter()
        .map(|p| p.url.path().to_string())
        .collect();

    assert!(visited_paths.contains("/"));
    assert!(visited_paths.contains("/about"));
    assert!(visited_paths.contains("/deep"));
    assert!(visited_paths.contains("/from-sitemap"));
    assert!(!visited_paths.contains("/private"));
    assert!(!visited_paths.contains("/too-deep"));
    assert_eq!(progress_calls.load(Ordering::SeqCst), result.pages.len());
    assert!(result.robots_txt.is_some());
    assert_eq!(result.sitemap_urls.len(), 1);

    server_handle.abort();
}

#[tokio::test]
async fn crawl_enforces_max_pages_cap() {
    let (addr, server_handle) = spawn_test_server().await;
    let root = Url::parse(&format!("http://{}/", addr)).unwrap();

    let config = CrawlConfig {
        max_pages: 2,
        max_depth: 5,
        concurrency: 4,
        ..CrawlConfig::default()
    };

    let crawler = Crawler::new(config).unwrap();
    let result = crawler
        .crawl(&root, CancellationToken::new(), |_| {})
        .await
        .unwrap();

    assert!(result.pages.len() <= 2);
    server_handle.abort();
}

#[tokio::test]
async fn crawl_tracks_redirects_accurately() {
    let (addr, server_handle) = spawn_test_server().await;
    let start = Url::parse(&format!("http://{}/redirect-start", addr)).unwrap();

    let config = CrawlConfig {
        max_pages: 1,
        max_depth: 0,
        use_sitemap: false,
        respect_robots_txt: false,
        ..CrawlConfig::default()
    };

    let crawler = Crawler::new(config).unwrap();
    let result = crawler
        .crawl(&start, CancellationToken::new(), |_| {})
        .await
        .unwrap();

    assert_eq!(result.pages.len(), 1);
    let page = &result.pages[0];
    assert_eq!(page.redirect_count, 1);
    assert_eq!(page.final_url.path(), "/about");
    assert_eq!(page.status, 200);

    server_handle.abort();
}

#[tokio::test]
async fn crawl_aborts_when_cancelled() {
    let (addr, server_handle) = spawn_test_server().await;
    let root = Url::parse(&format!("http://{}/", addr)).unwrap();

    let crawler = Crawler::new(CrawlConfig::default()).unwrap();
    let token = CancellationToken::new();
    token.cancel();

    let err = crawler.crawl(&root, token, |_| {}).await.unwrap_err();
    assert!(matches!(err, AlphaError::ScanCancelled));

    server_handle.abort();
}
