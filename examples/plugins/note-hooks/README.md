# Note hooks

Enable the package, place a note and drag it. Both commits snap X to a multiple of 45. Eraser gestures and Delete Selection are canceled when they include notes. Disable the package to restore normal editing. Use DevTools → Diagnostics to see hook and event timings.

The example observes editor creation, selection, playback and saves. It never writes a separate transaction. The native gesture owns undo and redo.

Build with `python3 tools/plugin-catalog.py --examples` from the repository root. Package only `manifest.json` and `plugin.wasm`.
