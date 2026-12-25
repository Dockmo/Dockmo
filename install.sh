#!/bin/sh
# Installs Dockmo for this user on a Mac or Linux computer. No admin rights.
#
#   curl -fsSL https://raw.githubusercontent.com/Dockmo/Dockmo/main/install.sh | sh
#
# Downloads the newest release from GitHub, compares it with the checksum list
# of that release, and runs `dockmo --install`. DOCKMO_VERSION=0.2.0 picks a
# version. To remove Dockmo, use "Remove Dockmo" in its settings.
set -eu

main() {
  repo=https://github.com/Dockmo/Dockmo
  say() { printf '%s\n' "$*"; }
  die() { say "$*" >&2; exit 1; }

  [ "$(id -u)" != 0 ] || [ -n "${DOCKMO_ALLOW_ROOT:-}" ] || die "Please run this without sudo: Dockmo installs for your own user."
  case "$(uname -s)" in
    Darwin) os=macos ;;
    Linux) os=linux ;;
    *) die "This script is for Mac and Linux. On Windows, see $repo#install" ;;
  esac
  case "$(uname -m)" in
    arm64 | aarch64) cpu=arm64 ;;
    x86_64 | amd64) cpu=x64 ;;
    *) die "There is no ready-made Dockmo for this processor ($(uname -m))." ;;
  esac
  # A terminal running under Rosetta says x86_64 on Apple silicon.
  if [ "$os" = macos ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" = 1 ]; then cpu=arm64; fi

  version=${DOCKMO_VERSION:-}
  if [ -z "$version" ]; then
    # .../releases/latest leads to .../releases/tag/v1.2.3
    version=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$repo/releases/latest") || die "Can't reach GitHub."
    version=${version##*/v}
  fi
  case "$version" in *[!0-9.]* | "") die "Can't find the newest version of Dockmo." ;; esac

  name=dockmo-$version-$os-$cpu
  from=${DOCKMO_DOWNLOAD:-$repo/releases/download/v$version}
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  say "Downloading Dockmo $version..."
  curl -fsSL -o "$tmp/$name.tar.gz" "$from/$name.tar.gz" || die "The download failed."
  curl -fsSL -o "$tmp/SHA256SUMS" "$from/SHA256SUMS" || die "The download failed."
  want=$(awk -v f="$name.tar.gz" '$2 == f { print $1 }' "$tmp/SHA256SUMS")
  if command -v sha256sum >/dev/null; then got=$(sha256sum "$tmp/$name.tar.gz"); else got=$(shasum -a 256 "$tmp/$name.tar.gz"); fi
  [ -n "$want" ] && [ "${got%% *}" = "$want" ] || die "The download is damaged. Please try again."
  tar -xzf "$tmp/$name.tar.gz" -C "$tmp"

  exe=$tmp/$name/dockmo
  if [ "$os" = macos ]; then exe=$tmp/$name/Dockmo.app/Contents/MacOS/dockmo; fi
  [ -x "$exe" ] || die "Dockmo $version can't be installed this way. Get it from $repo/releases"
  if [ "$os" = linux ] && command -v ldd >/dev/null; then
    missing=$(ldd "$exe" 2>/dev/null | awk '/not found/ { print $1 }' | sort -u | tr '\n' ' ')
    if [ -n "$missing" ]; then
      say "Dockmo needs a few system libraries that are missing: $missing"
      say "On Ubuntu, Debian or Raspberry Pi OS: sudo apt install libgtk-3-0 libayatana-appindicator3-1 libxdo3"
      die "On Fedora: sudo dnf install gtk3 libayatana-appindicator-gtk3 libxdo. Then run this again."
    fi
  fi
  "$exe" --install "$@"
}

# In a function, so a download that stops halfway runs nothing.
main "$@"
