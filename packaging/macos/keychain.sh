#!/bin/sh
# For build machines: puts a signing certificate in a throwaway keychain and
# prints its fingerprint, for MACOS_SIGN_IDENTITY.
# keychain.sh <certificate.p12> <password>
set -eu
kc=${RUNNER_TEMP:?only for build machines}/sign.keychain-db
pw=$(uuidgen)
security create-keychain -p "$pw" "$kc"
security set-keychain-settings "$kc"
security unlock-keychain -p "$pw" "$kc"
security import "$1" -P "$2" -k "$kc" -T /usr/bin/codesign >&2
security set-key-partition-list -S apple-tool:,apple: -s -k "$pw" "$kc" >/dev/null
security list-keychains -d user -s "$kc" login.keychain-db
security find-identity -p codesigning "$kc" | awk 'length($2) == 40 { print $2; exit }'
