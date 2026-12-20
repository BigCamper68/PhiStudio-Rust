# UI Explorer

A live inspector for editors supporting `ui.tree.v2`, `ui.action_row.v1` and `ui.translations.v1`. Install the ZIP through **Projects → Plugins → Import…**, review the UI, layout and service grants and enable it.

1. Open a chart, choose **Windows → UI Explorer** and press **Refresh tree**.
2. Select a container and node. The initial selection follows the native Tools control even if another plugin moved it.
3. Try **Highlight**, **Hide**, **Below Preview**, **Start of toolbar** or **Float**. Use **New caption** and **Rename** to change a label. A floating palette can hold several controls.
4. Use **Reset my edits** to remove only this plugin's changes. Refresh after enabling or disabling other plugins. Exit the panel and use Back at the editor root if you hide the controls needed to open it again.

The inspector reads registered IDs and style overrides through `host/editor` method `ui_tree_v2`. Its edits stay in memory and it requests no chart access. Host sections can be hidden and styled in their original regions. The available operations depend on the kind of node.

The Wasm module embeds [locales.json](locales.json) during compilation. Change the editor language while the window is open to switch captions. English comes from the widget definitions. Keep the event names, container IDs and node IDs unchanged. Rebuild the module after editing the catalogue. The import ZIP only needs `manifest.json` and `plugin.wasm`.

See the [UI tree guide](../../../docs/UI-TREE.md) for composition, build and test commands.
