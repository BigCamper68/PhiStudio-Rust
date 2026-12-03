# Custom easing

The graph workspace and persistent template library are connected to individual
and selected normal line events, Storyboard events, interpolated Noise Field
keyframes and shader uniforms. Eligible curves use compact native playback keys.

## Data and playback integration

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

Portable chart projection supports up to 200,000 intervals. Reference behavior
was studied at rpe-next tree `811699d87c3a3cc25be546da4be8f56c7ceb5bb4`.
