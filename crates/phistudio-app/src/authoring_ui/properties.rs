use super::*;

impl Workbench {
    pub(crate) fn event_draft_dirty(&self) -> bool {
        self.events.draft.as_ref().is_some_and(|d| {
            self.events.selected == Some(d.id)
                && d.revision == self.editor.revision()
                && (d.event != d.original
                    || d.start != d.original.start_time.to_string()
                    || d.end != d.original.end_time.to_string())
        })
    }

    pub(crate) fn apply_event_draft(&mut self) -> bool {
        let Some(d) = self.events.draft.as_ref() else {
            return false;
        };
        let id = d.id;
        let mut event = d.event.clone();
        let times = d
            .start
            .parse::<Beat>()
            .and_then(|start| d.end.parse::<Beat>().map(|end| (start, end)));
        match times {
            Ok((start, end)) => {
                event.start_time = start;
                event.end_time = end;
                if event == d.original {
                    self.clear_event_draft();
                    return true;
                }
                self.commit_authoring(Command::UpdateEvent { id, event })
            }
            Err(e) => {
                self.error = Some(e.to_string());
                false
            }
        }
    }

    pub fn event_properties(&mut self, ui: &mut egui::Ui) {
        self.plugin_context_menu(ui, phistudio_sdk::ContextTarget::Event);
        let Some(id) = self.events.selected else {
            ui.label(crate::i18n::tr(
                "Select an event to edit its values and curve.",
            ));
            return;
        };
        let revision = self.editor.revision();
        let modern_speed = self.project_options.modern_speed(self.editor.document());
        if self
            .events
            .draft
            .as_ref()
            .is_none_or(|v| v.id != id || v.revision != revision)
        {
            match self.editor.document().event(id) {
                Ok(event) => {
                    self.events.draft = Some(EventDraft {
                        id,
                        revision,
                        start: event.start_time.to_string(),
                        end: event.end_time.to_string(),
                        original: event.clone(),
                        event,
                    })
                }
                Err(_) => {
                    self.select_event(None);
                    return;
                }
            }
        }
        let draft = self.events.draft.as_mut().unwrap();
        let key = crate::custom_easing_ui::DraftKey {
            session: self.session,
            revision,
            id,
            event: draft.event.clone(),
            times: [draft.start.clone(), draft.end.clone()],
        };
        if let Some(event) = self.custom_easing.take_completed(&key) {
            draft.event = event;
        }
        let channel = crate::event_grid::channel_color(id.kind);
        let title = crate::i18n::tr(id.kind.label());
        let layer = crate::i18n::format("Layer {0}", &[id.layer.to_string()]);
        let meta = format!("{layer} · #{}", id.index + 1);
        event_heading(ui, &title, &meta, channel);
        let editable = id.layer < 4;
        ui.add_enabled_ui(editable, |ui| {
            ui.push_id("event-fields", |ui| {
                let form = event_form(ui, &mut draft.start, &mut draft.end, self.transport.beat);
                let mut edited_end = false;
                for (label, value) in [
                    ("Start value", &mut draft.event.start),
                    ("End value", &mut draft.event.end),
                ] {
                    let changed = form.field(ui, label, |ui| {
                        ui.add(
                            crate::numeric::Value::field(value)
                                .speed(0.2)
                                .max_decimals(5),
                        )
                        .changed()
                    });
                    if changed && label == "End value" {
                        edited_end = true;
                    }
                }
                form.field(ui, "Constant value", |ui| {
                    crate::theme::checkbox(
                        ui,
                        &mut draft.event.constant,
                        crate::i18n::tr("Link endpoints"),
                    );
                });
                if draft.event.constant {
                    if edited_end {
                        draft.event.start = draft.event.end;
                    } else {
                        draft.event.end = draft.event.start;
                    }
                }
                ui.separator();
                if id.kind == EventType::Speed {
                    super::curves::speed_easing_fields(ui, &form, &mut draft.event);
                } else {
                    event_easing_fields(ui, &form, &mut draft.event);
                }
                form.field(ui, "Link group", |ui| {
                    ui.add(
                        crate::numeric::Value::field(&mut draft.event.link_group)
                            .range(0..=i32::MAX),
                    )
                });
            });
        });
        let mut speed_mode = modern_speed;
        let change_speed_mode = id.kind == EventType::Speed
            && crate::theme::checkbox(
                ui,
                &mut speed_mode,
                crate::i18n::tr("Use RPE 1.7 speed playback"),
            )
            .changed();
        if id.kind == EventType::Speed && !speed_mode {
            ui.small(crate::i18n::tr("Enable RPE 1.7 speed playback for standard Speed curves. This setting applies to the whole chart."));
        }
        let curve_editor = crate::theme::rows::enabled_row(ui, "Edit custom easing…", editable);
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                egui::Id::unique("event-custom-easing-open"),
                curve_editor.rect,
            )
        });
        let curve_request = curve_editor
            .clicked()
            .then(|| crate::custom_easing_ui::DraftKey {
                session: self.session,
                revision,
                id,
                event: draft.event.clone(),
                times: [draft.start.clone(), draft.end.clone()],
            });
        draw_curve(ui, id.kind, &draft.event);
        let apply_button = crate::theme::rows::enabled_row(ui, "Apply event", editable);
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("event-apply"), apply_button.rect));
        let apply = apply_button.clicked();
        let delete = crate::theme::rows::enabled_row(ui, "Delete event", editable).clicked();
        if apply {
            self.apply_event_draft();
        } else if delete {
            self.commit_authoring(Command::DeleteEvent(id));
        } else if change_speed_mode {
            let anchor = self.anchor();
            match self.editor.set_modern_speed(speed_mode) {
                Ok(changed) => {
                    self.error = None;
                    if changed {
                        self.transport.playing = false;
                        self.remember_anchor(anchor);
                        if let Some(draft) = &mut self.events.draft {
                            draft.revision = self.editor.revision();
                        }
                    }
                }
                Err(error) => self.error = Some(error.to_string()),
            }
        } else if let Some(key) = curve_request {
            self.open_custom_easing(key);
        }
    }
}

