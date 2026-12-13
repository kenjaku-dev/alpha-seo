use std::net::SocketAddr;
use std::time::{SystemTime, UNIX_EPOCH};

use alpha_seo_lib::models::{CrawlConfig, ExportFormat, SeoReport};
use alpha_seo_lib::orchestrator::run_audit;
use alpha_seo_lib::report::export_to_file;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use url::Url;

async fn spawn_report_server() -> (SocketAddr, tokio::task::JoinHandle<()>) {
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

                let (status_line, content_type, body) = match path {
                    "/robots.txt" => (
                        "HTTP/1.1 200 OK",
                        "text/plain",
                        format!("User-agent: *\nAllow: /\nSitemap: http://{}/sitemap.xml\n", addr),
                    ),
                    "/sitemap.xml" => (
                        "HTTP/1.1 200 OK",
                        "application/xml",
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
                        r#"<!doctype html><html><head></head><body>
                            <p>Page missing title, meta description, canonical, and H1.</p>
                            <a href="/missing-404">Broken</a>
                        </body></html>"#
                            .to_string(),
                    ),
                    _ => (
                        "HTTP/1.1 404 Not Found",
                        "text/plain",
                        "Not Found".to_string(),
                    ),
                };

                let resp_body = if method == "HEAD" { "" } else { &body };
                let resp = format!(
                    "{status_line}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    body.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
            });
        }
    });

    (addr, handle)
}

#[tokio::test]
async fn stage4_audit_aggregates_prioritizes_and_exports_all_three_formats() {
    let (addr, server_handle) = spawn_report_server().await;
    let root = Url::parse(&format!("http://{}/", addr)).unwrap();

    let report = run_audit(
        "stage4-export-scan".to_string(),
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

    assert!(!report.summary.top_issues.is_empty());
    assert!(report.summary.top_issues.len() <= 5);
    assert!(report.summary.health_score <= 100);
    assert!(report.issues.windows(2).all(|w| w[0].priority_score >= w[1].priority_score));

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("alpha_seo_stage4_{nonce}"));

    let html_path = dir.join("report.html");
    let md_path = dir.join("report.md");
    let json_path = dir.join("report.json");

    export_to_file(&report, ExportFormat::Html, &html_path).unwrap();
    export_to_file(&report, ExportFormat::Markdown, &md_path).unwrap();
    export_to_file(&report, ExportFormat::Json, &json_path).unwrap();

    let html_content = std::fs::read_to_string(&html_path).unwrap();
    assert!(html_content.contains("<!doctype html>"));
    assert!(html_content.contains("@media print"));
    assert!(html_content.contains("TITLE_MISSING"));

    let md_content = std::fs::read_to_string(&md_path).unwrap();
    assert!(md_content.contains("# Alpha SEO Audit Report"));
    assert!(md_content.contains("## Executive Summary"));

    let json_content = std::fs::read_to_string(&json_path).unwrap();
    let round_trip: SeoReport = serde_json::from_str(&json_content).unwrap();
    assert_eq!(round_trip.scan_id, report.scan_id);
    assert_eq!(round_trip.summary.total_issues, report.summary.total_issues);

    let _ = std::fs::remove_dir_all(&dir);
    server_handle.abort();
}
