#!/bin/sh
# Usage: scripts/fill-packaging.sh 0.1.0 path/to/SHA256SUMS
# Writes filled copies to packaging/out/. Does not publish anything.
set -eu
VER="$1"; SUMS="$2"
sha() { grep "dockmo-$VER-$1\." "$SUMS" | cut -d' ' -f1; }
rm -rf packaging/out && mkdir -p packaging/out
for f in packaging/scoop/dockmo.json packaging/homebrew/dockmo.rb packaging/winget/*.yaml; do
  sed -e "s/VERSION/$VER/g" \
      -e "s/SHA_WINDOWS_X64/$(sha windows-x64)/" \
      -e "s/SHA_WINDOWS_ARM64/$(sha windows-arm64)/" \
      -e "s/SHA_MACOS_UNIVERSAL/$(sha macos-universal)/" \
      -e "s/SHA_LINUX_X64/$(sha linux-x64)/" \
      -e "s/SHA_LINUX_ARM64/$(sha linux-arm64)/" \
      "$f" > "packaging/out/$(basename "$f")"
done
echo "Filled manifests in packaging/out/"
