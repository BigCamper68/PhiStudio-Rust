# Editing the native UI tree

Use the API 1 extension `ui.tree.v1` to change existing controls without installing a replacement editor shell. It works in the standard editor and inside native views mounted by [custom shells](EDITOR-LAYOUT.md). Multiple plugins can edit the same tree. This feature requires an editor build that implements the extension. Older 1.35 builds also advertise API 1.

## Move a control

Return an `Effect::UiPatch` on activation with the `ui` and `layout` grants. This moves the real Tools control, including its native action and availability rules.

```rust
use phistudio_sdk::*;

fn on_activate() -> Effect {
    Effect::UiPatch {
        version: None,
        patch: UiPatch {
            priority: 0,
            edits: vec![UiEdit::Move {
                id: "editor.toolbar.tools".into(),
                at: UiPlacement::After("editor.sidebar.preview".into()),
            }],
        },
    }
}
```

For a live change, return a patch from a command or panel action with `version: Some(context.version)`. Send the complete edit list for this activation. An empty list clears your edits. Declare `Contribution::Buttons { buttons: vec![] }` if your commands or panels should have no automatic entries.

The [Move Tools example](../examples/plugins/move-tools/) adds a group and an arrow to switch positions. [UI Explorer](../examples/plugins/ui-explorer/) lets you inspect the composed tree, change a caption, highlight, hide, move and float controls at runtime.

## Find IDs

`UiTree::editor()` returns the built-in catalog. To see the current composition, call `host/editor` v1 method `ui_tree` with `EditorStatusQuery { version: context.version }` and deserialize the success value as `UiTree`. This read requires `services` and `ui`. A snapshot includes node IDs, owners, kinds, ordering, style overrides and skipped edits. It excludes widget input values, chart data and raw egui pointers. It describes registered controls. A conditional control can be absent on screen in the current mode.

Use `tree.get(id)` for a single node or iterate `tree.children[parent]` in display order. Built-in IDs remain stable across translations and moves. A new node with local ID `row` becomes `plugin:example.move-tools/row`. Use `@row` in the same plugin's edits. Use `ui_node_id(plugin, local)` to target nodes owned by another plugin. Existing `Contribution::Buttons` entries participate under the same naming scheme.

| Region | Examples |
| --- | --- |
| `editor.header`, `editor.menus` | `editor.header.play`, `editor.header.undo`, `editor.menus.file` |
| `editor.file`, `editor.windows` | `editor.file.save`, `editor.windows.history` |
| `editor.toolbar`, `editor.navigation`, `editor.status` | `editor.toolbar.tap`, `editor.navigation.line`, `editor.status.clock` |
| `editor.sidebar`, `editor.preview` | `editor.sidebar.preview`, `editor.sidebar.bpm`, `editor.preview.mode` |
| `editor.inspector`, `editor.inspector.footer`, `editor.tools` | `editor.inspector.body`, `editor.inspector.footer.actions`, `editor.tools.selector` |
| `editor.edit`, `editor.paste`, `editor.selection`, `editor.clipboard` | Each has a `.body` section |
| `editor.line`, `editor.monitor`, `editor.bpm`, `editor.groups`, `editor.controls`, `editor.sounds`, `editor.notes`, `editor.lines` | Each has a `.body` section |
| `editor.overlay` | Movable palettes over the editor |

### Tools sections

Each page below has a region under `editor.tools`. For example, `editor.tools.events.easing` is the easing group in Event tools. Sections can be reordered within their own region. A closed group reports its header bounds. An open group includes its visible fields. The section IDs remain independent of translated or overridden titles.

| Region suffix | Native sections |
| --- | --- |
| `selection` | `range` |
| `transform` | `shift`, `mirror`, `time`, `x`, `kind`, `line`, `repeat` |
| `values` | `target`, `profile`, `random` |
| `events` | `easing`, `split`, `values`, `clone` |
| `notes` | `range`, `pattern` |
| `path` | `source`, `shape`, `position`, `easing`, `simplify` |
| `trace` | `source`, `output`, `precision` |
| `text` | `source`, `position`, `style`, `help` |
| `story` | `range`, `time`, `clone` |
| `presets` | `save`, `load` |
| `clipboard` | `list` |

