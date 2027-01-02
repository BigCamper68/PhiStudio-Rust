# Selection handles

Open **Settings → Editing → Selection handles** or use the three colored dots in the note grid header alongside Lock X and Multiple lines. The button remains available when the handles are disabled. Narrow headers scroll horizontally.

Select objects with Select or Box select. The two grids have independent handle groups. With a mixed selection, dragging a handle edits only the objects in its grid.

| Default order | Notes | Events |
|---|---|---|
| Top | Move in time and along X | Move in time, retaining durations. Drag horizontally to transfer between judge lines. |
| Middle | Scale X. Press 1 for the earliest note, 2 for the latest or 0 for the selection center during the drag. | Drag vertically to change end beats. Start horizontally to scale numeric values. Tap to toggle axes. |
| Bottom | Drag horizontally to move between judge lines | Change start beats, retaining end beats. |

## Repositioning

Enable **Allow repositioning handles** in General (off by default). Hold a point or the gap between points for 0.4 seconds by default, then drag when the group outline lights up. Automatic placement becomes Free, which remembers the offset from the selection. Fixed remembers a position relative to the pane. Choose Reset position in Notes or Events to restore automatic placement. Repositioning never edits the chart.

## Line transfer

The grid displays the destination, its existing objects and the moved selection as soon as the threshold is crossed. By default the first line change takes 50 logical pixels for notes or 75 for events. Further changes use 50 pixels per line. Enable **Advance at edges** in Interaction (off by default), then hold near the left or right edge to continue stepping after a short delay. Moving closer to the edge increases the rate. Move away from the edge to stop. Layer numbers and relative line distances are preserved. In Multiple lines, releasing reveals the destination column, adding it to the view if necessary.

## Scaling

The note frame and anchor axis appear during X scaling. The frame can also be always visible or hidden. Event scaling starts at 1×. At default sensitivity, drag 150 logical pixels left to reach 0× and continue left to mirror values. Drag a dashed axis or enter its value under Events. Each line, layer and event type has its own temporary axis.

## Settings

General controls visibility, including automatic hiding of unavailable actions. Notes and Events each provide draggable action rows, colors, individual visibility switches and gesture settings. Drag a row by its grip or caption to reorder it. The preview uses the current tap skin and grid event renderer at fixed sizes. Appearance controls marker size, touch area, orientation, shape, opacity, symbols and animation. Spacing expands to avoid overlapping touch targets. Interaction controls thresholds, automatic line stepping, feedback, long press and the information label. Near pointer above/right placement flips at pane boundaries. Fixed at top keeps the label still. The default and all built-in presets use an 11-point font and fixed positioning, except RPEN Classic which keeps the label near the pointer.

Presets includes Default, Compact, Touch, Minimal and RPEN Classic. Save a named preset to reuse the current settings. Loading a preset leaves the master visibility switch unchanged. Reset all restores factory settings and keeps saved presets. Editor settings and preset names stay outside chart data.

Release to apply a single edit. Escape cancels. By default a second finger cancels the draft and starts navigation. Invalid overlaps or values leave the chart unchanged.

## Mirroring a selection or copy

Open **Tools → Transform / arrange → Mirror options** and choose **Mirror selection** to edit the selected objects in place. To make a reflected copy, copy the objects and open **Edit → Paste options**. Choose **Paste mirrored** at the cursor or **Paste mirrored at original time** on a free destination line or layer. Both panels and **Mirror pattern** share the same settings. Each operation takes one Undo.

- **Mirror X** reflects note positions and Move X events around the X center. **Mirror Y** reflects Move Y events around the Y center. Both centers default to zero.
- **Mirror rotation** negates rotation values. **Horizontal** combines X and rotation. **Vertical** combines Y and rotation.
- **Custom mirror** lets you select X, Y, rotation and note side independently. To reflect both coordinates while preserving the original rotation, select X and Y only.

**M** always mirrors X around zero. **Ctrl+Shift+V** uses the current mirror options, initially X around zero. Ordinary paste ignores the mirror settings. Mirroring retains event durations and easing, and leaves speed, alpha and Storyboard tracks unchanged.
