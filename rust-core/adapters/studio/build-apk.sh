#!/usr/bin/env bash
# Package an already linked native ARM64 library. No Java bytecode or Gradle.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}"
: "${sdk:?Set ANDROID_SDK_ROOT or ANDROID_HOME}"
tools="$sdk/build-tools/${OE_BUILD_TOOLS:-35.0.0}"
android="$sdk/platforms/android-35/android.jar"
so="${1:?Usage: bash build-apk.sh /path/to/liboe_studio.so [output-directory]}"
out="${2:-$here/build}"
test -f "$android"
test -f "$so"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/package/lib/arm64-v8a" "$work/res/drawable-nodpi"
# Verified launcher derivative of the approved dragon and OE logo.
base64 -d "$here/assets/inferno-launcher.jpg.b64" > "$work/res/drawable-nodpi/inferno_icon.jpg"
(cd "$work/res/drawable-nodpi" && echo 'c3e5fed7261bd2ae541fa359dd4bbd2d5e3053561f170fe778e28d71f3491953  inferno_icon.jpg' | sha256sum -c -)
"$tools/aapt2" compile --dir "$work/res" -o "$work/compiled.zip"
"$tools/aapt2" link -I "$android" --manifest "$here/AndroidManifest.xml" -o "$work/base.apk" "$work/compiled.zip"
cp "$so" "$work/package/lib/arm64-v8a/liboe_studio.so"
(cd "$work/package" && zip -q -0 "$work/base.apk" lib/arm64-v8a/liboe_studio.so)
"$tools/zipalign" -P 16 -f 4 "$work/base.apk" "$work/aligned.apk"
key="${OE_STUDIO_KEYSTORE:-$out/oe-studio-debug.jks}"
if [[ ! -f "$key" ]]; then
    keytool -genkeypair -keystore "$key" -storepass android -keypass android \
        -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 3650 \
        -dname "CN=OE Studio Debug,O=Development,C=US" -noprompt
fi
"$tools/apksigner" sign --ks "$key" --ks-key-alias androiddebugkey \
    --ks-pass pass:android --key-pass pass:android \
    --out "$out/oe-studio-inferno-arm64.apk" "$work/aligned.apk"
"$tools/apksigner" verify --verbose "$out/oe-studio-inferno-arm64.apk"
"$tools/zipalign" -c -P 16 4 "$out/oe-studio-inferno-arm64.apk"
"$tools/aapt2" dump badging "$out/oe-studio-inferno-arm64.apk" | tee "$work/badging.txt"
grep -q "application-icon-.*inferno_icon" "$work/badging.txt"
unzip -Z1 "$out/oe-studio-inferno-arm64.apk" | grep -q "inferno_icon.jpg"
unzip -l "$out/oe-studio-inferno-arm64.apk"
echo "Built $out/oe-studio-inferno-arm64.apk"
