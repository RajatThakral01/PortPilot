#!/bin/sh
# Installs (or updates / uninstalls) PortPilot's `lpm` command-line tool,
# on macOS and Linux (x86_64, arm64). POSIX sh; needs curl or wget, tar, and
# sha256sum or shasum.
#
#   sh ./install.sh          from the install folder made by scripts/package-local.sh
#                            (files next to the script or in the current folder win)
#   curl -fsSL https://YOUR_HOST/install.sh | sh
#   curl -fsSL https://YOUR_HOST/install.sh | sh -s -- --version 1.2.0
#   curl -fsSL https://YOUR_HOST/install.sh | sh -s -- --uninstall
#
# Options / environment variables:
#   --version X      LPM_VERSION        version to install (default: latest)
#   --dir PATH       LPM_INSTALL_DIR    install folder (default: ~/.local/bin)
#   --url URL|DIR    LPM_DOWNLOAD_URL   web URL or folder that directly holds the release files
#                                       (lpm-<target>.tar.gz + SHA256SUMS), e.g. an
#                                       internal file server
#   --releases URL   LPM_RELEASES       GitHub-style releases root
#   --uninstall                         remove lpm (keeps your PortPilot data)
set -eu

# ---- the one place to change when the download location is decided ----------
DEFAULT_RELEASES="https://github.com/YOUR_ORG/lpm/releases"
# -----------------------------------------------------------------------------

VERSION="${LPM_VERSION:-}"
INSTALL_DIR="${LPM_INSTALL_DIR:-$HOME/.local/bin}"
DOWNLOAD_URL="${LPM_DOWNLOAD_URL:-}"
RELEASES="${LPM_RELEASES:-$DEFAULT_RELEASES}"
UNINSTALL=0

say() { printf '\033[32m==>\033[0m %s\n' "$*"; }
die() { printf '\033[31mlpm install:\033[0m %s\n' "$*" >&2; exit 1; }

while [ $# -gt 0 ]; do
  case "$1" in
    --version) VERSION="${2:?--version needs a value}"; shift 2 ;;
    --dir) INSTALL_DIR="${2:?--dir needs a value}"; shift 2 ;;
    --url) DOWNLOAD_URL="${2:?--url needs a value}"; shift 2 ;;
    --releases) RELEASES="${2:?--releases needs a value}"; shift 2 ;;
    --uninstall) UNINSTALL=1; shift ;;
    -h|--help) sed -n '2,20p' "$0" 2>/dev/null || true; exit 0 ;;
    *) die "unknown option $1" ;;
  esac
done

EXE="$INSTALL_DIR/lpm"
OS="$(uname -s)"

# Stops the background service only if it runs from the binary being replaced
# (the PortPilot desktop app runs its own service on the same port).
stop_running() {
  [ -x "$EXE" ] || return 0
  if command -v pgrep >/dev/null 2>&1 && ! pgrep -f "^$EXE( |$)" >/dev/null 2>&1; then return 0; fi
  "$EXE" daemon stop >/dev/null 2>&1 || true
}

if [ "$UNINSTALL" = 1 ]; then
  say "Stopping PortPilot"
  stop_running
  if [ -e "$EXE" ]; then rm -f "$EXE"; say "Removed $EXE"; else echo "lpm is not installed in $INSTALL_DIR"; fi
  case "$OS" in
    Darwin) DATA="$HOME/Library/Application Support/lpm" ;;
    *) DATA="${XDG_DATA_HOME:-$HOME/.local/share}/lpm" ;;
  esac
  echo "Your PortPilot data (projects, logs) is kept in $DATA. Delete that folder to remove it too."
  exit 0
fi

case "$(uname -m)" in
  x86_64|amd64) CPU=x86_64 ;;
  arm64|aarch64) CPU=aarch64 ;;
  *) die "unsupported CPU $(uname -m) (need x86_64 or arm64)" ;;
esac
case "$OS" in
  Darwin) TARGET="$CPU-apple-darwin" ;;
  Linux) TARGET="$CPU-unknown-linux-musl" ;;
  *) die "unsupported OS $OS. On Windows use install.ps1." ;;
esac
ASSET="lpm-$TARGET.tar.gz"

