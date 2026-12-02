#!/usr/bin/env sh
# Builds the browser editor into web/pkg: the editor module, plus one language module per
# pack (web/pkg/syntax-<pack>/), loaded by the page the first time a language needs it.
# Requires wasm-bindgen-cli matching the crate version, and clang for the C grammars.
# `PACKS="rust json" ./scripts/build-web.sh` limits the language modules built.
set -e
cd "$(dirname "$0")/.."
. ./scripts/wasm-env.sh

PROFILE=wasm-release
OUT=target/wasm32-unknown-unknown/$PROFILE

cargo build --profile $PROFILE -p rustaco-web --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir web/pkg "$OUT/rustaco_web.wasm"

# SQL's tree-sitter grammar compiles to 1.2 MB gzipped; the browser gets SQL colours from
# the TextMate fallback instead, and the desktop build keeps the grammar.
SKIP_PACKS=${SKIP_PACKS:-sql}
# Packs are the features of rustaco-syntax-wasm, except the internal `tree-sitter` flag.
ALL_PACKS=$(sed -n '/^\[features\]/,$ s/^\([a-z-]*\) = \[.*/\1/p' crates/rustaco-syntax-wasm/Cargo.toml \
  | grep -vxF -e tree-sitter $(printf -- '-e %s ' $SKIP_PACKS))
BUILT=${PACKS:-$ALL_PACKS}
for pack in $BUILT; do
  cargo build --profile $PROFILE -p rustaco-syntax-wasm --target wasm32-unknown-unknown --features "$pack"
  wasm-bindgen --target web --no-typescript --out-dir "web/pkg/syntax-$pack" "$OUT/rustaco_syntax_wasm.wasm"
  # Every pack gets the same glue file; a bundler that emits it as an asset would merge them
  # into one and the worker would run one module instance for all packs. A line naming the
  # pack keeps the files distinct (an export, because a minifier drops comments).
  echo "export const languagePack = '$pack';" >> "web/pkg/syntax-$pack/rustaco_syntax_wasm.js"
done
# The pack list for bundlers: literal imports of exactly the packs built above.
./scripts/gen-packs.sh $BUILT

mkdir -p web/pkg/licenses && cp licenses/*.LICENSE licenses/*.NOTICE LICENSE web/pkg/licenses/ && cp THIRD_PARTY.md web/pkg/
ls -l web/pkg/rustaco_web_bg.wasm web/pkg/syntax-*/rustaco_syntax_wasm_bg.wasm
