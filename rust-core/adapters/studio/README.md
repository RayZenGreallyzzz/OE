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

## UI-02.4 — ECO / A523 tablet reference

First Android Studio APK verified in CI #451 (46978306141), artifact
15660235160. game.oe.studio versionCode 1, 0.1-inferno-preview, ARM64,
API26+, target35, Vulkan required. ZIP archive and APK integrity checked,
ELF AArch64 verified, CI signatures v2/v3 true. Extracted 12681661 bytes,
SHA-256 b883dad73e1947a47c531aa4b6c178ed934184caa12f105bb427237efa84a5a0.
Linux/Windows Studio passed, macOS queued. On-device launch pending.

User-confirmed reference device: 12-inch Android 15 tablet, Allwinner
A523, 4 GB RAM, 128 GB storage. Exact GPU driver, display resolution,
available RAM and thermal limits not measured. Use ECO by default on Android,
Balanced on desktop; Settings permits switching. ECO diagnostic CPU viewport
256x144, 80 ms update interval (nominal 12.5 updates/s); Balanced 384x216,
50 ms (nominal 20 updates/s). Same 16:9 camera/picking coordinates, native
UI resolution and brand assets. ECO reduces preview pixel count by 55.6%;
not a measured speedup or UI FPS cap. Profile change replaces Frame and
texture, resets fixed-step accumulator. Logical preview Budget remains 8 MiB,
not total process RAM. No claim of 128 MiB total limit, real thermal control,
GPU viewport or worker pool integration yet.

Preview simulation/render and periodic repaint stop while the diagnostic
viewport is hidden, a non-scene workspace is selected, or focus is lost.
Reentry resets time; gaps >250 ms discard accumulated elapsed time. Playback
state is retained. This is diagnostic behavior, not general game scheduling.
Tablet layout at >=800x560 logical points in landscape (wide at >=1100x700),
no redundant navigation sidebar, narrower hierarchy/inspector and shorter
bottom dock; compact pages for phones and smaller portrait screens. User
controls remain available; pixel density matters more than screen diagonal.
Xvfb tablet 960x600 ECO smoke added alongside wide/portrait/landscape,
plus profile/layout/visibility test. Android APK versionCode 2
0.1-inferno-eco. New CI and physical A523 testing pending. No visual parity
with approved concept yet. Next: device launch/rotation/focus feedback,
measured CPU/RAM/frame times, better tablet artwork/layout, then GPU viewport
and file/project workflow. Core/old editor/main untouched.

## UI-02.5 — English / Русский localization

User requested explicit English/Russian selection on all Studio hosts.
Settings / Настройки → Language / Язык → English or Русский. English is
fallback on first launch. Changes apply on repaint without restarting,
changing the scene, selection, playback or performance profile.
Offline locale catalog, no new dependencies; covers existing workspace
names, menus, controls, hierarchy, inspector, resource dock, status,
compact navigation and visible module placeholders. Original brand,
English subtitle in top workspace tabs (reference design), asset/object
names, raw diagnostic logs and technical identifiers remain unchanged.
Persist en/ru in app-private internal storage on Android and user config
folder on desktop, with bounded read, fallback and temp-file replacement.
No language setting is stored during smoke runs. Added preference roundtrip,
translation and Cyrillic glyph coverage tests, Russian tablet/phone captures.
Android versionCode 3, 0.1-inferno-eco-i18n. CI/device verification pending;
no claim of complete visual fidelity or translated future modules.

Physical QA: user provided a screenshot of first INFERNO APK running on
A523 Android 15 tablet (1280x800 screenshot, Profiler placeholder workspace,
selected Sphere_03 inspector, bottom dock). This confirms app launch and
basic UI display, not sustained FPS, thermal performance, lifecycle or
ECO v2/v3. User also supplied approved concept for comparison; visual
fidelity remains a priority. Core/main and old editor unchanged.

## UI-02.6 — INFERNO Visual Overhaul, pass 1

Compared approved Russian INFERNO concept and user's 1280x800 real
A523 capture. Actual UI was too flat, missing pictograms and metal-like
angular trim. Added shared vector icon painter, darkened panel tokens,
angular two-line workspace tabs with persistent orange Game / violet AI /
amber Hybrid accents, double borders, corner header trim, decorative
accent stripes, custom play/pause/stop controls and selected scene rows.
Existing resource entries now have selectable cards with symbolic vector
pictograms and real asset labels, NOT fabricated thumbnails or imports.
Both EN/RU use the same UI components, labels clipped/tooltip available.
No blur pass or animated glow; no added image/font dependency. This is a
visual foundation pass, not full reference fidelity. Original brand still
uses 390x41 JPEG. Detailed original ornaments, actual mesh thumbnails,
assistant avatar, full asset tree and PBR scenery remain pending. Custom
controls use pointer interactions; keyboard/accessibility work remains.
Android versionCode 4 (0.1-inferno-visual); new CI unconfirmed. Last checked
#487 bilingual and #473 ECO queued. #461 Android responsive v1 and desktop
Linux/Windows succeeded. Do not present v1 as the latest visual build.
Main, existing editor and core untouched. Next verify screenshot and APK
of the newest changes on A523 before further fidelity work.

## UI-02.7 — resident asset thumbnails and verified localization

CI #487 (46982174817): Android ARM64 APK v3 0.1-inferno-eco-i18n,
artifact 15664185859, v2/v3 signatures passed, Windows/Linux builds passed,
8 Studio tests and 6 live Xvfb layout/language captures passed, macOS queued.
Downloaded APK: 12726717 bytes, SHA-256
c77fcbbbfdc23d463ff27ceadbbb8f680912b297b2ae84ba9cea24fdfe6e6a36.
Outer ZIP and APK CRC verified, ELF AArch64 verified locally. Screenshot
artifact 15663613135: all six PNGs decoded, Russian tablet 960x600 inspected.
User device v3 not yet verified. Debug signing keys are ephemeral; upgrades
may require uninstall (deletes private app data). No release key committed.

Visual pass 2: cache real sphere and floor mesh CPU reference thumbnails
(96x64, unlit) and 4 actual material color swatches once during startup,
using existing resident asset store and one 49,152-byte budgeted scratch
frame. Three RGBA images total 73,728 bytes before UI/driver overhead;
UI texture allocations are not charged to core Budget. No per-frame
thumbnail work. Fall back to pictograms on raster failure; smoke requires
all thumbnails. Test checks dimensions, distinct/nonempty output, actual
palette and scratch budget release. Existing asset cards use these images.
Center live viewport inside available space, preserve picking mapping;
add diagonal metallic inspector trim and violet brain pictogram for AI
placeholder. No fake assistant backend, no canyon scene, no high-resolution
brand replacement yet. APK versionCode 5 0.1-inferno-assets. New CI pending;
visual pass 1 v4 still awaiting result at last inspection. Core/main/editor
unchanged. Next: verify v5 and refine reference artwork after actual capture.

