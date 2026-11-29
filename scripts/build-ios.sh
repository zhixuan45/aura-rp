#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
OUT_ROOT="$REPO_ROOT/dist-packages/ios"

[[ "$(uname -s)" == "Darwin" ]] || { echo "iOS build requires macOS + Xcode." >&2; exit 1; }
command -v xcodebuild >/dev/null 2>&1 || { echo "xcodebuild is required for iOS packaging." >&2; exit 1; }

cd "$REPO_ROOT"

if [[ ! -d "$REPO_ROOT/src-tauri/gen/ios" ]]; then
  pnpm tauri ios init
fi

pnpm tauri ios build

mkdir -p "$OUT_ROOT"
IPA_BASE="$REPO_ROOT/src-tauri/gen/ios/build"
FOUND=0
while IFS= read -r -d '' file; do
  cp -f "$file" "$OUT_ROOT/"
  FOUND=1
done < <(find "$IPA_BASE" -type f -name '*.ipa' -print0 2>/dev/null || true)

if [[ $FOUND -eq 1 ]]; then
  (
    cd "$OUT_ROOT"
    shopt -s nullglob
    FILES=(*.ipa)
    if [[ ${#FILES[@]} -gt 0 ]]; then
      shasum -a 256 "${FILES[@]}" > SHA256SUMS.txt
    fi
  )
fi

echo "iOS packaging complete -> $OUT_ROOT"
