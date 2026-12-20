# Sidebar Tools

This Wasm plugin adds a **Tools** button below **Preview** on the default sidebar. It keeps the bottom button and registers no menu entries, commands or windows.

1. In **Projects → Plugins → Import…**, select the ZIP, review permissions and enable **Sidebar Tools**.
2. Open a chart and tap **Tools** in the sidebar. Use **Back** to return.
3. Disable the plugin to remove the extra button.

Requires an editor with [`ui.buttons.v1`](../../../docs/EDITOR-LAYOUT.md#editor-buttons). The activation response registers one button at `ButtonLocation::SidebarAfterPreview`. Change this field to `SidebarBeforePreview` to put it above the preview. The target stays the same.

The button needs `ui`. Native navigation uses `layout` and `editor_control`. The plugin never installs a layout or requests chart access.

## Build and test

Run from the repository root with the `wasm32-unknown-unknown` target installed.

```sh
python3 tools/plugin-catalog.py --examples
stage=$(mktemp -d)
cp examples/plugins/sidebar-tools/manifest.json examples/plugins/sidebar-tools/plugin.wasm "$stage/"
cargo run --locked -p phistudio-plugins --bin phistudio-plugin -- pack "$stage" Sidebar-Tools.zip
cargo test --locked -p phistudio-app --lib -- installed_sidebar_tools --ignored
```