## UI-02.8 — Original-dragon launcher icon and measured preview profiler

The user explicitly requires keeping the approved dragon art unchanged.
The original 1672x941 concept remains the visual target. Extracted the
exact original dragon header crop x=[0,165), y=[0,80) as lossless PNG
(pixel equality verified), SHA-256
6637efa60fc2138ffb7902c5864bde6bda9ec651131c9068309d710958fa2413.
The OE mark crop is x=[165,291), y=[8,70). Composed a separate 512x512
launcher master by proportionally resizing these original crops onto a
dark square, no generative redraw, no changes to source artwork. Master
PNG and original crops delivered separately as a brand asset ZIP.
The repository contains a 192x192 JPEG launcher derivative (5436 bytes),
base64 text asset, Git blob verified against local original derivative:
f6d58e7876ddebffeca0371e2114d4313bb4b5ca, SHA-256
c3e5fed7261bd2ae541fa359dd4bbd2d5e3053561f170fe778e28d71f3491953.
This is a resized/compressed derivative, not a lossless master. Packaging
decodes and checks SHA-256, compiles drawable-nodpi through aapt2, sets
application icon and roundIcon in manifest, checks APK resource presence
and badging. Legacy launcher icon, adaptive masking on actual device
still to be checked. Header art unchanged in this pass. VersionCode 6,
0.1-inferno-brand. V6 build and device QA pending.

PreviewMetrics stores last 64 successful diagnostic preview CPU update
times in a fixed ring (no dynamic history allocations); mean, max, total
updates, sparkline and core logical budget progress in real Profiler
workspace, localized English/Russian. Includes physics/raster/CPU texture
preparation, not GPU completion, display FPS, process RAM or OS CPU/GPU
utilization. History reset when profile changes, preserved when leaving
viewport. No polling or additional simulation when hidden. Unit test for
ring wrap and order, smoke assertion for measured samples. CI pending.
No fabricated system telemetry; core/main/editor unaffected.

QA: CI #501 V4 Android, Linux, Windows succeeded; macOS queued.
CI #511 V5 Android succeeded (15666365613), signed v2/v3, ARM64,
versionCode 5 0.1-inferno-assets. Downloaded outer ZIP and APK CRC passed,
ELF AArch64 verified. APK 12755389 bytes, SHA-256
d1fde4fbfd1a5cb4acdc24c69ff4f400996fd421b621af3517f44768381d42e0.
V5 desktop and device QA pending at inspection; this APK predates the
launcher icon and profiler. Next check V6 build, launcher masking and
screenshots on A523; improve original header art quality and complete
reference ornament/layout. Never claim complete reference parity yet.

## UI-02.9 — tablet fit and actual profiler QA

CI #511 V5 Linux/Windows/Android success (macOS queued); Linux 9 Studio
tests, all six responsive EN/RU Xvfb captures passed. Inspected the genuine
960x600 Russian tablet capture from artifact 15665018098: icon-first
visual pass and resident thumbnails visible, but bottom card labels are
clipped at default dock height and workspace tabs require scrolling.
V7 changes: fit ten workspace tabs to available logical width where
possible (86-point minimum, scroll fallback, stacked pictogram/label
when narrower than 125 points). Compact resource cards 64 points high,
tablet dock 136-point default, skip redundant asset title on Tablet,
share actual resident preview cards with compact Assets page. Header
uses the existing approved brand texture at a smaller maximum displayed
size to reduce magnification; no redraw, no new original high-resolution
header texture incorporated yet. Exact original dragon artwork remains
unchanged. Existing 192px launcher derivative from V6 retained.
Added --smoke-profiler mode (1280x800, ECO, Russian capture via CI):
render scene for a second, switch to Profiler and assert measured history,
retain previous smoke checks; seven capture modes total. APK versionCode
7, 0.1-inferno-tablet. V6 CI #528 still queued at last inspection; V7
new code/CI not confirmed. Physical tablet feedback remains necessary.
Core/main/editor untouched. No claim of exact reference visual parity.

## UI-02.10 — verified V7 and metallic interface pass

CI #528 V6 and #542 V7 Studio Android, Linux, Windows and macOS check
all successful. V7 Linux 10 tests, seven real Xvfb captures including
1280x800 Russian profiler. Verified actual screenshot composition.
V7 APK artifact 15667518897, extracted 12,780,049 bytes, SHA-256
9d0b9d8a7a465e7dcf1294cc79d6c37cbd2a8018cee063070823a7a705c0a1cd.
Outer ZIP and APK CRC valid, native ELF AArch64 checked. CI APK
v2/v3 signatures, API 35 build, icon resource 192x192 JPEG verified
against original derivative SHA-256. Seven PNGs decoded from
15669261198. All files actual CI output, not generated concepts.
Physical V7 launch/performance still unconfirmed.

V8 adds static two-triangle metal gradients to tabs and headers,
angular icon-bearing scrollable dock tabs, collapsible inspector
sections, compact XYZ value chips, actual selected mesh thumbnail
and triangle count, actual material ID and RGBA swatch, physical
properties. Values are read-only. Narrow inspector stacks XYZ fields.
Playback label reports suspended preview when hidden/unfocused.
Smoke selects real Sphere_03 to exercise inspector display.
English/Russian new labels. Android versionCode 8, 0.1-inferno-metal.
No new shader/blur pass, same ECO preview profile. New CI pending.
No higher-resolution header integrated yet: original lossless source
preserved separately, existing header and launcher assets unchanged.
Need actual V8 screenshots/device validation before claiming visual
improvement or performance. Main and core untouched.

## Stage 28 QA and UI-02.11 — interactive contact physics

CI #563 (47075936833), head 7f7e2bbb78a59c2cf707c694cea7595d0d8b2821:
all 17 Rust jobs completed successfully, including macOS, Windows, Linux,
Android core/GPU/Studio and native adapters. Five new contact tests passed.
Linux stable core suite 127 tests (100+6+1+6+5+7+1+1) and 18 importer
tests. Arena smoke: 16 spheres, 500 steps, 5877 floor body visits,
1326 wall body visits, 14032 sphere contact visits; scratch budget released
each step. Counts are visits, not unique contacts over the whole run.

