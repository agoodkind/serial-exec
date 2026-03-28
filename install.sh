#!/usr/bin/env bash
set -euo pipefail

REPO="agoodkind/serial-exec"
BIN_NAME="serial-exec"
GIT_URL="https://github.com/${REPO}.git"
TMP_DIR="$(mktemp -d)"
cleanup() {
  rm -rf "${TMP_DIR}"
}
trap cleanup EXIT

OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"

case "${OS}:${ARCH}" in
  linux:x86_64)
    ASSET="${BIN_NAME}-linux-amd64"
    ;;
  linux:aarch64)
    ASSET="${BIN_NAME}-linux-arm64"
    ;;
  darwin:arm64 | darwin:aarch64)
    ASSET="${BIN_NAME}-darwin-arm64"
    ;;
  darwin:x86_64)
    echo "unsupported macOS architecture for this installer: ${ARCH}" >&2
    exit 1
    ;;
  *)
    echo "unsupported platform: ${OS}/${ARCH}" >&2
    exit 1
    ;;
esac

TMP_BIN="${TMP_DIR}/${BIN_NAME}"
URL="https://github.com/${REPO}/releases/latest/download/${ASSET}"

download_asset() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "${URL}" -o "${TMP_BIN}"
    return 0
  fi

  if command -v wget >/dev/null 2>&1; then
    wget -qO "${TMP_BIN}" "${URL}"
    return 0
  fi

  return 1
}

if ! download_asset; then
  if ! command -v cargo >/dev/null 2>&1; then
    echo "curl or wget is required, or install cargo to use fallback path" >&2
    exit 1
  fi

  echo "release asset not available; falling back to cargo install"
  cargo install --git "${GIT_URL}" --locked --bin "${BIN_NAME}"
  exit 0
fi

chmod +x "${TMP_BIN}"

TARGET_DIR="/usr/local/bin"
if [ ! -w "${TARGET_DIR}" ] || [ ! -d "${TARGET_DIR}" ]; then
  TARGET_DIR="${HOME}/.local/bin"
  mkdir -p "${TARGET_DIR}"
fi

install -m 0755 "${TMP_BIN}" "${TARGET_DIR}/${BIN_NAME}"

echo "installed ${BIN_NAME} to ${TARGET_DIR}/${BIN_NAME}"

echo "${BIN_NAME} --help for usage"
