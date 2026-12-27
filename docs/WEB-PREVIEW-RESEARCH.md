# Web interface feasibility, first experiment

Baseline `f6c93ad`. Keep the shipping editor unchanged while testing a transparent
HTML layer above the existing native preview. Defer the egui upgrade and SDK
version change. The first decision is whether the window system can compose both
layers with correct input and acceptable frame times.

## Existing boundaries

- [Runtime](../crates/phistudio-app/src/runtime/mod.rs) sizes the render target,
  records its GL name, builds egui shapes, handles picking and transport, renders
  prpr, then calls `gui.draw()`. [Resolution](../crates/phistudio-prpr/src/resolution.rs)
  retires the old target on resize. A GL name cannot identify the same texture
  in an unrelated WebView process. Keep the final textured quad in Macroquad.
  [Preview](../crates/phistudio-prpr/src/inspection.rs) already exposes
  `render_texture()`. Reserve `snapshot()` for comparisons. At 1280 × 720 and
  60 Hz one RGBA8 copy alone moves 211 MiB/s before encoding or IPC.
- [Preview UI](../crates/phistudio-app/src/preview_ui.rs) fits the project aspect,
  crops centered UVs and flips the texture vertically. Keep those operations
  native. Picking takes normalized top-left coordinates in the visible rectangle.
  Playtest takes bottom-left physical pixels. Preserve the 12-point pick radius
  and redraw after resize before picking. Keep audio time authoritative in Rust.
- A search for `egui::` under workspace crate sources matched 296 app files and
  zero in other crates. [SDK widgets](../crates/phistudio-sdk/src/ui.rs) and
  [layout](EDITOR-LAYOUT.md) already separate descriptions from rendering.
  Port the host widget interpreter incrementally. Keep permission checks,
  document revisions and gesture ownership in Rust. Treat plugin text as data.
  Tables, custom canvases, tree IDs, overlays and keyboard routing still need
  compatibility tests. No plugin JavaScript is required for this path.

## Reproduce the browser experiment

Run `python3 tools/web-preview/check.py` with Python Playwright, Pillow and
Chromium installed. The runner uses system Chromium when available. It loads
the local HTML into an empty page and records messages in memory.

All four configurations passed in headless Chromium 156.0.8078.79 on Linux.

| CSS viewport | DPR | Chart aspect | Physical playtest x, y, width, height |
| --- | ---: | --- | --- |
| 1280 × 720 | 1 | 16:9 | 0, 0, 1280, 720 |
| 1280 × 720 | 1.25 | 4:3 | 200, 0, 1200, 900 |
| 360 × 800 | 2 | 16:9 | 0, 598, 720, 405 |
| 1200 × 800 | 1.5 | 2:1 | 0, 150, 1800, 900 |

The probe checks screenshot alpha at the preview, panel and outer bars, mouse
and simulated touch picks, release over a panel and resize during capture.
A [Note Statistics](../examples/plugins/note-statistics/src/lib.rs) fixture
checks Button → UiEvent with null value and plain Label text. This exercises
the message shape only. The Wasm plugin, Rust host and native compositor
were absent. CSS pixels here equal editor points. Browser zoom, monitor changes
and independent editor scaling need separate validation.

## Next experiment and decision criteria

