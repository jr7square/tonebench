#!/usr/bin/env bash
# Loads a packed plugin and runs the tests of clap-validator on it:
#   packaging/check-plugin.sh FOLDER
# FOLDER has Tonebench.vst3 and Tonebench.clap. For the system that it runs on.
set -euo pipefail

folder=$1
base=https://github.com/free-audio/clap-validator/releases/download/0.4.1/clap-validator-0.4.1-127-g152b982
case $(uname -s) in
Linux)
    system=ubuntu-22.04
    sum=49edadcfb407ea0dd946ce418300e853fbd2660fa4b0d00e4f19ff8eef24ad90
    vst3=Contents/x86_64-linux/Tonebench.so
    ;;
Darwin)
    system=macos-universal
    sum=bbec8cd7d18274e549d5d8c12ece3cec54be966129388dd2e742b9957f2ba9f1
    vst3=Contents/MacOS/Tonebench
    ;;
*)
    system=windows
    sum=d935c3af0a45c3911ea2e900f4aa5d6709dac82bb485f0c4ce28648ab2cd0c10
    vst3=Contents/x86_64-win/Tonebench.vst3
    ;;
esac
python=$(command -v python3 || command -v python)

"$python" - "$folder/Tonebench.vst3/$vst3" <<'PYTHON'
import ctypes, os, sys
library = ctypes.CDLL(os.path.abspath(sys.argv[1]))
library.GetPluginFactory.restype = ctypes.c_void_p
assert library.GetPluginFactory(), "the VST3 has no factory"
print("The VST3 loads.")
PYTHON

work=$(mktemp -d)
curl -sSfL --retry 3 -o "$work/validator.zip" "$base-$system.zip"
echo "$sum  $work/validator.zip" > "$work/sums"
if command -v sha256sum > /dev/null; then sha256sum -c "$work/sums"; else shasum -a 256 -c "$work/sums"; fi
(cd "$work" && "$python" -c 'import zipfile; zipfile.ZipFile("validator.zip").extractall()')
for archive in "$work"/*.tar.gz; do
    if [ -e "$archive" ]; then tar -xzf "$archive" -C "$work"; fi
done
validator=$(find "$work" -type f \( -name clap-validator -o -name clap-validator.exe \) | head -n 1)
chmod +x "$validator"
"$validator" validate "$folder/Tonebench.clap"
