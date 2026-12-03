#!/usr/bin/env sh
# The browser tests (tests/e2e-rs): Chromium and Firefox, no Node.
#
#   ./scripts/e2e.sh                 every test, then the @perf tests alone
#   ./scripts/e2e.sh <filter>...     only tests whose name contains a filter, for example
#                                    `./scripts/e2e.sh editing::drag` or `./scripts/e2e.sh firefox`
#
# Needs web/pkg (./scripts/build-web.sh) and the two browsers: ./scripts/e2e-browsers.sh
# downloads them into target/e2e-browsers/ (run here when they are missing), or set
# RUSTACO_CHROMIUM and RUSTACO_FIREFOX to executables. E2E_THREADS sets how many tests run
# at once (default 4; each test starts its own browser). RUSTACO_E2E_NO_SANDBOX=1 passes
# --no-sandbox to Chromium, which a container running as root needs.
# The bundler tests need Node by nature and are run by ./scripts/e2e-bundlers.sh instead.
set -e
cd "$(dirname "$0")/.."

[ -f web/pkg/rustaco_web.js ] || { echo "web/pkg is missing: run ./scripts/build-web.sh first" >&2; exit 1; }
if [ -z "$RUSTACO_CHROMIUM" ] || [ -z "$RUSTACO_FIREFOX" ]; then
  ./scripts/e2e-browsers.sh
fi

threads=${E2E_THREADS:-4}
cd tests/e2e-rs
if [ $# -gt 0 ]; then
  exec cargo test --no-fail-fast -- --test-threads="$threads" "$@"
fi
status=0
# The timing tests run alone: they measure milliseconds and fail under parallel load.
cargo test --no-fail-fast -- --test-threads="$threads" --skip perf_ || status=1
cargo test --no-fail-fast -- --test-threads=1 perf_ || status=1
exit $status