## Compose and style

- `Move` relocates a node. Use `Before` or `After` with a sibling ID and `First` or `Last` with a parent ID. Right-to-left rows follow their native layout direction.
- `Insert` creates a namespaced button, label, separator, space, group, menu, panel, native control copy or floating palette. Add children to groups and menus using their new ID. Button targets follow the [button permission rules](EDITOR-LAYOUT.md#editor-buttons). An inline panel uses a window panel registered by the same plugin. A native copy additionally requires `editor_control`.
- `Replace` swaps a leaf's content and handler while keeping its ID and position. It clears earlier style overrides on that node. The replacement's plugin owns the new handler. A command, track, tool or panel target must belong to that plugin.
- `Style` updates only specified fields. Use `hidden`, `disabled`, `title`, `tooltip`, `color`, `background`, `font_size`, `spacing` and `min_size`. RGBA channels are bytes. Sizes are logical points. Native icons and custom-painted widgets can supply their own colors and sizes. A title override affects controls that draw a caption.
- `UiContent::Overlay { position: [0.1, 0.2], width: 168. }` creates a movable palette under `editor.overlay`. Its initial position is a fraction of the available screen. Insert or move controls into it. Modal workflows and expanded workspaces take priority.

A `Section` groups host rendering that needs local state, such as a preview or inspector body. It can be hidden, styled, reordered in its own region or used as an anchor. Its internal fields are not individually selectable unless they have separate registered IDs. System dialogs, plugin management, permissions and recovery controls are outside the tree.

## Lifetime and conflicts

The editor starts from stock controls and registered buttons. It applies patches in ascending priority and plugin ID order, then in list order. Later moves and style values win. A missing anchor, duplicate node, invalid container or cycle leaves that operation unapplied. Check `tree.skipped` for the plugin and zero-based edit index. Disabling or reloading a plugin rebuilds from the remaining registrations, including their original handlers.

Use one patch per response, up to 128 edits and eight nested containers. Activation patches omit the version. User actions are checked against the current document before application. Canvas ticks, hooks and service replies cannot replace the tree. Edits live for the plugin activation and do not enter chart history. At the point where Back would normally request closing the editor, Back first clears active tree patches. Reload a plugin to replay its activation patch.

## Verification

```sh
python3 tools/plugin-catalog.py --examples
cargo test --locked -p phistudio-app --lib -- patches_compose installed_tree --include-ignored
cargo build --locked -p phistudio-app --example ui-layout-probe
target/debug/examples/ui-layout-probe artifacts/tree-move-tools move-tools 873x393
target/debug/examples/ui-layout-probe artifacts/tree-ui-explorer ui-explorer 873x393
```

## UI Tree 2.0

Check for `ui.tree.v2` and call the editor service with the same versioned query as `ui_tree`. Use `ui_tree_v2` for all style fields or `ui_frame` for the previous frame of rendered controls. Legacy `ui_tree` omits new style keys for strict API 1 clients. Each `UiBounds` carries the ID, parent, clipped allocation in logical points and enabled state of the enclosing UI. Rectangles can overlap, especially around compound sections. Convert to physical pixels with `pixels_per_point`. Hidden, collapsed and fully clipped nodes have no rectangle. A control can still reject an action according to its own state.

Each dedicated timeline has separate navigation controls. The following IDs are sections that can be reordered within their native row. Only visible controls report bounds. The former `previous` and `next` IDs in both left rows are reserved for compatibility with saved profiles.

| Region | Control suffixes |
| --- | --- |
| `editor.timeline.shaders.left` | `x`, `preset` |
| `editor.timeline.shaders.right` | `mode`, `effect`, `parameter` |
| `editor.timeline.noise.left` | `x`, `format`, `subtract` |
| `editor.timeline.noise.right` | `mode`, `field` |
| `editor.shader.inspector` | `page`, `back` |
| `editor.shader.source` | `apply`, `discard`, `revert` |
| `editor.noise.toolbar` | `generate`, `inversion` |
| `editor.noise.picker` | `hint`, `cancel` |
| `editor.noise.preview` | `apply`, `cancel` |
| `editor.noise.preview.options` | `grid`, `beat` (reserved for compatibility, hidden in full-screen Preview) |

The inspector exposes `editor.note` (start, end, x, size, speed, visible, offset, alpha, area, volume, hint, color, below, fake) and `editor.note.actions`. Additional roots include `editor.timeline.notes`, `editor.timeline.events`, `editor.tools.pages`, `editor.settings.grid` and `editor.context.<target>` (kebab case). Use section-local ordering for stateful fields. Embed an owned panel containing `InteractiveCanvas` to implement a custom drawn widget with its own input.

- `padding: [x,y]` sets button padding. `rounding` controls widget corners. `opacity` scales standard widget visuals from 0 to 1. Custom painting can override these defaults.
- `animation: {"kind":"pulse","seconds":1.6,"minimum":0.6}` and `{"kind":"hover","seconds":0.2,"idle":0.5}` animate standard visuals.
- `font` and `icon` reference package-relative font files and PNGs. The worker accepts up to 1 MiB per file, 256 × 256 pixels per icon, four fonts and 32 resources per delivery. The host qualifies names by package and adds the default fallback faces. Icons appear alongside controls.
- Grips appear when at least two controls in the composed tree share a `drag_group` ID and are neither hidden nor disabled. A single highlight reserves no grip space. Drag a grip onto another group member's first or second half to move before or after it. Session moves follow normal composition rules and reset on patch changes or activation changes. Try Highlight on two controls in UI Explorer.

## DevTools

Open Windows → DevTools. Select the page from the drop-down at the top. Pick element hides the window until the next pointer release. It consumes the gesture, highlights the smallest matching registered rectangle and shows its ID, handler owner, parent, position and size. A tap outside registered bounds clears the selection. Back beside Copy ID clears the selection and returns to the tree. Search accepts a full ID, a partial ID or a custom caption, including hidden nodes. Controls with custom painting or overlapping rectangles may require selection by ID.

Use **Create** for a new control or **Duplicate** for a second instance of a registered button. Choose the destination container and first, last, before or after placement. Copy action from element uses the picker. Select the new item to set its presentation, appearance, conditions and actions. To populate a new group or menu, select it before choosing Create. Rearrange captures the next drag in the editor. Drop near an edge to place a sibling or inside a group to append. Position also works for hidden and off-screen nodes. A section stays in its native region.

Undo and Redo affect the local patch. Restore element removes its local overrides. Delete on a local container removes dependent local edits, returning moved native controls to their previous locations. The JSON tab accepts a full patch and can copy JSON or a Rust decoding statement. Apply validates the draft. Missing targets are reported with the edit index. Undo keeps 32 previous drafts. Reset removes the local override. Closing DevTools keeps it visible in the editor until reset or recovery via Back. The local draft composes last, outside chart history.

Log shows host diagnostics and the last 128 bounded error/notification messages. Diagnostics shows per-plugin callback costs, peak time, failures and reported memory. Reload plugins restores installed builds. For a trusted development build with the same manifest as an enabled portable plugin, confirm the permission reuse and choose Preview ZIP. Desktop uses the path field. Android and iOS use the system picker. The worker stages the build in a temporary directory, reloads activations, and falls back if activation fails. The installed files remain unchanged. The temporary build shares permissions and persistent plugin data with the original. Preview one package at a time.

## UI tree v3

Check for `ui.tree.v3` and use the `ui_tree_v3` inspection method with the same query and grants as v2. Earlier snapshot methods filter newer style fields and expose macro captions as labels. Existing patch formats remain valid.

This patch builds a collapsible group, adds a second Tools shortcut and inserts a macro with different tap and hold actions. Use it in the JSON tab or as the entry in a JSON package with UI, layout and editor control grants.

```json
{"edits":[
  {"op":"insert","id":"favorites","at":{"after":"editor.sidebar.preview"},"content":{"kind":"group","axis":"vertical"}},
  {"op":"style","id":"@favorites","style":{"layout":"collapse","title":"Favorites"}},
  {"op":"copy","id":"tools","source":"editor.toolbar.tools","at":{"last":"@favorites"}},
  {"op":"style","id":"@tools","style":{"presentation":"sidebar","enabled_when":{"rules":[{"test":"playing","invert":true}]}}},
  {"op":"insert","id":"view","at":{"last":"@favorites"},"content":{"kind":"macro","title":"Preview","gestures":{
    "tap":[{"editor":{"kind":"navigate","page":"fullscreen_preview"}},{"editor":{"kind":"set_playback","playing":true}}],
    "hold":[{"editor":{"kind":"navigate","page":"tools"}}]
  }}}
]}
```

- `copy` references the source at composition time. It preserves the target and handler owner. A missing source skips the copy. Local references use `@name`, including when the draft is exported under a new package ID.
- `presentation` supports `auto`, `original`, `sidebar`, `button`, `text`, `icon`, `icon_text`, `toggle`, `menu_item`, `dropdown` and `round`. Presentation changes the face of an action. Use menu content for an actual list of child actions. A toggle reflects state supplied by its handler. Use `width` with `content`, `fill` or `{"fixed":160}`, plus `align`, `pressed`, `margin` and a built-in `symbol`. Reset appearance leaves the action, title and visibility rules intact.
- Group layouts include `list`, `row`, `strip`, `collapse`, `tabs` and `{"grid":2}` with one to eight columns. Tabs display one child at a time. Use named groups for multi-control pages.
- `visible_when` and `enabled_when` each take up to 16 rules. The default requires all rules. Set `any` to true for alternatives. Empty rules pass. Predicates cover selection, playback, grid mode, note placement, tool, sidebar, panel, installed plugin and minimum viewport dimensions in points. Invert a minimum to express an upper bound.
- A macro has a required `tap` sequence and optional `hold` and `double` sequences, each up to 16 steps. Steps include `"save"`, `{"wait":250}` in milliseconds (maximum 5000), `{"sidebar":false}`, `{"toolbar":true}`, `{"command":{"plugin":"example.tools","id":"inspect"}}` and editor navigation, grid, transport, selection of a line, mode, zoom and tool actions. Commands require an active registration and receive null arguments. UI macros cannot directly issue document mutation actions. Each step runs on a separate frame. Pending editor hooks, saves and foreground plugin work delay subsequent actions. A failed save, rejected editor action, blocking dialog, lost focus, project change or timeout can stop the sequence. Earlier steps stay applied.
- **Profiles** saves named drafts in `ui-profiles.json` in application storage (64 profiles, 4 MiB total). Apply one after startup. Preview original is temporary. Import JSON opens the patch editor for pasting and applying a patch. Export uses the same JSON and ZIP workflow as the JSON tab. Profiles contain local edits only. Install referenced plugins separately. Use F12 to open Profiles or use Back through editor panels to recover the stock UI. Saved profiles survive recovery.

## Data-only JSON mods

The [Sidebar Tools example](../examples/plugins/json-tools) contains exactly two files. Zip them at the archive root and import through Projects → Plugins. The manifest declares `"backend": {"kind":"json","entry":"ui.json"}` and capabilities `["ui","layout"]`. The entry is a UTF-8 `UiPatch` up to 256 KiB. No compiler is needed.

```json
{"edits":[
  {"op":"move","id":"editor.toolbar.tools","at":{"after":"editor.sidebar.preview"}},
  {"op":"style","id":"editor.toolbar.erase","style":{"hidden":true}}
]}
```

The loader validates the patch, paths and resources. A native control, a copy or a macro requires `editor_control` in addition to the two UI capabilities. Executable callbacks and guest panels require a code plugin. Data packages register no automatic menu buttons. Disable to undo their changes.

In DevTools → JSON enter a lowercase dotted package ID such as `local.my-layout` and select Export ZIP. The export uses the JSON currently in the text editor. Mobile devices open the system save picker. Desktop writes to the selected folder and refuses to overwrite an existing ZIP. For bundled icons or fonts add files to your package folder and use the CLI.

```sh
cargo run --locked -p phistudio-plugins --bin phistudio-plugin -- pack examples/plugins/json-tools sidebar-tools.zip
cargo run --locked -p phistudio-plugins --bin phistudio-plugin -- validate sidebar-tools.zip
```
