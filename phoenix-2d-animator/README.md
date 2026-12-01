# Phoenix 2D Animator — Android beta 0.13

English-language 3D-to-2D sprite capture studio. The application is isolated in this directory and does not replace the existing OE project.

## Neon plasma branding
- Purple-black panels, cyan navigation, magenta recording accents and golden action buttons. Checkerboard canvases remain neutral for evaluating sprites.
- Launch screen uses optional packaged artwork at `app/src/main/assets/branding/splash.jpg`; if absent, the neon loading screen is shown. To set the original artwork directly on the device, expand Camera, framing & lighting > Branding & launch screen > Choose splash artwork. The selected image is resized if necessary and stored locally for subsequent launches; Preview splash and Reset splash are provided. No upload or network is required.
- The build now prepares the uploaded neon flame PNG as the actual launcher icon, and the uploaded cosmic meerkat PNG as the default splash. Run `python3 scripts/prepare-branding.py` with Pillow installed before a local Gradle build. An optional exact image crop can override it at `app/src/main/res/drawable-nodpi/ic_phoenix_art.png` during build. GitHub Actions generates both packaged assets automatically from the two PNG files in the repository root.

## View Setup and camera lock
- Before capturing, choose one of three quick views: Isometric (45° yaw, 35.3° elevation), Side (90° yaw, 0° elevation), or Top (90° elevation). Front-facing is a direction within the horizontal view, not a separate projection. Custom yaw, elevation and zoom remain available. Horizontal/vertical drag orbits the model; pinch adjusts zoom.
- **Confirm view · Fit & lock** or the first capture automatically locks the camera for the loaded model. **Lock without fitting** preserves the current framing. The lock freezes orthographic scale, elevation, pivot, frame size and pixel scale, but yaw remains editable. Automatic framing scans all animations before locking unless manual zoom is selected for first capture. Capture 8 directions renders eight separate horizontal strips, starting from the yaw at lock time; this same base yaw is reused for all subsequent multi-direction recordings while locked. Single-direction capture uses the currently selected yaw. JSON records camera parameters. The lock resets on model change. Manual framing may crop extreme poses; fit before locking if necessary.

## Sprite Slicer
- Expand Sprite Slicer below the atlas. Tap a sprite in the atlas or select a frame number to preview the original untrimmed frame. Save frame PNG exports just that frame; Slice this atlas exports individual PNGs and a manifest; Slice animation exports all captured directions of the selected animation, including original sheets and separate frame PNGs in each direction folder.
- Slicing uses recorded frame rectangles, removes only atlas gutters, preserves frame dimensions, alpha, timing and pivot coordinates in the ZIP manifest. No rerendering or rescaling. The tool operates on captured sheets in the current session. Imported third-party sheets are not yet supported.

## Animation folders
- The gallery filters by animation; selecting another animation shows its own captured sheets instead of mixing all actions. Direction / atlas selects a sheet inside that group.
- Save animation ZIP exports only the chosen animation, with separate `dir_000`, `dir_045`, etc. folders and an animation manifest. Save all folders exports the complete organized collection. Repeated recordings of the same direction are kept in separate `take_###` subfolders rather than overwritten. PNGs remain separate, not concatenated into one giant strip. Unzip on your device to obtain the actual folders. The collection is session-only until exported.

## Canvas-first workspace
- Wide single-column layout, compact model and animation controls, collapsible rig/camera/export settings. The 3D preview and atlas can expand independently into full-screen workspace modes. 3D playback and direction controls remain available in expanded mode.
- Atlas display height is adjustable from 128 to 512 screen pixels, independent of export dimensions. The larger 2D playback preview can focus on the union of visible pixels across the sheet, keeping one crop for all displayed frames. Focus is preview-only; exported PNG and pivot coordinates are unchanged.

## Quick capture (default)
1. Load a character and choose Run, Attack, Idle or another clip.
2. Select a camera angle (0–360°), 8/16/24 frames and transparent spacing (default 4 px).
3. Press **Play & Capture**. One cycle plays, then fixed-time samples are rendered as a horizontal atlas below the viewport. Swipe horizontally to inspect all frames.
4. Save PNG or ZIP + JSON directly under the atlas. Disable auto capture to play without recording. Record captures immediately without playback. Quick capture uses the current direction; batch export still supports 1/4/8 directions. The single-row atlas is capped at 8192 px wide; reduce frame size for large frame counts.

