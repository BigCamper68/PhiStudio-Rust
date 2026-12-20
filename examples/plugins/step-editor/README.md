# Step editor

Requires an editor build with `editor.custom.v1`. See [Registered editors and tools](../../../docs/EDITOR-LAYOUT.md#registered-editors-and-tools) for the SDK APIs.

Build with `python3 tools/plugin-catalog.py --examples`. Import a ZIP with `manifest.json` and `plugin.wasm` at its root. Enable it and open Windows → Step editor.

- The grid covers four beats of the current line. Rows advance by half a beat. The eight columns are X positions from −630 to 630 in steps of 180.
- Tap a cell to toggle an above-line, non-fake tap at that exact position. Sweep across cells to edit the sampled positions in one undo operation. With coincident taps, one tap is removed at a time. Other positions and note types remain untouched.
- Use −4 and +4 to page. Here returns to the four-beat page containing the playhead. The right pane has Preview, Timeline and Notes tabs. In portrait it moves below the grid.
- Choose Timeline and activate Pairs. Tap the native note grid to insert mirrored notes at the host's snapped beat. A center tap places a single note. Tap Pairs again to deselect.
- Undo, Redo and Save invoke native handlers. Exit or the host's × restores the original editor.

The example expects an existing RPE notes array. It requests selected fields in pages, discards old query sequences and checks line and document revision before editing. The guest uses fixed tap defaults. It never rewrites an entire line or chart.
