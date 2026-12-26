#!/bin/sh
# Makes the icons for Windows, macOS and the window out of tonebench.svg. Needs
# rsvg-convert, ImageMagick and Python.
set -eu
cd "$(dirname "$0")"
work="$(mktemp -d)"
trap 'rm -r "$work"' EXIT
for size in 16 24 32 48 64 128 256 512 1024; do
    rsvg-convert -w "$size" -h "$size" tonebench.svg -o "$work/$size.png"
done
(cd "$work" && magick 16.png 24.png 32.png 48.png 64.png 128.png 256.png tonebench.ico)
cp "$work/tonebench.ico" .
magick "$work/256.png" -strip PNG32:../crates/tonebench-app/assets/icon.png
python3 - "$work" <<'PYTHON'
import struct, sys
kinds = [("ic11", 32), ("ic12", 64), ("ic07", 128), ("ic13", 256),
         ("ic08", 256), ("ic14", 512), ("ic09", 512), ("ic10", 1024)]
body = b""
for kind, size in kinds:
    data = open(f"{sys.argv[1]}/{size}.png", "rb").read()
    body += kind.encode() + struct.pack(">I", len(data) + 8) + data
with open("tonebench.icns", "wb") as file:
    file.write(b"icns" + struct.pack(">I", len(body) + 8) + body)
PYTHON
