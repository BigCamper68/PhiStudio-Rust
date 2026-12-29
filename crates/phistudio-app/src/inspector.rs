//! Native line-scoped controls, line groups and note sounds.
use crate::{
    files::FileRequest,
    form::Form,
    i18n::tr,
    media::{MediaFile, MediaKind},
    scroll::{TouchCombo, TouchScroll as _},
    theme::{self, rows},
    workbench::Workbench,
};
use phistudio_core::{Command, ControlKind, ControlPoint, GroupAction, NoteId, NoteKind};
use std::collections::BTreeSet;
#[derive(Default)]
pub(crate) struct InspectorState {
    pub group_filter: Option<usize>,
    pub control: Option<ControlDraft>,
    pub groups: Option<GroupDraft>,
    pub sound: Option<SoundDraft>,
    pub pending_sound: Option<SoundTarget>,
    pub audition: Option<(Option<String>, NoteKind)>,
}
pub(crate) struct ControlDraft {
    pub line: usize,
    pub kind: ControlKind,
    pub points: Vec<ControlPoint>,
    pub revision: u64,
}
pub(crate) struct GroupDraft {
    pub revision: u64,
    pub selected: usize,
    pub name: String,
    pub members: BTreeSet<usize>,
}
pub(crate) struct SoundDraft {
    pub target: SoundTarget,
    pub reference: String,
    pub catalog: Vec<String>,
}
#[derive(Clone)]
pub(crate) struct SoundTarget {
    pub ids: Vec<NoteId>,
    pub session: u64,
    pub revision: u64,
}
impl Workbench {
    pub(crate) fn set_note_volume(&mut self, id: NoteId, volume: f64) {
        if !volume.is_finite() || !(0. ..=1.).contains(&volume) {
            return;
        }
        let old = self.editor.document().note_sound_gain(id);
        if volume == old.as_ref().map_or(1., |g| g.volume) {
            return;
        }
        if volume == 1. {
            self.execute(Command::SetNoteVolume { id, gain: None });
            return;
        }
        let Some(root) = self.asset_root().map(ToOwned::to_owned) else {
            self.error =
                Some("Save this chart as a project before changing note sound volume".into());
            self.draft = None;
            return;
        };
        let Ok(note) = self.editor.document().note(id.line, id.index) else {
            return;
        };
        let source = old.map(|g| g.source).unwrap_or_else(|| {
            self.editor
                .document()
                .note_hitsound(id)
                .ok()
                .flatten()
                .map(str::to_owned)
        });
        let skin = self
            .options
            .skin
            .as_ref()
            .and_then(|id| self.skins.entries.iter().find(|s| &s.id == id))
            .map(|s| s.assets.clone());
        self.files.request = Some(FileRequest::NoteVolume {
            root,
            skin,
            source,
            kind: note.kind,
            volume,
            target: SoundTarget {
                ids: vec![id],
                session: self.session,
                revision: self.editor.revision(),
            },
        });
        self.transport.playing = false;
    }
    pub(crate) fn open_controls(&mut self, kind: ControlKind) {
        match self.editor.document().control_points(self.line, kind) {
            Ok(points) => {
                self.inspector.control = Some(ControlDraft {
                    line: self.line,
                    kind,
                    points,
                    revision: self.editor.revision(),
                })
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }
    pub(crate) fn open_groups(&mut self) {
        self.inspector.groups = Some(GroupDraft {
            revision: self.editor.revision(),
            selected: 0,
            name: "New group".into(),
            members: [self.line].into(),
        });
    }
    pub(crate) fn open_sounds(&mut self) {
        let ids = self.selection().notes;
        if ids.is_empty() {
            self.error = Some("Select notes first".into());
            return;
        }
        let reference = self
            .editor
            .document()
            .note_hitsound(ids[0])
            .ok()
            .flatten()
            .unwrap_or_default()
            .to_owned();
        let target = SoundTarget {
            ids,
            session: self.session,
            revision: self.editor.revision(),
        };
        self.open_panel(crate::workbench::Panel::Sounds);
        self.inspector.sound = Some(SoundDraft {
            target: target.clone(),
            reference,
            catalog: vec![],
        });
        if let Some(root) = self.asset_root() {
            self.files.request = Some(FileRequest::SoundCatalog {
                root: root.to_owned(),
                exclude: self.project_options.music.clone(),
                target,
            });
        }
    }
    pub(crate) fn sound_target_valid(&self, target: &SoundTarget) -> bool {
        target.session == self.session && target.revision == self.editor.revision()
    }
    pub(crate) fn apply_sound(&mut self, target: SoundTarget, reference: Option<String>) {
        if !self.sound_target_valid(&target) {
            self.error = Some("The chart changed. Select notes and reopen Hitsounds.".into());
            return;
        }
        let ids = target.ids.clone();
        self.commit_authoring(Command::SetNoteHitsound {
            ids: ids.clone(),
            reference,
        });
        self.set_selection(phistudio_core::tools::Selection {
            notes: ids,
            events: vec![],
        });
        if let Some(draft) = &mut self.inspector.sound {
            draft.target.revision = self.editor.revision();
        }
    }
    pub(crate) fn accept_hitsound(&mut self, file: MediaFile) {
        let Some(target) = self.inspector.pending_sound.take() else {
            return;
        };
        if !self.sound_target_valid(&target) {
            self.error = Some("The chart changed while selecting a hitsound".into());
            return;
        }
        if let Some(root) = self.asset_root() {
            self.files.request = Some(FileRequest::ImportHitSound {
                root: root.to_owned(),
                target,
                file,
            });
        }
    }
    pub(crate) fn controls_ui(&mut self, ui: &mut egui::Ui) {
        if let Some(mut draft) = self.inspector.control.take() {
            let mut action = None;
            let mut switch = None;

            ui.strong(crate::i18n::format(
                "Line {0} · distance-based controls",
                &[draft.line.to_string()],
            ));
            TouchCombo::from_id_salt("control-kind")
                .width(ui.available_width())
                .selected_text(crate::theme::rows::combo(
                    ui,
                    crate::i18n::tr(draft.kind.label()),
                ))
                .touch_show_ui(ui, |ui| {
                    for kind in ControlKind::ALL {
                        if ui
                            .selectable_label(draft.kind == kind, crate::i18n::tr(kind.label()))
                            .clicked()
                        {
                            switch = Some(kind);
                        }
                    }
                });
            ui.small(crate::i18n::tr("Distance is in native RPE units, not beats. Easing belongs to the segment arriving at a point."));
            draw_control(ui, &draft.points);
            let mut remove = None;
            let form = Form::new(ui, &["Distance", "Value", "Easing"]);
            for (i, point) in draft.points.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(format!("#{}", i + 1));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let size = egui::vec2(ui.available_width().min(104.), 32.);
                            if theme::ButtonKind::Danger
                                .sized(ui, "Remove", size, true)
                                .clicked()
                            {
                                remove = Some(i);
                            }
                        });
                    });
                    form.field(ui, "Distance", |ui| {
                        ui.add(crate::numeric::Value::field(&mut point.x).speed(5.));
                    });
                    form.field(ui, "Value", |ui| {
                        ui.add(crate::numeric::Value::field(&mut point.value).speed(0.01));
                    });
                    crate::authoring_ui::easing_picker(
                        ui,
                        &form,
                        "Easing",
                        &mut point.easing,
                        false,
                    );
                    ui.separator();
                });
            }
            if let Some(i) = remove {
                draft.points.remove(i);
            }
            let [add, reload] = rows::pair(
                ui,
                ("Add point", draft.points.len() < 1024),
                ("Reload", true),
            );
            if add.clicked() {
                let x = draft.points.iter().map(|p| p.x).fold(-100., f64::max) + 100.;
                draft.points.push(ControlPoint {
                    source: None,
                    x,
                    value: 1.,
                    easing: 1,
                });
            }
            if reload.clicked() {
                switch = Some(draft.kind);
            }
            if rows::row(ui, "Reset to identity").clicked() {
                action = Some(None);
            }
            if rows::row(ui, "Apply curve").clicked() {
                action = Some(Some(draft.points.clone()));
            }
            if let Some(kind) = switch {
                self.open_controls(kind);
            } else if let Some(points) = action {
                if draft.revision != self.editor.revision() {
                    self.error =
                        Some("The chart changed. Reopen Control curves before applying.".into());
                    self.inspector.control = Some(draft);
                } else {
                    self.commit_authoring(Command::SetControlCurve {
                        line: draft.line,
                        kind: draft.kind,
                        points,
                    });
                    let line = self.line;
                    self.line = draft.line;
                    self.open_controls(draft.kind);
                    self.line = line;
                }
            } else {
                self.inspector.control = Some(draft);
            }
        }
    }
    pub(crate) fn groups_ui(&mut self, ui: &mut egui::Ui) {
        if let Some(mut draft) = self.inspector.groups.take() {
            if draft.revision != self.editor.revision() {
                draft.members.clear();
                draft.revision = self.editor.revision();
            }

            let mut action = None;
            let names = match self.editor.document().group_names() {
                Ok(names) => names,
                Err(e) => {
                    self.error = Some(e.to_string());
                    return;
                }
            };
            draft.selected = draft.selected.min(names.len() - 1);
            draft
                .members
                .retain(|i| *i < self.editor.document().line_count());

            let caption = format!("{} · {}", draft.selected, names[draft.selected]);
            TouchCombo::from_id_salt("line-group")
                .width(ui.available_width())
                .selected_text(rows::combo(ui, caption))
                .touch_show_ui(ui, |ui| {
                    for (i, name) in names.iter().enumerate() {
                        if ui
                            .selectable_label(draft.selected == i, format!("{i} · {name}"))
                            .clicked()
                        {
                            draft.selected = i;
                            draft.name = name.clone();
                        }
                    }
                });
            Form::new(ui, &["Name"]).text(ui, "Name", &mut draft.name);
            if rows::row(ui, "Add group").clicked() {
                action = Some(GroupAction::Add(draft.name.clone()));
            }
            if rows::row(ui, "Rename").clicked() {
                action = Some(GroupAction::Rename {
                    index: draft.selected,
                    name: draft.name.clone(),
                });
            }
            if rows::enabled_row(ui, "Delete group", draft.selected > 0).clicked() {
                action = Some(GroupAction::Delete(draft.selected));
            }
            ui.small(crate::i18n::tr("Deleting a group moves its lines to group 0. Lines and parent links keep their indices."));
            ui.separator();
            ui.strong(tr("Lines to move"));
            self.group_line_list(ui, &mut draft.members);
            if rows::enabled_row(
                ui,
                "Move checked lines to selected group",
                !draft.members.is_empty(),
            )
            .clicked()
            {
                action = Some(GroupAction::Assign {
                    lines: draft.members.iter().copied().collect(),
                    group: draft.selected,
                });
            }
            if let Some(action) = action {
                self.commit_authoring(Command::EditGroups(action));
                draft.revision = self.editor.revision();
            }
            self.inspector.groups = Some(draft);
        }
    }
    fn group_line_list(&mut self, ui: &mut egui::Ui, members: &mut BTreeSet<usize>) {
        let lines = self.line_summaries();
        // Keep the entire nested viewport reachable above the move action,
        // even at the bottom of a short, scrollable landscape panel.
        let gap = ui.spacing().item_spacing.y;
        let row = ui.spacing().interact_size.y;
        let available = ui.clip_rect().height() - row.max(36.) - gap;
        let compact = available < 7. * (row + gap) + row + 14.;
        let margin: i8 = if compact { 3 } else { 6 };
        let slider_height = if compact { 24. } else { row };
        let spacing = if compact { 0. } else { gap };
        let budget = available - 2. * (f32::from(margin) + 1.) - slider_height;
        let line_height = if compact {
            (budget / 6.).floor().clamp(26., row)
        } else {
            row
        };
        let count = if compact {
            (budget / line_height).floor().clamp(1., 6.)
        } else {
            7.
        };
        let height = count * line_height + (count - 1.) * spacing;
        egui::Frame::new()
            .fill(theme::base())
            .stroke(egui::Stroke::new(1., theme::border()))
            .corner_radius(4)
            .inner_margin(margin)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = spacing;
                ui.spacing_mut().interact_size.y = slider_height;
                let list = egui::ScrollArea::vertical()
                    .id_salt("group-lines")
                    .min_scrolled_height(height)
                    .max_height(height)
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .touch_show_y(ui, |ui| {
                        ui.spacing_mut().interact_size.y = line_height;
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                        for line in lines.iter() {
                            let mut selected = members.contains(&line.index);
                            let group = self.editor.document().line_group(line.index);
                            let label = crate::i18n::format(
                                "L{0} · {1} · group {2}",
                                &[line.index.to_string(), line.name.clone(), group.to_string()],
                            );
                            if theme::checkbox(ui, &mut selected, &label)
                                .on_hover_text(label)
                                .changed()
                            {
                                if selected {
                                    members.insert(line.index);
                                } else {
                                    members.remove(&line.index);
                                }
                            }
                        }
                    });
                // Keep touch, wheel and the bottom slider on one scroll position.
                let end = list.content_size.y - list.inner_rect.height();
                if end > 0.5 {
                    let mut position = crate::scroll::Position::from_state(&list.state);
                    ui.spacing_mut().slider_width = ui.available_width();
                    let slider = ui.add(
                        egui::Slider::new(&mut position.offset.y, 0. ..=end).show_value(false),
                    );
                    crate::scroll::reserve(ui, slider.rect.intersect(ui.clip_rect()));
                    if slider.changed() {
                        position.store(ui.ctx(), list.id);
                        ui.ctx().request_repaint();
                    }
                }
            });
    }
    pub(crate) fn sounds_ui(&mut self, ui: &mut egui::Ui) {
        if let Some(mut draft) = self.inspector.sound.take() {
            let mut apply = false;
            let mut import = false;
            let mut audition = false;

            ui.label({
                let __i18n_arg_0 = &(draft.target.ids.len());
                crate::i18n::format("{0} selected notes", &[__i18n_arg_0.to_string()])
            });
            TouchCombo::from_id_salt("sound-choice")
                .selected_text(crate::theme::rows::combo(
                    ui,
                    if draft.reference.is_empty() {
                        crate::i18n::tr("Default by note type")
                    } else {
                        draft.reference.clone()
                    },
                ))
                .touch_show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut draft.reference,
                        String::new(),
                        crate::i18n::tr("Default by note type"),
                    );
                    for (path, label) in [
                        ("tap.mp3", "Tap / Hold"),
                        ("flick.mp3", "Flick"),
                        ("drag.mp3", "Drag"),
                    ] {
                        ui.selectable_value(
                            &mut draft.reference,
                            path.into(),
                            crate::i18n::tr(label),
                        );
                    }
                    for path in &draft.catalog {
                        ui.selectable_value(&mut draft.reference, path.clone(), path);
                    }
                });
            ui.add(
                egui::TextEdit::singleline(&mut draft.reference)
                    .hint_text(crate::i18n::tr("Project-relative audio path")),
            );
            ui.vertical(|ui| {
                import = crate::theme::rows::row(ui, "Import from files").clicked();
                apply = crate::theme::rows::row(ui, "Apply hitsound").clicked();
                audition = crate::theme::rows::row(ui, "Test applied sound").clicked();
            });
            ui.small(crate::i18n::tr("Custom clips: up to 8 MiB and 10 seconds. Imports are copied into the project and included in package exports."));
            if import {
                if self.asset_root().is_some() {
                    self.inspector.pending_sound = Some(draft.target.clone());
                    self.open_media_picker(MediaKind::HitSound);
                } else {
                    self.error =
                        Some("Save this chart as a project before importing sounds".into());
                }
            }
            if audition && let Some(id) = draft.target.ids.first() {
                match self.editor.document().note(id.line, id.index) {
                    Ok(note) => {
                        self.inspector.audition = Some((
                            self.editor
                                .document()
                                .note_hitsound(*id)
                                .ok()
                                .flatten()
                                .map(str::to_owned),
                            note.kind,
                        ))
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
            let target = draft.target.clone();
            let reference =
                (!draft.reference.trim().is_empty()).then(|| draft.reference.trim().to_owned());
            self.inspector.sound = Some(draft);
            if apply {
                if reference
                    .as_deref()
                    .is_none_or(phistudio_core::builtin_hitsound)
                {
                    self.apply_sound(target, reference);
                } else if let Some(root) = self.asset_root() {
                    self.files.request = Some(FileRequest::CheckHitSound {
                        root: root.to_owned(),
                        target,
                        reference: reference.unwrap(),
                    });
                }
            }
        }
    }
}
fn draw_control(ui: &mut egui::Ui, points: &[ControlPoint]) {
    let width = ui.available_width();
    let (frame, _) = ui.allocate_exact_size(
        egui::vec2(width, (width * 0.48).clamp(88., 156.)),
        egui::Sense::hover(),
    );
    let rect = frame.shrink(8.);
    let mut points = points.to_vec();
    points.sort_by(|a, b| a.x.total_cmp(&b.x));
    if points.len() == 2
        && points[0].easing == 1
        && (points[0].value - 1.).abs() < 1e-4
        && points.iter().any(|p| p.value != 1.)
    {
        points[0].easing = 2;
    }
    let min = points.first().map_or(0., |p| p.x);
    let max = points.last().map_or(1000., |p| p.x).max(min + 1.);
    let mut curve = phistudio_prpr::ControlCurve::new(&points);
    let samples: Vec<_> = (0..=160)
        .map(|i| curve.sample(min + (max - min) * i as f64 / 160.))
        .collect();
    let low = samples.iter().copied().fold(0., f32::min);
    let high = samples.iter().copied().fold(1., f32::max).max(low + 0.1);
    ui.painter().rect_filled(frame, 4., theme::base());
    let grid = egui::Stroke::new(1., theme::border());
    for i in 1..4 {
        let t = i as f32 * 0.25;
        ui.painter()
            .vline(rect.left() + t * rect.width(), rect.y_range(), grid);
        ui.painter()
            .hline(rect.x_range(), rect.top() + t * rect.height(), grid);
    }
    ui.painter().add(egui::Shape::line(
        samples
            .into_iter()
            .enumerate()
            .map(|(i, y)| {
                egui::pos2(
                    rect.left() + rect.width() * i as f32 / 160.,
                    rect.bottom() - (y - low) / (high - low) * rect.height(),
                )
            })
            .collect(),
        egui::Stroke::new(1.5_f32, crate::theme::accent()),
    ));
}
