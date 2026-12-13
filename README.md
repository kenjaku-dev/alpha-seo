<div align="center">

<img src="src-tauri/icons/app-icon.svg" alt="Alpha SEO Logo" width="108" height="108" />

# Alpha SEO

**Fast, local-first, 100% deterministic desktop SEO auditor built with Tauri v2, Rust, and Svelte 5.**

[![CI & Release Build](https://github.com/kenjaku-dev/alpha-seo/actions/workflows/build.yml/badge.svg)](https://github.com/kenjaku-dev/alpha-seo/actions/workflows/build.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-10b981.svg)](LICENSE)
[![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white)](https://v2.tauri.app/)
[![Rust](https://img.shields.io/badge/Backend-Rust-dea584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Svelte 5](https://img.shields.io/badge/Frontend-Svelte%205-FF3E00?logo=svelte&logoColor=white)](https://svelte.dev/)
[![Zero AI](https://img.shields.io/badge/AI%20%2F%20Cloud%20APIs-None%20(100%25%20Local)-0f172a)](CONTRIBUTING.md)

[Overview](#overview) · [Audit Modules](#audit-modules) · [Architecture](#architecture) · [Getting Started](#getting-started) · [Low-RAM Builds](#low-ram--fast-build-optimization) · [Project Structure](#project-structure) · [Contributing](#contributing)

</div>

---

## Overview

**Alpha SEO** is an open-source desktop application that crawls websites, runs **10 deterministic technical, on-page, structural, and performance SEO checks**, prioritizes issues by real impact, and exports clean **HTML**, **Markdown**, and **JSON** reports—all directly from your machine.

### Core Design Principles

| Principle | What It Means in Practice |
| :--- | :--- |
| **100% Local & Deterministic** | No LLMs, no machine learning black boxes, no paid SEO APIs (PageSpeed, Ahrefs, Semrush, Moz), and no cloud accounts. Every rule is reproducible Rust logic. |
| **Privacy & Offline Capable** | Zero telemetry or background network calls. Once installed, Alpha SEO only communicates with the target site you explicitly scan. |
| **Permissive Open Source** | Every Rust crate and npm dependency uses permissive open-source licensing (`MIT`, `Apache-2.0`, `BSD`, or `ISC`). |
| **Lightweight & Resource-Friendly** | Built with **Tauri v2 + Rust + Svelte 5** (plus `rustls-tls`, eliminating OpenSSL system friction) and pre-tuned low-RAM build profiles. |

---

## Audit Modules

Alpha SEO pairs a configurable site crawler with **10 specialized audit modules** and a unified **Prioritization & Export Engine**:

| # | Module | Source | Key Checks & Diagnostics |
| :-: | :--- | :--- | :--- |
| **1** | **Web Crawler** | `crawler/` | Depth- and page-capped BFS crawl (`max_pages`, `max_depth`), RFC-compliant `robots.txt` rules, automatic `sitemap.xml` seeding, HTTP redirect tracking, and live progress events. |
| **2** | **Title & Meta** | `checks/title_meta.rs` | Missing, short (`< 30` chars), long (`> 60` chars), and duplicate `<title>` tags; missing, short (`< 70`), long (`> 160`), and duplicate `<meta name="description">` using Unicode scalar character counting. |
| **3** | **Headings Structure** | `checks/headings.rs` | Missing `<h1>`, multiple `<h1>` elements, skipped heading hierarchy levels (e.g., `H1 -> H3`), empty headings, long headings (`> 70` chars), and full per-page heading outline reports. |
| **4** | **Broken Links** | `checks/broken_links.rs` | Deduplicated parallel link checks (`HEAD` with automatic `GET` fallback) across internal and optional external links: `404`/`410`, `5xx` server errors, timeouts, and long redirect chains (`> 3` hops). |
| **5** | **Robots & Sitemap** | `checks/robots_sitemap.rs` | Missing `/robots.txt`, blanket `Disallow: /`, CSS/JS blocking rules, missing or malformed `sitemap.xml`, empty sitemaps, and discovered URL counts. |
| **6** | **Structured Data** | `checks/structured_data.rs` | Extracts `<script type="application/ld+json">`, validates JSON syntax, verifies required Schema.org fields (`Article`, `Product`, `Organization`, `BreadcrumbList`, `FAQPage`), including `@graph` nodes. |
| **7** | **Performance & CWV** | `checks/performance.rs` | Measures server TTFB, HTML payload size (`> 500 KB`), and embedded asset request estimates (`> 100`), plus optional headless local Chromium **Core Web Vitals** (`LCP`, `CLS`, `INP`) via `--features cwv-browser`. |
| **8** | **Content Analysis** | `checks/content_analysis.rs` | Thin content (`< 300` words), exact duplicate text detection via `SHA-256` digests, keyword stuffing (`> 5%` term frequency), word counts, top-10 keywords, and estimated reading time (supports Unicode/Arabic scripts). |
| **9** | **Internal Link Graph** | `checks/internal_links.rs` | Builds a directed internal link graph to flag orphan pages (`0` inbound links), low-link pages (`< 2`), deep pages (`> 4` clicks from root), dead-end pages (`0` outgoing links), plus depth distribution and top linked targets. |
| **10** | **Canonicals & Images** | `checks/canonicals.rs`<br>`checks/images_alt.rs` | Missing, mismatched, cross-domain, or multiple `<link rel="canonical">` tags; missing or empty `alt` attributes, missing `width`/`height` dimensions (CLS risk), and oversized images (`> 200 KB`). |
| **+** | **Report & Prioritizer** | `report/` | Ranks every finding with `priority = severity_weight × impact_weight`, computes a normalized site Health Score, extracts the Top 5 critical fixes, and exports **printable Dark-Mode HTML**, **Git-friendly Markdown**, and **structured JSON**. |

---

## Architecture

```
+-------------------------------------------------------------------+
|                  Frontend UI (Svelte 5 + TypeScript)              |
|  - ScanForm (URL, crawl limits, optional CWV & external checks)   |
|  - ProgressBar (real-time URL feed, crawled counter, cancel)      |
|  - ReportView (Health Score, severity summary, category filters)  |
|  - ExportBar (native Save As dialog for HTML / Markdown / JSON)   |
+---------------------------------+---------------------------------+
                                  | Tauri v2 IPC (invoke / listen)
+---------------------------------v---------------------------------+
|                   Rust Orchestrator (orchestrator.rs)             |
|                                                                   |
|  1. BFS Crawler (reqwest + rustls-tls + robots.txt + sitemap.xml) |
|  2. CPU Audit Pipeline (rayon parallel execution over PageData)   |
|  3. Async Network Probes (broken links + image byte size checks)  |
|  4. Optional Local Headless Chromium CWV (chromiumoxide)           |
|  5. Aggregator & Prioritizer -> HTML (Askama) / Markdown / JSON   |
+-------------------------------------------------------------------+
```

---

## Tech Stack

| Layer | Technologies |
| :--- | :--- |
| **Desktop Shell** | [Tauri v2](https://v2.tauri.app/) (`tauri-plugin-dialog`, `tauri-plugin-opener`) |
| **Backend** | Rust 2021, `tokio`, `rayon`, `reqwest` (`rustls-tls`), `scraper`, `quick-xml`, `serde`, `serde_json`, `sha2`, `url`, `chrono`, `thiserror`, `tracing`, `askama` |
| **Optional CWV Engine** | `chromiumoxide` (behind the optional `cwv-browser` Cargo feature; disabled by default) |
| **Frontend** | [Svelte 5](https://svelte.dev/), TypeScript, Vite 6, custom Dark Mode CSS |

---

## Getting Started

### Prerequisites

- **Rust** (`stable` toolchain via [rustup](https://rustup.rs/))
- **Node.js 20+** and **pnpm** (`corepack enable` or `npm i -g pnpm`)
- **Linux system libraries** (Debian/Ubuntu package names shown; install equivalents on Arch/Fedora):
  - `libwebkit2gtk-4.1-dev`
  - `libappindicator3-dev`
  - `librsvg2-dev`
  - `patchelf` (needed only for `.AppImage` bundling)
  - *(Optional, strongly recommended on Linux)* `clang` + `mold` (or `lld`) for much faster Rust linking with lower memory usage

### Installation & Local Development

```bash
# 1. Clone the repository
git clone https://github.com/kenjaku-dev/alpha-seo.git
cd alpha-seo

# 2. Install frontend dependencies
pnpm install

# 3. Launch the desktop app in development mode
pnpm run dev:fast
```

> [!NOTE]
> Opening `http://localhost:1420` directly in a web browser renders the UI in safe read-only preview mode (since Tauri's desktop IPC bridge is only injected inside the native desktop window). Always use `pnpm run dev:fast` or the compiled binary to run real scans.

### Building & Installing Locally

```bash
# Build a fast stripped release binary (build/release output in src-tauri/target/release/alpha-seo)
pnpm run build:fast

# Optional (Linux): Install binary + FreeDesktop icon into ~/.local/bin and ~/.local/share/applications
pnpm run install:desktop

# Build platform installers (.AppImage / .deb / .dmg / .msi)
./scripts/fast-cargo.sh build-release --bundle
```

---

## Low-RAM & Fast Build Optimization

To keep local compilation smooth even on laptops with modest RAM (`<= 8–9 GiB`), Alpha SEO includes preconfigured optimization profiles:

- **[`scripts/fast-cargo.sh`](scripts/fast-cargo.sh)**:
  - Automatically pairs `clang` with `mold` (or `lld`) on Linux to drastically cut linker RAM spikes and link times.
  - Detects `/proc/meminfo` and caps `CARGO_BUILD_JOBS=2` automatically when total RAM is `<= 9 GiB` to prevent swap thrashing.
- **[`src-tauri/Cargo.toml`](src-tauri/Cargo.toml)**:
  - `[profile.dev]` keeps line-table debuginfo for the app (`debug = "line-tables-only"`) while stripping dependency debug symbols (`debug = 0`).
  - `[profile.release]` produces a compact, stripped binary (`opt-level = "s"`, `lto = "thin"`, `codegen-units = 4`, `strip = "symbols"`, `panic = "abort"`).

---

## Optional Core Web Vitals (`cwv-browser`)

Core Web Vitals measurement via local headless Chromium (`chromiumoxide`) is gated behind the `cwv-browser` Cargo feature so default builds stay lightweight and quick.

To compile with headless Chromium support enabled:

```bash
cargo build --manifest-path "src-tauri/Cargo.toml" --features cwv-browser
```

When enabled at compile time and checked in the UI (**Enable Performance Check**), Alpha SEO drives your local Chromium/Chrome installation without any external APIs to measure **LCP**, **CLS**, and **INP**. If no local Chromium binary is present, audits fall back gracefully with an informational diagnostic instead of failing.

---

## Testing & Verification

Every check module includes unit tests alongside multi-stage local integration suites (using real `tokio::net::TcpListener` HTTP servers and sample fixtures in [`src-tauri/tests/fixtures/`](src-tauri/tests/fixtures/)):

```bash
# Frontend TypeScript & Svelte typechecking
./node_modules/.bin/svelte-check --tsconfig ./tsconfig.json

# Frontend production bundle
./node_modules/.bin/vite build

# Rust unit & integration test suite (fast, low-RAM profile)
./scripts/fast-cargo.sh test

# Strict Clippy lints (-D warnings)
./scripts/fast-cargo.sh clippy

# Verify optional cwv-browser feature compilation
cargo check --manifest-path "src-tauri/Cargo.toml" --features cwv-browser
```

Automated CI checks and cross-platform release builds (`.AppImage`, `.deb`, `.dmg`, `.msi`) are configured in [`.github/workflows/build.yml`](.github/workflows/build.yml).

---

## Project Structure

```text
alpha-seo/
├── .github/workflows/
│   └── build.yml                       # CI verification & cross-platform release bundles
├── public/
│   └── favicon.svg                     # Browser/UI SVG icon
├── scripts/
│   ├── fast-cargo.sh                   # Low-RAM + mold/lld Cargo/Tauri wrapper
│   └── install-desktop-app.sh          # Linux local desktop launcher & icon installer
├── src/                                # Svelte 5 + TypeScript frontend
│   ├── App.svelte
│   ├── main.ts
│   ├── lib/
│   │   ├── api.ts                      # Tauri IPC wrappers + browser preview guard
│   │   ├── stores.ts                   # Reactive scan & report state
│   │   ├── types.ts                    # Shared TypeScript domain types
│   │   └── components/                 # ScanForm, ProgressBar, ReportView, IssueCard, ExportBar
│   └── styles/app.css                  # Dark Mode design system
└── src-tauri/                          # Tauri v2 + Rust backend
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── icons/                          # SVG, PNG, ICO, ICNS desktop & store icons
    ├── templates/report.html           # Printable Askama HTML report template
    ├── src/
    │   ├── lib.rs                      # App setup, window icon, state & command registration
    │   ├── commands.rs                 # start_scan, cancel_scan, get_report, export_report
    │   ├── events.rs                   # scan://started, progress, page_done, completed, error
    │   ├── orchestrator.rs             # Audit lifecycle coordinator (crawler -> rayon -> exports)
    │   ├── crawler/                    # HTTP fetcher, HTML link parser, BFS queue, robots/sitemap
    │   ├── checks/                     # 10 deterministic SEO check modules
    │   ├── report/                     # Aggregator, prioritizer, HTML/Markdown/JSON exporters
    │   ├── models/                     # Config, PageData, Issue, SeoReport
    │   └── utils/                      # URL normalization & Unicode text extraction
    └── tests/                          # Multi-stage local TcpListener integration tests & fixtures
```

---

## Contributing

Contributions that respect the project's **zero-AI, offline-first, permissive open-source, panic-free Rust** rules are very welcome! Please read [`CONTRIBUTING.md`](CONTRIBUTING.md) before opening a pull request.

## License

Licensed under the [MIT License](LICENSE).
