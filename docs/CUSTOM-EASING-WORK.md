# Custom easing implementation record

The graph workspace and persistent template library are connected to individual
and selected normal line events, Storyboard events, interpolated Noise Field
keyframes and shader uniforms. Eligible curves use compact native playback keys.

## Implemented data and playback integration

`phistudio-core::custom_easing` owns normalized multi-node cubic geometry,
locked endpoints, automatic/smooth/corner/linear/hold modes, shape-preserving
insertion, node/handle edits and validation. Curves support 2–256 nodes. Named
libraries serialize as `phistudio-animation-curves` version 1 and accept
`rpen-animation-curves` version 1 template files. Input/output size is bounded
at 8 MiB and 512 templates; merging resolves name collisions without overwriting
saved work. Rpe-next imports normalize omitted template identifiers/names;
`.rpencurve` exports use `rpen-animation-curves` version 1 directly.
Automatic tangents retain finite geometry even for imported subnormal point
spacing; validation does not rely on an overflowing intermediate slope.

`LineEvent.custom_easing` stores an authoritative boxed `Binding` under
`phiStudioCustomEasing`. The binding retains the full curve, source domain and
optional affine source endpoints. A curve stays one logical event on the grid
and in saved editor data. X/Y timing links, properties, clipboard/clone offsets,
ordinary time changes and BPM edits retain that event and its curve. Cropping
keeps the original domain/source mapping, including loops with equal visible
endpoints. Endpoint edits rebase that mapping; incompatible unequal values on a
flat source domain produce an atomic validation error. Reversed domains use
native right-continuous jump semantics; reversing twice restores the original
binding. Standard easing replacement explicitly removes the custom binding.
Join checks the actual active curve geometry before merging intervals.

`Snapshot::prepare` applies a fresh curve over an event's visible endpoints.
`prepare_preserving_domains` edits existing root curves while retaining cropped
source mappings, recalculating their visible endpoint values. Prepared edits
hold focused source records, reject changed revisions/inputs and apply as one
Undo transaction. Their native preview fragments are separate from authored
records. The caller must also guard project session and request ownership.

Portable export and special-case playback use ordinary linear RPE intervals.
The control hull bounds geometric approximation by 0.001 event-value units
before native floating-point/time rounding. This avoids aliasing in the original
parser's quantized Bezier cache and retains excursions between equal values.
Hold boundaries use instantaneous native value keys in the projection. Logical
authoring events keep positive duration and retain prpr's terminal clock.

In both initial load and chart replacement, the preview adapter passes eligible
continuous line and Storyboard events to the original parser as single rows. It
attaches the existing normalized geometry to each row's outgoing native tween
after verifying its time keys and animation layer. The native engine continues
to interpolate values and own timing. Playback preserves the portable path for
Hold, cropped or reversed curves, clamped RGB channels, speed and GIF tracks,
PEC alpha and leading numeric rows that prpr extrapolates before their start.
The editable document and portable export retain their existing formats.

Package export also projects secondary RPE chart resources. Opaque JSON resource
bytes and source files remain unchanged. Exported groups carry complete source
metadata and a fingerprint; import reconstructs a logical curve only when every
native fragment and its BPM context still match. Edited/invalid hints retain
their ordinary native data. Sparse imports never acquire missing/null fields.

`phistudio-prpr::editable_easing` retains legacy Bezier handles or samples the
original native easing/window tween. Playback remains the original prpr parser
and animations. Authoring displays can show actual cropped-loop values through
`EventCurve::value`. The note-distance graph parses the same projected speed
data as ordinary playback, retaining its native terminal clock. Explicit custom
speed invalidates an older PEC height override; Undo restores that override.
Unused legacy Bezier controls do not enter the native speed parser's cache.

