# API 1 examples

Run `python3 tools/plugin-catalog.py --examples` to build all Wasm modules
against the workspace SDK. Use the plugin CLI to validate or pack each folder.
Open **Projects → Plugins** to install, review permissions and enable. The editor
does not open a window on activation. By default, window panels also appear in
**Tools → Plugins**, where they open in the sidebar. Use the window button
and **Open workspace** for the central view.

| Example | Window panels | Requested capabilities |
| --- | --- | --- |
| [Editor action lab](action-lab/README.md) | 1 | hooks, ui, services, editor_control, document_read, document_edit |
| [Asset view](asset-view/README.md) | 1 | services, project_read, ui, preview, timeline |
| [Chart envelope](chart-envelope/README.md) | 0 | formats, services, document_read |
| [Editor guides](editor-guides/README.md) | 1 | preview, timeline, ui |
| [Studio Layout](editor-shell/README.md) | 1 | ui, layout, input, editor_control |
| [File workflow lab](file-lab/README.md) | 1 | hooks, ui |
| [Move Tools](move-tools/README.md) | 0 | ui, layout |
| [Note shift example](note-shift/README.md) | 1 | document_read, document_edit, ui |
| [Note stamp](note-stamp/README.md) | 0 | input, document_read, document_edit, services |
| [Note statistics](note-statistics/README.md) | 1 | document_read, services, ui |
| [Pixel grid](pixel-grid/README.md) | 0 | resources, services |
| [Preview FX](preview-fx/README.md) | 1 | preview, ui |
| [Project data](project-data/README.md) | 1 | document_read, document_edit, services, ui |
| [Project pack](project-pack/README.md) | 0 | formats, services, document_read, project_read |
| [SDK Lab](sdk-lab/README.md) | 2 | ui, services, audio, timeline, network |
| [Sidebar Tools](sidebar-tools/README.md) | 0 | ui, layout, editor_control |
| [Service interception lab](service-lab/README.md) | 1 | hooks, services, ui |
| [UI Explorer](ui-explorer/README.md) | 1 | ui, layout, services |