Playground now exposes validated opt-in contact settings and a fixed
6x6 logical arena, plus a capped impulse for a selected dynamic sphere.
Legacy Playground defaults remain frictionless/no walls for existing hosts.
Studio enables friction 0.35 and arena by default for its diagnostic scene.
Physics menu in both languages exposes friction 0..1, arena checkbox,
selected sphere impulse and last simulation batch contact counts.
Walls are logical constraints, not rendered wall meshes. Settings apply
on next step and are retained through demo reset, not across app restarts.
No new graphics assets or dependencies; existing ECO resolution/cadence,
original dragon and existing editor retained. New playground regression
checks validation, kick selection, wall hit, bounds, budget and reset;
Studio smoke exercises selected impulse and checks contact defaults.
Android versionCode 9 (0.1-inferno-physics). New integration CI and physical
device QA pending; Stage 29 animation remains next core milestone.

## Release signing and workspace completion gate (user request 2026-12-03)

V9 integration CI #573 (47081147297) all 17 jobs succeeded. Stage 29.1 CI
#580 (47081931647): at inspection 13 jobs succeeded, four macOS jobs not
complete; all seven animation tests and 64-entity/300-step/19200-pose smoke
passed on Linux stable. V8 and V9 APKs have the same game.oe.studio package
but distinct debug certificate fingerprints. Neither debug signature can
be replaced in place by an unrelated key. Existing debug installs require
one-time removal (private app data lost) before installing permanent-key
release. Keep game.oe.studio and monotonically increasing versionCode.

Created and validated a password-encrypted RSA3072 PKCS12 signing key,
alias oe-studio, certificate valid until 2066-12-03. Public SHA256 pin:
d514e4735518c938244319e6a41897767439a6e1f0c1458f387fcfec21d95a28.
Private keystore and password provided separately to the project owner,
NOT committed. Owner must configure repository Actions secrets
OE_STUDIO_KEYSTORE_B64 (base64 of PKCS12 bytes) and OE_STUDIO_KEY_PASSWORD.
GitHub integration cannot create secrets. On trusted branch pushes/manual
runs, CI signs release using secrets, verifies single signer and pin,
uploads only APK, cleans temporary key. Without both secrets, only
explicitly named debug-smoke artifact is available; partial secret setup
fails. Never deliver debug-smoke artifact as an upgrade. New signing CI
and actual two-version Android update test pending. Key backup and password
must remain private and recoverable; no secrets in logs/artifacts/git.
For production distribution reassess owner-controlled signing custody.

User notes many incomplete tabs. Stop adding placeholder workspaces;
complete existing tabs in vertical slices through real core APIs, with
EN/RU, touch/desktop layout and CI/device checks. Keep approved INFERNO
artwork, original dragon, ECO, main and existing editor unchanged.

| Workspace | Current actual function | Next acceptance gate |
|---|---|---|
| Game | Bounded CPU physics scene, read-only inspector | Editable scene/project save/load; GPU viewport later |
| Hybrid | Same physics preview, no combined AI runtime | Real game/agent integration with explicit permissions |
| Profiler | CPU preview times and logical budget | Measured process/GPU telemetry where supported |
| Assets | Resident mesh/material previews in dock/mobile; central workspace placeholder | Registry, file picker, bounded background PNG/GLB import, visible errors |
| Animation / Timeline | Core local TRS clips verified on Linux; UI placeholder | Separate non-physics preview, playback, seek/scrub, loop, real keyframes |
| Materials | Inspector swatch only; workspace placeholder | Edit real material, preview and save |
| Audio | Workspace placeholder | Stage 30 playback/mixer and asset integration |
| AI | Placeholder; backend not connected | Safe model registry, real local backend, permissions/tools |
| Code | Placeholder | Project text editing, validation and explicit execution policy |
| Nodes | Placeholder | Typed graph, validation and bounded execution |

Priority: verify permanent signing and upgrade; Stage 29.2 Animation/Timeline,
then project/assets/inspector/material workflow, Stage 30 audio, Stage 31
navigation, and AI/code/nodes/hybrid integration as dependencies permit.
Core and editor work proceed in dependency order; do not mark placeholder
tabs complete merely because they display a panel.

## Stage 29.3 / UI-02.12 — V11 local project persistence foundation

V10 CI #602 (47096013904) not yet complete: at inspection Android core
and Windows Rust 1.75 tests passed; Studio Android and Linux UI still
queued. Permanent V9 installation reported by owner. No debug APK
distributed as an upgrade; key file available in current local session,
not in repository. V10/V11 signed upgrade still needs actual build/device QA.

Added DemoSnapshot in core playground: stable ordered positions and
velocities of 12 demo spheres, friction and arena flag, finite/range
validation and reconstruction of a fresh scene. No serialized ECS handles.
V11 Studio uses three local slots (project-1.oep through project-3.oep)
in projects/ under app-private data on Android and user config on desktop.
Versioned OEPROJ01 fixed 447-byte little-endian format, exact-size read,
strict boolean/float bounds, FNV-1a corruption checksum (not authentication).
Saves use a process-specific exclusive temp file, sync and rename;
failed validation/write does not intentionally replace existing slot.
A crash may leave an unused temporary file. No general project archive,
arbitrary scene graph, external asset path, user scripts or format migration.
Load constructs both validated scene and budgeted animation clip before
swapping either; clears selection and pauses simulation, returns to Game.
Saves current sphere positions/velocities, contact settings, five fixed
animation key poses (XYZ position/scale, Z rotation), interpolation and
looping. Does not save simulation clock, playback cursor, imported assets
or project UI state. New demo, save, load with confirmation; EN/RU labels
and status. No automatic save or external file picker. Three slots are
private to installation; uninstall deletes them. UI still needs device QA.
Added five tests covering core scene restoration, key reconstruction,
codec corruption/truncation, slot replacement/failure and integrated
real scene + animation file roundtrip. Android versionCode 11,
0.1-inferno-projects, same package and certificate policy. No new
dependencies or placeholder workspaces. New CI pending. Next verify
V10/V11 and permanent-key update; then general project/resource model,
import/export via platform file picker, Assets and editable inspector.

## UI-02.13 — V12 batch resource import, Android multi-select

V10 CI #602 (47096013904) all 17 jobs succeeded; V11 CI #620
(47098068153) 16 successful, macOS Rust 1.75 cancelled, no failed jobs.
V11 Linux Studio 16 tests and eight real layout captures (including
animation) passed; Android and Windows succeeded. V11 debug smoke artifact
15716266320 downloaded and re-signed locally with the owner's permanent
key, pin d514e4735518c938244319e6a41897767439a6e1f0c1458f387fcfec21d95a28.
V11 release APK 13046090 bytes, SHA-256
0668f7a0bec7cdcf6347bed87f332c67b9aaf0c73382819f9f1fc6b5891ce4e6.
Local APK v2/v3 cryptographic verification, same certificate, ZIP CRC,
AArch64 and 16KiB native library alignment, unchanged non-signature
payload and original icon verified. Official apksigner not available in
local environment; Android in-place update over V9 still unconfirmed.
CI signing secrets remain unconfigured; never distribute debug as update.

