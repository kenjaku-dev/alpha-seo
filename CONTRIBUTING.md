# Contributing to Alpha SEO

Thank you for helping improve **Alpha SEO**! Please follow these project standards when submitting pull requests.

## Non-Negotiable Project Constraints

1. **Zero AI / ML / Cloud APIs:** Alpha SEO must remain 100% deterministic, offline-capable, and free of paid APIs, LLMs, or external cloud services.
2. **Open-Source Licenses Only:** All Rust and npm dependencies must use permissive open-source licenses (`MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, or `ISC`).
3. **Production Error Handling:** Never use `.unwrap()` or `.expect()` in production Rust code under `src-tauri/src/` (only allowed inside `#[cfg(test)]` and `src-tauri/tests/`). Return `AlphaError` / `Result<T>` cleanly.
4. **Test-Driven Changes:** Every bug fix or new SEO check must include unit tests and, where applicable, an integration test using a local `tokio::net::TcpListener`.

## Adding a New SEO Check

1. Implement `crate::checks::SeoCheck` in a dedicated module under `src-tauri/src/checks/`.
2. Assign canonical `Issue::new(...)` codes, `Severity`, `IssueCategory`, and `impact_weight`.
3. Register the impact weight in `src-tauri/src/report/prioritizer.rs` and register the check in `src-tauri/src/orchestrator.rs`.

## Local Verification Before Opening a PR

```bash
./node_modules/.bin/svelte-check --tsconfig ./tsconfig.json
./node_modules/.bin/vite build
./scripts/fast-cargo.sh test
./scripts/fast-cargo.sh clippy
cargo check --manifest-path "src-tauri/Cargo.toml" --features cwv-browser
```