pub(crate) fn event_heading(ui: &mut egui::Ui, title: &str, meta: &str, channel: egui::Color32) {
    ui.horizontal(|ui| {
        let width = ui.available_width();
        let font = egui::TextStyle::Small.resolve(ui.style());
        let info = rows::single_line(ui, meta, width * 0.47, font, muted());
        let name = rows::single_line(
            ui,
            title,
            (width - info.size().x - 6.).max(1.),
            egui::TextStyle::Body.resolve(ui.style()),
            channel,
        );
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 24.), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.galley(
            rect.left_center() - egui::vec2(0., name.size().y * 0.5),
            name,
            channel,
        );
        painter.galley(
            rect.right_center() - egui::vec2(info.size().x, info.size().y * 0.5),
            info,
            muted(),
        );
        response.on_hover_text(format!("{title} · {meta}"));
    });
}

pub(crate) fn event_form(
    ui: &mut egui::Ui,
    start: &mut String,
    end: &mut String,
    playhead: f64,
) -> crate::form::Form {
    let form = crate::form::Form::new(
        ui,
        &[
            "Start beat",
            "End beat",
            "Start value",
            "End value",
            "Constant value",
            "Link group",
            "Easing",
            "Easing left",
            "Easing right",
        ],
    );
    for (label, text) in [("Start beat", start), ("End beat", end)] {
        form.field(ui, label, |ui| crate::beat_input::edit(ui, text, playhead));
    }
    form
}

#[test]
fn invalid_event_time_keeps_the_draft_and_blocks_project_replacement() {
    let mut app = Workbench::new(
        phistudio_core::ChartDocument::empty("Chart", 120.).unwrap(),
        None,
    );
    let id = EventId {
        line: 0,
        layer: 0,
        kind: EventType::MoveX,
        index: 0,
    };
    app.execute(Command::AddEvent {
        line: 0,
        layer: 0,
        kind: id.kind,
        event: LineEvent {
            end_time: Beat::ONE,
            ..Default::default()
        },
    });
    app.select_event(Some(id));
    let event = app.editor.document().event(id).unwrap();
    app.events.draft = Some(EventDraft {
        id,
        revision: app.editor.revision(),
        original: event.clone(),
        start: "?".into(),
        end: event.end_time.to_string(),
        event,
    });
    app.open("other.json".into());
    app.resolve_inspector(true);
    assert!(app.files.pending_open.is_none() && app.error.is_some() && app.inspector_dirty());
    app.events.draft.as_mut().unwrap().start = Beat::ZERO.to_string();
    app.events.draft.as_mut().unwrap().event.end = 25.;
    app.request_close();
    app.resolve_inspector(true);
    assert!(app.close_requested && app.editor.is_dirty() && !app.inspector_dirty());
    assert_eq!(app.editor.document().event(id).unwrap().end, 25.);
}

#[test]
fn timeline_navigation_keeps_drafts_until_a_real_selection_change() {
    use crate::workbench::{Panel, Tool};
    use egui::{Event, Pos2, Rect, pos2};
    let button = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: Default::default(),
    };
    let area = Rect::from_min_max(Pos2::ZERO, pos2(900., 600.));
    let send = |app: &mut Workbench, events: &[Event]| {
        let grid = crate::grid_input::geometry(area, app);
        crate::grid_input::handle(app, events, grid, area, |_| true, false);
    };
    for warn in [true, false] {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Draft", 120.).unwrap(),
            None,
        );
        app.options.warn_event_drafts = warn;
        app.timeline.tool = Tool::Select;
        let id = EventId {
            line: 0,
            layer: 0,
            kind: EventType::MoveX,
            index: 0,
        };
        let event = app.editor.document().event(id).unwrap();
        app.select_event(Some(id));
        app.open_panel(Panel::Properties);
        app.events.draft = Some(EventDraft {
            id,
            revision: app.editor.revision(),
            original: event.clone(),
            start: "unfinished".into(),
            end: event.end_time.to_string(),
            event,
        });
        let revision = app.editor.revision();
        let grid = crate::grid_input::geometry(area, &app);
        let same = pos2(
            grid.event_rect.left() + grid.event_rect.width() * 0.1,
            grid.y(0.),
        );
        send(&mut app, &[button(same, true), button(same, false)]);
        assert!(app.inspector_dirty() && !app.modal_open());
        for p in [grid.rect.center(), grid.event_rect.center(), same] {
            let end = p + egui::vec2(0., 32.);
            let before = app.transport.beat;
            send(&mut app, &[button(p, true)]);
            assert!(!app.modal_open());
            send(&mut app, &[Event::PointerMoved(end), button(end, false)]);
            assert!(app.transport.beat > before);
            assert_eq!(app.events.draft.as_ref().unwrap().start, "unfinished");
            assert!(!app.modal_open());
        }
        let p = grid.rect.center();
        send(&mut app, &[button(p, true), button(p, false)]);
        assert_eq!(app.modal_open(), warn);
        if warn {
            assert!(app.inspector_dirty());
            app.resolve_inspector(false);
        }
        assert!(app.events.selected.is_none() && !app.inspector_dirty());
        assert_eq!(app.editor.revision(), revision);
    }
}
