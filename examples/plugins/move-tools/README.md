# Move Tools

Install the ZIP through **Projects → Plugins → Import…**, grant UI and layout access and enable the plugin in an editor with `ui.tree.v1`.

Open a chart. The existing **Tools** button now sits below Preview. Tap **↓** to send it back to the toolbar or **→** to bring it to the sidebar. Disable the plugin to remove the arrows and restore native placement. The separate Sidebar Tools example creates an additional shortcut, so leave that example disabled to see a single Tools button.

The activation response moves `editor.toolbar.tools` into a horizontal group. The switch command returns a new edit list with the current document version. The native control retains its original action. The button list is empty to opt out of automatic entries.

Build and test using the [UI tree guide](../../../docs/UI-TREE.md#verification).
