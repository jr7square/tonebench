#!/bin/sh
# Installs Tonebench for the current user. Run again to update.
# Works from a release package, or from the source after:
#   cargo build --release --locked -p tonebench-app -p tonebench-cli
set -eu
cd "$(dirname "$0")"
bin="$HOME/.local/bin"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
apps="$data/applications"
icons="$data/icons/hicolor/scalable/apps"
built=.
[ -e tonebench-app ] || built=../target/release
if [ ! -e "$built/tonebench-app" ] || [ ! -e "$built/tonebench" ]; then
    echo "Build it first: cargo build --release --locked -p tonebench-app -p tonebench-cli" >&2
    exit 1
fi
mkdir -p "$bin" "$apps" "$icons"
install -m 755 "$built/tonebench-app" "$built/tonebench" "$bin/"
install -m 644 tonebench.svg "$icons/"
cat > "$apps/tonebench.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Tonebench
Comment=A pedalboard for guitar
Exec="$bin/tonebench-app"
Icon=tonebench
StartupWMClass=tonebench
Categories=AudioVideo;Audio;
Terminal=false
EOF
echo "Installed. Start it from the app menu or with: $bin/tonebench-app"
if ! ldconfig -p 2>/dev/null | grep -q 'libjack\.so\.0'; then
    echo "Live audio needs the JACK library. On Arch or Omarchy: sudo pacman -S pipewire-jack"
fi
