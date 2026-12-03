#!/usr/bin/env sh
set -eu

REPO="Vinisilva0010/slopguard"
INSTALL_DIR="${HOME}/.local/bin"

OS="$(uname -s)"
ARCH="$(uname -m)"

case "${OS}-${ARCH}" in
  Linux-x86_64)
    TARGET="x86_64-unknown-linux-gnu"
    ;;
  Darwin-arm64)
    TARGET="aarch64-apple-darwin"
    ;;
  Darwin-x86_64)
    TARGET="x86_64-apple-darwin"
    ;;
  *)
    echo "Unsupported platform: ${OS}-${ARCH}. Install with: cargo install --git https://github.com/${REPO}.git slopguard-cli"
    exit 1
    ;;
esac

ARCHIVE="slopguard-${TARGET}.tar.gz"
URL="https://github.com/${REPO}/releases/latest/download/${ARCHIVE}"

mkdir -p "${INSTALL_DIR}"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

echo "Downloading ${URL}..."
curl -fsSL "${URL}" -o "${TMP_DIR}/${ARCHIVE}"
tar -xzf "${TMP_DIR}/${ARCHIVE}" -C "${TMP_DIR}"
mv "${TMP_DIR}/slopguard" "${INSTALL_DIR}/slopguard"
chmod +x "${INSTALL_DIR}/slopguard"

echo "Installed slopguard to ${INSTALL_DIR}/slopguard"
case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) ;;
  *) echo "Add to your PATH: export PATH=\"${INSTALL_DIR}:\$PATH\"" ;;
esac
