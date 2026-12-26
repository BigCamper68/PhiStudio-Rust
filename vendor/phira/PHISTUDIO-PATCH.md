# Local prpr patches

`patches/noise-touch-filter.patch` adds `Judge::update_with_touch_filter`, a single
callback after native touches have been merged, transformed and timestamped,
before any note is judged. Existing `update` supplies a no-op callback. Autoplay,
note matching, grades, holds, flick detection and score calculation retain their
upstream implementation.

The integration layer needs this hook to implement Phigros Noise Field finger
blocking for Tap, Hold, Drag and Flick together. The upstream input queue is
private; filtering only its public snapshot cannot suppress native judgement.
All block geometry and finger state live in `phistudio-prpr`, outside the vendor.

`patches/autoplay-fx-color.patch` makes autoplay use the same per-note tint
as manual Perfect hits, including the final burst of a Hold. The private
autoplay loop emits these particles directly before returning to the editor.
Notes without a tint still use the resource pack's Perfect effect.

`patches/zip-entry-names.patch` adapts archive entry name decoding in
`fs.rs` and `ext.rs` to zip 9. The archive API can return an error while
decoding a filename. Both callers propagate decoding failures and retain the
existing root-folder handling for valid archives.

`patches/speed-bezier.patch` builds the tween for a Bézier Speed Event directly
before the native height integration. Upstream populates the shared Bézier
cache from visual tracks and omits speed, so a speed-only control pair would
otherwise fail lookup. Other speed modes and visual-tween caching are unchanged.

`UPSTREAM.json` retains the original revision and hashes. The source verifier
reverses the patches in a temporary directory, then checks the restored files
against their upstream SHA-256 and Git blobs.