The normal event inspector opens **Edit custom easing…** for all five tracks.
Legacy Beziers seed editable node/handle geometry; the old four-number Bezier
workflow is replaced there. Unconverted events keep their original data.
The workspace offers shape-preserving point insertion, point/handle dragging,
multiple selection, node modes, precision fields, pan/pinch/fit, an animated
normalized preview and a local history bounded to 128 edits. Endpoints stay
locked; a completed drag creates one local Undo. Pinch promotion and system
touch cancellation restore any unfinished edit and retain navigation ownership
until all fingers leave the graph. The graph has no parent touch-scroll area.
Compact windows place the graph and precision fields on separate tabs; short
localized titles and shared Undo/Redo icons keep controls accessible at larger
interface scales.

**Use curve** validates/prepares the current draft on a worker and returns it to
the same inspector. The owner checks project session, document revision, event
identity and unchanged draft values/times before accepting a result. Opening,
canceling or using the graph does not edit the chart; **Apply event** publishes
the inspector draft as one normal chart action. Cropped/reversed source domains
remain attached when editing the root curve. The inspector also permits an
explicit return to standard easing. Workspace labels cover all seven locales.

## Selected line events

**Edit easing for selection…** opens the same graph from **Event tools** or
**Selection properties**, seeded from the lead event. A legacy tool preset with
Bezier enabled can seed the graph with its saved handles. Standard easing and
its window are still available in Event tools.

**Apply to selection** prepares one normalized curve on a worker and applies
it to each selected line event over its current interval and endpoint values.
The selection, project session, revision and X/Y link mode are checked again
before applying. X/Y timing remains linked, while easing is applied only to
the selected axes. Notes in a mixed selection are retained. The whole update
is one chart Undo, independent of graph Undo and the template library.

Batch capture and playback projection index start beats once per affected
track to find the native boundary after each custom event. On the local ARM
debug build, capturing all 800 events in one synthetic track took 18 ms
compared with 1985 ms at `2227283`. Render copy and JSON encoding went from
1034 ms to 73 ms and produced the same byte count. A 16,000-event linear batch
took 390 ms to capture, 2323 ms to prepare, 1134 ms to apply and 1327 ms to
project and encode. This measures a synthetic linear curve, excludes native
parsing and makes no claim about large nonlinear curves or production frame time.

## Noise Field keyframes

**Edit custom easing…** works on rpe-next motion, scale and rotation intervals,
and on RGB color intervals in both field formats. Native point keys keep their
per-axis easing controls. The graph returns a draft to the current field, track
and keyframe. **Apply keyframe** commits it in one Undo step.

The field sampler compiles the normalized curve separately from the typed
endpoints. Motion keeps its anchor and transform reference, and color keeps each
RGB channel. The timeline, editor preview and export use the same progress
function. The Phira Pro guide export samples curve boundaries, extrema and both
sides of Hold jumps, including for fields that only have custom motion. The
source field and curve are restored when the generated guide and its tempo
context are unchanged.

## Storyboard and shader keyframes

Storyboard retains numbers, RGB arrays and strings as typed endpoints, including
when copying easing across a mixed Storyboard selection. Reverse time preserves
the root curve and reverses its traversal. The inspector stages a curve draft;
**Apply storyboard event** records one chart action. Legacy Bezier handles can
seed the graph, and **Use standard easing** removes the custom binding.

Portable Storyboard curves use native numeric and RGB intervals. Color channels
are rounded at the RPE byte precision and kept flat when saturated. Text uses
constant native intervals at Unicode prefix and `%P%` counter transitions.
Text progress is clamped to 0–1 to preserve valid character counts. The
projection retains the original event, fields and curve in a checked reimport
hint. The parser sees ordinary typed values and tracks.

Shader keyframes retain scalar, vec2 and RGBA values. Their curve progress uses
the separate `extra.json` BPM map. The original effect parser receives native
keyframes, and package export writes a compatible sidecar with reimport hints.
The logical chart and inspector retain one keyframe. The graph uses the project,
revision, effect, parameter, index, endpoint values and time inputs to reject
stale results. **Apply keyframe** commits the inspector draft.

## Shared template library

**Templates** opens a searchable list with cached curve thumbnails and point
counts. Save current curve and Import templates remain visible; Template actions
groups rename, replacement, deletion and selected/all-library export. Replacement
and deletion require confirmation. The selected template's Use template button
stays outside the scroll area, including compact phone layouts.