V12 adds a content-based PNG/GLB registry in optional oe-import adapter;
actual bounded decoding with a single worker, a 64-record session queue
(includes successful and failed entries), per-file result, cancellation
of waiting files, clear resident assets, PNG preview and GLB vertex/index
geometry retained with triangle count. Desktop batch paths and dropped
files. Android NativeActivity subclass offers ACTION_OPEN_DOCUMENT with
EXTRA_ALLOW_MULTIPLE via JNI, user-authorized content URIs only, background
copy to app-private staging then atomic ready-batch directory. No broad
storage permission. Cap 64 selected files, 4 MiB per input, 64 MiB
staged batch, 32 MiB logical import budget, PNG dimensions <=1024,
GLB <=50000 vertices and <=150000 indices, first primitive of first mesh.
These are conservative initial A523 limits, not total process memory.
UI labels EN/RU, provider/copy and decoder diagnostics may be technical
or bilingual. Files larger than limit and unsupported formats rejected,
not falsely recognized as imported. Cancel stops waiting decoder jobs,
not the current decoder or Java provider copy. Staging copies deleted
after queue drains; originals untouched. A crash can leave temporary
staging; cleanup/recovery still needs QA. Imported data session-only:
project references, original-file persistence, actual GLB model viewport
and scene insertion remain open. V12 adds JNI and existing import adapter
dependencies only to Studio (core remains dependency-free). Same package,
versionCode 12, permanent signing policy, approved icon and ECO profile.
Added registry detection test, queue capacity and real mixed PNG/GLB/error
batch regression. V12 source committed; build and physical Android SAF
multi-select/permission/lifecycle QA pending. Next: verify build; implement
resource persistence, preview and scene insertion, expand formats in
dependency order, then inspector/material editing. Do not add placeholders.

## V12 QA / V13 import test limits (owner request)

CI #642 (47132646511): Android Studio, Linux Studio and Windows Studio
successful; Linux Studio 18 tests and eight layout captures passed,
including mixed PNG/GLB queue and invalid-file continuation. Remaining
native/macOS jobs not complete at inspection. V12 Android debug artifact
15740860834 re-signed locally using the pinned owner's certificate.
APK 13394331 bytes SHA256
1300131073821c781847ac3b855ba56644fdebb62b3ddd39c11b5bd0f1550497.
Both v2/v3 signatures cryptographically verified, ZIP payload unchanged
except signature metadata, classes.dex and AArch64 library checked.
Official apksigner unavailable locally. V12 still has old test limits;
physical SAF and in-place upgrade not yet verified.

Owner requests removing import limits for testing. V13 removes fixed
64-file count, 4 MiB file limit, 64 MiB staging batch cap, desktop drop
65-item truncation, and old fixed geometry/1024px thresholds. Android
stages user-authorized documents with a 128 MiB free-space reserve.
Decoder reads actual file size under shared 256 MiB cooperative logical
budget (formerly 32 MiB); allocation failure/insufficient budget becomes
per-file error. PNG max dimension remains the implementation ceiling
16384, pixel count constrained by available budget; GLB JSON capped at
16 MiB with 32 MiB logical parser allowance; mesh counts budget-derived.
Texture preview downsampled to <=512px for UI only, full decoded pixels
retained. No claim of unlimited file size or actual RSS bound; streaming,
persistent assets, paging and memory eviction remain needed for very large
libraries. No new format support, original dragon unchanged. Tests changed
to queue 1024 paths and decode a valid GLB >5 MiB, reject insufficient
budget and verify release. V13 versionCode 13, same package/key policy.
New CI and device QA pending. Resume resource persistence, model preview
and insertion after validating V13.

## V13 QA / V14 — persistent asset library and model preview

V13 CI #654 (47140862780) 13 successful jobs, four macOS jobs queued
at inspection; all 19 Studio tests passed, including 1024 paths and
valid GLB >5 MiB. Android artifact 15744094429 re-signed locally with
the pinned permanent certificate. V13 release APK 13394725 bytes,
SHA256 27eac86b9e1857c207521f6ee3fad68b694dcb38451042b518e04dd76787f569.
Local v2/v3 cryptographic verification, identical non-signature payload,
ZIP integrity, AArch64 and 16KiB native library alignment verified.
Official local apksigner unavailable; actual upgrade and SAF QA pending.

V14 retains V13 import test limits. Successfully decoded PNG and GLB
original bytes now persist under app-private library/ (desktop user
config equivalent); copy is synced and renamed from exclusive temporary
file, with unique sanitized filenames. Failed decode or save is reported;
partial files excluded. Source paths not used as destinations. Browser
lists saved assets on opening Assets when idle, with 64 visible rows per
page (not a count cap). Reopen through the existing background queue,
without copying a second original; no automatic decoding of entire
library at startup. Clear imported assets frees session geometry/pixels,
not saved originals. New tests cover exact-byte persistence, unique names,
restart scan, ignored partial files and reopening after source deletion.
GLB selection displays actual sampled triangle edges in rotatable
orthographic wireframe with yaw/pitch/zoom and drag. Max 3000 preview
triangles, not a mesh import limit. Sample-based fitting; no filled
materials, scene insertion or original glTF hierarchy yet. Test checks
finite projected geometry of imported fixture. Library scan currently
synchronous when idle, metadata resident; further indexing, paging of
session results, deduplication, deletion/export, crash recovery, free
space preflight on persistent copy and project asset references remain
open. V14 versionCode 14, same package/signing policy, no new dependency,
original brand and ECO retained. New CI and physical QA pending.
Next V15: general scene model and stable resource references, insert,
delete/duplicate objects, save scene with resource IDs. Then inspector
and materials. XR requirements retained in master plan.

## V14 QA / V15 — editable static scene and project V2

V14 CI #675 (47147318560): 13 jobs successful, four macOS queued at
inspection. Linux Studio 21 tests passed, eight live layout captures;
Windows and Android Studio successful. Artifact 15750092731 re-signed
locally with permanent certificate pin
d514e4735518c938244319e6a41897767439a6e1f0c1458f387fcfec21d95a28.
V14 release APK 13385341 bytes SHA256
9d94a11d57e2bd918a82737777c096921f9adc6dbc100a9dcd7668b976f22299.
Verified v2/v3 cryptographically, identical non-signature ZIP payload,
CRC, dex and aligned AArch64 library. Official apksigner unavailable
locally; in-place device update still unconfirmed.

