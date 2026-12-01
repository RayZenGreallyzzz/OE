#!/usr/bin/env bash
# Standalone debug APK, no Gradle or changes to existing OE editor.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}"
: "${sdk:?Set ANDROID_SDK_ROOT or ANDROID_HOME}"
tools="$sdk/build-tools/${OE_BUILD_TOOLS:-35.0.0}"
android="$sdk/platforms/android-35/android.jar"
so="${1:?Usage: bash build-apk.sh /path/to/liboe_rust_bridge.so [output-directory]}"
out="${2:-$here/build}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
test -f "$android"
test -f "$so"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/classes" "$work/dex" "$work/package/lib/arm64-v8a"
# Java 8 bytecode; no AndroidX or external Java dependencies.
javac --release 8 -classpath "$android" -d "$work/classes" \
    "$here/../java/game/oe/core/RustRuntime.java" \
    "$here/java/game/oe/smoke/SmokeActivity.java"
jar cf "$work/classes.jar" -C "$work/classes" .
"$tools/d8" --min-api 26 --lib "$android" --output "$work/dex" "$work/classes.jar"
"$tools/aapt2" link -I "$android" --manifest "$here/AndroidManifest.xml" -o "$work/base.apk"
cp "$work/dex/classes.dex" "$work/package/classes.dex"
cp "$so" "$work/package/lib/arm64-v8a/liboe_rust_bridge.so"
(cd "$work/package" && zip -q -0 "$work/base.apk" classes.dex lib/arm64-v8a/liboe_rust_bridge.so)
"$tools/zipalign" -P 16 -f 4 "$work/base.apk" "$work/aligned.apk"
# Debug-only key. Retain key locally for reinstall/update; CI uses an ephemeral key.
key="${OE_SMOKE_KEYSTORE:-$out/oe-smoke-debug.jks}"
if [[ ! -f "$key" ]]; then
    keytool -genkeypair -keystore "$key" -storepass android -keypass android \
        -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 3650 \
        -dname "CN=OE Smoke Debug,O=Development,C=US" -noprompt
fi
"$tools/apksigner" sign --ks "$key" --ks-key-alias androiddebugkey \
    --ks-pass pass:android --key-pass pass:android \
    --out "$out/oe-core-smoke-arm64.apk" "$work/aligned.apk"
"$tools/apksigner" verify --verbose "$out/oe-core-smoke-arm64.apk"
"$tools/zipalign" -c -P 16 4 "$out/oe-core-smoke-arm64.apk"
"$tools/aapt2" dump badging "$out/oe-core-smoke-arm64.apk"
unzip -l "$out/oe-core-smoke-arm64.apk"
echo "Built $out/oe-core-smoke-arm64.apk"
