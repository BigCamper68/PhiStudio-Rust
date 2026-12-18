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

## Panel placement (1.35)

A window panel can be moved to the sidebar with **Dock in sidebar** below its
controls. Use the sidebar pin, Back and window buttons as for built-in pages.
**Tools → Plugins** opens a registered window panel directly in the sidebar.
The editor remembers placement by plugin ID and panel ID across launches.
Reopening a plugin uses its current panel model. Enabling a plugin does not
automatically open a window. Inline Sidebar and Inspector contributions stay
in their original sections.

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

The [online catalog](https://github.com/BigCamper68/PhiStudio-Plugins) provides
Chart Linter, the nine Studio Tools and community packages. The first catalog
load and each new installation require network access.
Opening **Catalog** checks GitHub at most once every ten minutes. **Refresh**
checks immediately. The last valid list and README snapshots remain available
offline. Search also matches a community plugin's repository, authors and README.
Open the repository link on its page to inspect the reviewed commit.
Installing or updating a plugin from the catalog downloads the mirrored Wasm module
and checks its SHA-256. Updates require a newer plugin version and explicit
user action. **Submit a plugin** opens the submission form in PhiStudio-Plugins.
Moderators can publish, hide and restore entries through the
[Manage plugins workflow](https://github.com/BigCamper68/PhiStudio-Plugins/actions/workflows/moderate.yml).

Hiding removes the listing on the next successful refresh. Installed copies
and their permissions remain available in **Installed**.

**Import** opens the package picker on mobile or the path field on desktop.
**Diagnostics** shows per-plugin failures, timings and expandable recent calls.
A package starts disabled. **Update plugin** also works
for older Studio Tools and Chart Linter installations that have the same
version but different capabilities or editor requirements. The editor disables the old instance, checks the replacement and
requires a fresh permission decision. Choose **Enable plugin** to review
the permissions and **Apply and enable** to activate the replacement.
See [Studio Tools](../plugins/studio-tools/README.md) for scope and build steps.
