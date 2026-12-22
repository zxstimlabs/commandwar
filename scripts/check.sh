#!/usr/bin/env bash
# Runs every check CI runs, plus the War Pack check, so you can run them before
# you push.
#
#   scripts/check.sh            everything
#   scripts/check.sh --no-web   skip the web build (no wasm-pack, Bun or Node needed)
set -euo pipefail
cd "$(dirname "$0")/.."

web=true
for arg in "$@"; do
  case "$arg" in
    --no-web) web=false ;;
    -h | --help) sed -n '2,6p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "unknown option $arg; try --help" >&2; exit 2 ;;
  esac
done

step() { printf '\n==> %s\n' "$1"; }

step "Formatting"
cargo fmt --all --check
step "Clippy"
cargo clippy --workspace --all-targets -- -D warnings
step "Tests"
cargo test --workspace --release
step "War Packs"
cargo run -q --release -p cw-cli -- --check
step "TypeScript types match the Rust definitions"
cargo test -q -p warsim --features ts --lib export_typescript
if ! git diff --quiet -- web/src/generated; then
  git diff --stat -- web/src/generated
  echo "The generated types changed: review them and commit web/src/generated." >&2
  exit 1
fi
if $web; then
  step "Web build"
  (cd web && bun run build)
fi
printf '\nAll checks passed.\n'
