# Phoenix 2D Animator (prototype 0.2)

English-language 3D-to-2D sprite capture studio for Android and browsers. The application lives in this directory and does not replace the existing OE project.

## Use

1. Choose a GLB or select a glTF plus all external textures and BIN assets. Try **Open demo character** to check the renderer first.
2. Pick an embedded clip or a basic procedural animation. Procedural motions require matching humanoid bones; use Manual bone mapping if needed.
3. Set yaw (0–360 degrees), pitch, zoom, lighting, FPS, resolution and direction count.
4. Play or scrub the timeline. The guide grid and orange ground pivot marker are preview-only. Horizontal hips stabilization keeps locomotion in place when the hips are mapped.
5. Record samples the animation at fixed intervals and packs transparent PNG sheets and a JSON manifest into ZIP. The first page is previewed and can be saved separately.
6. On Android, select a destination in the system save dialog. The app does not need storage permissions.

## Build

The branch-specific GitHub Actions workflow builds a debug APK as an artifact. Local build: JDK 17, Android SDK 35, Gradle 8.9; run `gradle :app:assembleDebug` from this directory. APK: `app/build/outputs/apk/debug/app-debug.apk`.

The prototype needs an internet connection for the pinned Three.js 0.180.0, decoder and ZIP libraries. Android System WebView must support WebGL2. Browser code: `app/src/main/assets/index.html`. Models and rendered frames are processed locally. Do not load untrusted external resources. Basic humanoid presets are not full motion-capture retargeting. Pixel-art conversion is not implemented yet.

## Device test checklist

- Demo model, play and timeline, all seven procedural motions.
- GLB with embedded animations, skinned humanoid without clips, Draco, Meshopt, KTX2 and multipart glTF.
- Touch yaw dial, 4/8 directions, stable pivot and framing.
- Record ZIP, transparent PNG preview, manifest frame coordinates, cancel export.
- Save files with Android's system document picker.
- Verify large model and sheet performance; reduce resolution/FPS if memory is low.