V15 adds an editable static ECS world in Game, independent of the existing
auto-reset physics demo. Actual imported first-primitive GLB geometry
and procedural cubes can be inserted; duplicate instances share a mesh
inside the editor; delete releases unused scene meshes. Stable local
object IDs and sanitized library basenames, not serialized ECS handles
or external paths. Scene owns full render meshes under the existing
256 MiB import budget; copying or restoring may fail safely for
insufficient memory. Object list, XYZ position/scale and Y-axis rotation,
CPU unlit 320x180 preview refreshed on edits, EN/RU. CPU preview refuses
over 60000 triangles rather than truncating geometry; this is not an
import limit. ECS slot capacity 4096 objects. Static scene does not yet
support physics, arbitrary parent hierarchy, mesh picking, editor gizmos,
full glTF materials or lighting. Global physics transport hidden while
editing. Separate preview not yet GPU accelerated.

Single atomic OEPROJ02 file embeds V1 demo data plus scene mode and
validated object records; backwards reads OEPROJ01. Both new scene and
old demo/timeline rebuilt before replacement. Scene load reads referenced
GLB originals from library, missing/invalid resource rejects load;
synchronous restoration can take time and temporarily require double
memory. References remain local to installed library, not portable
archives. No resource duplication when reopening library originals.
Four new tests: create/duplicate/delete/restore, reject path/missing
asset, V2 roundtrip and old-format compatibility/corruption, and real
GLB insertion/shared mesh/restoration. V15 versionCode 15, unchanged
package, signing and artwork. Source committed; new CI/device QA pending.
Next: verify, improve inspector transforms/picking/scene hierarchy,
material editing, project portability and background loading. XR remains
mandatory optional direction; no new placeholder workspaces.

## V16 — PNG sprites and practical scene workflow (owner device feedback)

Owner tested V14 and reports seeing animations/spheres and imported PNGs
without useful editing actions. Uploaded APK inspected: ZIP CRC valid,
AArch64 native library, certificate SHA256 pin matches both signing
schemes, native text confirms scene insertion pending. V15 source already
implements static GLB/cube scene editor and project V2; CI #693 queued
at inspection, not yet certified. Prioritize actual resource usage over
new formats or workspaces.

V16 connects existing saved PNG resources to real core texture/material/
quad assets and ECS entities. Aspect-correct sprite quad, initial scale
3, translation and scale XYZ, Z-axis rotation for PNG (GLB/cube retain Y
rotation), duplicate/delete and shared mesh/texture resources. Original
pixels stored in texture under shared import budget; source file remains
unchanged. Restore PNG references from library using existing OEPROJ02
record layout (new PNG records require V16+; V1/V2 GLB records retain
meaning). Opt-in CPU alpha cutout: alpha below 128 skips color/depth,
remaining pixels opaque. No smooth alpha blending or arbitrary material
assignment yet. Existing opaque draw API unchanged. Scene camera
distance control, viewport above object list, obvious resource insertion
buttons, selected asset label, auto-select reopened assets, shortcut back
to library. Normal startup and New Project now open editable blank scene,
physics demo remains accessible; old demo smoke behavior retained.
New regressions for cutout depth, imported sprite render/shared texture/
restore, PNG project record roundtrip and unsafe paths. Static editor
only, no general gameplay, sprite animation, material assignment to
arbitrary meshes, or scene picking gizmos yet. VersionCode 16, same
package and certificate policy. Original brand and existing batch test
limits retained. V16 compilation and physical device QA pending. Signing
private key not mounted in current execution session; do not regenerate
or distribute debug APK as upgrade. Use original key or configured CI
secrets when available. Next: verify V16 and real user resource workflow;
then editable materials, texture assignment and animation of project
objects before expanding formats. XR requirements preserved.

## V17 — opt-in GPU viewport (experimental feature branch)

Base: V16 commit 3f64825c596128f8e96b5cff7fe9ad24875ef5b8; V16 CI
still queued at inspection. Develop independently in
feature/inferno-v17-gpu-viewport. Main, rust-universal-core and original
signed V14 APK remain unchanged.

Editable Game scene can now select CPU (default) or GPU preview.
The latter uses the existing oe-gpu wgpu renderer, a separate lazily
created device, cached mesh/material/texture snapshots and reusable color
and depth targets, with explicit synchronous RGBA readback to egui.
Insert/remove of distinct assets invalidates the snapshot; transforms
and camera edits reuse it. Profile dimensions remain ECO/Balanced/High/Ultra.
Render only on dirty edits, not continuously. Selecting CPU or GPU errors
release the GPU preview and return to CPU cutout, with diagnostic text.
The GPU adapter name and reported kind are displayed; logical resident
bytes share the scene import Budget and are not real VRAM or RSS.

Opt-in GPU alpha cutout matches CPU threshold 128 and writes opaque
surviving pixels; transparent fragments do not write depth. Existing
opaque API still rejects alpha-bearing assets. Directional geometric
Lambert lighting and ambient slider are available in GPU mode; CPU
fallback remains unlit. Camera orbit/elevation and distance work in both.
All controls have English/Russian labels. Project format OEPROJ02 and
saved assets unchanged; preview settings are session-only. No new
workspaces, RPG systems or artificial AI responses.

The GPU path can block the UI during device creation/upload/readback;
it is a diagnostic integration, not a production asynchronous viewport.
Separate device may be unsuitable for some Android drivers. Shared-device
zero-copy presentation, background staging, real hardware timings,
smooth alpha, PBR, editable materials, normal maps and shadows remain
open. Test limit 60000 triangles is retained for both preview paths;
original geometry is unchanged. GPU resource budgets are cooperative.
No frame rate or physical A523 compatibility promised.

CI adds exact alpha 127/128 and depth-order checks to render_smoke and a
separate software-Vulkan Studio integration test for cache/release.
Feature branch CI builds desktop and ARM64 debug smoke only; unchanged
trusted-branch release signing policy. Do not install a debug smoke APK
over the permanent signed app. Compilation, CI, physical device and
release signing are not yet confirmed. Next: verify V16/V17 independently;
measure device behavior, implement shared-device rendering and editable
materials; then AI Hub with explicit provider adapters and secure keys,
typed node graphs with bounded execution, and their integration. Keep
the general-purpose core independent of game genre and model provider.

## V18 — per-object material editing (feature branch)

Base: V17 79cc5f0b3c89bcadf432603e960ca09d68959ab2. Its CI
run 47166129345 was queued at inspection; V18 is an independent
experimental branch, feature/inferno-v18-materials, not a merge or release.

Select a cube, GLB or PNG object in Game; edit its RGBA base color in
the inspector or Materials workspace. In Assets select a decoded saved
PNG and press Assign PNG to selected object. The renderer now uses that
texture and the object's own tint, including on meshes. A duplicated
object inherits the material values but subsequent edits are independent.
PNG textures share storage by library basename, geometry remains shared;
unreferenced textures and meshes are released. Changes invalidate GPU
snapshots, and both CPU and GPU previews consume the same material.
Reset restores the original source PNG for sprites or the default
untextured orange material for meshes. Missing assets or invalid paths
reject the operation. This is still nearest sampling and binary alpha
cutout (integer threshold 128), not smooth blending.

