# Editor layouts and interactive panels

A plugin can provide the chart editing surface. The host still draws egui, routes gestures, renders prpr and owns document history. [Studio Layout](../examples/plugins/editor-shell/) is a complete standalone Wasm example.

## Editing native controls

Use the [UI tree API](UI-TREE.md) to discover IDs, move and restyle native controls, replace handlers, build menus and share the editor with other plugins. Move Tools and UI Explorer demonstrate this extension.

## Editor buttons

Use `Contribution::Buttons` during activation to add shortcuts to native controls without installing a layout. This requires an editor with the `ui.buttons.v1` extension. Older API 1 editors do not recognize this contribution. The [Sidebar Tools plugin](../examples/plugins/sidebar-tools/src/lib.rs) uses one entry.

```rust
response.contributions.push(Contribution::Buttons {
    buttons: vec![EditorButton {
        id: "tools".into(),
        title: "Tools".into(),
        location: ButtonLocation::SidebarAfterPreview,
        order: 0,
        target: ButtonTarget::Navigate { page: EditorPage::Tools },
    }],
});
```

| ButtonLocation | Position |
| --- | --- |
| `SidebarBeforePreview`, `SidebarAfterPreview` | Above or below the sidebar preview |
| `ToolbarBeforeTools`, `ToolbarAfterTools` | Around the Tools position in the scrollable bottom strip |
| `Tools` | Below the page selector in Tools |
| `Inspector` | At the start of Properties |
| `File`, `Windows` | Inside the chosen menu |

Only visible native sections render their buttons. Multiple plugins can share a location. Smaller `order` values come first, with ties in registration order. Each button has its own ID so one target can appear in several places. Titles use the editor translation catalog when a key matches.

Use `ButtonTarget::Command`, `Panel`, `Track` or `Tool` with the ID of your own command, window panel, timeline track or input tool. Commands receive null arguments. Tool buttons toggle selection. `Navigate` opens an `EditorPage` through the editor action system. Visible buttons require `ui`. Navigation also requires `layout` and `editor_control`.

Register a single list with up to 64 unique IDs and single-line titles of up to 128 UTF-8 bytes. A list, including `buttons: vec![]`, replaces automatic File, Windows, Tools → Plugins and toolbar entries for that plugin. Explicit menus, panel widgets and context menus remain active. Omit the list to keep legacy behavior. Disabling or reloading a plugin clears its previous registrations.

## Getting started

Query `host/features` v1 and look for `ui.layout.v1` in extensions. Check the actual grants for `ui` and `layout`. Hosts built before this extension also use wire API 1. They cannot load a manifest containing the new permission.

Return an `Effect::Layout` from a command or a panel action. The following helper moves the toolbar to the top, hides the title bar and places the sidebar on the left.

```rust
use phistudio_sdk::{DockSide, EditorContext, EditorLayout, Effect, NativeView};

fn left_hand_layout(context: &EditorContext) -> Effect {
    let mut layout = EditorLayout::default();
    layout.root.hide(NativeView::Header);
    layout.root.dock(NativeView::Toolbar, DockSide::Top, 64.);
    layout.root.dock(NativeView::Sidebar, DockSide::Left, 240.);
    Effect::Layout {
        version: context.version,
        layout: Some(Box::new(layout)),
    }
}
```

The version must match the request and current project. Activation, notifications, render hooks and animation ticks cannot install a shell. The editor accepts a single owner at a time. Return `layout: None` to relinquish control. The host keeps a 32-point **×** at the upper right for recovery, including when the root is empty. Reserve 38 points in this corner. Back exits the layout after closing transient windows. Disabling or reloading the owner, leaving the project and opening Projects restore the stock layout. Fullscreen Preview, expanded Preview, Playtest and plugin workspaces take priority. Permission review, native dialogs, Projects and the plugin manager stay host-owned.

Layout state is session-local. Store preferences through the ordinary plugin storage API and reapply them from an explicit action. Neither applying a layout nor changing tabs creates a chart undo entry.

On Android, a shell with a portrait tree follows the system rotation preference until the shell exits. With rotation locked, the system can keep the current orientation. The stock Android editor and iOS app retain their landscape defaults.

## Composition

The [SDK types](../crates/phistudio-sdk/src/layout.rs) use snake_case tags. Supply a `root` and optionally a complete `portrait` tree for screens taller than wide. `palette` overrides eleven RGBA tokens in workspace order. It leaves the user's stored theme unchanged. The optional `shortcuts` map binds editor key spellings such as `Ctrl+Shift+L` to owned commands while the layout is active. Text focus, modals and expanded views retain their normal input priority. Escape is reserved.

| Node | Behavior |
| --- | --- |
| Native | Mount one component by its view name. Use each view once per orientation. |
| Panel | Mount an owned Window contribution with its live widgets. Supply a panel model before opening the layout. |
| Row, Column | Arrange fixed-size and flexible slots in logical points. Flexible slots divide the remaining space equally. |
| Split | Arrange two views horizontally or vertically. Drag the divider to adjust the initial fraction of 0.05–0.95. |
| Grid | Fill equal cells in row order. |
| Tabs | Switch among titled pages with individual view state. |
| Stack | Paint back to front. The top child receives input. |
| Scroll | Provide a vertical viewport over a child of the specified height. |
| Floating | Show a movable egui window with an initial size. |
| Bar, Menu | Show ordered buttons in a scrolling strip or popup. |
| Space | Leave an empty region. |

