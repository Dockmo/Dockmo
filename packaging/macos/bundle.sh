#!/bin/sh
# Makes and signs Dockmo.app: bundle.sh <dockmo program> <Dockmo.app to create>
#
# Info.plist and the icon must stay the same between versions, and nothing
# else may go in: an update replaces only the program inside the app, and its
# signature covers those two files. That is why there is no version in there.
#
# MACOS_SIGN_IDENTITY names a certificate in the keychain. Without it the app
# is signed ad hoc, and macOS asks for permissions again after every update.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
exe=$1
app=$2
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$exe" "$app/Contents/MacOS/dockmo"
chmod 755 "$app/Contents/MacOS/dockmo"
cp "$here/Info.plist" "$app/Contents/Info.plist"
cp "$here/Dockmo.icns" "$app/Contents/Resources/Dockmo.icns"
codesign --force --sign "${MACOS_SIGN_IDENTITY:--}" --identifier io.github.dockmo "$app"
codesign --verify --strict "$app"
