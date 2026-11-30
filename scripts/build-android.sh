#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
OUT_ROOT="$REPO_ROOT/dist-packages/android"
REQUIRED_TARGETS=("aarch64-linux-android" "armv7-linux-androideabi" "i686-linux-android" "x86_64-linux-android")

FORMAT="apk"
DEBUG_MODE=0
UNIVERSAL=0
AUTO_INSTALL_TARGETS=0
CHECK_ONLY=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --format)
      FORMAT="${2:-apk}"
      shift 2
      ;;
    --debug)
      DEBUG_MODE=1
      shift
      ;;
    --universal)
      UNIVERSAL=1
      shift
      ;;
    --auto-install-targets)
      AUTO_INSTALL_TARGETS=1
      shift
      ;;
    --check-only)
      CHECK_ONLY=1
      shift
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

detect_java_home() {
  if [[ -n "${JAVA_HOME:-}" && -x "$JAVA_HOME/bin/java" ]]; then
    echo "$JAVA_HOME"
    return
  fi
  if [[ "$(uname -s)" == "Darwin" ]]; then
    if command -v /usr/libexec/java_home >/dev/null 2>&1; then
      /usr/libexec/java_home -v 21 2>/dev/null || /usr/libexec/java_home 2>/dev/null || true
      return
    fi
  fi
  for candidate in /usr/lib/jvm/zulu-21* /usr/lib/jvm/java-21* /usr/lib/jvm/java-17*; do
    if [[ -x "$candidate/bin/java" ]]; then
      echo "$candidate"
      return
    fi
  done
}

detect_android_home() {
  for candidate in "${ANDROID_HOME:-}" "${ANDROID_SDK_ROOT:-}" "$HOME/Library/Android/sdk" "$HOME/Android/Sdk"; do
    if [[ -n "$candidate" && -d "$candidate" ]]; then
      echo "$candidate"
      return
    fi
  done
}

detect_ndk_home() {
  local sdk="$1"
  for candidate in "${NDK_HOME:-}" "${ANDROID_NDK_HOME:-}"; do
    if [[ -n "$candidate" && -d "$candidate" ]]; then
      echo "$candidate"
      return
    fi
  done
  if [[ -n "$sdk" && -d "$sdk/ndk" ]]; then
    local latest
    latest="$(ls -1 "$sdk/ndk" | sort -V | tail -n 1 || true)"
    if [[ -n "$latest" && -d "$sdk/ndk/$latest" ]]; then
      echo "$sdk/ndk/$latest"
      return
    fi
  fi
}

JAVA_HOME_VAL="$(detect_java_home || true)"
ANDROID_HOME_VAL="$(detect_android_home || true)"
NDK_HOME_VAL="$(detect_ndk_home "$ANDROID_HOME_VAL" || true)"

echo "=== Mellowlight Android Build Check ==="
echo "JAVA_HOME    : ${JAVA_HOME_VAL:-MISSING}"
echo "ANDROID_HOME : ${ANDROID_HOME_VAL:-MISSING}"
echo "NDK_HOME     : ${NDK_HOME_VAL:-MISSING}"

INSTALLED_TARGETS="$(rustup target list --installed 2>/dev/null || true)"
MISSING_TARGETS=()
for t in "${REQUIRED_TARGETS[@]}"; do
  if echo "$INSTALLED_TARGETS" | grep -qx "$t"; then
    echo "[OK]   Rust target $t"
  else
    echo "[MISS] Rust target $t"
    MISSING_TARGETS+=("$t")
  fi
done

if [[ $AUTO_INSTALL_TARGETS -eq 1 && ${#MISSING_TARGETS[@]} -gt 0 ]]; then
  rustup target add "${MISSING_TARGETS[@]}"
  MISSING_TARGETS=()
fi

if [[ $CHECK_ONLY -eq 1 ]]; then
  exit 0
fi

[[ -n "$JAVA_HOME_VAL" ]] || { echo "JAVA_HOME is required." >&2; exit 1; }
[[ -n "$ANDROID_HOME_VAL" ]] || { echo "ANDROID_HOME is required." >&2; exit 1; }
[[ -n "$NDK_HOME_VAL" ]] || { echo "NDK_HOME is required." >&2; exit 1; }
if [[ ${#MISSING_TARGETS[@]} -gt 0 ]]; then
  echo "Missing Rust targets: ${MISSING_TARGETS[*]}" >&2
  exit 1
fi

export JAVA_HOME="$JAVA_HOME_VAL"
export ANDROID_HOME="$ANDROID_HOME_VAL"
export NDK_HOME="$NDK_HOME_VAL"
export PATH="$JAVA_HOME/bin:$ANDROID_HOME/platform-tools:$PATH"

cd "$REPO_ROOT"

if [[ ! -d "$REPO_ROOT/src-tauri/gen/android" ]]; then
  pnpm tauri android init
fi

BUILD_ARGS=(tauri android build)
if [[ $DEBUG_MODE -eq 1 ]]; then
  BUILD_ARGS+=(--debug)
fi
if [[ $UNIVERSAL -eq 0 ]]; then
  BUILD_ARGS+=(--split-per-abi)
fi
if [[ "$FORMAT" == "apk" ]]; then
  BUILD_ARGS+=(--apk)
elif [[ "$FORMAT" == "aab" ]]; then
  BUILD_ARGS+=(--aab)
fi

pnpm "${BUILD_ARGS[@]}"

mkdir -p "$OUT_ROOT"
rm -f "$OUT_ROOT"/*.apk "$OUT_ROOT"/*.aab
OUTPUT_BASE="$REPO_ROOT/src-tauri/gen/android/app/build/outputs"
FOUND=0

if [[ "$FORMAT" == "apk" || "$FORMAT" == "both" ]]; then
  while IFS= read -r -d '' file; do
    cp -f "$file" "$OUT_ROOT/"
    FOUND=1
  done < <(find "$OUTPUT_BASE" -type f -name '*.apk' -print0)
fi

if [[ "$FORMAT" == "aab" || "$FORMAT" == "both" ]]; then
  while IFS= read -r -d '' file; do
    cp -f "$file" "$OUT_ROOT/"
    FOUND=1
  done < <(find "$OUTPUT_BASE" -type f -name '*.aab' -print0)
fi

[[ $FOUND -eq 1 ]] || { echo "No APK/AAB artifacts found in $OUTPUT_BASE" >&2; exit 1; }

(
  cd "$OUT_ROOT"
  shopt -s nullglob
  FILES=(*.apk *.aab)
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "${FILES[@]}" > SHA256SUMS.txt
  else
    shasum -a 256 "${FILES[@]}" > SHA256SUMS.txt
  fi
)

echo "Android packaging complete -> $OUT_ROOT"