Templates live in `custom-easing/templates.json` below the private workspace
root, independently of chart data, preferences and chart Undo/Redo. A bounded,
serialized worker owns parsing, thumbnail preparation and atomic writes. A failed
write/import leaves the previous file and published model unchanged. Writes also
check the previously loaded bytes so externally changed libraries require a
reload. The worker and queued writes survive project replacement; app lifecycle
checkpoints flush them before continuing. Pending confirmations are dismissed
when their source editor/project closes.

Loading a template copies its geometry into the curve draft as one local Undo
step and applies it over the event's complete visible interval. Existing cropped
source mappings remain intact when editing their root curve directly. Local
history retains this distinction even when the two curve geometries are equal.
Neither template management nor loading changes chart history; Use curve and
Apply event retain their inspector ownership rules.

Import/export use the existing platform file workflows. Mobile template exports
use the generic file bridge with the `.rpencurve` filename. Imported picker
snapshots are released after success or failure. The private library stays
available across charts and application launches.

## Validation

The logical-binding checkpoint passes 846 workspace tests with zero failures
and 26 explicitly ignored cases, workspace Clippy with warnings denied for
project code, explicit-package formatting and the desktop application build.
Locale keys/placeholders agree across all seven catalogs. Original prpr, note
skin and preview-resource provenance checks pass.

Focused cases cover geometry editing, library formats, logical-event persistence,
X/Y links, cropped/reversed mappings, exact Undo/Redo, cancellation/stale results,
portable package export/reimport, secondary charts, sparse imports, PEC ownership,
standard easing replacement and safe Join behavior. Native parser checks compare
1,001 times per curve for X/Y/rotation/alpha through BPM changes. Speed tests
exercise both playback choices and RPE 140/170 within the native judgment clock;
extra cases verify clock preservation, reversed Hold boundaries and agreement
between the distance graph and normal playback. Idealized integration beyond
prpr's actual terminal clock is not asserted as native behavior.

`tools/custom-easing-data-smoke.py` exercises the ordinary application with
private managed storage: selecting one logical event, editing its endpoint,
Save, exact header Undo/Redo, explicit standard-easing replacement and restoration,
and preservation of curve metadata, unrelated fields and the external input.
It does not exercise a new graph window or claim physical-device verification.

The workspace checkpoint adds ten focused app cases. All 402 runnable app
library tests pass (22 explicitly ignored), as do the 15 custom easing core
integration cases and workspace Clippy. Actual Miniquad/Gui probes include
runtime modal-input preflight, insertion, node/handle dragging, native touch
cancellation, pinch promotion, local history, worker-to-inspector ownership,
native prpr loading and exact chart Undo/Redo. Both 873×393 and a 990×2145
framebuffer at density 2.75 pass in all seven locales. Equivalent 150% interface
scaling also passes using densities 1.5 and 4.125. A regression test covers both
graph and precision views at those compact logical dimensions. Screenshots were
inspected; evidence is in `artifacts/checks/custom-easing-248` through
`custom-easing-251`.
These are simulated platform inputs, not physical Android/APK verification.

`tools/custom-easing-workspace-smoke.py` also passes two ordinary application
sessions: the actual inspector entry, canceled and accepted graph drafts,
retained unsaved numeric properties, Save, exact header Undo/Redo, reimport of
the saved logical curve and unchanged external source. Evidence is in
`artifacts/checks/custom-easing-workspace-runtime`.

Template-library validation additionally covers optional import metadata,
selected/all-library portability, name collisions, stale replacements, failed
writes, external file changes, corrupt libraries, picker ownership, queued writes
through project replacement and fresh event values after loading a shared curve.
The Miniquad probe's `curve-templates` mode extends the real graph/touch checks
with name input, scrolling, selection, save, import/export and lifecycle flushing.
The ordinary two-session smoke also saves/reopens a template and verifies that
chart Undo/Redo never changes its private file.

