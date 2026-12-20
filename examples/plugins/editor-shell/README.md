# Studio Layout

A standalone Wasm guest for editors advertising `ui.layout.v1`. Build from the repository root with `python3 tools/plugin-catalog.py --examples`. Pack this directory with the [plugin CLI](../../../docs/SDK-SERVICES.md#developer-tools).

1. Install the package in **Projects → Plugins**, review the four permissions and enable it.
2. Open a chart and choose **File → Studio Layout · More… → Use Studio Layout**.
3. Drag the divider or switch among Preview, Properties and Pad. Drag the curve handle with one finger. Change stroke width with a second finger. Press R on a focused pad to reset it.
4. Choose **Studio → Standard layout**, press Ctrl+Shift+L or use the upper-right × to leave the shell.

The same chart, transport and timeline remain active. The pad is an independent drawing example and does not edit the chart. The portrait layout is selected when the host viewport is taller than wide.

Run the installed-guest test and graphics probe after building the example.

```sh
cargo test -p phistudio-app --lib --locked -- installed_editor_shell --ignored
cargo build -p phistudio-app --example ui-layout-probe --locked
target/debug/examples/ui-layout-probe artifacts/shell-wide editor-shell 873x393
target/debug/examples/ui-layout-probe artifacts/shell-tall editor-shell 390x820
```

See the [layout reference](../../../docs/EDITOR-LAYOUT.md).
