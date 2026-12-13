#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MANIFEST="$ROOT_DIR/src-tauri/Cargo.toml"

# Use fast Linux linkers (mold > lld) when paired with clang to drastically cut link time & RAM.
if [[ "$(uname -s)" == "Linux" ]] && command -v clang >/dev/null 2>&1; then
  if command -v mold >/dev/null 2>&1; then
    export RUSTFLAGS="${RUSTFLAGS:-} -C linker=clang -C link-arg=-fuse-ld=mold"
  elif command -v lld >/dev/null 2>&1; then
    export RUSTFLAGS="${RUSTFLAGS:-} -C linker=clang -C link-arg=-fuse-ld=lld"
  fi
fi

# Cap parallel rustc jobs to 2 on <= 9 GiB RAM systems to avoid swap thrashing.
if [[ -z "${CARGO_BUILD_JOBS:-}" ]] && [[ -r /proc/meminfo ]]; then
  mem_kb=$(awk '/MemTotal:/ {print $2}' /proc/meminfo)
  if [[ -n "$mem_kb" ]] && (( mem_kb <= 9437184 )); then
    export CARGO_BUILD_JOBS=2
  fi
fi

cmd="${1:-test}"
shift || true

case "$cmd" in
  test)
    exec cargo test --manifest-path "$MANIFEST" "$@"
    ;;
  clippy)
    exec cargo clippy --manifest-path "$MANIFEST" --all-targets -- -D warnings "$@"
    ;;
  dev)
    cd "$ROOT_DIR"
    exec ./node_modules/.bin/tauri dev "$@"
    ;;
  build-release)
    cd "$ROOT_DIR"
    ./node_modules/.bin/vite build
    if [[ " $* " == *" --bundle "* ]]; then
      exec ./node_modules/.bin/tauri build
    else
      exec ./node_modules/.bin/tauri build --no-bundle "$@"
    fi
    ;;
  *)
    echo "Usage: $0 {test|clippy|dev|build-release} [extra args...]" >&2
    exit 2
    ;;
esac
