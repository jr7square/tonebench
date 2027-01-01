#!/bin/sh
# Puts a built plugin library into the shapes that recording programs look for:
#   packaging/plugin.sh LIBRARY TARGET FOLDER
# TARGET is a Rust target such as x86_64-unknown-linux-gnu. Makes Tonebench.vst3 and
# Tonebench.clap in FOLDER.
set -eu

library=$1
target=$2
folder=$3
vst3=$folder/Tonebench.vst3/Contents
clap=$folder/Tonebench.clap

case $target in
*-apple-darwin)
    version=$(sed -n 's/^version = "\([0-9.]*\).*"$/\1/p' "$(dirname "$0")/../Cargo.toml" | head -n 1)
    for contents in "$vst3" "$clap/Contents"; do
        mkdir -p "$contents/MacOS"
        cp "$library" "$contents/MacOS/Tonebench"
        printf 'BNDL????' > "$contents/PkgInfo"
        cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key><string>Tonebench</string>
  <key>CFBundleIdentifier</key><string>io.github.jr7square.tonebench.plugin</string>
  <key>CFBundleName</key><string>Tonebench</string>
  <key>CFBundlePackageType</key><string>BNDL</string>
  <key>CFBundleSignature</key><string>????</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
        # macOS runs nothing on Apple silicon without a signature, even if it is nobody's.
        codesign --force --sign - "${contents%/Contents}"
    done
    ;;
*-windows-*)
    mkdir -p "$vst3/x86_64-win"
    cp "$library" "$vst3/x86_64-win/Tonebench.vst3"
    cp "$library" "$clap"
    ;;
*)
    mkdir -p "$vst3/${target%%-*}-linux"
    cp "$library" "$vst3/${target%%-*}-linux/Tonebench.so"
    cp "$library" "$clap"
    ;;
esac
