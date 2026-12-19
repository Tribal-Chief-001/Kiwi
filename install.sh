#!/usr/bin/env sh
# Kiwi One-Line Universal Installer & Uninstaller (Linux & macOS)
# https://github.com/Tribal-Chief-001/Kiwi
#
# Install:
#   curl -fsSL https://raw.githubusercontent.com/Tribal-Chief-001/Kiwi/main/install.sh | sh
# Uninstall:
#   curl -fsSL https://raw.githubusercontent.com/Tribal-Chief-001/Kiwi/main/install.sh | sh -s -- --uninstall
#
# Optional environment variables:
#   KIWI_VERSION       Pin a specific release tag (e.g. v1.2.0); defaults to latest
#   KIWI_INSTALL_DIR   Override target install directory
#   KIWI_NO_MODIFY_PATH=1  Skip editing shell profile files
#   KIWI_SKIP_CHECKSUM=1   Bypass SHA256 failure if .sha256 cannot be fetched

set -eu

REPO="Tribal-Chief-001/Kiwi"
UNINSTALL=0

for arg in "$@"; do
  case "$arg" in
    --uninstall|-u)
      UNINSTALL=1
      ;;
    --help|-h)
      cat <<'EOF'
Kiwi Universal Installer (Linux & macOS)

Usage:
  install.sh               Install or upgrade Kiwi to the latest release
  install.sh --uninstall   Remove installed Kiwi binary

Environment variables:
  KIWI_VERSION             Install a specific tag (e.g. v1.2.0)
  KIWI_INSTALL_DIR         Override installation directory
  KIWI_NO_MODIFY_PATH=1    Do not modify shell profile files
  KIWI_SKIP_CHECKSUM=1     Continue if .sha256 download fails
EOF
      exit 0
      ;;
    *)
      echo "❌ Unknown option: $arg (try --help)" >&2
      exit 1
      ;;
  esac
done

remove_if_exists() {
  target_dir="$1"
  target_bin="${target_dir}/kiwi"
  if [ -e "$target_bin" ] || [ -L "$target_bin" ]; then
    if [ -w "$target_dir" ] || [ -w "$target_bin" ]; then
      rm -f "$target_bin"
      echo "🗑️  Removed ${target_bin}"
      REMOVED=1
    else
      echo "⚠️  Cannot remove ${target_bin} (permission denied). Remove manually with: sudo rm -f \"${target_bin}\"" >&2
      FAILED_REMOVE=1
    fi
  fi
}

if [ "$UNINSTALL" -eq 1 ]; then
  echo "🥝 Uninstalling Kiwi..."
  REMOVED=0
  FAILED_REMOVE=0

  if [ -n "${KIWI_INSTALL_DIR:-}" ]; then
    remove_if_exists "$KIWI_INSTALL_DIR"
  else
    remove_if_exists "/usr/local/bin"
    remove_if_exists "/opt/homebrew/bin"
    remove_if_exists "$HOME/.local/bin"
  fi

  if [ "$FAILED_REMOVE" -eq 1 ]; then
    exit 1
  elif [ "$REMOVED" -eq 1 ]; then
    echo "✅ Kiwi uninstalled successfully."
  else
    echo "ℹ️  No Kiwi binary found in standard install directories."
  fi
  exit 0
fi

echo "🥝 Installing Kiwi: Zero-Hijack CLI Network Intelligence Engine..."

# 1. Detect OS
OS_RAW="$(uname -s | tr '[:upper:]' '[:lower:]')"
case "$OS_RAW" in
  linux*) OS="linux" ;;
  darwin*) OS="macos" ;;
  *)
    echo "❌ Unsupported operating system: $OS_RAW" >&2
    exit 1
    ;;
esac

# 2. Detect Architecture
ARCH_RAW="$(uname -m)"
case "$ARCH_RAW" in
  x86_64|amd64) ARCH="x86_64" ;;
  arm64|aarch64) ARCH="arm64" ;;
  *)
    echo "❌ Unsupported architecture: $ARCH_RAW" >&2
    exit 1
    ;;
esac

# 3. Select HTTP downloader (curl preferred, wget fallback)
download_file() {
  url="$1"
  dest="$2"
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$url" -o "$dest"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$dest" "$url"
  else
    echo "❌ Neither curl nor wget is available. Please install one and retry." >&2
    return 1
  fi
}

