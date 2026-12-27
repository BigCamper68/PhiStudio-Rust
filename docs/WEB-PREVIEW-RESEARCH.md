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
The research environment lacked Cargo, WebKitGTK and a hardware GPU device.
