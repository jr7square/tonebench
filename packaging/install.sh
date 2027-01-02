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
if [ -e plugins/Tonebench.clap ]; then
    # Renamed into place, so that a recording program that has them open goes on.
    vst3="$HOME/.vst3/Tonebench.vst3/Contents/x86_64-linux"
    mkdir -p "$vst3" "$HOME/.clap"
    install -m 755 plugins/Tonebench.vst3/Contents/x86_64-linux/Tonebench.so "$vst3/.new"
    mv -f "$vst3/.new" "$vst3/Tonebench.so"
    install -m 755 plugins/Tonebench.clap "$HOME/.clap/.new"
    mv -f "$HOME/.clap/.new" "$HOME/.clap/Tonebench.clap"
    echo "The VST3 and CLAP plugins are in ~/.vst3 and ~/.clap. Restart your recording program."
fi
echo "Installed. Start it from the app menu or with: $bin/tonebench-app"
if ! ldconfig -p 2>/dev/null | grep -q 'libjack\.so\.0'; then
    echo "Live audio needs the JACK library. On Arch or Omarchy: sudo pacman -S pipewire-jack"
fi
