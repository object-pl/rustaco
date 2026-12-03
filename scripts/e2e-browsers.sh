#!/usr/bin/env sh
# Downloads the browsers the end-to-end tests drive into target/e2e-browsers/:
# Chrome for Testing (chrome/) and Firefox (firefox/), Linux x86-64 builds.
# Needs curl, unzip, tar and xz; no Node. Skips what is already there.
# `E2E_BROWSERS=chromium` or `E2E_BROWSERS=firefox` fetches one of them. The tests also
# accept browsers from elsewhere: RUSTACO_CHROMIUM and RUSTACO_FIREFOX name the executables.
set -e
cd "$(dirname "$0")/.."
dir=target/e2e-browsers
want=${E2E_BROWSERS:-"chromium firefox"}
mkdir -p "$dir"

for browser in $want; do
  case $browser in
    chromium)
      [ -x "$dir/chrome/chrome" ] && { echo "chrome: already in $dir/chrome"; continue; }
      url=$(curl -fsSL https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions-with-downloads.json \
        | grep -o 'https://[^"]*/linux64/chrome-linux64\.zip' | head -n 1)
      [ -n "$url" ] || { echo "no Chrome for Testing download found" >&2; exit 1; }
      echo "chrome: $url"
      curl -fsSL "$url" -o "$dir/chrome.zip"
      rm -rf "$dir/chrome-linux64" "$dir/chrome"
      unzip -q "$dir/chrome.zip" -d "$dir"
      mv "$dir/chrome-linux64" "$dir/chrome"
      rm "$dir/chrome.zip"
      ;;
    firefox)
      [ -x "$dir/firefox/firefox" ] && { echo "firefox: already in $dir/firefox"; continue; }
      echo "firefox: latest release"
      curl -fsSL "https://download.mozilla.org/?product=firefox-latest-ssl&os=linux64&lang=en-US" -o "$dir/firefox.tar.xz"
      rm -rf "$dir/firefox"
      tar -xJf "$dir/firefox.tar.xz" -C "$dir"
      rm "$dir/firefox.tar.xz"
      ;;
    *) echo "unknown browser: $browser" >&2; exit 1 ;;
  esac
done
"$dir/chrome/chrome" --version 2>/dev/null || true
"$dir/firefox/firefox" --version 2>/dev/null || true