OEPROJ03 adds optional RGBA tint and validated local PNG basename to
each object record; bounded decode, checksum and atomic slot replacement
retained. V1/V2 reads use default material settings; V3 files are not
readable by V16/V17, so back up existing projects before resaving.
Referenced resources remain local to the private library. Restoration
and resetting a replaced sprite texture can decode synchronously;
large files can stall the UI or fail the shared cooperative budget.
No project portability or actual VRAM guarantees. New regression tests
exercise texture rendering, independent duplicate tints, shared allocation,
reset/delete/release, invalid texture refs and V1/V2/V3 persistence.
No new dependency, original branding and signing policy unchanged.

V18 does NOT implement PBR metalness/roughness, normal maps, shadows,
smooth alpha, arbitrary shaders, or a GPU-native asynchronous viewport.
No AI API or node execution changes in this slice. Next: verify V17 and
V18 CI and device behavior; implement physically based materials with
actual GPU shader tests, then provider adapters and typed node execution.
Only debug smoke CI artifacts on this feature branch; no signed upgrade.

## V19 — direct-light PBR and shadow preview; V20 optimization foundations

Development consolidated in rust-universal-core at the owner's request;
no further per-version branches. V18 head 0ec22e4212065dfd2e5f2e02cac7c0c123224a93
CI run 47172115914: Android Studio ARM64 and native-adapters successful,
Linux/Windows core successful at inspection; Studio desktop results were
still running. These are V18 results, not validation of V19.

V19 adds opt-in direct-light metallic/roughness GPU BRDF (GGX distribution,
Schlick Fresnel, Smith approximation, sRGB decoding/encoding), per-object
quantized metallic/roughness, and a GPU PBR toggle. Existing unlit and
Lambert modes remain. Geometric derivative normals only; no normal maps,
smooth authored normals, HDR/IBL or full glTF PBR import. OEPROJ04 stores
two additional bytes per material; V1/V2/V3 readers use defaults.
Older applications cannot read V4 files; back up projects before saving.

Optional single directional depth map with alpha-cutout caster pass,
3x3 PCF, finite orthographic region centered on the scene editor focus;
256/512/1024 resolution for ECO/Balanced/High/Ultra (High and Ultra share
1024). Shadows outside region are not computed. Fixed bias is an initial
approximation; acne/peter-panning and performance need device validation.
Shadows default off. CPU fallback is still unlit/cutout. No smooth
alpha or point/spot/multiple-light shadows. Resource allocation is
cooperative; shadow depth is transient and charged during rendering.
Actual render still synchronous on UI thread, separate GPU device/readback.

V20 foundations: cache local mesh bounds, reject only when all eight
corners lie outside one homogeneous clip plane; preserve original total
triangle caps. GPU considers camera-visible draws and shadow-visible
casters separately. CPU clipping now uses bounded stack arrays instead
of two heap allocations per triangle. Tint-only edits update the
resident material snapshot without reuploading geometry/texture; metal
and roughness are draw parameters. Texture replacement still rebuilds
the snapshot. No measured speedup asserted. New test cases cover PBR
pixel response, actual displaced cast shadow, tint changes without
allocation changes, frustum bounds, clipping and V4 persistence.

Owner requested finishing graphics before delivering an APK. VersionCode
19 source only; no release APK claimed. Automatic CI still builds per
existing workflow; new changes must pass Rust/WGSL tests and Android
link, then verify actual A523 rendering, memory, responsiveness and
upgrade with the original signing certificate before distribution.
Remaining visual acceptance work: normal textures and authored normals,
smooth transparency/material sorting, resource and shadow target reuse,
shared-device asynchronous GPU presentation, lighting/quality benchmarks,
editor viewport/asset usability. Larger visual systems (terrain, water,
particles, skeleton animation, XR) remain separate later work. Do not
mark the full graphics roadmap finished based on this source slice.

## V20 — normal maps and directional light editing

V19 CI 47174072827: Android ARM64 Studio, Linux/Windows Studio and core
tests passed. Software Vulkan render_smoke passed PBR, 437 shadow-darkened
receiver pixels, cutout and resident resources. Native adapter job failed
later in import_scene because its exact-budget test reserved 256 bytes
for uniforms but missed the additional 4-byte dummy depth texture.
Adjusted the explicit test allowance; full native retest required.
No physical GPU benchmark inferred from llvmpipe.

V20 adds optional normal texture per material in core Assets with
validated references and texture lifetime. GPU uploads the normal
texture once by ID, reconstructs tangent basis from world-position
and UV derivatives, uses linear RGB (+X tangent/+Y increasing UV)
only in PBR mode; degenerate UVs retain geometric normals. No authored
smooth normals, normal strength, mip filtering or GLB material import.
Assets can assign a saved PNG as normal map on the selected object;
Materials can remove it or reset material. Shared normal/base texture
references are retained until unused. OEPROJ05 stores the local PNG
basename and reads V1..V4; older Studio versions cannot read V5.
Light azimuth/elevation affect both Lambert and PBR. Light settings
remain session-only. New tests cover normal response, reference
lifetime, project migration and normal map restoration.
VersionCode 20 source only. No signed APK distributed.

Outstanding: viewport direct manipulation, smooth transparency/sorting,
actual environment reflection, authored normals and fuller glTF,
asynchronous shared-device viewport, shadow target reuse and
hardware/device QA. APK distribution deferred per owner. Original
signing credentials not used or committed.


## V21 — material alpha modes

Core Assets supports Opaque (ignore alpha), Mask (default, threshold
128), and Blend (straight-alpha source-over). GPU scene snapshots use
a shared explicit bind-group layout for opaque and blended pipelines.
The latter is allocated only when a snapshot contains a blend material.
Opaque/masked surfaces write depth first; blend surfaces retain depth
testing without writing depth, sorted far-to-near by projected mesh
bounds center, with original submission order for ties. Blend surfaces
receive shadows but do not cast them. Opaque ignores texture/material
alpha in color and shadow passes. Legacy strict opaque API still
rejects alpha-bearing inputs and blend material mode.

Source-over happens in the existing RGBA8 display-space target, not
linear HDR. This is approximate object sorting, not per-triangle or
order-independent transparency, refraction, or physically based glass.
Intersecting or concave meshes may show ordering artifacts. CPU fallback
respects Opaque and uses Mask for Blend; no CPU smooth blending.
Studio Materials exposes alpha modes and stores them in OEPROJ06.
Older V1..V5 files default to Mask. V6 cannot open in older versions.
New GPU smoke checks known composite colors independent of draw order,
opaque depth occlusion and alpha override; project migration and
material duplication/restoration tests extended. No measured speedup.
V20 CI was still queued at V21 inspection; V21 requires verification.
VersionCode 21 source only, no distributed APK or signing key use.
Remaining graphics work: environment reflection/HDR, viewport tools,
asynchronous presentation, quality/performance QA and richer assets.


