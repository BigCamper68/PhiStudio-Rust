# Plugin architecture and limitations

Built-in tools use the editor directly. Plugins extend the editor with chart
transactions, commands, inspectors, input tools, timeline tracks, preview effects,
file providers, hooks and versioned services.

The public protocol is independent of Rust's ABI, egui, the graphics context and
platform APIs. The application owns document/history invariants. An extension
never supplies callbacks needed to replay history. User extensions can be
disabled without deleting their project data. Native internals, when exposed,
are an explicitly version-coupled interface rather than part of the portable SDK.

## Architectural decisions

- Bundled Rust plugins implement the same request/response protocol as external
  plugins. They can be statically linked; plugin-first does not require loading
  every bundled feature from a dynamic library.
- Portable modules execute in an interpreter. No JIT, OS imports or direct GL
  access are required by the protocol. Host integrations remain explicit.
- Object indices belong to a `(session, revision)` document version. Work from
  an earlier revision is rejected rather than applied to a different object.
- The host checks declared capabilities and registration ownership. These
  checks constrain portable host access; they do not sandbox bundled/native code.
- Hooks have documented cancellation and replacement semantics. Notifications
  cannot implicitly replace operations. Providers advertise namespaced services.
- UI and draw descriptions cross the portable boundary; egui and prpr remain
  the application's implementations. Heavy work must not run in a frame callback.

## Provider and protocol limits

Format providers convert custom files to and from RPE or native project ZIP
snapshots. Resource providers return a resource supported by the native pipeline.
Users select provider actions explicitly. Source JSON snapshots are bounded by
the message limit. Large-document readers can page through the query service.
The portable protocol is API 1.

See the [SDK reference](../crates/phistudio-sdk/README.md) for the ABI and the
[host service reference](SDK-SERVICES.md) for capabilities and limits.

## Editor shells

Plugins with layout access can compose native editor views, menus and their own panels. See the [editor layout and canvas guide](EDITOR-LAYOUT.md).

## Panel placement (1.35)

A window panel can be moved to the sidebar with **Dock in sidebar** below its
controls. Use the sidebar pin, Back and window buttons as for built-in pages.
**Tools → Plugins** opens a registered window panel directly in the sidebar.
The editor remembers placement by plugin ID and panel ID across launches.
Reopening a plugin uses its current panel model. Enabling a plugin does not
automatically open a window. Inline Sidebar and Inspector contributions stay
in their original sections.

## Editing native controls

Use the [UI tree API](UI-TREE.md) to discover IDs, move and restyle native controls, replace handlers, build menus and share the editor with other plugins. Move Tools and UI Explorer demonstrate this extension.

## Choosing where buttons appear

During activation, register one `Contribution::Buttons` to choose exactly where
your plugin appears. The editor then skips automatic entries for this plugin
in File, Windows, Tools → Plugins and the toolbar. Explicit `Menu`, context
menus and inline panels still work. An empty button list is useful for a
background plugin. Omitting the contribution keeps legacy placement.

The [Sidebar Tools example](../examples/plugins/sidebar-tools/README.md)
adds one shortcut below Preview. See the [button API](EDITOR-LAYOUT.md#editor-buttons)
for locations, targets and permissions.

## Workspaces and catalog

In a floating plugin window, **Open workspace** displays its controls in the
central editor. **Back to timeline** restores the chart. Plugins share their
widget state across window, workspace and sidebar. The editor owns navigation
and input routing. An active preview workspace takes precedence.

Open **Projects → Plugins** to manage extensions. Search **Installed** or
**Catalog** by name, ID or description. The catalog also filters by category.
Select a plugin name to open its own page with instructions, requested access
and available settings. The close button returns to the filtered list.
**More…** opens a menu with shortcuts to the plugin page, permissions and
removal. Removal requires confirmation.

Open **Catalog** to browse the [online catalog](https://github.com/BigCamper68/PhiStudio-Plugins).
Use **Refresh** to check for changes. The first visit, installations and updates
require internet access. You can browse the last saved list and plugin descriptions
offline. Installed plugins remain available under **Installed**.

The editor verifies each download before installation. **Submit a plugin**
opens the [submission form](https://github.com/BigCamper68/PhiStudio-Plugins/issues/new?template=plugin.yml).

**Import** opens the package picker on mobile or the path field on desktop.
**Diagnostics** shows per-plugin failures, timings and expandable recent calls.
A package starts disabled. **Update plugin** also works
for older Studio Tools and Chart Linter installations that have the same
version but different capabilities or editor requirements. The editor disables the old instance, checks the replacement and
requires a fresh permission decision. Choose **Enable plugin** to review
the permissions and **Apply and enable** to activate the replacement.
See [Studio Tools](../plugins/studio-tools/README.md) for scope and build steps.
