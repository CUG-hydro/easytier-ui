#!/bin/sh
# Build EasyTier's Android JNI library from the same core version as desktop.
set -eu
cd "$(dirname "$0")/.."
root=$PWD
work="$root/dist/android"
mkdir -p "$work/lib/arm64-v8a"
cd "$work"
if [ ! -f source.tar.gz ]; then
    curl -fL --retry 2 https://codeload.github.com/EasyTier/EasyTier/tar.gz/refs/tags/v2.7.1 -o source.tmp
    mv source.tmp source.tar.gz
fi
echo 'dd0ba6b726a843c3c25d2dcde4cac1002738c2246d70d647747c64adf21fc7b8  source.tar.gz' | shasum -a 256 -c -
tar -xzf source.tar.gz
cd EasyTier-2.7.1

. "$root/android/ndk.sh"
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo build --locked --release --target aarch64-linux-android -p easytier-android-jni
cp "$CARGO_TARGET_DIR/aarch64-linux-android/release/libeasytier_android_jni.so" "$work/lib/arm64-v8a/"
cp LICENSE "$work/EasyTier-LICENSE.txt"
