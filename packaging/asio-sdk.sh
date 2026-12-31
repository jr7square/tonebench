#!/bin/sh
# Gets Steinberg's ASIO SDK, which is needed to build with the feature "asio", and
# prints the variables to build with. What is built with it may only be distributed under
# the GPLv3, see WINDOWS-LICENSE.txt.
set -eu

url=https://download.steinberg.net/sdk_downloads/ASIO-SDK_2.3.5_2026-12-10.zip
sum=ef5c3d2d6ce0ee83adfd90dad9fc1c77a7e0e82e46218312ff610919503d8da6

to=${1:?usage: asio-sdk.sh FOLDER}
mkdir -p "$to"
curl --fail --silent --show-error --location --retry 3 --output "$to/asio-sdk.zip" "$url"
echo "$sum  $to/asio-sdk.zip" | sha256sum --check --quiet
# Git for Windows has no unzip, but CMake can do it.
(cd "$to" && cmake -E tar xf asio-sdk.zip)
echo "CPAL_ASIO_DIR=$to/ASIOSDK"
# Since 2.3.5 its files include each other from the top, where asio-sys 0.4 does not look.
echo "CXXFLAGS_x86_64_pc_windows_msvc=-I$to/ASIOSDK"
# Clang only reads the declarations here, so it may be older than Visual Studio wants.
echo "BINDGEN_EXTRA_CLANG_ARGS=-I$to/ASIOSDK -D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH"