TARBALL="kiwi-${OS}-${ARCH}.tar.gz"
if [ -n "${KIWI_VERSION:-}" ]; then
  DOWNLOAD_URL="https://github.com/${REPO}/releases/download/${KIWI_VERSION}/${TARBALL}"
else
  DOWNLOAD_URL="https://github.com/${REPO}/releases/latest/download/${TARBALL}"
fi
SHA_URL="${DOWNLOAD_URL}.sha256"

TEMP_DIR="$(mktemp -d)"
TMP_BIN=""
cleanup() {
  rm -rf "$TEMP_DIR"
  if [ -n "$TMP_BIN" ] && [ -e "$TMP_BIN" ]; then
    rm -f "$TMP_BIN"
  fi
}
trap cleanup EXIT INT TERM

# 4. Download archive + verify SHA256 checksum
echo "⬇️  Downloading ${TARBALL} from GitHub Releases..."
if download_file "$DOWNLOAD_URL" "$TEMP_DIR/$TARBALL"; then
  if download_file "$SHA_URL" "$TEMP_DIR/${TARBALL}.sha256" 2>/dev/null; then
    EXPECTED_SHA="$(awk 'NR==1 {print tolower($1)}' "$TEMP_DIR/${TARBALL}.sha256")"
    if [ -z "$EXPECTED_SHA" ]; then
      echo "❌ Downloaded SHA256 file is empty or malformed." >&2
      exit 1
    fi

    ACTUAL_SHA=""
    if command -v sha256sum >/dev/null 2>&1; then
      ACTUAL_SHA="$(sha256sum "$TEMP_DIR/$TARBALL" | awk '{print tolower($1)}')"
    elif command -v shasum >/dev/null 2>&1; then
      ACTUAL_SHA="$(shasum -a 256 "$TEMP_DIR/$TARBALL" | awk '{print tolower($1)}')"
    elif command -v openssl >/dev/null 2>&1; then
      ACTUAL_SHA="$(openssl dgst -sha256 "$TEMP_DIR/$TARBALL" | awk '{print tolower($NF)}')"
    fi

    if [ -z "$ACTUAL_SHA" ]; then
      echo "⚠️  No SHA256 tool found on system (sha256sum/shasum/openssl); skipping checksum check."
    elif [ "$EXPECTED_SHA" != "$ACTUAL_SHA" ]; then
      echo "❌ SHA256 checksum mismatch for ${TARBALL}!" >&2
      echo "   Expected: $EXPECTED_SHA" >&2
      echo "   Actual:   $ACTUAL_SHA" >&2
      exit 1
    else
      echo "🔒 SHA256 checksum verified."
    fi
  elif [ "${KIWI_SKIP_CHECKSUM:-0}" = "1" ]; then
    echo "⚠️  Could not fetch SHA256 checksum; continuing because KIWI_SKIP_CHECKSUM=1."
  else
    echo "❌ Could not fetch SHA256 checksum from ${SHA_URL}." >&2
    echo "   Aborting for safety. Set KIWI_SKIP_CHECKSUM=1 only if you intentionally want to bypass verification." >&2
    exit 1
  fi

  echo "📦 Extracting binary..."
  tar -xzf "$TEMP_DIR/$TARBALL" -C "$TEMP_DIR"
  BINARY="$TEMP_DIR/kiwi"
  if [ ! -f "$BINARY" ]; then
    echo "❌ Extracted archive did not contain 'kiwi' binary." >&2
    exit 1
  fi
elif command -v cargo >/dev/null 2>&1; then
  echo "⚠️  Pre-built release asset download failed. Cargo detected — compiling from source..."
  cargo install --git "https://github.com/${REPO}.git" --bin kiwi --force
  echo "🎉 Kiwi installed via Cargo! Run 'kiwi' to test your network."
  exit 0
else
  echo "❌ Failed to download pre-built release asset from ${DOWNLOAD_URL}." >&2
  echo "   Check https://github.com/${REPO}/releases for manual downloads." >&2
  exit 1
fi

# 5. Select target directory (no sudo required)
if [ -n "${KIWI_INSTALL_DIR:-}" ]; then
  INSTALL_DIR="$KIWI_INSTALL_DIR"
  mkdir -p "$INSTALL_DIR"
