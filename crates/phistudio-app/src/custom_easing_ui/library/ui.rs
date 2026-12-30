//! Template gallery and management tools. The footer stays in the parent window.
use super::*;
use crate::{
    form,
    i18n::{format, tr},
    scroll::TouchScroll as _,
    theme::{self, ButtonKind, rows},
};
use egui::{Align2, FontId, Rect, Stroke, Ui, pos2, vec2};
use phistudio_core::custom_easing::MAX_TEMPLATES;

/// Returns true when the ordinary platform import picker should open.
pub(crate) fn draw(
    ui: &mut Ui,
    curve: &crate::custom_easing_ui::State,
    state: &mut State,
    height: f32,
) -> bool {
    state.request_load();
    let width = ui.available_width();
    let scroll = |key| {
        egui::ScrollArea::vertical()
            .id_salt(key)
            .min_scrolled_height(0.)
            .min_scrolled_width(0.)
            .max_height(height)
    };
    let mut import = false;
    let (tools, list) = if width >= 580. {
        let sidebar = (width * 0.36).round().clamp(246., 324.);
        let w = width - sidebar - ui.spacing().item_spacing.x;
        ui.horizontal_top(|ui| {
            let list = ui
                .allocate_ui_with_layout(
                    vec2(w, height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(w);
                        header(ui, state);
                        let remaining = ui.available_height();
                        scroll("template-gallery")
                            .max_height(remaining)
                            .touch_show_y(ui, |ui| gallery(ui, state))
                            .inner_rect
                    },
                )
                .inner;
            let tools = ui
                .vertical(|ui| {
                    scroll("template-tools")
                        .touch_show_y(ui, |ui| {
                            import = manage(ui, curve, state, height >= 410.);
                        })
                        .inner_rect
                })
                .inner;
            (tools, list)
        })
        .inner
    } else {
        let rect = scroll("template-compact")
            .touch_show_y(ui, |ui| {
                import = manage(ui, curve, state, false);
                ui.separator();
                header(ui, state);
                gallery(ui, state);
            })
            .inner_rect;
        (rect, rect)
    };
    ui.ctx().data_mut(|d| {
        d.insert_temp(egui::Id::unique("curve-template-viewport"), tools);
        d.insert_temp(egui::Id::unique("curve-template-list-viewport"), list);
    });
    import
}

fn header(ui: &mut Ui, state: &mut State) {
    ui.horizontal(|ui| {
        let width = ui.available_width();
        let reload = crate::custom_easing_ui::toolbar::caption_width(ui, "Reload library");
        let text =
            reload + crate::custom_easing_ui::toolbar::caption_width(ui, "Curve templates") < width;
        let size = if text { reload } else { 32. };
        let space = (width - size - ui.spacing().item_spacing.x).max(1.);
        ui.allocate_ui_with_layout(
            vec2(space, 32.),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(space);
                if state.pending.is_some() {
                    ui.spinner();
                }
                ui.add(
                    egui::Label::new(egui::RichText::new(tr("Curve templates")).strong())
                        .truncate(),
                );
            },
        );
        let enabled = state.pending.is_none() && state.confirm.is_none();
        let button = if text {
            ButtonKind::Ghost.sized(ui, "Reload library", vec2(size, 32.), enabled)
        } else {
            rows::icon(ui, "Reload library", enabled, size)
        };
        if button.clicked() {
            if state.sender.is_some() {
                state.send(Action::Reload);
            } else {
                state.request_load();
            }
        }
    });
    ui.horizontal(|ui| {
        let width = ui.available_width();
        if form::search(
            ui,
            "template-search",
            &mut state.filter,
            "Search templates",
            width,
        ) {
            state.filter = state.filter.chars().take(160).collect();
            if state.selected.is_some() && !state.can_use() {
                state.selected = None;
            }
        }
    });
}

