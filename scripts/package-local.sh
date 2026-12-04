#!/usr/bin/env bash
# Builds the LPM install folder on this macOS/Linux machine (no GitHub needed).
#
#   scripts/package-local.sh [out-dir]        default out-dir: <repo>/release
#
# Writes lpm-<target>.tar.gz, SHA256SUMS (over every lpm-* archive in the
# folder), install.sh, install.ps1 and README.txt. Copy archives built on other
# OSes into the same folder and run again to serve them all from one folder.
# Linux builds are static (musl): needs `rustup target add <cpu>-unknown-linux-musl`
# and musl-tools (Debian/Ubuntu: apt install musl-tools).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/release}"
case "$(uname -m)" in x86_64|amd64) CPU=x86_64 ;; arm64|aarch64) CPU=aarch64 ;; *) echo "unsupported CPU" >&2; exit 1 ;; esac
case "$(uname -s)" in
  Darwin) TARGET="$CPU-apple-darwin" ;;
  Linux) TARGET="$CPU-unknown-linux-musl" ;;
  *) echo "On Windows use scripts/package-local.ps1" >&2; exit 2 ;;
esac

cd "$ROOT"
echo "==> cargo build --release --target $TARGET"
(cd web && { [ -d node_modules ] || npm ci; } && npm run build)
cargo build --release --locked -p lpm-server --bin lpm --features embed-ui --target "$TARGET"
mkdir -p "$OUT"
tar -czf "$OUT/lpm-$TARGET.tar.gz" -C "target/$TARGET/release" lpm
cp install/install.sh install/install.ps1 "$OUT/"
chmod 755 "$OUT/install.sh"
(
  cd "$OUT"
  if command -v sha256sum >/dev/null; then sha256sum lpm-*.zip lpm-*.tar.gz 2>/dev/null
  else shasum -a 256 lpm-*.zip lpm-*.tar.gz 2>/dev/null; fi
) | sed 's/ \*/  /' > "$OUT/SHA256SUMS.new" || true
mv "$OUT/SHA256SUMS.new" "$OUT/SHA256SUMS"
cat > "$OUT/README.txt" <<EOF
$("target/$TARGET/release/lpm" --version) - install folder

macOS / Linux:  sh ./install.sh
Windows:        powershell -ExecutionPolicy Bypass -File .\\install.ps1
Then open a new terminal and run:  lpm
EOF
echo "==> Install folder ready: $OUT"
ls -l "$OUT"
