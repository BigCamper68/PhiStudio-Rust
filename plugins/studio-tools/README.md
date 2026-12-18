# Studio Tools

Open **Projects → Plugins → Catalog**. Install an entry, review its
permissions and enable it. In the editor use **Windows** or **Tools → Plugins**.
A floating panel can also replace the central timeline with **Open workspace**.
Back restores the timeline. Every generator sends a preview transaction.
Change parameters after canceling the preview, or Apply and undo once.

All nine entries share one Wasm build. Each installed package has a separate
manifest, instance and permissions. Beat Analyzer uses the host audio service.
Pattern Studio, Particle Studio and Image to Chart build their previews from
the active line and cursor position without reading chart data. The other
tools use Read chart and Use plugin services to query the active line through
`host/document`. Analyzers and motion tools request up to 512 projected rows
at a time. Optimizer reads up to 128 complete notes per page for exact
comparison, with a 16 MiB comparison budget. A scan accepts up to 400 pages.

For previously installed copies, use **Update plugin** under **Installed**,
then review permissions and enable the replacement.

| Entry | Operation |
| --- | --- |
| Pattern Studio | Place 2–128 taps along a sine wave, one every quarter beat. |
| Motion Designer | Add four beats of Move X segments to a free interval on the selected layer. |
| Easing Lab | Drag normalized control points to shape four beats of horizontal motion. |
| Particle Studio | Scatter fake notes with variable speed, opacity and hit-effect tint. |
| Image to Chart | Paste a plain PBM P1 bitmap without comments, or slash-separated binary rows up to 64 by 64 pixels. Dark pixels become fake notes. |
| Hand Analyzer | Greedily assign touches to two hands. Flag simultaneous overload and reaches above 1800 chart units per beat. Coordinates are line-local. Holds and line transforms are not modeled. |
| Difficulty Analyzer | Show playable note counts for up to 128 occupied four-beat intervals. This is a density measure. |
| Beat Analyzer | Request audio analysis, then refresh to list up to 128 candidate timestamps and bands. |
| Chart Optimizer | Propose removing exact duplicate notes. Review intentional stacked notes before applying. |

## Building and verification

Run `python3 tools/plugin-catalog.py` from the repository root with Python
3.11+, Cargo and the wasm32-unknown-unknown target. Add `--examples` to
refresh every example's local plugin.wasm. The two release modules and the
source hash record live under assets/plugin-catalog. Use `--check` to compare
the recorded inputs and bytes. Rebuild before committing changes to either
plugin or the SDK. Publish reviewed revisions through the
[online catalog](https://github.com/BigCamper68/PhiStudio-Plugins).
The editor downloads a module when you select Install or Update.

The desktop layout probe exercises the manager using an isolated temporary library.
Build `cargo build -p phistudio-app --example ui-layout-probe --locked` and run
`target/debug/examples/ui-layout-probe target/plugin-layout catalog 768x460`
on a graphical desktop. The catalog integration test covers installation,
permission review, generator preview, application, undo, disable and replacement.
