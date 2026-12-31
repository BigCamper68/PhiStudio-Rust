use super::{
    repository::{Action, Comparison, Page, State},
    versions_panel::{button, date, name},
    *,
};
use crate::i18n::{format as translate, tr};
use egui::{RichText, Ui};
use phistudio_core::vcs::{HistoryEntry, VersionStats};

impl Workbench {
    pub(super) fn version_tools(
        &mut self,
        ui: &mut Ui,
        entries: &[HistoryEntry],
        state: &mut State,
        action: &mut Option<Action>,
    ) {
        let scroll = egui::ScrollArea::vertical()
            .id_salt(("history-tools", state.page))
            .min_scrolled_height(0.)
            .max_height(ui.available_height());
        scroll.touch_show_y(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            if let Some(error) = &self.error {
                ui.colored_label(crate::theme::flick(), tr(error));
            }
            match state.page {
                Page::Archive => self.version_archive(ui, state, action),
                Page::Clean => {
                    ui.label(tr("Delete unused files? All listed versions and their resources will be kept."));
                    if button(ui, "Confirm delete") {
                        *action = Some(Action::Clean);
                    }
                }
                Page::Compare => compare_page(ui, entries, state),
                Page::Choose => {
                    if let Some(data) = &state.comparison {
                        choose(ui, entries, &state.other, data, action);
                    }
                }
                _ => {}
            }
        });
    }

    fn version_archive(&mut self, ui: &mut Ui, state: &mut State, action: &mut Option<Action>) {
        if let Some(usage) = &state.storage {
            let stats = |ui: &mut Ui| {
                ui.strong(translate("History storage · {0}", &[size(usage.bytes)]));
                ui.label(translate(
                    "Automatic versions · {0}",
                    &[usage.automatic.to_string()],
                ));
            };
            let mut cleanup = |ui: &mut Ui| {
                if usage.reclaimable > 0 {
                    let label = translate("Free up {0}…", &[size(usage.reclaimable)]);
                    if crate::theme::rows::caption_button(
                        ui,
                        "Free up {0}…",
                        label,
                        true,
                        false,
                        ui.available_width(),
                    )
                    .clicked()
                    {
                        state.page = Page::Clean;
                    }
                } else {
                    ui.small(tr("No unused files"));
                }
            };
            if ui.available_width() >= 410. {
                ui.horizontal(|ui| {
                    let width = ui.available_width() - 172. - ui.spacing().item_spacing.x;
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        stats(ui);
                    });
                    cleanup(ui);
                });
            } else {
                stats(ui);
                cleanup(ui);
            }
            ui.separator();
        }
        let form = crate::form::Form::aligned(ui, 148., 158.);
        crate::theme::checkbox(
            ui,
            &mut self.options.automatic_versions,
            tr("Automatic versions"),
        );
        if self.options.automatic_versions {
            form.slider(
                ui,
                "Interval (min)",
                &mut self.options.version_interval_minutes,
                1..=120,
            );
            form.slider(
                ui,
                "Versions to keep",
                &mut self.options.version_limit,
                1..=100,
            );
            ui.small(tr(
                "Only changed projects are captured. Pin or edit a version to keep it.",
            ));
        }
        ui.separator();
        archive_controls(ui, state, action);
    }
}

fn archive_controls(ui: &mut Ui, state: &mut State, action: &mut Option<Action>) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    crate::form::Form::aligned(ui, 148., 158.).text(
        ui,
        "History archive path",
        &mut state.import_path,
    );
    let [export, import] =
        crate::theme::rows::pair(ui, ("Export history…", true), ("Import history…", true));
    if export.clicked() {
        *action = Some(Action::Export);
    }
    if import.clicked() {
        state.import_requested = true;
    }
}

fn compare_page(ui: &mut Ui, entries: &[HistoryEntry], state: &mut State) {
    let Some(data) = &state.comparison else {
        return;
    };
    let label = |id: &str| {
        entries
            .iter()
            .chain(&state.other)
            .find(|e| e.snapshot.id == id)
            .map(name)
            .unwrap_or_default()
    };
    let to = data
        .to
        .as_deref()
        .map(label)
        .unwrap_or_else(|| tr("Current chart"));
    ui.strong(label(&data.from));
    if crate::theme::rows::caption_button(ui, "Compare", to, true, true, ui.available_width())
        .clicked()
    {
        state.page = Page::Choose;
    }
    ui.separator();
    comparison(ui, &data.stats);
}

