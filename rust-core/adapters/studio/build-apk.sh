#!/usr/bin/env bash
# Package native ARM64 library and small SAF bridge without Gradle.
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
mkdir -p "$work/classes"
javac -encoding UTF-8 -source 8 -target 8 -classpath "$android" -d "$work/classes" "$here/android/game/oe/studio/StudioActivity.java"
"$tools/d8" --min-api 26 --lib "$android" --output "$work/package" "$work/classes/game/oe/studio/"*.class
test -s "$work/package/classes.dex"
cp "$so" "$work/package/lib/arm64-v8a/liboe_studio.so"
(cd "$work/package" && zip -q -0 "$work/base.apk" lib/arm64-v8a/liboe_studio.so classes.dex)
"$tools/zipalign" -P 16 -f 4 "$work/base.apk" "$work/aligned.apk"
mode="${OE_STUDIO_SIGNING:-debug}"
apk="$out/oe-studio-inferno-arm64.apk"
case "$mode" in
    release)
        : "${OE_STUDIO_KEYSTORE:?Release keystore required}"
        : "${OE_STUDIO_KEY_PASSWORD:?Release password required}"
        test -f "$OE_STUDIO_KEYSTORE"
        export OE_STUDIO_KEY_PASSWORD
        "$tools/apksigner" sign --ks "$OE_STUDIO_KEYSTORE" --ks-type PKCS12 \
            --ks-key-alias oe-studio --ks-pass env:OE_STUDIO_KEY_PASSWORD \
            --key-pass env:OE_STUDIO_KEY_PASSWORD --out "$apk" "$work/aligned.apk"
        ;;
    debug)
        # Ephemeral CI smoke only. Never publish as an installable update.
        key="$work/oe-studio-debug.jks"
        keytool -genkeypair -keystore "$key" -storepass android -keypass android \
            -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 3650 \
            -dname "CN=OE Studio Debug,O=Development,C=US" -noprompt
        "$tools/apksigner" sign --ks "$key" --ks-key-alias androiddebugkey \
            --ks-pass pass:android --key-pass pass:android --out "$apk" "$work/aligned.apk"
        ;;
    *) echo "Unknown OE_STUDIO_SIGNING mode" >&2; exit 2 ;;
esac
"$tools/apksigner" verify --verbose --print-certs "$apk" | tee "$work/signature.txt"
if [[ "$mode" == release ]]; then
    # Public certificate pin; private key never belongs in source control.
    expected=d514e4735518c938244319e6a41897767439a6e1f0c1458f387fcfec21d95a28
    grep -Fxq "Signer #1 certificate SHA-256 digest: $expected" "$work/signature.txt"
    grep -Fxq "Number of signers: 1" "$work/signature.txt"
fi
"$tools/zipalign" -c -P 16 4 "$out/oe-studio-inferno-arm64.apk"
"$tools/aapt2" dump badging "$out/oe-studio-inferno-arm64.apk" | tee "$work/badging.txt"
grep -q "application-icon-.*inferno_icon" "$work/badging.txt"
unzip -Z1 "$out/oe-studio-inferno-arm64.apk" | grep -q "inferno_icon.jpg"
unzip -Z1 "$out/oe-studio-inferno-arm64.apk" | grep -Fxq "classes.dex"
unzip -l "$out/oe-studio-inferno-arm64.apk"
echo "Built $out/oe-studio-inferno-arm64.apk"