## Capture library and touch controls
- Each successful recording stays in the session library; failed or cancelled captures do not remove prior recordings. Select the animation, angle and page from the atlas selector. Save PNG or ZIP + JSON for that capture, play the selected sheet as 2D sprites, remove a capture, or save the entire collection in one ZIP.
- Swipe the 3D viewport to change yaw; pinch with two fingers to zoom. Direction presets highlight the current angle. Frame size, count and spacing sit next to the atlas.
- Camera and render preferences persist locally between launches. The capture collection is session-only and cleared on a successful model change (with confirmation); save it before closing. Collection storage is limited to 96 MB of compressed in-memory data.

## Automatic safe framing
- Auto Fit (default: all animations, same scale) scans the actual exported poses and 33 evenly spaced phases of each selected clip, including animated mesh vertices. The conservative all-angle envelope protects weapons and limbs from cropping, with a configurable safe margin. Results are cached per clip, frame count and rig mapping for the session.
- Select **Selected animation** to fill the frame more tightly, or **Manual zoom** for intentional cropping. Dragging the zoom slider or pinching switches to manual. Press **Auto Fit Now** or simply use Play & Capture. The locked ground pivot must sit inside the chosen safe margin. Scale stays fixed within a recording and, in all-animations mode, across captures with unchanged settings. Actual foot contact is not solved by Auto Fit; this is camera framing rather than IK.
- Very large meshes or animation libraries may take longer to scan; cancel or switch to Selected animation. The renderer does not guarantee unsampled poses are bounded.

## Grounding and sprite style
- Auto Ground estimates the lowest sole point from the mapped foot bones and applies a bounded vertical offset on grounded animations. It does not solve foot IK and intentionally skips jumps, falls, hits, dodges and deaths. For a rig with unusual feet, disable Auto Ground or adjust bone mapping.
- Optional 1–3 native render-pixel outlines (dark, black or white) and a soft ground shadow are included in both preview and PNG output. Auto Fit reserves extra room for the outline and shadow. Pixel-art scaling enlarges the outline with the pixels. The shadow is a stylized contact ellipse, not a ray-traced cast shadow.
- Five additional approximate procedural humanoid presets: Block, Magic Cast, Crouch, Dodge and Heavy Attack. Embedded animations are still supported. Weapon-specific motion and quality depend on the imported rig.

## Advanced workflow
1. Open the demo or choose a GLB / glTF and its local BIN and texture assets.
2. Select an embedded animation or a procedural humanoid preset (Idle, Walk, Run, Attack, Jump, Hit, Death). Map bones manually if needed.
3. Set yaw with the circular dial (0–360°), camera pitch, zoom and lighting. Lock the ground pivot to a chosen percentage of the frame (default X 50%, Y 75%). Horizontal root-motion stabilization uses hips or a root fallback. Grid and pivot marker are preview-only.
4. Play, pause, scrub the timeline or step one sampled frame at a time.
5. Choose output frame size, fixed frame count or FPS, sheet columns, pixel scale (1/2/4/8), and 1/4/8 directions. Record samples one animation deterministically and previews all its sheets. Export All renders all non-static animations.
6. Select a captured sheet and save its transparent PNG, or save the complete recording ZIP. JSON includes sheet paths, frame rectangles, timing, camera angles and pivot coordinates in frame pixels. Android uses the system document save picker.

## Build and run
GitHub Actions workflow **Phoenix 2D Animator APK** builds the debug APK on pushes to the `phoenix-2d-animator` branch. Download its artifact `Phoenix-2D-Animator-debug` from a successful run and extract the APK. It is debug-signed for direct testing, not a Play Store release.

Local prerequisites: JDK 17, Android SDK 35, Gradle 8.9, Node/npm and Bash. From this folder, run `bash scripts/vendor-web.sh`, then `gradle :app:assembleDebug`. Output: `app/build/outputs/apk/debug/app-debug.apk`.

To run in a desktop browser after vendoring: `python3 -m http.server 8080 --directory app/src/main/assets`, then open http://localhost:8080.

Three.js 0.180.0 (including Draco, Meshopt and KTX2 decoders) and JSZip 3.10.1 are packaged in the APK; internet access is required at build time, not for normal app operation. Models must use local resources. WebGL2 and a modern Android System WebView are required. No model is uploaded.

## Device test checklist
- Demo, all seven basic motions, playback and frame stepping.
- Embedded clips and skinned humanoid GLB without clips; manual bone mapping.
- Draco, Meshopt, KTX2 and multipart glTF.
- Touch yaw dial, fixed pivot, 4/8 directions, smooth and pixel rendering.
- Transparent PNG sheet preview and save, ZIP and manifest, export cancellation.
- Offline mode, large models, Android document picker, restart and screen rotation.

Procedural animation is approximate, not motion-capture retargeting; arbitrary rigs can require manual mapping or embedded clips. Large exports are capped to reduce memory pressure. Real-device testing remains required.
