use super::*;

impl Workbench {
    pub(super) fn event_tools_ui(&mut self, ui: &mut egui::Ui) {
        let curve = self.batch_custom_easing_button(ui, !self.selection().events.is_empty());
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::unique("batch-custom-easing-open"), curve.rect));
        let selection = match self.timing_selection() {
            Ok(s) => s,
            Err(e) => {
                ui.colored_label(flick(), crate::i18n::tr(e.to_string()));
                Selection::default()
            }
        };
        let events = selection.events.len();
        if events == 0 {
            ui.small(crate::i18n::tr("Select objects matching the chosen field"));
        }

        let name = crate::authoring_ui::EASINGS
            .get(self.tools.event_easing.saturating_sub(1) as usize)
            .unwrap_or(&"Unknown");
        const SPLIT_HINT: &str = "Split and subdivision retain the original prpr curve, including Bezier and easing windows. Split fractions account for BPM changes.";
        const JOIN_HINT: &str = "Event tracks reject overlaps. Join requires matching metadata and slopes, so the resulting motion stays the same.";
        self.ui_region(ui, "editor.tools.events", |app, ui, id| match id {
            "editor.tools.events.easing" => app
                .tool_section(id, "Easing and bounds")
                .summary(crate::i18n::tr(name))
                .show(ui, |ui| {
                    ui.add_enabled_ui(events > 0, |ui| {
                        let form = Form::new(ui, &["Easing"]);
                        crate::authoring_ui::easing_picker(
                            ui,
                            &form,
                            "Easing",
                            &mut app.tools.event_easing,
                            true,
                        );
                        number_pair(
                            ui,
                            ["Easing left", "Easing right"],
                            &mut app.tools.curve_window,
                        );
                        easing_graph(ui, app.tools.event_easing, app.tools.curve_window);
                        if crate::theme::rows::row(ui, "Apply easing to selection").clicked() {
                            app.transform_selection(Transform::Curve {
                                easing: app.tools.event_easing,
                                window: app.tools.curve_window,
                                bezier: None,
                            });
                        }
                    });
                }),
            "editor.tools.events.split" => {
                app.tool_section(id, "Split and join")
                    .collapsed()
                    .show(ui, |ui| {
                        ui.add_enabled_ui(events > 0, |ui| {
                            ui.small(RichText::new(crate::i18n::tr(SPLIT_HINT)).color(muted()));
                            if crate::theme::rows::row(ui, "Split selected events at cursor")
                                .clicked()
                            {
                                let edit =
                                    Beat::from_grid(app.transport.beat, app.timeline.division)
                                        .and_then(|beat| {
                                            tools::subdivide_events(
                                                app.editor.document(),
                                                &selection,
                                                2,
                                                Some(beat),
                                                phistudio_prpr::slice_event,
                                            )
                                        });
                                app.apply_tool(edit);
                            }
                            let form = Form::new(ui, &["Equal beat intervals"]);
                            form.field(ui, "Equal beat intervals", |ui| {
                                ui.add(
                                    crate::numeric::Value::field(&mut app.tools.parts)
                                        .range(2..=256),
                                );
                            });
                            if crate::theme::rows::row(ui, "Subdivide selected events").clicked() {
                                app.apply_tool(tools::subdivide_events(
                                    app.editor.document(),
                                    &selection,
                                    app.tools.parts,
                                    None,
                                    phistudio_prpr::slice_event,
                                ));
                            }
                            if rows::enabled_row(
                                ui,
                                "Join continuous linear events",
                                selection.events.len() >= 2,
                            )
                            .clicked()
                            {
                                app.apply_tool(tools::join_events(
                                    app.editor.document(),
                                    &selection,
                                ));
                            }
                        });

                        ui.small(RichText::new(crate::i18n::tr(JOIN_HINT)).color(muted()));
                    })
            }
            "editor.tools.events.values" => app
                .tool_section(id, "Values and time")
                .collapsed()
                .show(ui, |ui| {
                    ui.add_enabled_ui(events > 0, |ui| {
                        if crate::theme::rows::row(ui, "Connect start values to previous ends")
                            .clicked()
                        {
                            app.apply_tool(tools::connect_events(
                                app.editor.document(),
                                &app.selection(),
                            ));
                        }
                        if crate::theme::rows::row(ui, "Swap start / end values").clicked() {
                            app.transform_selection(Transform::ReverseValues);
                        }
                        if crate::theme::rows::row(ui, "Reverse events in time").clicked() {
                            let only_events = Selection {
                                notes: vec![],
                                events: selection.events.clone(),
                            };
                            app.apply_tool(tools::transform(
                                app.editor.document(),
                                &only_events,
                                Transform::ReverseTime,
                            ));
                        }
                    });
                }),
            "editor.tools.events.clone" => app
                .tool_section(id, "Cloning and selection")
                .collapsed()
                .show(ui, |ui| {
                    if rows::row(ui, "Clone events…").clicked() {
                        app.open_clone();
                    }
                    if rows::enabled_row(ui, "Select matching X/Y intervals", events > 0).clicked()
                    {
                        app.select_xy_pairs();
                    }
                }),
            _ => {}
        });
    }
}

// Use the same windowed RPE tween as playback, including overshoot.
fn easing_graph(ui: &mut egui::Ui, easing: i32, window: [f64; 2]) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, (width * 0.26).clamp(54., 88.)),
        egui::Sense::hover(),
    );
    if !ui.is_rect_visible(rect) {
        return;
    }
    let curve = phistudio_prpr::LegacyEasing::rpe(easing, window, None);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4., field());
    let area = rect.shrink(7.);
    let samples: [f32; 97] = std::array::from_fn(|i| curve.sample(i as f32 / 96.));
    let low = samples.iter().copied().fold(0., f32::min);
    let high = samples.iter().copied().fold(1., f32::max);
    for i in 1..4 {
        let t = i as f32 / 4.;
        p.vline(
            area.left() + t * area.width(),
            area.y_range(),
            egui::Stroke::new(0.75, border()),
        );
        p.hline(
            area.x_range(),
            area.top() + t * area.height(),
            egui::Stroke::new(0.75, border()),
        );
    }
    let points: Vec<_> = samples
        .iter()
        .enumerate()
        .filter(|(_, y)| y.is_finite())
        .map(|(i, y)| {
            egui::pos2(
                area.left() + i as f32 * area.width() / 96.,
                area.bottom() - (y - low) * area.height() / (high - low),
            )
        })
        .collect();
    for point in [points.first(), points.last()].into_iter().flatten() {
        p.circle_filled(*point, 2.5, accent());
    }
    p.add(egui::Shape::line(points, egui::Stroke::new(1.75, accent())));
}
