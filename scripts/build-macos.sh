#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
OUT_ROOT="$REPO_ROOT/dist-packages/macos"

ARCH="universal"
SKIP_TESTS=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch)
      ARCH="${2:-universal}"
      shift 2
      ;;
    --skip-tests)
      SKIP_TESTS=1
      shift
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

[[ "$(uname -s)" == "Darwin" ]] || { echo "macOS build requires Darwin host." >&2; exit 1; }

case "$ARCH" in
  aarch64) TARGET="aarch64-apple-darwin" ;;
  x86_64) TARGET="x86_64-apple-darwin" ;;
  universal) TARGET="universal-apple-darwin" ;;
  *)
    echo "Unsupported --arch: $ARCH (expected aarch64|x86_64|universal)" >&2
    exit 1
    ;;
esac

cd "$REPO_ROOT"

if [[ $SKIP_TESTS -eq 0 ]]; then
  cargo test --workspace
fi

pnpm build
pnpm tauri build --target "$TARGET" --bundles app,dmg

BUNDLE_BASE="$REPO_ROOT/src-tauri/target/$TARGET/release/bundle"
mkdir -p "$OUT_ROOT"

if [[ -d "$BUNDLE_BASE/dmg" ]]; then
  find "$BUNDLE_BASE/dmg" -maxdepth 1 -name '*.dmg' -exec cp -f {} "$OUT_ROOT/" \;
fi
if [[ -d "$BUNDLE_BASE/macos" ]]; then
  find "$BUNDLE_BASE/macos" -maxdepth 1 -name '*.app' -exec cp -Rf {} "$OUT_ROOT/" \;
fi

if [[ -n "${APPLE_ID:-}" && -n "${APPLE_PASSWORD:-}" && -n "${APPLE_TEAM_ID:-}" ]]; then
  for dmg in "$OUT_ROOT"/*.dmg; do
    [[ -f "$dmg" ]] || continue
    xcrun notarytool submit "$dmg" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" --wait
    xcrun stapler staple "$dmg"
  done
fi

(
  cd "$OUT_ROOT"
  shopt -s nullglob
  FILES=(*.dmg)
  if [[ ${#FILES[@]} -gt 0 ]]; then
    shasum -a 256 "${FILES[@]}" > SHA256SUMS.txt
  fi
)

echo "macOS packaging complete -> $OUT_ROOT"
