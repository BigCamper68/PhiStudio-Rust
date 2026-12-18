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
