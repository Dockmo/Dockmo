#!/bin/sh
# Checks, with a throwaway certificate, that two different versions of the Mac
# app count as the same app for macOS, also when an update replaces only the
# program inside. test-signing.sh <old program> <new program>
set -eu
here=$(cd "$(dirname "$0")" && pwd)
t=$(mktemp -d)
cat > "$t/req.cnf" <<'C'
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = Dockmo test
[ext]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = critical,codeSigning
C
/usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 2 -config "$t/req.cnf" -keyout "$t/key.pem" -out "$t/cert.pem" 2>/dev/null
/usr/bin/openssl pkcs12 -export -inkey "$t/key.pem" -in "$t/cert.pem" -passout pass:test -out "$t/sign.p12"
MACOS_SIGN_IDENTITY=$("$here/keychain.sh" "$t/sign.p12" test)
export MACOS_SIGN_IDENTITY
"$here/bundle.sh" "$1" "$t/old.app"
"$here/bundle.sh" "$2" "$t/new.app"
req=$(codesign -d -r- "$t/old.app" 2>/dev/null | sed -n 's/^.*designated => //p')
echo "macOS remembers this app as: $req"
case "$req" in *cdhash* | "") echo "no lasting identity" >&2; exit 1 ;; esac
codesign --verify --strict -R="$req" "$t/new.app"
echo "ok: the new version is the same app"
cp "$t/new.app/Contents/MacOS/dockmo" "$t/old.app/Contents/MacOS/dockmo.new"
mv "$t/old.app/Contents/MacOS/dockmo.new" "$t/old.app/Contents/MacOS/dockmo"
codesign --verify --strict -R="$req" "$t/old.app"
echo "ok: also after an update from inside Dockmo"
rm -rf "$t"