At the template-library checkpoint, all 412 runnable app library tests pass
(22 explicitly ignored), together with 18 custom easing core cases and seven
native parser cases. Workspace all-target Clippy, the desktop app/probe build
and an `aarch64-linux-android` library check pass. The four density/viewport
probes in `artifacts/checks/curve-templates-261` through `curve-templates-264`
pass graph and template acceptance in all seven locales; compact library
screenshots were inspected. This includes touch scrolling, file workflows and
the fixed footer at 240×520 logical points. Logs are retained in
`artifacts/checks/template-library`. No APK or physical-device run is implied.

The batch checkpoint passes 871 workspace tests (26 explicitly ignored). The
new cases cover independent endpoints, linked X/Y timing, selection ownership,
cancellation and exact one-step Undo/Redo. The `curve-batch` Miniquad probe
opens Event tools, taps the batch editor, inserts a point, applies the curve and
reloads it in prpr. It passes in all seven locales at 873×393, 582×262 and
360×780 logical points. The existing template probe and two-session application
smoke also pass. See `artifacts/checks/custom-easing-batch`.

Noise Field checks cover 15 core cases and 29 app cases, including motion and
RGB at a tempo change, a Hold jump in the guide export, restoration of the
logical source, the inspector draft and exact Undo/Redo. The `curve-noise`
probe exercises the color inspector, graph and Apply using Miniquad touch at
873×393 and 360×780 logical points in all seven locales. It reloads the chart
through prpr. Evidence is in `artifacts/checks/custom-easing-noise`.
All 415 runnable app library tests, workspace Clippy, the desktop build and
Android arm64 library check pass at this checkpoint. The batch touch probe
also passes with the updated draft routing.

For typed owners, native tests compare Storyboard RGB and scale samples through
overshoot, and compare Unicode reveals and integer/decimal counters against
prpr text interpolation across tempo changes, Hold jumps and reversal. Core
tests cover mixed Storyboard easing, exact history, vector/RGBA shader timing,
portable recipes and edits that invalidate those recipes. The `curve-story`
and `curve-shader` Miniquad probes pass at 873×393 and 360×780 logical points.
They use the real inspector controls, add a point by touch, check seven locales,
apply the draft, reload the original parser and verify exact Undo/Redo. The
shader probe loads one native vignette with no shader warning. The Noise Field
probe still passes. Workspace tests pass (878 passed, 26 explicitly ignored),
alongside all-target Clippy, Android arm64 library check, desktop build, and the
two-session application smoke. Evidence is in `artifacts/checks/custom-easing-typed`.

A synthetic ARM debug fixture with 160 four-node Auto movement curves produces
72,320 native intervals and takes 2.87 seconds to build the playback copy.
Adding 96 RGB and 96 text curves takes 6.71 seconds including JSON encoding,
with a 28.1 MB render copy. The same movement fixture at 640 events reaches
the 200,000-interval chart cap. These measurements exclude native parsing and
capture a remaining performance limit for dense nonlinear charts.

## Compact native playback validation

The 640-event movement fixture now prepares a 135,210-byte parser copy and
loads through the original parser and native tween installation in about 47 ms
on the ARM debug host. The measurement excludes editor startup and graphics.
Comparisons sample multiple layers, tempo changes, right-continuous Hold and
reversed fallbacks, pre-start values, both native speed clocks, and typed text,
scale, incline and RGB.

The ordinary app smoke imports the dense chart and a mixed chart with 160
movement, 96 RGB and 96 text curves. Both render, replace the native chart after
an edit and Undo/Redo, and Save/reopen with exactly the original event tracks.
The two-session curve workspace and template smoke passes again. Logs and
screenshots are in `artifacts/checks/custom-easing-compact`. The template,
batch, Storyboard, shader and Noise Field Miniquad touch probes pass at
360×780 logical points in all seven locales. Portable projection still has its
200,000-interval chart cap. Physical Android testing remains separate from
simulated input.

Workspace validation passed with 881 tests passing and 26 ignored, alongside
all-target Clippy, desktop builds, Android arm64 library check, formatting and
native source/resource provenance checks.

The behavior reference remains the pinned rpe-next tree in
`EDITOR-UPGRADE-WORK.md`. No upstream implementation or assets are copied.