## V22 — linear HDR, analytic environment and post processing

V20 CI 47198374561 and V21 CI 47199106013 both passed native-adapters,
Android Studio ARM64 and Linux/Windows Studio/core jobs; macOS jobs
still queued at inspection. The earlier import-scene budget regression
is resolved. This is software-Vulkan verification, not physical GPU QA.

An optional HDR snapshot renders PBR surfaces and transparency into a
linear RGBA16Float attachment, then a separate fullscreen GPU pass maps
to the existing RGBA8 output. Exposure uses 2^EV, Reinhard tone mapping
and sRGB encoding. Bloom is a bounded 9-tap bright-pass gather at radius
3 pixels (not a broad multiscale blur). Emission adds up to 8 times the
linear base albedo; it does not illuminate other objects. Analytic
hemisphere reflection uses the reflected view direction, roughness and
Schlick Fresnel; no HDRI import, cubemap convolution, scene reflections
or full physically based IBL. Optional procedural sky uses world-space
perspective camera rays; otherwise use a user-selected solid background.
HDR is disabled by default; HDR requires GPU PBR. The regular RGBA8
path and CPU fallback remain. HDR resources and extra post/sky uniform
bytes are transient and included in the logical render budget, not real
VRAM accounting. Switching HDR recreates the GPU snapshot; exposure,
emission and bloom adjustments do not reupload geometry.

OEPROJ07 persists one additional quantized emission byte per material,
reads V1..V6 with zero emission defaults, and cannot be opened by older
Studio versions. Camera, background, HDR and light settings are
session-only. Tests added for reflection, exposure above-unity radiance,
bloom outside geometry, sky orientation, budget errors and V7 migration.
VersionCode 22 source only; CI not yet confirmed for V22.
Remaining: richer HDRI and authored normals, broad bloom, viewport tools,
asynchronous shared-device presentation, shadow/HDR attachment reuse,
particles/VFX, hardware QA. No release APK requested at this stage.

## V23 — interactive viewport

Scene preview supports nearest transformed local AABB picking, camera orbit
and focus/reset, world XYZ translation, local axis scaling, single-axis
rotation (Y for models, Z for sprites), screen-space grid and handles.
Snap steps: 0.5 units, 0.1 scale, 15 degrees. Bounded 64-entry transform
history; one entry per viewport drag, numeric inspector changes recorded
individually. Deletion removes history for that object. No undo of asset
or material edits, no arbitrary three-axis rotation or exact triangle
picking. Grid and handles are editor overlays, not depth-tested geometry.
Camera/tools/history are session-only; project format OEPROJ07 unchanged.
New picking, projection, snap, history and scene integration tests.
V22 CI still running at inspection; V23 source requires CI and physical
touch validation. No APK release or signing changes.


## V24 — particle simulation and editable VFX preview

V22 run 47220323436 and V23 run 47221603271: all 17 jobs passed,
including macOS, Windows, Linux and ARM64 Android. No physical tablet QA.

Core particles module: dependency-free deterministic seeded emitters,
continuous fractional emission and burst, bounded preallocated CPU pool
(up to 65,536), lifetime, velocity, acceleration, size/RGBA interpolation,
saturation counters and cooperative memory reservation. Hosts may advance
one pool and submit multiple emitters. Not a GPU compute simulation.

Game / editable scene / Particle effects: enable one live preview,
choose Fire, Smoke, Sparks, Rain, Snow or Magic; play/pause/restart,
burst 64 particles, place emitter at selected object, adjust spawn rate,
lifetime, spread, XYZ position/velocity, vertical acceleration, initial
and final size/color. Position copies the selected transform at click;
does not attach/follow. Preview fixed 60 Hz steps, at most six per UI
update; long inactive gaps are dropped. Profile caps ECO 64, Balanced
128, High 256, Ultra 512. Quality changes may reset preview and memory.
Pool releases on disable. Eight quantized age materials share one
radial texture and billboard mesh. GPU preloads palette without drawing
dummy geometry; particles enter the existing depth-tested sorted Blend
pipeline, never cast shadows. CPU uses alpha mask instead. Fire, sparks
and magic have HDR emission; no lighting of other geometry. Preview
renders at profile update cadence, not measured display FPS. Rain/snow
are point-emitter billboards, not full weather simulation.

VFX is opt-in, session-only and not saved in OEPROJ07. Eight highest
u64 material IDs reserved for preview; records with these extreme IDs
are now rejected. Additional preview allowances are 520 draws / 1040
triangles. No new workspaces or signing changes. Regression tests:
pool lifecycle/determinism/budget, CPU occlusion, shared palette and
GPU preloading. V24 CI pending. Next: GPU optimization and device QA;
persistent multiple scene emitters, collision, GPU instancing and VFX
node integration remain future work. APK distribution still deferred.


## V25 — retained GPU attachments and frame worker

V24 CI 47301930945 was still queued/running at inspection; V25 does not
claim V24 or V25 tests passed. V22/V23 full CI remains confirmed.
Studio enables optional FrameTarget attachment caching: shadow depth
(including dummy), linear HDR texture and aligned readback staging are
retained and charged to the shared logical budget. Shadow size changes
replace the old attachment; disabling HDR releases its texture on the
next render; disabling the cache or dropping the target releases all
cached resources. Existing GPU APIs default to transient attachments,
preserving legacy exact-budget tests. New regression checks repeat
HDR/shadow/readback with identical byte accounting and release.

A dedicated native worker owns the prepared GPU state during frame
rendering and synchronous readback; the UI submits at most one job and
polls a bounded result channel. Snapshot upload, device initialization,
CPU fallback and texture upload to egui remain synchronous. Old displayed
frame stays visible while pending. Camera overlay uses the camera of the
last displayed frame; object changes may be temporarily ahead of it.
Asset changes and tint edits during a pending job discard its stale
image; pending updates are applied when the state returns. A worker
error falls back to CPU. Dropping preview disconnects the channels; a
running frame can finish before its resources are released. No unbounded
frame queue, no cancellation of already submitted GPU work. Separate
GPU device and CPU readback remain; this is not shared-device zero-copy
presentation. Worker wall time (render plus readback, not display FPS)
is exposed in UI. Particle updates now follow the configured profile
cadence; paused effects avoid unnecessary renders. Per-draw uniform
and bind-group allocation remains, GPU instancing remains future work.
No physical performance improvement measured. Added software Vulkan
worker and cache tests; V25 build pending. VersionCode 25 source only,
no signed APK distributed. Next: verify CI and fix regressions, measure
actual device responsiveness, complete release-signing/device QA.

