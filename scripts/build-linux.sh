#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
OUT_ROOT="$REPO_ROOT/dist-packages/linux"

BUNDLES="deb,rpm,appimage"
SKIP_TESTS=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --bundles)
      BUNDLES="${2:-deb,rpm,appimage}"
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

[[ "$(uname -s)" == "Linux" ]] || { echo "Linux build requires a Linux host." >&2; exit 1; }

if command -v pkg-config >/dev/null 2>&1; then
  if ! pkg-config --exists webkit2gtk-4.1 && ! pkg-config --exists webkit2gtk-4.0; then
    echo "Missing webkit2gtk development package (libwebkit2gtk-4.1-dev)." >&2
    exit 1
  fi
  if ! pkg-config --exists ayatana-appindicator3-0.1 && ! pkg-config --exists appindicator3-0.1; then
    echo "Warning: appindicator3 not found; tray features may require libayatana-appindicator3-dev." >&2
  fi
fi

cd "$REPO_ROOT"

if [[ $SKIP_TESTS -eq 0 ]]; then
  cargo test --workspace
fi

pnpm build
pnpm tauri build --bundles "$BUNDLES"

BUNDLE_BASE="$REPO_ROOT/src-tauri/target/release/bundle"
mkdir -p "$OUT_ROOT"

for ext in deb rpm AppImage; do
  find "$BUNDLE_BASE" -type f -name "*.$ext" -exec cp -f {} "$OUT_ROOT/" \;
done

(
  cd "$OUT_ROOT"
  shopt -s nullglob
  FILES=(*.deb *.rpm *.AppImage)
  if [[ ${#FILES[@]} -gt 0 ]]; then
    sha256sum "${FILES[@]}" > SHA256SUMS.txt
  fi
)

echo "Linux packaging complete -> $OUT_ROOT"