Use `NativeView::ALL` and `NativeView::id()` to match entries in the host's feature extensions. For example, `editor.line_selector` maps to `{"kind":"native","view":"line_selector"}`. The available components are header, menus, toolbar, timeline, preview, sidebar, inspector, transport, status, line selector, tools, clipboard, selection, BPM, line properties, monitor and edit. The toolbar includes tools and status. Sidebar includes its own navigation and inline Preview. Prefer individual views when arranging their contents separately. Native dialogs open as floating windows when a shell omits the sidebar. The timeline needs at least 80 × 90 logical points.

Each orientation accepts at most 128 nodes and 12 levels. Rows, columns, grids and stacks accept up to 64 children. Tabs accept up to 32 pages. Fixed sizes are 16–8192 points. The combined description admits 512 buttons, at most 64 per bar or menu, and 64 shortcuts. Validation covers both orientations and inactive tabs.

## Controls and actions

A button can run an owned command, request a native `EditorAction`, navigate to an `EditorPage`, toggle playback, save through the native workflow or reset the shell. Custom native action buttons require `editor_control`. Document mutations also require `document_edit`, and Copy requires `document_read`. A menu or shortcut can only invoke the caller's own registered commands. The file picker and Save workflow remain host-controlled.

The existing `host/editor` v1 action service accepts additional operations under `editor.navigation`. Use the usual version and editor-control grants. Navigation also requires `layout` and an interactive request.

- `navigate` opens editor pages, settings, preview modes, tools or project workspaces. Navigating to Timeline restores the stock editor.
- `select_line` uses a zero-based line index. `set_mode` switches among Events, Storyboard, Shaders and Noise Fields.
- `set_zoom` takes 24–280 points per beat. `set_grid` uses the editor's division and lane presets plus time and horizontal snapping. These use normal editor preferences.
- `set_playback_rate` takes 0.25, 0.5, 0.75, 1 or 1.5.
- `mirror_x`, `reverse_time`, `quantize` and `nudge` use the native selection handlers. Nudge accepts up to 1920 grid steps and 128 lanes in either direction.

## InteractiveCanvas

Check for the `interactive_canvas` widget and request `ui` and `input`. Provide a unique widget ID, height of 16–2048 points, drawing layers and optional `fps` from 0 to 60. Zero is event-driven. The host paints the last accepted layers and requests animation updates only while visible. Frame rate is a scheduling hint. A busy worker may skip intermediate moves and ticks.

Handle `Request::Ui` with `event.canvas_frame()`. Each frame includes time in seconds, viewport size, focus and ordered events. A pointer starts inside the visible canvas and stays captured through release or cancellation. Use the pointer IDs for multitouch, dragging and pinch distance. Mouse primary uses the maximum u64 ID. A focused canvas can handle key and text events. Use a Text widget when a mobile IME is needed. Scroll deltas, pressure and local positions are provided. Cancel resets the gesture. Input batches are bounded to 16 simultaneous contacts and 256 events.

The optional transform maps local coordinates to screen points by uniform scale and translation. Pointer coordinates use the inverse transform. Drawing is clipped to the canvas. Stroke widths, circle radii and font sizes remain in screen points. Use prepared images, convex polygons and cubic Bézier strokes alongside ordinary primitives. The `drawing.paths` feature also covers static panels, preview overlays and timeline tracks.

Animation, intermediate pointer events and cancellation are read-only for editor operations. Send an updated `Effect::Panel` for feedback. An uncanceled last release or a focused key press can trigger an interactive action. Keep expensive work off the frame path.

## Registered editors and tools

Check for `editor.custom.v1`. Register `Contribution::Editor { id, title, layout }` and a button targeting `ButtonTarget::Editor { id }`. Use `Contribution::Buttons` or insert the button through a tree patch. The editor definition alone creates no menu entry. The host checks both orientations, panel ownership, shortcuts, native actions and permissions during activation. A user click mounts the layout under its owning activation.

`LayoutNode::Surface { id }` fills a slot with an owned window panel containing one `InteractiveCanvas`. Its frame size follows the slot, including changes due to rotation or split resizing. The layout needs UI, Layout and Input. A normal `Panel` keeps its own header and widget heights. Use `LayoutTarget::Tool { id }` in a bar or menu to select or release an owned input tool. Active tools are highlighted. Reset releases tools owned by the editor plugin.

Subscribe to `ON_EDITOR_MOUNTED` and `ON_EDITOR_UNMOUNTED` for owner-only notifications with the editor ID in `payload.editor`. The unmount notification is best effort when switching sessions or unloading. Use document versions to invalidate cached data independently. `context.note_rows(request_id, offset)` requests a projected page of the active line's notes. Follow `DocumentItems.next_offset` until it is absent. Services and DocumentRead are required. `ChartEdit::insert_tap` and `remove_note` create individual operations in a versioned transaction. Group the stroke into one transaction on release, and cancel it on lost input or a changed document.

The [Step editor](../examples/plugins/step-editor) includes a touch grid, native timeline and preview, a mirrored placement tool, history and portrait layout. Run the integration check after building the examples.

```sh
cargo test --locked -p phistudio-app --lib -- installed_step_editor --ignored
cargo build --locked -p phistudio-app --example ui-layout-probe
target/debug/examples/ui-layout-probe artifacts/step-editor step-editor 873x393
```