fn choose(
    ui: &mut Ui,
    entries: &[HistoryEntry],
    other: &[HistoryEntry],
    data: &Comparison,
    action: &mut Option<Action>,
) {
    if button(ui, "Current chart") {
        *action = Some(Action::Compare(data.from.clone(), None));
    }
    let height = 42.;
    let start = ui.cursor().min;
    let width = ui.available_width();
    let count = entries.len() + other.len();
    ui.allocate_space(egui::vec2(width, count as f32 * height));
    let first = ((ui.clip_rect().top() - start.y) / height).max(0.) as usize;
    for (i, e) in entries.iter().chain(other).enumerate().skip(first) {
        let pos = start + egui::vec2(0., i as f32 * height);
        if pos.y > ui.clip_rect().bottom() {
            break;
        }
        let rect = egui::Rect::from_min_size(pos, egui::vec2(width, height - 3.));
        let v = &e.snapshot;
        let response = ui.interact(rect, ui.scope_id().with(&v.id), egui::Sense::click());
        let painter = ui.painter_at(rect);
        let source = v.id == data.from;
        painter.rect_filled(rect, 4., ui.style().interact(&response).weak_bg_fill);
        let text = format!("{} · {}", date(v.created_ms, "%Y-%m-%d %H:%M"), name(e));
        painter.text(
            rect.left_center() + egui::vec2(6., 0.),
            egui::Align2::LEFT_CENTER,
            text,
            egui::FontId::proportional(14.),
            if source {
                ui.visuals().weak_text_color()
            } else {
                ui.visuals().text_color()
            },
        );
        if !source && response.clicked() {
            *action = Some(Action::Compare(data.from.clone(), Some(v.id.clone())));
        }
    }
}

fn comparison(ui: &mut Ui, [a, b]: &[VersionStats; 2]) {
    ui.spacing_mut().interact_size.y = 22.;
    let rows = [
        ("Notes", a.notes, b.notes),
        ("Events", a.events, b.events),
        ("Judge lines", a.lines, b.lines),
        ("Storyboard", a.story, b.story),
        ("Resource files", a.resources, b.resources),
        ("BPM points", a.tempo_points, b.tempo_points),
        ("Tap", a.kinds[0], b.kinds[0]),
        ("Hold", a.kinds[1], b.kinds[1]),
        ("Flick", a.kinds[2], b.kinds[2]),
        ("Drag", a.kinds[3], b.kinds[3]),
    ];
    for (label, old, new) in rows {
        metric(ui, label, old, new);
    }
    bpm(ui, a, b);
}

fn metric_label(ui: &mut Ui, label: &str) {
    let width = (ui.available_width() * 0.43).min(170.);
    ui.allocate_ui_with_layout(
        egui::vec2(width, 22.),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width);
            ui.label(tr(label));
        },
    );
}

fn metric(ui: &mut Ui, label: &str, old: usize, new: usize) {
    ui.horizontal_wrapped(|ui| {
        metric_label(ui, label);
        let delta = new as i64 - old as i64;
        if delta == 0 {
            ui.colored_label(crate::theme::muted(), old.to_string());
        } else {
            ui.label(format!("{old} → {new}"));
            ui.label(RichText::new(format!("{delta:+}")).color(if delta > 0 {
                crate::theme::accent()
            } else {
                crate::theme::flick()
            }));
        }
    });
}

fn bpm(ui: &mut Ui, a: &VersionStats, b: &VersionStats) {
    let range = |(min, max): (f64, f64)| {
        if min == max {
            min.to_string()
        } else {
            format!("{min}–{max}")
        }
    };
    ui.horizontal_wrapped(|ui| {
        metric_label(ui, "BPM");
        if a.bpm == b.bpm {
            ui.colored_label(crate::theme::muted(), range(a.bpm));
        } else {
            ui.label(format!("{} → {}", range(a.bpm), range(b.bpm)));
        }
    });
}
