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
            .id_source(("history-tools", state.page))
            .max_height(ui.available_height());
        scroll.touch_show_y(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.style_mut().wrap = Some(true);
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
        if ui.available_width() >= 640. {
            ui.columns(2, |cols| {
                self.storage_controls(&mut cols[0], state);
                archive_controls(&mut cols[1], state, action);
            });
        } else {
            self.storage_controls(ui, state);
            ui.separator();
            archive_controls(ui, state, action);
        }
    }

    fn storage_controls(&mut self, ui: &mut Ui, state: &mut State) {
        if let Some(usage) = &state.storage {
            ui.strong(translate("History storage · {0}", &[size(usage.bytes)]));
            ui.label(translate(
                "Automatic versions · {0}",
                &[usage.automatic.to_string()],
            ));
            if usage.reclaimable > 0 {
                if ui
                    .button(translate("Free up {0}…", &[size(usage.reclaimable)]))
                    .clicked()
                {
                    state.page = Page::Clean;
                }
            } else {
                ui.small(tr("No unused files"));
            }
            ui.separator();
        }
        self.automatic_versions_ui(ui);
    }
}

fn archive_controls(ui: &mut Ui, state: &mut State, action: &mut Option<Action>) {
    if button(ui, "Export history…") {
        *action = Some(Action::Export);
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        ui.label(tr("History archive path"));
        ui.add(
            egui::TextEdit::singleline(&mut state.import_path).desired_width(ui.available_width()),
        );
    }
    if button(ui, "Import history…") {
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
    ui.horizontal_wrapped(|ui| {
        ui.strong(label(&data.from));
        ui.label("→");
        if ui.button(format!("{to} ▾")).clicked() {
            state.page = Page::Choose;
        }
    });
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
        let response = ui.interact(rect, ui.id().with(&v.id), egui::Sense::click());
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
    let wide = ui.available_width() > 560.;
    if wide {
        ui.columns(2, |cols| {
            for (i, (label, old, new)) in rows.into_iter().enumerate() {
                metric(&mut cols[usize::from(i >= 6)], label, old, new);
            }
            bpm(&mut cols[1], a, b);
        });
    } else {
        for (label, old, new) in rows {
            metric(ui, label, old, new);
        }
        bpm(ui, a, b);
    }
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

fn size(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} B"),
        1024..=1048575 => format!("{:.1} KiB", bytes as f64 / 1024.),
        _ => format!("{:.2} MiB", bytes as f64 / 1048576.),
    }
}