fn manage(
    ui: &mut Ui,
    curve: &crate::custom_easing_ui::State,
    state: &mut State,
    show_preview: bool,
) -> bool {
    if let Some(error) = &state.error {
        ui.colored_label(theme::flick(), tr(error));
    }
    if state.confirm.is_some() {
        confirm(ui, state);
        return false;
    }
    let prepared = state.prepared.clone();
    let room = prepared
        .as_ref()
        .is_some_and(|p| p.library.templates.len() < MAX_TEMPLATES);
    let selected = prepared.as_ref().and_then(|p| {
        p.library
            .templates
            .iter()
            .find(|t| Some(&t.id) == state.selected.as_ref())
    });
    if show_preview && let Some(preview) = &state.current {
        ui.strong(tr("Current curve"));
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 105.), egui::Sense::hover());
        ui.painter().rect_filled(rect, 4., theme::base());
        thumbnail(ui, rect.shrink(12.), preview);
    }
    let mut import = false;
    ui.add_enabled_ui(state.ready && state.pending.is_none(), |ui| {
        let name = ui.add(
            form::text_field(ui, &mut state.name)
                .hint_text(tr("Template name"))
                .desired_width(ui.available_width())
                .char_limit(160),
        );
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("curve-template-name"), name.rect));
        let save = rows::enabled_row(ui, "Save current curve", room);
        let load = rows::enabled_row(ui, "Import templates…", room);
        ui.ctx().data_mut(|d| {
            d.insert_temp(egui::Id::unique("curve-template-save"), save.rect);
            d.insert_temp(egui::Id::unique("curve-template-import"), load.rect);
        });
        if save.clicked() {
            state.send(Action::Save {
                name: state.name.clone(),
                curve: curve.draft.curve.clone(),
                replace: None,
            });
        }
        import = load.clicked();
        ui.separator();
        let actions = ui.add_sized(
            [ui.available_width(), 34.],
            egui::Button::selectable(
                state.actions_open,
                (
                    tr("Template actions"),
                    egui::Atom::grow(),
                    if state.actions_open { "▴" } else { "▾" },
                ),
            )
            .truncate(),
        );
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("curve-template-actions"), actions.rect));
        if actions.clicked() {
            state.actions_open = !state.actions_open;
        }
        if state.actions_open {
            let export = rows::row(ui, "Export library…");
            ui.ctx().data_mut(|d| {
                d.insert_temp(egui::Id::unique("curve-template-export"), export.rect)
            });
            if export.clicked() {
                state.send(Action::Export(None));
            }
            if let Some(t) = selected {
                ui.add(
                    egui::Label::new(egui::RichText::new(&t.name).color(theme::accent()))
                        .truncate(),
                )
                .on_hover_text(&t.name);
                if rows::row(ui, "Rename template").clicked() {
                    state.send(Action::Rename {
                        id: t.id.clone(),
                        name: state.name.clone(),
                    });
                }
                if rows::row(ui, "Replace template").clicked() {
                    state.confirm = Some(Confirm::Replace {
                        id: t.id.clone(),
                        name: t.name.clone(),
                        curve: curve.draft.curve.clone(),
                    });
                }
                if rows::row(ui, "Delete template").clicked() {
                    state.confirm = Some(Confirm::Remove {
                        id: t.id.clone(),
                        name: t.name.clone(),
                    });
                }
                ui.separator();
                if rows::row(ui, "Export selected…").clicked() {
                    state.send(Action::Export(Some(t.id.clone())));
                }
            }
        }
        if state.confirm.is_some() {
            ui.scroll_to_rect(ui.min_rect(), Some(egui::Align::Min));
        }
    });
    import
}

fn confirm(ui: &mut Ui, state: &mut State) {
    let Some(confirm) = state.confirm.as_ref() else {
        return;
    };
    let (message, name) = match confirm {
        Confirm::Replace { name, .. } => ("Replace the saved curve “{0}”?", name),
        Confirm::Remove { name, .. } => ("Delete curve template “{0}”?", name),
    };
    ui.colored_label(theme::flick(), format(message, std::slice::from_ref(name)));
    let [cancel, apply] = rows::pair(ui, ("Cancel", true), ("Confirm", true));
    if cancel.clicked() {
        state.confirm = None;
    }
    if apply.clicked()
        && let Some(c) = state.confirm.take()
    {
        state.send(match c {
            Confirm::Replace { id, name, curve } => Action::Save {
                name,
                curve,
                replace: Some(id),
            },
            Confirm::Remove { id, .. } => Action::Remove(id),
        });
    }
}

