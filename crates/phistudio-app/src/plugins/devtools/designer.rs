use super::*;
use phistudio_sdk::{Presentation, UiContent, UiNode};

fn choice<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    key: &str,
    current: &mut T,
    options: &[(T, &str)],
) -> bool {
    ui.label(tr(key));
    let before = current.clone();
    let value = options
        .iter()
        .find(|(v, _)| v == current)
        .map_or("…", |(_, s)| *s);
    egui::ComboBox::from_id_source(ui.next_auto_id())
        .width(ui.available_width())
        .selected_text(rows::combo(ui, tr(value)))
        .touch_show_ui(ui, |ui| {
            for (v, s) in options {
                ui.selectable_value(current, v.clone(), tr(s));
            }
        });
    *current != before
}

fn reference(id: &str) -> String {
    id.strip_prefix("plugin:devtools/")
        .map_or_else(|| id.to_owned(), |s| format!("@{s}"))
}

impl DevTools {
    pub(super) fn presentation(
        &mut self,
        ui: &mut egui::Ui,
        c: &mut tree::Composition,
        node: &UiNode,
    ) {
        use Presentation::*;
        if !matches!(
            node.content,
            UiContent::Button { .. } | UiContent::Native { .. }
        ) {
            return;
        }
        let mut kind = node.style.presentation.unwrap_or_default();
        if choice(
            ui,
            "Button type",
            &mut kind,
            &[
                (Auto, "Automatic"),
                (Original, "Original"),
                (Button, "Button"),
                (Sidebar, "Sidebar"),
                (Text, "Text"),
                (Icon, "Icon"),
                (IconText, "Icon and text"),
                (Toggle, "Toggle"),
                (MenuItem, "Menu item"),
                (Dropdown, "Dropdown"),
                (Round, "Round"),
            ],
        ) {
            self.add(
                c,
                UiEdit::Style {
                    id: reference(&node.id),
                    style: UiStyle {
                        presentation: Some(kind),
                        ..Default::default()
                    },
                },
            );
        }
    }
}