1. Start with [Wry](https://docs.rs/wry/latest/wry/struct.WebViewBuilder.html)
   on Windows using the existing Miniquad window. First verify access to a
   compatible parent handle, message pump and transparent child composition.
   Test Linux GTK/WebKitGTK and macOS WKWebView independently. A Tauri shell
   would still need these composition checks. If child layering fails, compare
   a separate preview window with CEF off-screen **UI** composition. Measure
   the cost of uploading dirty UI regions before adopting CEF.
2. Run the existing demo through prpr. Draw the cropped texture into the window
   under the HTML layer. Compare paused pixels against the current editor using
   the same chart time and [reference harness](../tools/preview-reference.py).
   Keep each pick tied to the last presented layout generation and project.
   Drop stale messages. A transparent pixel does not guarantee input pass-through.
   Give each gesture one owner and cancel on focus loss or layout change.
3. Compare identical 60-second playbacks after warmup with and without the layer.
   Record p50/p95/p99 frame times, input-to-present latency, process-tree RSS,
   dropped frames and audio drift. Require correct overlay occlusion, no duplicate
   actions and no frame readback in steady playback. Repeat at fractional scale,
   with a modal, playtest, continuous resizing and fullscreen transitions.
   Validate Android and iOS separately for touch, IME, lifecycle and GPU surfaces.

No native timing or platform support claim follows from the browser test.
The initial browser-only environment lacked Cargo, WebKitGTK and a hardware GPU device.

## Native experiment, Linux X11

The [native example](../crates/phistudio-prpr/examples/web-preview.rs) runs
the original prpr Preview on the bundled four-note demo. Macroquad draws the
1280 × 720 texture directly to a 960 × 540 window. A separate transparent
[Qt WebEngine window](../tools/web-preview/overlay.py) runs the existing HTML
probe at the same origin. X11 composes the two windows. Only JSON messages
cross the process boundary during playback. No video frames go through JS.

This isolates one composition strategy on Linux. Qt and Python are test tools.
The pinned Miniquad backend keeps its Windows HWND private, and this experiment
does not exercise Wry, native child windows, a desktop window manager, Wayland
or mobile. Never use the console message bridge for untrusted plugin content.

### Reproduce

Use the repository's Linux build prerequisites plus Xvfb, xauth, xcompmgr,
xdotool, Mesa software GL and Python with Pillow, psutil and PyQt6-WebEngine.
The runner creates a private X display for screenshots and synthetic clicks.
Run from the repo root with the default Cargo target directory.

```sh
CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked -p phistudio-prpr --example web-preview
LIBGL_ALWAYS_SOFTWARE=1 LP_NUM_THREADS=2 python3 tools/web-preview/native.py --seconds 60
```

The [runner](../tools/web-preview/native.py) writes paused PNGs and results.json
to `artifacts/checks/web-preview/`. Use `--seconds 2` for a smoke test. All three modes
loop the first 2.5 seconds of the same chart on Rust wall time. The live web run
also sends clock ticks at up to 30 Hz and checks that JS processes them.
The runner takes screenshots before timing and samples process-tree memory
once during the two-second warmup. RSS counts shared pages repeatedly.
PSS apportions them among processes. Both omit the supervisor, Xvfb and
xcompmgr. Frame intervals span consecutive Macroquad loop iterations.
They measure application throughput, not monitor presentation or dropped
display frames. Audio drift cannot be measured with this silent chart.

### Findings

- In the pinned Macroquad fork, `set_default_camera()` leaves the previous
  viewport in place. The first run put the judge line at y=180 instead of 270
  and cropped the image. Resetting the viewport before the final quad fixed
  alignment. A center pixel check now guards against this regression.
- The harness compares a paused frame before and after mapping the web layer.
  It detects the blue tap in the original pixels, clicks through the DOM,
  forwards normalized coordinates and requires native `pick_note` to return
  line 0, index 0 ten times. It rejects a stale layout generation.
- Rust serializes SDK `Effect::Panel` with Button and Label. A click returns
  a typed `UiEvent`, Rust counts the demo line's four notes and the DOM confirms
  the new label. The fixture models Note Statistics without loading Wasm.
- The click timer includes xdotool startup, the browser, Python forwarding,
  native picking and waiting for the next frame before acknowledgement.
  It cannot measure physical input-to-photon latency.

### Linux measurements

[Raw 60-second measurements](web-preview/measurements-60s.json) ·
[Native frame](web-preview/native.png) · [Frame with HTML panel](web-preview/overlay.png)

![Paused Phira demo with the HTML Note Statistics panel](web-preview/overlay.png)

The screenshots show the paused input check from the final smoke test.
The JSON contains the separate one-minute runs.

One run per mode, two CPU cores of quota, software GL, Xvfb, xcompmgr,
Rust 1.95 dev profile, PyQt6-WebEngine 6.140.1. Use `--mode native`,
`--mode live` or `--mode static` to repeat one path. A single-mode run writes
its own JSON file. The two web modes differ only in clock updates during timing.
The native baseline excludes the rest of the editor and egui.

| Mode | Frames/s | p50 ms | p95 ms | p99 ms | >16.67 ms | RSS MiB | PSS MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Native | 162.24 | 5.78 | 8.87 | 11.73 | 39/9735 | 201.0 | 178.2 |
| Static | 148.11 | 6.08 | 10.79 | 18.27 | 116/8887 | 773.4 | 515.0 |
| Live | 121.89 | 7.57 | 13.03 | 16.94 | 79/7314 | 769.9 | 513.9 |

The live run forwarded 1,667 clock messages including warmup. The median
click round trip was 20.37 ms, with a 66.73 ms first click. Only pixels
inside the panel bounds (8, 8) to (210, 80) changed in the paused comparison.
The X11 log included a BadWindow warning. The compositor stayed alive and
the pixel and click checks passed. There was no physical audio device.

In this setup the web process tree added about 336 MiB PSS. Updating a
single label coincided with lower mean throughput than the static layer,
but the static run had more long frames. Repeat runs in alternating order
on target GPUs before attributing the difference to DOM updates. Keep the
clock in Rust and benchmark selective updates before porting the timeline.

### Single-window follow-up

[Wry build_as_child](https://docs.rs/wry/latest/wry/struct.WebViewBuilder.html#method.build_as_child)
requires a parent implementing `HasWindowHandle`. At Miniquad revision
`138679c`, the [Windows HWND](https://github.com/Mivik/prpr-miniquad/blob/138679cab57d84637bbada4d7eef54da34c2871a/src/native/windows.rs#L52)
and [X11 window](https://github.com/Mivik/prpr-miniquad/blob/138679cab57d84637bbada4d7eef54da34c2871a/src/native/linux_x11.rs#L77)
are private. Test a lifetime-bound handle adapter in an isolated fork before
changing the editor. On Windows check WebView2 composition against the GL
surface under resize and focus changes. On Linux this Wry path requires GTK
initialization and event pumping and supports X11 only. Wry recommends a GTK
container for native Wayland. Android and iOS need separate integration paths.
Keep the existing editor and SDK during these tests.

## Android device probe

The [Android host](../tools/web-preview/android/Benchmark.java) is a standalone
landscape app for ARM64, Android 10 or later. Package `com.phistudio.webprobe`
can coexist with the editor. It has no network or storage permissions. It
runs a bundled workload with audio levels at zero. No user project is opened.

The [native example](../crates/phistudio-prpr/examples/web_preview_android.rs)
uses the pinned Miniquad SurfaceView bridge and draws the 1280 × 720 prpr
texture fitted to the display. The WebView is a transparent sibling above
that SurfaceView. A Java status label stays visible in every mode.

### First device run (v1)

The [initial probe](https://github.com/BigCamper68/PhiStudio-Rust/tree/0f2e1cb/tools/web-preview/android)
used the four-note demo. The four modes were

1. Native Preview, before creating any WebView.
2. Static HTML inspector.
3. Inspector with native clock updates requested every 33 ms.
4. Same clock with a synthetic canvas timeline. The timeline is a workload
   fixture and has no editing or input logic.

The first device run reported roughly 120 native frames/s in every mode,
with no native interval above 16.67 ms. The active HTML modes received about
30 updates/s. Native p99 increased from 10.07 to 10.95 ms, and app PSS
increased by about 44 MiB from baseline to the simulated editor. This is
one fixed-order run. At 120 Hz a refresh takes 8.33 ms. The original 16.67 ms
counter cannot establish how often the app exceeded that shorter interval.
The web clock cadence and end-to-end gesture latency remained open questions.

### Dense playback (v2)

The [fixture](../crates/phistudio-prpr/examples/web_probe/mod.rs) generates
four staggered judge lines at 150 BPM, with 600 notes per line and one
onset every 25 ms. All modes use the same chart. Rust projects a sorted
list of note times and lane numbers once. The HTML timeline uses binary
search to draw a six-second window, including wraparound at the loop point.

| Mode | Clock messages | Canvas redraw |
| --- | --- | --- |
| Native | None | No WebView |
| Canvas 30 Hz | Requested every 33 ms | Once per clock message |
| Interpolated 30 Hz | Requested every 33 ms | Every animation callback |
| Interpolated 10 Hz | Requested every 100 ms | Every animation callback |

Between messages the last two modes advance by elapsed browser time,
capped at 150 ms. Compare the second and third modes to isolate the extra
drawing load. Compare the last two to test whether fewer messages preserve
clock agreement. Compare each with the **v2 native** baseline, since v1
renders a much lighter chart.

The JSON records native intervals above one and 1.5 refresh periods based on
the rate at the start of each phase. Check for display rate changes at the end.
The web object distinguishes clock messages, canvas draws and animation callbacks.
Its RAF percentiles describe callback spacing. The clock gap is the shortest
circular distance between the last drawn playhead and the next incoming native
time, ignoring the first two updates. It includes clock sampling and scheduling
effects. It does not measure physical presentation or touch latency.

After all samples freeze, the panel enables play, pause, one-second steps and
dragging the timeline. These commands only control the temporary chart. The
local WebView blocks navigation, network, file and content access. The only
JavaScript interface accepts a bounded playhead time and playback state after
measurement. Do not reuse this interface for untrusted plugin content.

### Running on a phone

Each mode warms up for five seconds and records for 60 seconds. Keep the
app in the foreground for about 4 min 20 s. Interrupting the test cancels
the run. Close and reopen to restart. For comparable measurements, keep
refresh and power settings unchanged and let the phone cool between runs.

The app saves `PhiStudio-Probe-v2-<timestamp>.json` in Downloads using MediaStore.
Tap the result to open the system share sheet. If saving fails, tap to copy
JSON. Reports include device model, OS and WebView versions, surface size,
end-of-phase display rate, Android thermal status, frame statistics, JS tick
counts and end-of-phase app PSS. PSS excludes separate renderer processes.
Intervals cover consecutive native frames including buffer swap. JS ticks
count script executions, not presented web frames. Neither measure establishes
input latency. The 16.67 ms threshold is a fixed reference even at 120 Hz.
The order is fixed, so thermal throttling can influence later phases.

### Build a local test APK

On Linux x86-64 install a JDK (tested with 21), zip, Rust with
`aarch64-linux-android`, SDK platform 35, build tools 35.0.0 and NDK r27c.
Set `ANDROID_HOME` and `ANDROID_NDK_HOME`, then run from the repository root.

```sh
tools/web-preview/android/build.sh
```

The script uses a local test key under the ignored
`artifacts/checks/android-probe/` directory. Only distribute
`PhiStudio-Web-Probe-v2-arm64.apk`. Never use the probe key for releases.
The host shares QuadNative.java and bundled license notices with the editor.

### Verify the panel on Linux

With the Linux dependencies above, Xvfb, Chromium and Python Playwright, run

```sh
cargo build --locked -p phistudio-prpr --example web-preview
python3 tools/web-preview/android/check.py
```

The check renders five positions with prpr, checks all 2,400 projected events,
runs each panel mode at two viewport sizes and replays the browser's transport
commands against prpr. It checks that frames change during playback and stay
stable on pause. Android WebView, JNI dispatch and actual phone performance
still require a device run.
