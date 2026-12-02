# OE Studio — INFERNO (UI-01/UI-02 foundation)

Approved visual target: generated concept, 1672×941, original PNG
SHA-256 54366e121729d009722861813a5940f56034b02636981208879807613e2236b7.
Keep the approved reference as the visual acceptance target; this file
identifies it but does not embed the bitmap. Do not present the concept
as a screenshot of the running application.

The shell is a separate Rust executable using eframe 0.27.2 with wgpu
renderer. Core remains dependency-free; existing editor and Android GPU
diagnostic unchanged. Dependency version intentionally aligns with the
wgpu 0.19 / winit 0.29 generation; resolve and lock transitive versions
from CI before release. Desktop first, Android layout/host later.

Run from rust-core:
```sh
cargo +stable run --release --manifest-path adapters/studio/Cargo.toml
```

Implemented initial layout:
- Angled workspace tabs, orange fire/purple AI/amber hybrid accents,
  graphite panels, optional glow, geometric temporary brand mark.
- Navigation left, resizable scene hierarchy and inspector, bottom dock,
  AI assistant placeholder, central workspace and honest status bar.
- Live 384x216 unlit CPU reference physics frame, uploaded to the UI
  texture; capped update cadence (67 ms), no repeated preview render
  while paused/unchanged. Rendering and simulation currently synchronous
  on UI thread but deliberately small; production GPU texture sharing
  and background tasks are next integration work.
- Real Play/Pause/Stop, hierarchy search and object selection in viewport,
  read-only position/scale/mass/radius/speed, panel visibility/reset.
- Other workspaces and docks are explicitly labeled pending; no fake AI,
  fabricated system CPU/GPU percentages or file import claims.

Visual acceptance: match the approved concept's angular typography,
dragon art, orange frame ornament, workspace labels, navigation, scene
hierarchy, inspector, asset browser, assistant and telemetry composition.
Exact artwork, asset thumbnail cards, PBR scenery, full docking, locale,
touch layout, real OS/GPU telemetry and functional AI are not yet done.
No promise of pixel-perfect match at arbitrary resolution; measure
against reference at a comparable aspect ratio. Keep decorative layers
optional and avoid continuous full-window redraw when idle.

CI: Linux/Windows/macOS check, Linux state tests and Xvfb live smoke,
Linux/Windows binary artifacts. Compilation and visual runtime verification
pending. The software-rendered live scene is not the concept canyon.

## UI-02.1 — verified build and reference artwork

CI #420 (46959661088): Windows x64 release built; Linux check/build and
2 UI state tests passed, Xvfb launch failed because libxkbcommon-x11.so
was missing. macOS still queued. Windows executable artifact 15647893520
extracted, ZIP CRC passed, PE x86-64 machine 0x8664, 9374720 bytes,
SHA-256 e7dc6bcaabb59edff3dea76bf0ccfd37927af916ca33a722edfb61d3677454cc.
This is the pre-artwork preview, not a tested native Windows session.

The approved original PNG is 1672x941, SHA-256 already recorded above.
The original brand crop is x=[0,780), y=[0,82). The embedded asset is a
390x41 JPEG rendition of that crop (LANCZOS resize, quality 70), including
the fire dragon, OE mark and wordmark. 4836 bytes, git blob
bb53c9565b0145bc77414ccbcc56a730369cb560, SHA-256
19f06cc58b4e705b7fcb0ee447e50aae4f6bedcc532175b8170e921d20abda3d.
The Git blob SHA matches the locally derived rendition. CI checks SHA-256
and decoder tests. Decode once, retain texture. JPEG-only image 0.24.9
is a Studio dependency, not core. Only decorative artwork is sampled;
all panels and viewport interaction are drawn independently. Full-resolution
branding, bottom dragon and additional ornaments remain to be integrated.

Panel ordering revised: navigation and inspector flank hierarchy/viewport
and bottom dock, closer to the reference; viewport has angular accent
brackets with optional low-cost layered strokes. Added X11 runtime/dev
packages and Xvfb screenshot capture via xdotool/ImageMagick; archive only
an actual window capture after smoke success, dimensions/color count
checked. New CI and visual comparison pending. No screenshot claimed yet.

## UI-02.2 — Android-first platform kit

Shared Studio library (desktop entry and Android NativeActivity entry),
compact layout below 1100 logical points with Scene/Objects/Inspect/Assets/AI
touch pages. Separate game.oe.studio APK, ARM64, API 26+, Vulkan required.
CI cross-link, ELF/16KiB verification, packaging and debug signatures
configured; #446 queued. No APK verified yet. Physical lifecycle, screen
insets, touch, orientation, storage and memory tests remain required.
Desktop x64 release builds remain available. iOS, WebAssembly and further
ARM/desktop variants are planned, not implemented.

UI-02.1 CI #436 Linux/Windows success, macOS queued; three Linux tests,
brand checksum and live Xvfb capture passed. Actual screenshot artifact
15652313757, 1536x864, 30538 colors, 13 live draws. Screenshot ZIP and PNG
verified. Actual design remains a basic foundation, not reference parity.

## UI-02.3 — Android startup correction

CI #449 (46973381323) failed Android build with E0560:
NativeOptions.android_app is absent in eframe 0.27.2. The version-specific
source exposes event_loop_builder (FnOnce); use with_android_app on
the winit builder. Linux/Windows Studio builds passed. New Android APK
and real mobile startup still unconfirmed.

Compact layout now also handles short landscape screens. Enlarged
playback buttons, shorter brand/status, wrapped viewport labels.
New layout breakpoint test and Xvfb wide/portrait/landscape captures;
desktop smoke commands --smoke-portrait and --smoke-landscape render
the shared compact interface at 390x844 and 844x390 logical points.
These are not Android runtime captures. New CI pending.
