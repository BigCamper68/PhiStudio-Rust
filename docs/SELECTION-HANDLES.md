# Selection handles

Choose Select or Box Select and select objects in the Notes or Events grid. Drag a colored circle next to the selection. Hover over the circles for labels. When both panes contain a selection, each set of handles edits its own pane.

| Handle | Notes | Events |
| --- | --- | --- |
| Top | Move in time and along X with the current grid snapping settings | Move in time while keeping durations. Drag horizontally to move between judge lines. |
| Middle | Scale X around the anchor in Tools → Transform. During a drag, press 1 for the earliest note, 2 for the latest or 0 for the selection center. | Drag vertically to move end beats. Start horizontally to scale numeric values. Tap to show or hide axes. |
| Bottom | Drag horizontally to move between judge lines | Move start beats while keeping end beats fixed |

The first line change takes 50 logical pixels for notes or 75 for events. Further changes use 50 pixels per line. The offset is limited by the outermost selected lines. Track layers and relative line distances are preserved.

Event scaling starts at 1×. Drag 150 logical pixels left to reach 0× and continue left to mirror values around each axis. Drag a dashed axis or enter its value in Tools → Transform. Each line, layer and event type has its own axis. Axis positions are temporary editor state. The handle visibility and 0.05 scale snapping options are in Tools → Transform.

Release to apply one history entry. Escape or a second finger cancels the draft. The editor checks event overlaps and value limits on release. Invalid edits leave the chart unchanged.
