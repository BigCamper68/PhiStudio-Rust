# PhiStudio workspace study

## Current study · PhiStudio Rust workspace

![PhiStudio workspace with the Move X interval selected](phistudio-move-x.png)

This static mockup adapts the [PhiStudio Rust 1.35 event inspector](https://github.com/BigCamper68/PhiStudio-Rust-Guide/blob/d349a1917a2422fe7d34fcf1e2c83dd0c269ae3d/images/move-x-properties.png).
It shows the same Meridian passage as the previous study, with Move X selected
from beat 42 to 46, from −160 to 0 with quadratic easing.

- File, Windows, playback, save and history sit above the work area.
- Notes take 43% of the width, event channels 33% and the inspector 24%.
  Both grids share the beat ruler and playhead.
- The selected event retains its channel color. An outline and two endpoint
  handles distinguish the editable interval. The inspector aligns numeric values
  and shows the easing curve immediately below its selector.
- Placement tools and workspace menus share a bottom strip. The right edge
  keeps Preview, line selection, properties and sidebar controls together.
  A separate status row shows time, beat, tempo, selection and grid settings.

The PNG was captured at 2670 × 1200. Layout bounds were checked in Chromium at
1068 × 480 and 890 × 400 CSS pixels. This is a visual review only. Touch targets
and on-device behavior have not been tested. The mockup uses the project's
[Phigros Official note textures by PigeonGames](../../THIRD_PARTY.md#phigros-official-resource-pack)
and [bundled Ubuntu typeface](../../assets/fonts/SOURCE.json).

## Previous study · Editing Move X on a phone

![Selected Move X interval and its properties](event-inspector.png)

Static design review at 2670 × 1200, based on the
[Inkline reference](https://github.com/kclg-YSJ/rpe-next/blob/main/screenshots/editor-inkline.png).
The example shows one X interval from beat 42 to 46, moving from −160 to 0
with quadratic easing. The two grids use the same time axis.

- Playback, current line and project actions occupy the top row.
- Note tools, snapping and zoom sit directly above their grids.
- The active inspector tab has an underline. Aligned fields keep the beat
  range, values and easing visible together. Event operations live in this panel.
- The bottom strip groups history, clipboard and selection actions.
  Preview is available at the right.

This is a visual proposal. The phone's actual WebView scale, hit areas and
keyboard behavior still need testing. It changes no app code. The note images
use the project's [Phigros Official pack by PigeonGames](../../THIRD_PARTY.md#phigros-official-resource-pack).

## Archived study · Three layout presets

The downloadable HTML below only contains the earlier, superseded sketches.

[Download the offline study](https://raw.githubusercontent.com/BigCamper68/PhiStudio-Rust/design/workspace-study/docs/workspace-study/PhiStudio-Study.zip) · [Single HTML source](index.html)

Extract the ZIP and open `index.html` in a browser in landscape. The upper-right
menu switches between three presets. Use **Layout** and **Theme** independently
to test all nine combinations without changing the note selection or history.
The concept selector occupies test space and is not a proposed permanent toolbar.

This is a standalone interaction study. It never reads real charts. Notes are
temporary. Reloading resets everything. The waveform, event curves and schematic
preview are illustrative. The sketch has no audio, native prpr, project I/O,
event editing or plugin runtime.

## A · Split / Graphite

![Split layout with a graphite palette](graphite.png)

Notes, events and selection properties share the screen. The warm cursor continues
across both grids. The tradeoff is less horizontal room for notes.
Try matching the start of the selected hold with the X event at beat 43.5.

## B · Focus / Ultraviolet

![Note-focused layout with an indigo palette](ultraviolet.png)

Tools move to the left thumb and a small preview sits above the inspector.
The wider grid gives more room to place notes. Event tracks are hidden.
Try choosing Hold and dragging upward, then use Select to adjust the endpoint.

## C · Tracks / Porcelain

![Two grids without a sidebar in a light palette](porcelain.png)

Both grids get more width when the right panel is closed. This favors reading
adjacent curves. The lower-right panel button restores the inspector.
Try switching the theme to Graphite while keeping these proportions.

## What to compare

Drag the ruler to scrub, drag a selected note to move it, undo, redo, then
open Preview and return. Which layout requires the fewest reach changes?
Check if note types remain distinct on both light and dark surfaces.
The captures use 890 × 400 CSS pixels at 2×, matching the aspect ratio of the
2670 × 1200 device report. Actual WebView density, insets and reach vary.
Mock controls have not been verified for physical touch target size.

## References

- [PhiStudio Rust 1.35 workspace](https://github.com/BigCamper68/PhiStudio-Rust-Guide/blob/d349a1917a2422fe7d34fcf1e2c83dd0c269ae3d/images/editor-workspace.jpg) and [VUI-1](../EDITOR-UI.md) for shared vertical time, the context sidebar and stable action groups.
- [Re:PhiEdit Next](https://github.com/kclg-YSJ/rpe-next/blob/main/screenshots/editor-inkline.png) for synchronized note and event columns, the inspector and the restrained active color.
- [Logic Pro on iPad](https://www.apple.com/logic-pro/) for a compact transport with colored editing content.
- [djay on iOS](https://www.algoriddim.com/djay-ios) for alternative workspaces organized around a task.
- [FabFilter Pro-Q 4](https://www.fabfilter.com/products/pro-q-4-equalizer-plug-in) for colored curve handles and lower-contrast fills.
- [Android accessibility](https://developer.android.com/guide/topics/ui/accessibility/apps) for the 48 dp touch target recommendation when testing the eventual build.