elif [ -d "/usr/local/bin" ] && [ -w "/usr/local/bin" ]; then
  INSTALL_DIR="/usr/local/bin"
elif [ "$OS" = "macos" ] && [ -d "/opt/homebrew/bin" ] && [ -w "/opt/homebrew/bin" ]; then
  INSTALL_DIR="/opt/homebrew/bin"
else
  INSTALL_DIR="$HOME/.local/bin"
  mkdir -p "$INSTALL_DIR"
fi

# 6. Atomic install (prevents ETXTBSY when upgrading while kiwi --server is running)
TMP_BIN="${INSTALL_DIR}/.kiwi.tmp.$$"
cp "$BINARY" "$TMP_BIN"
chmod 755 "$TMP_BIN"
mv -f "$TMP_BIN" "${INSTALL_DIR}/kiwi"
TMP_BIN=""

# 7. Ensure install dir is in PATH (accurate active-shell profile detection)
IN_PATH=0
case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) IN_PATH=1 ;;
esac

SHELL_PROFILE=""
PATH_LINE=""
IS_FISH=0
if [ "$IN_PATH" -eq 0 ] && [ "${KIWI_NO_MODIFY_PATH:-0}" != "1" ]; then
  SHELL_NAME="$(basename "${SHELL:-}")"
  if [ -z "$SHELL_NAME" ] && [ "$OS" = "macos" ]; then
    SHELL_NAME="zsh"
  fi

  case "$SHELL_NAME" in
    zsh)
      SHELL_PROFILE="$HOME/.zshrc"
      PATH_LINE="export PATH=\"${INSTALL_DIR}:\$PATH\""
      ;;
    fish)
      IS_FISH=1
      SHELL_PROFILE="$HOME/.config/fish/config.fish"
      mkdir -p "$HOME/.config/fish"
      PATH_LINE="fish_add_path \"${INSTALL_DIR}\""
      ;;
    bash)
      SHELL_PROFILE="$HOME/.bashrc"
      PATH_LINE="export PATH=\"${INSTALL_DIR}:\$PATH\""
      if [ "$OS" = "macos" ] && [ -f "$HOME/.bash_profile" ]; then
        if ! grep -Fq "$INSTALL_DIR" "$HOME/.bash_profile"; then
          printf '\n# Added by Kiwi installer\n%s\n' "$PATH_LINE" >> "$HOME/.bash_profile"
          echo "💡 Added ${INSTALL_DIR} to $HOME/.bash_profile"
        fi
      fi
      ;;
    *)
      SHELL_PROFILE="$HOME/.profile"
      PATH_LINE="export PATH=\"${INSTALL_DIR}:\$PATH\""
      ;;
  esac

  if [ ! -f "$SHELL_PROFILE" ] || ! grep -Fq "$INSTALL_DIR" "$SHELL_PROFILE"; then
    printf '\n# Added by Kiwi installer\n%s\n' "$PATH_LINE" >> "$SHELL_PROFILE"
    echo "💡 Added ${INSTALL_DIR} to ${SHELL_PROFILE}"
  fi
fi

INSTALLED_VERSION="$("${INSTALL_DIR}/kiwi" --version 2>/dev/null || echo "kiwi")"

echo ""
echo "════════════════════════════════════════════════════════════════"
echo "  🎉 Installed ${INSTALLED_VERSION} → ${INSTALL_DIR}/kiwi"
if [ "$IN_PATH" -eq 1 ]; then
  echo "  ⚡ Run 'kiwi' right now to test your network!"
elif [ "${KIWI_NO_MODIFY_PATH:-0}" = "1" ]; then
  echo "  ▶️  Run directly: ${INSTALL_DIR}/kiwi"
elif [ "$IS_FISH" -eq 1 ]; then
  echo "  ▶️  Activate in this terminal:  fish_add_path \"${INSTALL_DIR}\"; and kiwi"
  echo "      (New terminals will find 'kiwi' automatically.)"
else
  echo "  ▶️  Activate in this terminal:  export PATH=\"${INSTALL_DIR}:\$PATH\" && kiwi"
  echo "      (Or open a new terminal — ${SHELL_PROFILE} was updated.)"
fi
echo "════════════════════════════════════════════════════════════════"
echo ""
