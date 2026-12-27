# PhiStudio 2.0 Alpha 3

An isolated Android experiment on the [WebView research branch](WEB-PREVIEW-RESEARCH.md).
The APK uses package `com.phistudio.alpha`, a local test signature and its own
private storage. It targets ARM64, Android 10 or later and a current Android
System WebView. The main app, its projects and the plugin SDK are unchanged.

## Try it

1. Launch in landscape. **Meridian** opens at 18 s, beat 42, with a Move X
   event selected. Try changing **Start value** and pressing **Undo**. The two
   vertical timelines share the playhead. Time increases upwards.
2. Drag the beat ruler to scroll with any tool. In **Select**, tap empty grid
   space to seek or drag vertically to scroll. Drag empty note space sideways
   to pan the camera. Tap **X** to recenter it. **Lock X** locks horizontal
   navigation while allowing note edits. **Grid** controls snap, zoom and camera.
3. Pick **Tap**, **Flick** or **Drag** to place notes. Draw a **Hold** in either
   direction. In **Select**, drag the lower handle to change its start, the
   upper handle to change its end or the middle to move the whole note.
   **Add** toggles additive note selection. Tap notes to include or exclude
   them, or use **Box** to extend the group. **Tools** can place notes at the
   playhead, select all notes on the line or mirror the selection across X = 0.
   Mirror and group deletion each take one undo step.
4. Choose **Event** and drag upwards in a free part of a track. Switch back
   to **Select** to move an interval or drag its ends. The inspector edits
   beats, values, endpoint linking and preset easing. The core rejects overlaps
   on the same track. Try a new layer if the track is full. The eye opens
   **Visible tracks**. Hidden channels stay in the document and preview.
5. The line selector changes the active judge line. **Multi-line** overlays
   notes from other lines for reference. **Windows** toggles panels and theme.
   Swipe the bottom toolbar horizontally if a tool is offscreen. **Preview**
   opens native playback. **Editor** returns to the workspace.
6. **File** creates a chart, opens a saved copy, loads a sample (including
   **2,400 notes** across four lines) or imports a trusted local RPE JSON.
   The picker reads a copy. The original file stays untouched.
7. **Save** creates a new private snapshot. **File → Export JSON** writes a
   separate RPE JSON to Downloads, leaving the private save state alone.
   Reimport it to check a round trip.

There is no automatic recovery after process death. Export work you want to keep
before uninstalling or replacing a test build. An independently generated test
key can require uninstalling an earlier build.

## Scope

- Chart JSON only. Import is capped at 8 MiB, 128 lines, 20,000 notes
  and 10,000 standard events across the first four layers of all lines.
  The event grid edits Move X, Move Y, Rotate, Alpha and Speed. Custom easing
  curves can be viewed but cannot be authored here.
  Use a copy of a known chart. Archives, background images, music, custom
  assets, plugins and multiplayer are outside this build.
  A chart can be editable even if the native preview cannot render it.
- Timeline time follows the chart tempo map. It displays the selected line,
  with X initially displayed across the standard range of −675 to 675. The transport is
  silent and uses chart time. The UI is English and the theme is session-local.
- The [Svelte 5 interface](../tools/alpha/App.svelte) is compiled into a local
  HTML asset. The WebView has no network or file access. Only the Android host
  handles picker URIs and publishes downloads. A single worker sends revisioned
  commands to the [Rust session](../crates/phistudio-prpr/examples/alpha/mod.rs).
- The GL thread consumes immutable snapshots and renders the original prpr
  Preview into the area measured by the WebView. While playing, Java samples
  the native clock about every 33 ms and Svelte interpolates between samples.
  Each edit currently returns a full note and event projection and reloads the preview.
  The probe's playback measurements do not measure Alpha edit latency.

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
verifies `artifacts/checks/alpha/PhiStudio-Alpha-3-arm64.apk`. Its local debug
keystore stays in that ignored directory. Do not use this key for production.

The Linux integration check needs Chromium, Python Playwright, Xvfb, xauth
and Mesa. It captures the actual initial workspace at five logical screen
sizes and writes `Alpha-3.png` and `Alpha-3-compact.png` to `artifacts/checks/alpha/`.
Checks include a delayed Rust reply, overlapping notes and touch cancellation.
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
