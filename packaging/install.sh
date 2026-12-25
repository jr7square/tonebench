#!/bin/sh
# Installs Tonebench for the current user. Run again to update.
set -eu
cd "$(dirname "$0")"
bin="$HOME/.local/bin"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
mkdir -p "$bin" "$apps"
install -m 755 tonebench-app tonebench "$bin/"
cat > "$apps/tonebench.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Tonebench
Comment=A pedalboard for guitar
Exec="$bin/tonebench-app"
Categories=AudioVideo;Audio;
Terminal=false
EOF
echo "Installed. Start it from the app menu or with: $bin/tonebench-app"
if ! ldconfig -p 2>/dev/null | grep -q 'libjack\.so\.0'; then
    echo "Live audio needs the JACK library. On Arch or Omarchy: sudo pacman -S pipewire-jack"
fi
