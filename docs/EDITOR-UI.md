# Editor UI reference

Use the current Tools panel as the reference for editor and plugin work. VUI-1 originated in [the docking and resizing update](https://github.com/BigCamper68/PhiStudio-Rust/commit/f1ce2ede0188c711551eca91031060eaace3f2b9) on `vui-1`. The maintained implementations are in the current checkout. No branch switch is needed.

## VUI-2

VUI-2 keeps the docking, touch and layout rules of VUI-1. Projects, Plugins and Multiplayer share the editor theme. The default palette is dark. Existing saved colors and gradients remain editable.

- Use [button roles](../crates/phistudio-app/src/theme/controls.rs) for custom painting. Reserve the inverted primary style for the main action. Keep toolbar commands quiet at rest, selected tools underlined, and destructive actions distinct. Assign roles from canonical keys before translation.
- Use `theme::checkbox` and `numeric::Value::field` for inspector settings. Use `numeric::Value::field` in each cell of a numeric pair. Reserve `numeric::Value::new` for compact inline values. Let native controls own focus, the keyboard and drag gestures. The shared field style centers single-line values in a 28-point frame with a 32-point touch target.
- Use text for note tools by default. Settings → General can replace these labels with live skin textures at any width. Keep accessible labels and fall back to text when no skin is loaded. Honor explicit plugin icons, tints and custom layouts.
- Keep title controls outside the scrollable body. Window shadows and hover backgrounds must leave hit targets and resize bounds unchanged.

| Task | Start here | Behavior to preserve |
| --- | --- | --- |
| Build a panel | [Tools](../crates/phistudio-app/src/toolkit/ui/mod.rs) | One page selector, a stable selection and a scrollable body. |
| Group actions | [Edit](../crates/phistudio-app/src/toolkit/edit.rs) and [shared rows](../crates/phistudio-app/src/theme/rows.rs) | Use `row`, `enabled_row`, `pair` or `link`. Keep related actions on the same row at every width. |
| Fit a narrow toolbar | [Quick edits](../crates/phistudio-app/src/toolkit/edit.rs) | Use `strip` for horizontal touch scrolling when the canvas needs the remaining height. |
| Add a field or choice | [Form](../crates/phistudio-app/src/form.rs) and [Tools](../crates/phistudio-app/src/toolkit/ui/mod.rs) | Measure translated labels. Bound the caption with `rows::combo` and use `TouchCombo`. |
| Stage inspector edits | [Inspector edits](../crates/phistudio-app/src/workbench/inspector_edits.rs) | Share one Apply and Reset row across docked and floating panels. Keep invalid input available for correction. |
| Dock or detach | [Dock](../crates/phistudio-app/src/workbench/dock.rs) and [Window](../crates/phistudio-app/src/window.rs) | Keep a shared draft, handlers and Back behavior. Use `TouchScroll` and preserve geometry across keyboard changes. |
| Build plugin UI | [VUI widget renderer](../crates/phistudio-app/src/plugins/widgets/vui.rs) and [UI Explorer](../examples/plugins/ui-explorer/src/lib.rs) | Use `Widget::ActionRow` with one or two buttons, `Widget::Choice` and plugin translations. Keep IDs stable across locales. |

Use the [shared palette](../crates/phistudio-app/src/theme.rs), including semantic note colors. Draw custom icons with painter primitives or approved assets. Text glyphs may be missing from the active font. Register new editor controls in the [UI tree](UI-TREE.md) and check their visible bounds with Pick element.

## Legacy UI

Source markers apply to the nearby block or function. Files may mix generations. The [existing SDK flow renderer](../crates/phistudio-app/src/plugins/widgets/legacy.rs) preserves the wrapping behavior of `Widget::Row`, tab headers and inline values. The stock toolbar moves its secondary actions into a touch-scrollable menu when they no longer fit. Custom toolbar layouts retain their horizontal scroll behavior.

Keep the behavior of existing plugins and the underlying editor commands. For new or redesigned controls, choose the VUI-2 pattern above. Avoid `horizontal_wrapped` for action groups. Wrapping prose and free-flow content is still appropriate.

## Verify the change

Exercise narrow and wide layouts, long translations, touch scrolling and cancellation. Check that resizing keeps the same actions together. For panel changes, detach and redock the panel and verify draft and selection state. Useful regression checks include

```sh
cargo test --locked -p phistudio-app --lib -- layout_regressions
cargo test --locked -p phistudio-app --lib -- inspector_pairs_stay_side_by_side
```
