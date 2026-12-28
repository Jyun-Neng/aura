#!/bin/bash
# Builds the Mac app: checks the tools, installs the packages, and builds the
# pages, the server and the app. Run it again after the code changes.
set -euo pipefail
cd "$(dirname "$0")"

missing=0
need() {
  echo "- $1" >&2
  missing=1
}

# at_least 1.93 1.100.1: is the second version the first one or newer?
at_least() {
  local want_major want_minor major minor
  IFS=. read -r want_major want_minor <<<"$1"
  IFS=. read -r major minor _ <<<"$2"
  ((major > want_major || (major == want_major && minor >= want_minor)))
}

if [[ $(uname) != Darwin ]]; then
  echo "The app only builds on a Mac. Elsewhere, start AURA with cargo run: see README.md." >&2
  exit 1
fi

xcode-select -p >/dev/null 2>&1 || need "Apple's command line tools: run xcode-select --install"

rust=$(cargo --version 2>/dev/null | cut -d' ' -f2) || true
if [[ -z $rust ]]; then
  need "Rust 1.93 or newer: https://rustup.rs (then open a new terminal)"
elif ! at_least 1.93 "$rust"; then
  need "Rust 1.93 or newer, this is $rust: run rustup update"
fi

node=$(node --version 2>/dev/null) || true
node=${node#v}
if [[ -z $node ]]; then
  need "Node.js 24: https://nodejs.org"
elif ! at_least 22.12 "$node" || [[ $node == 23.* ]]; then
  need "Node.js 22.12 or newer, but not 23, this is $node: https://nodejs.org"
fi

if ((missing)); then
  echo "Install these first, then run this script again." >&2
  exit 1
fi

app="$PWD/target/release/bundle/macos/Aura.app"
if pgrep -f "$app/" >/dev/null; then
  echo "AURA is open from the build folder. Quit it, then run this script again." >&2
  exit 1
fi

echo "Installing the packages for the pages..."
(cd ../client && npm ci --no-audit --no-fund)

echo "Building the app. The first time takes a few minutes..."
npx --yes @tauri-apps/cli@2 build

echo
echo "Done: $app"
echo "Drag it to Applications, or try it with: open \"$app\""
