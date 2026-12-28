# PhiStudio 2.0 Alpha 5

An isolated Android experiment on the [WebView research branch](WEB-PREVIEW-RESEARCH.md).
The APK uses package `com.phistudio.alpha`, a local test signature and its own
private storage. It targets ARM64, Android 10 or later and a current Android
System WebView. The main app, its projects and the plugin SDK are unchanged.

[Android ARM64 APK](../tools/alpha/downloads/PhiStudio-Alpha-5-arm64.apk) ·
[Projects](../tools/alpha/downloads/PhiStudio-Alpha-5-projects.png) ·
[Workspace](../tools/alpha/downloads/PhiStudio-Alpha-5.png) ·
[Compact workspace](../tools/alpha/downloads/PhiStudio-Alpha-5-compact.png)

## Try it

1. Launch in landscape. Choose **Continue editing** in **Projects**.
   On first launch **Meridian** opens at 18 s, beat 42, with a Move X
   event selected. Try changing **Start value** and pressing **Undo**. The two
   vertical timelines share the playhead. Time increases upwards.
2. Drag the beat ruler to scroll with any tool. In **Select**, drag vertically to
   scroll, including over unselected objects. Tap to select before dragging
   a note or event. Tapping the grid leaves playback time unchanged.
   Use the transport slider to seek. Drag empty note space sideways
   to pan the camera. Tap **X** to recenter it. **Lock X** locks horizontal
   navigation while allowing note edits. **Grid** controls snap, columns, zoom,
   note width, ruler labels, subdivisions and camera. Pinch around a beat to
   zoom without placing a note. The decimal counter stays on the playhead.
   The vertical guides mark X = ±675. Drag the divider between grids or
   the left edge of the inspector to resize. Both sizes persist locally.
3. Pick **Tap**, **Flick** or **Drag** to place notes. Draw a **Hold** in either
   direction. In **Select**, drag the lower handle to change its start, the
   upper handle to change its end or the middle to move the whole note.
   The inspector accepts exact start and end beats such as `3:1/7`, along
   with side, fake flag, speed, size, alpha, vertical offset and hit tint.
4. Choose **Event** and drag upwards in a free part of a track. Switch back
   to **Select** to move an interval or drag its ends. Use **Curve and links**
   for easing bounds, link groups and the Bézier editor. The core rejects
   overlaps on the same track. The eye opens **Visible tracks**. Hidden
   channels remain in the document and preview.
5. Turn on **Add** for additive selection or use **Box** across the grids.
   Drag the selected group or use **Edit** and **Tools** to copy, cut,
   paste, duplicate, relocate, scale, mirror, repeat or change properties.
   Both notes and events can participate. Swipe with **Erase** to delete
   a stroke in one undo step. **Panels → History** navigates the undo stack.
6. The sidebar opens **Panels**, **Chart** and history. **Chart** manages judge lines, parent relationships, line properties,
   groups, tempo keys and metadata. **Multi-line** overlays other lines.
   **Panels** toggles panels and theme. **Creation defaults** sets the
   initial properties of new notes and lines. Existing objects retain theirs.
7. **Projects** creates a chart, opens a copy, loads a sample (including 2,400
   notes across four lines) or imports local JSON, PEC, ZIP or PEZ. Choose
   the chart inside a multi-chart archive. To use separate media, expand
   **Project with music and artwork**, choose both files and create a project
   or use the current standalone chart. This starts a new edit history.
8. **Preview** opens native playback. Swipe vertically to scrub. **Editor**
   returns to the workspace. **Panels → Audio** controls music and hit
   volumes, per-kind delays and waveform visibility. **Preview settings**
   configures chart effects, particles, note scale, line highlighting and HUD.
9. **Save** creates a private snapshot. A saved copy from a package shares
   its resources. **Projects → Export ZIP** writes a portable project with media
   to Downloads. **Export JSON** writes only the RPE chart. Exports retain
   the current dirty state. The original source file stays untouched.

Alpha uses the core recovery file for unsaved work. After process death it
restores the document, resource location, line and beat at the last successful
edit checkpoint. Undo history and clipboard entries are session-local. Saving,
discarding changes or undoing back to the saved state clears recovery. Export
important work before uninstalling. A different signing key can require a
fresh install.

## Scope

- Android import limits are 8 MiB for standalone charts and 256 MiB for
  packages. Core extraction checks paths, duplicate names, file types and
  size limits (1,024 entries and 512 MiB expanded). Separate music and
  illustration inputs are capped at 64 and 32 MiB respectively.
- The editor supports 1–128 lines, 20,000 notes and 10,000 standard events
  across the first four layers. The event grid edits Move X, Move Y, Rotate,
  Alpha and Speed. Custom multi-node curves are protected. Storyboard and
  shader authoring, plugins and multiplayer remain outside this build.
  Some charts can be edited even if the native preview cannot render them.
- Time follows the chart tempo map and the native Phira transport. The
  supported playback rates are 0.25, 0.5, 0.75, 1 and 1.5. The interface
  is English. UI preferences are stored separately from project files.
- The [Svelte interface](../tools/alpha/App.svelte) is compiled into a local
  HTML asset. The WebView has no network or file access. Only the Android host
  handles picker URIs and publishes downloads. A single worker sends revisioned
  commands to the [Rust session](../crates/phistudio-prpr/examples/alpha/mod.rs).
- The GL thread consumes immutable snapshots and renders the original prpr
  Preview into a clipped Android TextureView above the WebView. Java samples the native
  clock about every 33 ms and Svelte interpolates between samples. A single
  local note edit can send one changed note to the WebView. Adjacent edits
  use native incremental preview when possible. Skipped revisions and
  structural changes fall back to a full projection or scene rebuild.

## Reproduce

Use the repository Rust toolchain, Node 22 with npm, a Linux Android build
environment as in the probe, Android platform and build tools 35, NDK r27c,
a JDK and zip. Set `ANDROID_HOME` and `ANDROID_NDK_HOME`. Install the Rust
`aarch64-linux-android` target. Run from the repository root.

```sh
npm ci --prefix tools/alpha
tools/alpha/android/build.sh
```

The script checks and bundles the UI, builds the native example, signs and
verifies `artifacts/checks/alpha/PhiStudio-Alpha-5-arm64.apk`. Its local debug
keystore stays in that ignored directory. Do not use this key for production.

The Linux integration check needs Chromium, Python Playwright, Xvfb, xauth
and Mesa. It captures the actual initial workspace at five logical screen
sizes and writes `Alpha-5-projects.png`, `Alpha-5.png` and `Alpha-5-compact.png` to `artifacts/checks/alpha/`.
Checks include playhead position, partial glyph pixels at both canvas edges,
a delayed Rust reply, crossing notes, two-finger gestures, touch cancellation,
mixed selections, edit history, creation defaults, crash recovery and a
two-chart archive with silent test audio.
It runs the compiled UI against the Rust protocol over stdio,
simulates the platform picker and transport, then replays the editing sequence
through prpr in a virtual display. It does not exercise Android JNI, storage
permissions, lifecycle or device performance.

```sh
npm --prefix tools/alpha run check
npm --prefix tools/alpha run build
cargo build --locked -p phistudio-prpr --example alpha-host
LIBGL_ALWAYS_SOFTWARE=1 python3 tools/alpha/check.py
```