## V26 candidate — asset import and placement repair

The V25 Android screenshot exposed the old 3,000-triangle sampled
wireframe in the resource workspace. Replaced it with a solid,
depth-tested, face-lit 384x216 reference preview of every decoded
triangle (explicit one-million-triangle preview limit; error rather
than sampling). No geometry duplication in that preview. Added direct
library-to-scene placement through the import worker, inline placement
button and automatic framing of the selected model. Raster formats:
PNG, JPEG, BMP, WebP, GIF (static), TIFF (default image), TGA, ICO,
PNM. Stored original bytes are preserved and each decoded raster can
be used as sprite, base texture or normal map. Non-PNG raster decoding
uses image 0.24.9 with explicit dimension and cooperative memory limits;
the decoder allocation limit is not a hard process memory cap.
GLB scene import now flattens all supported triangle primitives in the
default scene with node transforms, bounded by total geometry and memory.
Static geometry only: original GLB textures/materials, skinning, morph
targets, animations, sparse accessors, compression and external buffers
remain unsupported. Existing single-primitive APIs unchanged.
New scene hierarchy, limits, direct-placement and format regression tests.
This is a source candidate; CI and physical device QA required before
distribution. Further format priorities: OBJ/MTL, glTF + external files,
FBX, STL, PLY, DAE, SVG, PSD, DDS/KTX2, audio and animation.

### V26 material/format follow-up
Importer dependency lock synchronized from Studio build graph; Android
locked import check passed. Raster round-trip test failure is being
diagnosed (new test reports individual codec). Static GLB assets with
a common material now decode embedded PNG/JPEG base-color texture,
base color factor (linear to sRGB approximation), scalar metallic,
roughness and alpha mode. Preview applies texture and face lighting,
CPU alpha uses mask. Scene placement, duplicate and restore reuse the
embedded texture, with per-object editable material and reset to
imported defaults. Multiple distinct materials or unsupported embedded
image give an explicit geometry-only warning; extra material channels,
custom alpha cutoff and sampler differences are warned about. No
skinning or animation evaluation. Source textures copied into budgeted
preview storage; no external path resolution. Scene triangle cap raised
to one million (not a measured device performance guarantee).
OBJ supports static triangles and convex planar quads, UV and negative
indices; MTL and normals not evaluated. STL supports strict ASCII and
binary triangles, no STL color attributes. Original bytes preserved,
scene placement and project reload share existing library flow.
No FBX, glTF external resources, rig/animation or complete multi-material
implementation yet. No new APK distributed. CI pending.


### V26 — GLB skin/clip preview

The preceding multi-material revision 4d3153c passed the full CI
(47333725668). New reference skinning evaluates the node hierarchy,
inverse bind matrices and up to four joint weights per vertex. GLB
animation supports LINEAR/STEP independent translation, quaternion
rotation and scale channels; normalized u8/u16 and float weights.
Skinning uses world-space joint matrices on original local vertices.
Rigid animated mesh nodes are also supported. Original triangle
topology, UVs and material groups are retained. Unsupported rig features
produce a visible warning and keep static geometry usable.

Resources preview exposes named clips, time, play/pause/stop, speed
and loop. Editable Game scene exposes Character animation on a selected
source; expand this panel to advance its clip. CPU preview only during
deformation; copies of the same source share the pose, not independent
players. Bounds update with geometry, and per-source playback is
session-only. Bind pose resets to the original joint rest transforms.
No GPU skinning, clip blending/state machine, morph or cubic spline
tracks, >4 influences, rig retargeting or editing. This is a reference
implementation, not a measured tablet performance result.
Tests cover weighted pose interpolation, inverse bind, two material
parts, static fallback, scene deformation and bounds/release. Latest
source requires CI and device testing before signed APK distribution.


### V28 — fixed scene workspace
Viewport and its touch/mouse controls stay above the independently scrolling inspector. Rendering, camera, object properties and material controls have collapsible panels. Scene quality override selects Auto/Eco/Balanced/High/Ultra (up to 960×540); High/Ultra enable bilinear CPU texture sampling. The original nearest-filter reference API is unchanged. New layout and filtering require CI and real device validation; no claim of FPS or GPU skinning improvement.

### V27 — viewport repair (tablet feedback)
Camera no longer uses a fixed 2–30 world-unit range. Fit uses the
selected mesh bounds after applying its actual transform, with scale-
dependent near/far clipping, logarithmic distance, adaptive grid and
clipped grid segments. GLB initial sampled pose is shared by scene
and resource preview; original local vertices remain in the rig.
Touch pinch/pan and single-finger orbit/gizmos; mouse wheel zoom and
middle/right-drag pan. Large viewport mode, proportional scale and
step buttons. Tests cover rendering tiny and large imported triangles
(0.0001–1000 units) after auto-focus. Source changes pending CI and
physical touch testing; the reported specific character was not
available as an original GLB fixture. AI Hub is postponed until this
viewport repair is validated.

### V29 — native-quality viewport
Default scene and resource model rendering use physical viewport pixels (logical size × display scale), not fixed 384×216. Scene fills available width independently of height; projection and GPU sky use actual aspect ratio. Native is the default; lower resolution is an explicit manual scene choice. CPU linear texture filtering is always enabled in these previews. No per-frame triangle/draw cap in Studio; existing resource validation, checked allocation and shared memory budget remain. CPU frame size uses checked allocation rather than a 4096 cap; GPU uses actual device texture limits. Unsupported GLB channels and skinning limitations remain explicit. Original mesh/texture data are not resampled. CI and device test pending.

### V32 — smooth shading foundation
GLB float NORMAL attributes survive primitive decoding, node transforms and CPU skeletal poses. Vertex layout now includes normals; CPU/GPU preview interpolate normals rather than relying solely on a per-triangle normal. CPU preview uses linear-light directional and hemisphere fill; CPU scene exposes the lit/unlit switch. GPU vertex upload and shaders carry transformed normals with geometric fallback for missing data. No mesh simplification. Tangent import, full PBR channels, GPU skinning, MSAA and environment maps remain future work. CI and real model comparison required.

### V36 HDRI / IBL
The HDR controls in both viewports can load a readable local Radiance RGBE .hdr file by path (standard -Y +X orientation, modern scanline RLE or uncompressed RGBE; legacy repeat encoding is not supported). The original float panorama stays at source resolution. Select derived IBL resolution and sample count explicitly; CPU convolution produces cosine-weighted irradiance and GGX reflection mip levels, uploaded as RGBA32Float, with analytic split-sum BRDF fit. The procedural sky remains a separate background, not the loaded panorama. No Android document picker integration or EXR support yet. GPU tests and physical-device comparison required.
