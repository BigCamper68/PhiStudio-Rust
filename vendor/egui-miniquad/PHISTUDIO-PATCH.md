Source: crates.io `egui-miniquad` 0.14.0 (MIT OR Apache-2.0).

Compatibility change in `src/painter.rs`: pass
`miniquad::TextureFormat::RGBA8` to `Texture::from_raw_id`, as required by
Phira's pinned Miniquad fork. `src/lib.rs` adds `set_pixels_per_point` so the
host can supply Android display density before the first frame. It also adds
`push_input_event`: PhiStudio sends all ordered touch events, including second
fingers and cancellations, alongside the primary UI pointer. The painter also replaces growing vertex/index buffers before retiring the old
allocations, and deletes them only after applying the new bindings. Miniquad's
cached vertex attributes must not see an immediately reused OpenGL buffer name;
the old order caused a driver SIGSEGV on dense event grids. Missing textures are
resolved before buffer allocation so skipped meshes cannot leak retired buffers.
The DPI helpers in `src/dpi.rs` resolve pending RawInput scale for both screen
bounds and pointer coordinates. Scaling is queued directly as RawInput, avoiding
Context's deferred setter and its previous-frame screen rectangle. The host can
query this effective scale for Android touch routing. Native DPI updates do not
replace an explicit host scale. The pure DPI path is included in the app's
workspace tests, covering first-frame bounds, density changes and button input.
The adapter targets egui 0.38.1 and Rust 1.95 while keeping prpr's Miniquad
0.3.15 fork and shared OpenGL context. It supplies viewport DPI, ordered
modifier changes and point-based wheel events. The editor owns UI scaling
and runs one pass per frame because callbacks can mutate the chart. Platform
commands handle URL opening and text copy. The painter applies each texture's
ordered RGBA updates before drawing and frees textures after the frame.
Clipped clear primitives flush pending batches before clearing their region.

The macOS-only copypasta dependency uses its native clipboard backend. Its
optional X11 and Wayland dependencies are disabled.
