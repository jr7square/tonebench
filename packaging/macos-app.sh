#!/bin/sh
# Makes Tonebench.app out of a built program:
#   packaging/macos-app.sh target/release/tonebench-app Tonebench.app
# Without it, macOS opens a Terminal next to the window and has no words with
# which to ask for the microphone.
set -eu
program="$1"
app="$2"
here="$(dirname "$0")"
# macOS wants plain numbers, without `-alpha.3`.
version="$("$program" --version | sed -E 's/^[^ ]+ ([0-9.]+).*/\1/')"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 "$program" "$app/Contents/MacOS/tonebench-app"
install -m 644 "$here/tonebench.icns" "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>Tonebench</string>
    <key>CFBundleIdentifier</key>
    <string>io.github.jr7square.tonebench</string>
    <key>CFBundleExecutable</key>
    <string>tonebench-app</string>
    <key>CFBundleIconFile</key>
    <string>tonebench</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>CFBundleVersion</key>
    <string>$version</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.music</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSMicrophoneUsageDescription</key>
    <string>Tonebench listens to your guitar through the input you choose. Nothing is recorded or sent anywhere.</string>
</dict>
</plist>
EOF
# Signed by nobody, but whole: macOS remembers permissions by signature.
codesign --force --sign - "$app"
