#!/usr/bin/env sh
# Checks that npm consumers can bundle the package. This is the one part of the test suite
# that needs Node, because it tests npm bundlers (Vite 7 and webpack 5).
#
#   1. tests/e2e-bundlers/build.mjs builds a tiny app with each bundler from the packed
#      tarball (target/npm/rustaco-<version>.tgz, written by ./scripts/pack-web.sh, which
#      uses `npm pack`) and checks that the language modules and .wasm files are in the build.
#   2. tests/e2e-rs/tests/bundler.rs opens each built app in Chromium and checks that it
#      highlights, loads no missing file and logs no warning.
#
# Needs node, npm, web/pkg (./scripts/build-web.sh) and Chromium (./scripts/e2e-browsers.sh).
set -e
cd "$(dirname "$0")/.."

[ -f web/pkg/rustaco_web.js ] || { echo "web/pkg is missing: run ./scripts/build-web.sh first" >&2; exit 1; }
if [ -z "$RUSTACO_CHROMIUM" ]; then
  E2E_BROWSERS=chromium ./scripts/e2e-browsers.sh
fi

out=$(pwd)/target/e2e-bundled
(cd tests/e2e-bundlers && npm ci && node build.mjs "$out")
cd tests/e2e-rs
RUSTACO_BUNDLED_APPS=$out cargo test --test bundler -- --ignored --test-threads=1
