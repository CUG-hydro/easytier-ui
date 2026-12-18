#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
root=$PWD
sdk=${ANDROID_HOME:?}
tools=${BUILD_TOOLS:-$sdk/build-tools/35.0.0}
jar=${ANDROID_JAR:-$sdk/platforms/android-35/android.jar}
work="$root/dist/android"
out="$root/dist/EasyTier-UI-0.1.0-arm64.apk"
. "$root/android/ndk.sh"
CARGO_PROFILE_RELEASE_STRIP=symbols cargo rustc --lib --crate-type cdylib --release \
    --features mobile --target aarch64-linux-android
mobile=lib/arm64-v8a/libeasytier_ui.so
cp "$CARGO_TARGET_DIR/aarch64-linux-android/release/libeasytier_ui.so" "$work/$mobile"
lib=lib/arm64-v8a/libeasytier_android_jni.so
cd "$work"
test -s "$lib"
stage=$(mktemp -d "$work/apk.XXXXXX")
trap 'rm -rf "$stage"' EXIT
cd "$stage"
mkdir -p classes res/drawable assets
cp -R "$root/android/res/." res/
cp "$root/assets/icon.png" res/drawable/icon.png
cp "$work/EasyTier-LICENSE.txt" assets/
"$tools/aapt2" compile --dir res -o resources.zip
"$tools/aapt2" link -I "$jar" --manifest "$root/android/AndroidManifest.xml" \
    --java generated -A assets -o unsigned.apk resources.zip
javac --release 8 -Xlint:-options -encoding UTF-8 -cp "$jar" -d classes generated/io/github/kongdd/easytier/R.java "$root"/android/src/*.java
"$tools/d8" --release --min-api 26 --lib "$jar" --output . classes/com/easytier/jni/*.class classes/io/github/kongdd/easytier/*.class
zip -q unsigned.apk classes.dex
(cd "$work" && zip -q "$stage/unsigned.apk" "$lib" "$mobile")
"$tools/zipalign" -f 4 unsigned.apk aligned.apk
"$tools/apksigner" sign --ks "${KEYSTORE:?}" --ks-pass env:KEYSTORE_PASSWORD --out signed.apk aligned.apk
"$tools/apksigner" verify --verbose --print-certs signed.apk
"$tools/zipalign" -c 4 signed.apk
mv signed.apk "$out"
shasum -a 256 "$out"
