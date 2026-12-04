#!/usr/bin/env bash
# Fills the package-manager templates in packaging/ for one release.
#
#   scripts/render-packages.sh <version> <download-url> <homepage> <SHA256SUMS> <out-dir>
#
#   version       e.g. 1.2.0
#   download-url  folder holding that version's files, e.g.
#                 https://github.com/YOUR_ORG/lpm/releases/download/v1.2.0
#   homepage      your docs page
#   SHA256SUMS    "<sha256>  <file>" lines for the release archives
#
# Environment: NPM_NAME  npm package name (default: @your-org/portpilot)
#
# Writes <out-dir>/npm/, scoop/lpm.json, winget/<Id>/<version>/*.yaml, homebrew/lpm.rb
set -euo pipefail

[ $# -eq 5 ] || { sed -n '2,12p' "$0"; exit 2; }
VERSION="${1#v}" BASE="${2%/}" HOMEPAGE="$3" SUMS="$4" OUT="$5"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TARGETS="x86_64-pc-windows-msvc aarch64-pc-windows-msvc x86_64-apple-darwin aarch64-apple-darwin x86_64-unknown-linux-musl aarch64-unknown-linux-musl"

NPM_NAME="${NPM_NAME:-@your-org/portpilot}"
sedargs=(-e "s|{{NPM_NAME}}|$NPM_NAME|g" -e "s|{{VERSION}}|$VERSION|g" -e "s|{{BASE}}|$BASE|g" -e "s|{{HOMEPAGE}}|$HOMEPAGE|g")
for t in $TARGETS; do
  case "$t" in *windows*) f="lpm-$t.zip" ;; *) f="lpm-$t.tar.gz" ;; esac
  sha="$(awk -v f="$f" '{n=$NF; sub(/^\*/,"",n); if (n==f) {print tolower($1); exit}}' "$SUMS")"
  [ -n "$sha" ] || { echo "render-packages: no checksum for $f in $SUMS" >&2; exit 1; }
  sedargs+=(-e "s|{{SHA:$t}}|$sha|g" -e "s|{{SHAUP:$t}}|$(echo "$sha" | tr 'a-f' 'A-F')|g")
done

render() { # src dst
  mkdir -p "$(dirname "$2")"
  sed "${sedargs[@]}" "$1" > "$2"
}

rm -rf "$OUT"
mkdir -p "$OUT"
cp -R "$ROOT/packaging/npm" "$OUT/npm"
render "$ROOT/packaging/npm/package.json" "$OUT/npm/package.json"
render "$ROOT/packaging/npm/README.md" "$OUT/npm/README.md"
render "$ROOT/packaging/scoop/lpm.json" "$OUT/scoop/lpm.json"
render "$ROOT/packaging/homebrew/lpm.rb" "$OUT/homebrew/lpm.rb"
WG_ID="$(awk '/^PackageIdentifier:/ {print $2; exit}' "$ROOT/packaging/winget/YourOrg.Lpm.yaml")"
for f in "$ROOT"/packaging/winget/*.yaml; do
  render "$f" "$OUT/winget/$WG_ID/$VERSION/$(basename "$f")"
done

if grep -rn '{{' "$OUT" >/dev/null; then
  echo "render-packages: unfilled placeholders:" >&2
  grep -rn '{{' "$OUT" >&2
  exit 1
fi
echo "rendered packages for $VERSION into $OUT"