VERSION="${VERSION#v}"
# Local folder source: --url pointing at a folder, else this script's folder,
# else the current folder, when it holds the archive for this machine.
LOCAL_DIR=""
has_files() { [ -f "$1/$ASSET" ] && [ -f "$1/SHA256SUMS" ]; }
if [ -n "$DOWNLOAD_URL" ]; then
  case "$DOWNLOAD_URL" in http://*|https://*) ;; *) [ -d "$DOWNLOAD_URL" ] && LOCAL_DIR="$(cd "$DOWNLOAD_URL" && pwd)" ;; esac
else
  SCRIPT_DIR=""
  [ -f "$0" ] && SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
  if [ -n "$SCRIPT_DIR" ] && has_files "$SCRIPT_DIR"; then LOCAL_DIR="$SCRIPT_DIR"
  elif has_files "$PWD"; then LOCAL_DIR="$PWD"; fi
fi
if [ -z "$LOCAL_DIR" ]; then
  if [ -z "$DOWNLOAD_URL" ]; then
    RELEASES="${RELEASES%/}"
    if [ -n "$VERSION" ]; then DOWNLOAD_URL="$RELEASES/download/v$VERSION"; else DOWNLOAD_URL="$RELEASES/latest/download"; fi
  fi
  DOWNLOAD_URL="${DOWNLOAD_URL%/}"
  case "$DOWNLOAD_URL" in
    *YOUR_ORG*) die "no $ASSET + SHA256SUMS in this folder, and no download location is set. Run this script from the PortPilot install folder (made by scripts/package-local.sh), or set LPM_DOWNLOAD_URL to a URL or folder that has them." ;;
  esac
fi

fetch() { # name dest
  if [ -n "$LOCAL_DIR" ]; then cp "$LOCAL_DIR/$1" "$2"; return; fi
  set -- "$DOWNLOAD_URL/$1" "$2"
  if command -v curl >/dev/null 2>&1; then curl -fsSL --retry 3 -o "$2" "$1"
  elif command -v wget >/dev/null 2>&1; then wget -q -O "$2" "$1"
  else die "need curl or wget"; fi
}
sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  elif command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1" | cut -d' ' -f1
  else die "need sha256sum or shasum"; fi
}

TMP="$(mktemp -d 2>/dev/null || mktemp -d -t lpm)"
trap 'rm -rf "$TMP"' EXIT INT TERM

say "Getting $ASSET from ${LOCAL_DIR:-$DOWNLOAD_URL}"
fetch "$ASSET" "$TMP/$ASSET" || die "could not get $ASSET from ${LOCAL_DIR:-$DOWNLOAD_URL}"
fetch SHA256SUMS "$TMP/SHA256SUMS" || die "could not get SHA256SUMS from ${LOCAL_DIR:-$DOWNLOAD_URL}"
EXPECTED="$(awk -v f="$ASSET" '{n=$NF; sub(/^\*/,"",n); if (n==f) {print tolower($1); exit}}' "$TMP/SHA256SUMS")"
[ -n "$EXPECTED" ] || die "SHA256SUMS has no entry for $ASSET"
ACTUAL="$(sha256 "$TMP/$ASSET" | tr 'A-F' 'a-f')"
[ "$EXPECTED" = "$ACTUAL" ] || die "checksum mismatch for $ASSET (expected $EXPECTED, got $ACTUAL)"
say "Checksum OK"

mkdir -p "$TMP/x"
tar -xzf "$TMP/$ASSET" -C "$TMP/x"
BIN="$(find "$TMP/x" -type f -name lpm | head -n 1)"
[ -n "$BIN" ] || die "lpm not found inside $ASSET"

stop_running
mkdir -p "$INSTALL_DIR"
cp "$BIN" "$EXE.new" && chmod 755 "$EXE.new" && mv -f "$EXE.new" "$EXE"
[ "$OS" = Darwin ] && xattr -d com.apple.quarantine "$EXE" 2>/dev/null || true
say "Installed $EXE"

case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *)
    printf '\n\033[33mAdd %s to your PATH\033[0m, e.g. in ~/.zshrc or ~/.bashrc:\n  export PATH="%s:$PATH"\n' "$INSTALL_DIR" "$INSTALL_DIR"
    ;;
esac
printf '\n%s is ready. Run:\n  lpm         ports widget (x kills, f full page, q quits)\n  lpm ui      full page: projects, services, logs\n  lpm help    all commands\n' "$("$EXE" --version)"
