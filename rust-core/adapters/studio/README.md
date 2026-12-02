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
