#!/usr/bin/env sh
# Every check CI runs, runnable locally. `--e2e` adds the browser tests (Chromium and Firefox,
# no Node; the bundler check that needs Node is ./scripts/e2e-bundlers.sh).
set -e
cd "$(dirname "$0")/.."

echo "== format"
cargo fmt --all --check
cargo fmt --manifest-path tests/e2e-rs/Cargo.toml --check

echo "== clippy (native)"
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --manifest-path tests/e2e-rs/Cargo.toml --all-targets -- -D warnings

echo "== clippy (wasm)"
. ./scripts/wasm-env.sh
cargo clippy -p rustaco-web --target wasm32-unknown-unknown -- -D warnings
cargo clippy -p rustaco-syntax-wasm --features rust --target wasm32-unknown-unknown -- -D warnings
cargo clippy -p rustaco-syntax-wasm --features textmate --target wasm32-unknown-unknown -- -D warnings

echo "== tests"
cargo test --workspace

echo "== docs"
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

echo "== licenses and advisories"
cargo deny check
cargo deny --manifest-path tests/e2e-rs/Cargo.toml --config deny.toml check

echo "== wasm build and size budget"
./scripts/build-web.sh
./scripts/check-size.sh

if [ "$1" = "--e2e" ]; then
  echo "== browser tests"
  ./scripts/e2e.sh
fi