fn gallery(ui: &mut Ui, state: &mut State) {
    let Some(prepared) = state.prepared.clone() else {
        if state.error.is_none() {
            ui.label(tr("Loading curve templates…"));
        }
        return;
    };
    if prepared.library.templates.is_empty() {
        ui.label(tr(
            "No saved templates. Save the current curve or import a library.",
        ));
        return;
    }
    let filter = state.filter.to_lowercase();
    let entries = prepared
        .library
        .templates
        .iter()
        .zip(&prepared.previews)
        .filter(|(t, _)| filter.is_empty() || t.name.to_lowercase().contains(&filter))
        .collect::<Vec<_>>();
    if entries.is_empty() {
        ui.label(tr("No matching templates"));
        return;
    }
    let width = ui.available_width();
    let columns = (width / 158.).floor().clamp(1., 5.) as usize;
    let card_width =
        ((width - ui.spacing().item_spacing.x * (columns - 1) as f32) / columns as f32).floor();
    let active = state.ready && state.pending.is_none() && state.confirm.is_none();
    for row in entries.chunks(columns) {
        ui.horizontal(|ui| {
            for &(entry, preview) in row {
                let selected = state.selected.as_ref() == Some(&entry.id);
                let (rect, response) =
                    ui.allocate_exact_size(vec2(card_width, 122.), egui::Sense::click());
                ui.ctx().data_mut(|d| {
                    d.insert_temp(
                        egui::Id::unique(("curve-template-row", entry.id.as_str())),
                        rect,
                    )
                });
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Button, active, selected, &entry.name)
                });
                if active && response.clicked() {
                    state.selected = Some(entry.id.clone());
                    state.name = entry.name.clone();
                }
                let painter = ui.painter_at(rect);
                let fill = if selected || response.hovered() {
                    theme::raised()
                } else {
                    theme::base()
                };
                let edge = if selected {
                    theme::accent()
                } else {
                    theme::border()
                };
                painter.rect_filled(rect, 5., fill);
                painter.rect_stroke(
                    rect,
                    5.,
                    Stroke::new(if selected { 1.6 } else { 1. }, edge),
                    egui::StrokeKind::Inside,
                );
                let plot = Rect::from_min_max(rect.min + vec2(13., 12.), rect.max - vec2(13., 51.));
                thumbnail(ui, plot, preview);
                let name = rows::single_line(
                    ui,
                    &entry.name,
                    rect.width() - 20.,
                    FontId::proportional(13.),
                    if selected {
                        theme::accent()
                    } else {
                        theme::text()
                    },
                );
                painter.galley(rect.min + vec2(10., 83.), name, theme::text());
                painter.text(
                    rect.min + vec2(10., 101.),
                    Align2::LEFT_TOP,
                    format("Points: {0}", &[entry.curve.nodes.len().to_string()]),
                    FontId::proportional(11.),
                    theme::caption(),
                );
                response.on_hover_text(&entry.name);
            }
        });
    }
}
fn thumbnail(ui: &Ui, rect: Rect, preview: &Thumbnail) {
    let painter = ui.painter_at(rect.expand(3.));
    let map = |p: &[f32; 2]| {
        pos2(
            rect.left() + p[0] * rect.width(),
            rect.bottom()
                - (p[1] - preview.range[0]) / (preview.range[1] - preview.range[0]).max(1e-6)
                    * rect.height(),
        )
    };
    let line = preview.points.iter().map(map).collect::<Vec<_>>();
    let zero = map(&[0., 0.]).y;
    painter.hline(rect.x_range(), zero, Stroke::new(1., theme::border()));
    painter.extend(egui::Shape::dashed_line(
        &[map(&[0., 0.]), map(&[1., 1.])],
        Stroke::new(1., theme::muted().gamma_multiply(0.55)),
        3.,
        4.,
    ));
    theme::curve::shade(&painter, &line, zero);
    painter.add(egui::Shape::line(line, Stroke::new(1.8, theme::accent())));
    for p in [[0., 0.], [1., 1.]] {
        painter.circle_filled(map(&p), 2.6, theme::accent());
    }
}
