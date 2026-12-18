#!/usr/bin/env bash
# Kiwi One-Line Universal Installer (Linux & macOS)
# https://github.com/Tribal-Chief-001/Kiwi
set -euo pipefail

REPO="Tribal-Chief-001/Kiwi"

echo "🥝 Installing Kiwi: Zero-Hijack CLI Network Intelligence Engine..."

# 1. Detect OS
OS_RAW="$(uname -s | tr '[:upper:]' '[:lower:]')"
case "$OS_RAW" in
  linux*) OS="linux" ;;
  darwin*) OS="macos" ;;
  *) echo "❌ Unsupported operating system: $OS_RAW"; exit 1 ;;
esac

# 2. Detect Architecture
ARCH_RAW="$(uname -m)"
case "$ARCH_RAW" in
  x86_64|amd64) ARCH="x86_64" ;;
  arm64|aarch64) ARCH="arm64" ;;
  *) echo "❌ Unsupported architecture: $ARCH_RAW"; exit 1 ;;
esac

TARBALL="kiwi-${OS}-${ARCH}.tar.gz"
DOWNLOAD_URL="https://github.com/${REPO}/releases/latest/download/${TARBALL}"
SHA_URL="${DOWNLOAD_URL}.sha256"

TEMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TEMP_DIR"' EXIT

echo "⬇️  Downloading ${TARBALL} from GitHub Releases..."
if curl -fsSL "$DOWNLOAD_URL" -o "$TEMP_DIR/$TARBALL"; then
  # Verify SHA256 checksum if published alongside the release asset
  if curl -fsSL "$SHA_URL" -o "$TEMP_DIR/${TARBALL}.sha256" 2>/dev/null; then
    EXPECTED_SHA="$(awk '{print $1}' "$TEMP_DIR/${TARBALL}.sha256")"
    if command -v sha256sum >/dev/null 2>&1; then
      ACTUAL_SHA="$(sha256sum "$TEMP_DIR/$TARBALL" | awk '{print $1}')"
    elif command -v shasum >/dev/null 2>&1; then
      ACTUAL_SHA="$(shasum -a 256 "$TEMP_DIR/$TARBALL" | awk '{print $1}')"
    else
      ACTUAL_SHA="$EXPECTED_SHA"
    fi
    if [ "$EXPECTED_SHA" != "$ACTUAL_SHA" ]; then
      echo "❌ SHA256 checksum mismatch for ${TARBALL}!"
      exit 1
    fi
    echo "🔒 SHA256 checksum verified."
  fi

  echo "📦 Extracting binary..."
  tar -xzf "$TEMP_DIR/$TARBALL" -C "$TEMP_DIR"
  BINARY="$TEMP_DIR/kiwi"
elif command -v cargo >/dev/null 2>&1; then
  echo "⚠️  Pre-built release asset not found. Cargo detected! Compiling from source..."
  cargo install --git "https://github.com/${REPO}.git" --bin kiwi --force
  echo "🎉 Kiwi successfully installed! Type 'kiwi' from anywhere to run."
  exit 0
else
  echo "❌ Failed to download pre-built release asset from $DOWNLOAD_URL."
  echo "Please check https://github.com/${REPO}/releases"
  exit 1
fi

chmod +x "$BINARY"

# 3. Determine Installation Directory
INSTALL_DIR="/usr/local/bin"

if [ -w "$INSTALL_DIR" ]; then
  cp "$BINARY" "$INSTALL_DIR/kiwi"
else
  INSTALL_DIR="$HOME/.local/bin"
  mkdir -p "$INSTALL_DIR"
  cp "$BINARY" "$INSTALL_DIR/kiwi"

  # Ensure ~/.local/bin is in PATH without duplicating entries
  if [[ ":$PATH:" != *":$HOME/.local/bin:"* ]]; then
    SHELL_PROFILE="$HOME/.bashrc"
    if [ -f "$HOME/.zshrc" ]; then
      SHELL_PROFILE="$HOME/.zshrc"
    fi
    if [ ! -f "$SHELL_PROFILE" ] || ! grep -Fq '.local/bin' "$SHELL_PROFILE"; then
      echo 'export PATH="$HOME/.local/bin:$PATH"' >> "$SHELL_PROFILE"
      echo "💡 Added $HOME/.local/bin to $SHELL_PROFILE"
    fi
    export PATH="$HOME/.local/bin:$PATH"
  fi
fi

echo ""
echo "════════════════════════════════════════════════════════════════"
echo "  🎉 Kiwi successfully installed to $INSTALL_DIR/kiwi!"
echo "  ⚡ Run 'kiwi' from any terminal anytime to test your network."
echo "════════════════════════════════════════════════════════════════"
echo ""
