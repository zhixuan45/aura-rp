#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TARGET="${1:-auto}"
shift || true

HOST_OS="$(uname -s)"

case "$TARGET" in
  auto)
    if [[ "$HOST_OS" == "Darwin" ]]; then
      exec bash "$SCRIPT_DIR/build-macos.sh" "$@"
    elif [[ "$HOST_OS" == "Linux" ]]; then
      exec bash "$SCRIPT_DIR/build-linux.sh" "$@"
    else
      echo "Unsupported host OS for build-all.sh: $HOST_OS (use scripts/build-all.ps1 on Windows)" >&2
      exit 1
    fi
    ;;
  android)
    exec bash "$SCRIPT_DIR/build-android.sh" "$@"
    ;;
  macos)
    exec bash "$SCRIPT_DIR/build-macos.sh" "$@"
    ;;
  linux)
    exec bash "$SCRIPT_DIR/build-linux.sh" "$@"
    ;;
  ios)
    exec bash "$SCRIPT_DIR/build-ios.sh" "$@"
    ;;
  all)
    if [[ "$HOST_OS" == "Darwin" ]]; then
      bash "$SCRIPT_DIR/build-macos.sh" "$@"
      bash "$SCRIPT_DIR/build-android.sh"
    elif [[ "$HOST_OS" == "Linux" ]]; then
      bash "$SCRIPT_DIR/build-linux.sh" "$@"
      bash "$SCRIPT_DIR/build-android.sh"
    else
      echo "Unsupported host OS for 'all': $HOST_OS" >&2
      exit 1
    fi
    ;;
  *)
    echo "Usage: $0 [auto|android|macos|linux|ios|all] [extra args...]" >&2
    exit 1
    ;;
esac
