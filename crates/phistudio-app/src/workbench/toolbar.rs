use super::*;
impl Workbench {
    pub(super) fn toolbar(&mut self, ctx: &egui::Context) -> Option<Action> {
        if self.plugins.macros.hide_toolbar {
            return None;
        }
        let mut jump = None;
        ctx.root_ui(|root| {
            egui::Panel::bottom("tools")
                .exact_size(64.)
                .frame(
                    Frame::new()
                        .fill(panel())
                        .inner_margin(egui::Margin::symmetric(6, 4)),
                )
                .show(root, |ui| {
                    jump = self.toolbar_contents(ui);
                })
        });
        jump
    }
    pub(super) fn toolbar_contents(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        let mut jump = None;
        if self.modal_open() {
            ui.disable()
        };
        // Keep navigation under the thumb while the tool strip scrolls independently.
        ui.spacing_mut().item_spacing.y = 2.;
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 38.),
            egui::Layout::right_to_left(Align::Center),
            |ui| {
                let size = egui::vec2(
                    if ui.available_width() < 760. {
                        36.
                    } else {
                        42.
                    },
                    36.,
                );
                self.ui_region(ui, "editor.navigation", |app, ui, id| {
                    let action = match id {
                        "editor.navigation.sidebar" => Action::Sidebar,
                        "editor.navigation.properties" if !app.windows.floating_properties => {
                            Action::Properties
                        }
                        "editor.navigation.line" if !app.advanced.right_mode.dedicated() => {
                            Action::Line(app.line)
                        }
                        "editor.navigation.preview"
                            if app.preview.in_workspace
                                || !app.preview.floating
                                || app.options.preview_behind_grid =>
                        {
                            Action::Preview
                        }
                        _ => return,
                    };
                    let selected = action == Action::Sidebar && app.windows.sidebar;
                    if action.button(ui, size, selected, true).clicked() {
                        if action == Action::Sidebar {
                            app.windows.sidebar = !app.windows.sidebar;
                        } else if !(action == Action::Preview
                            && app.windows.dock.current() == Some(Panel::Properties)
                            && app.guard_inspector(|app| app.windows.dock.home()))
                        {
                            jump = Some(action);
                        }
                    }
                });
                if jump.is_some() {
                    self.windows.sidebar = true;
                    self.windows.scroll_to_properties = jump == Some(Action::Properties);
                }
                ui.separator();
                ui.allocate_ui_with_layout(
                    ui.available_size(),
                    egui::Layout::top_down(Align::Min),
                    |ui| self.tool_strip(ui),
                );
            },
        );
        self.status_contents(ui);
        jump
    }
    fn status_hint(&self) -> &str {
        if self.files.saving {
            return "Saving chart…";
        }
        if self.files.working_copy {
            return "Working copy · Save to keep this version";
        }
        if self.status != "Select a note or a placement tool" {
            return &self.status;
        }
        self.tool_hint()
    }

    pub(super) fn tool_hint(&self) -> &'static str {
        use crate::advanced_ui::RightMode;
        match (self.timeline.tool, self.advanced.right_mode) {
            (Tool::BoxSelect, _) => "Drag to select an area",
            (Tool::Erase, _) => "Swipe to erase objects",
            (Tool::Event, _) => "Drag upwards to draw an interval",
            (_, RightMode::Shaders) if self.shader_placement_label() == "+ Keyframe" => {
                "Select a keyframe or draw one on the animation track."
            }
            (_, RightMode::Shaders) => {
                "Select an effect on the timeline or in the effect list above."
            }
            (_, RightMode::NoiseFields) if self.noise.animation => {
                "Select a keyframe or draw one on the animation track."
            }
            (_, RightMode::NoiseFields) => {
                "Choose + Field and draw its lifetime upwards, or select an existing field."
            }
            (_, RightMode::Storyboard) => "Select an event to edit its values and curve.",
            (Tool::Place(NoteKind::Hold), _) => {
                "Select a note on the grid to edit it. Drag upward to place a Hold."
            }
            (Tool::Place(_), _) => "Pinch to zoom and pan. Swipe to scroll. Tap to place a note.",
            _ => "Tap a note to edit it. Drag a selected note to move it.",
        }
    }

    pub(super) fn status_contents(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().interact_size.y = 16.;
        ui.horizontal(|ui| {
            self.ui_region(ui, "editor.status", |app, ui, id| match id {
                "editor.status.clock" => {
                    ui.small(
                        RichText::new({
                            let __i18n_arg_0 =
                                &(app.editor.document().tempo().seconds_at(app.transport.beat));
                            let __i18n_arg_1 = &(crate::i18n::tr(
                                if app.advanced.right_mode == crate::advanced_ui::RightMode::Shaders
                                {
                                    "FX beat"
                                } else {
                                    "Beat"
                                },
                            ));
                            let __i18n_arg_2 = &(app.grid_beat());
                            let __i18n_arg_3 = &(app.grid_bpm());
                            crate::i18n::format(
                                "{0} s   {1} {2}   BPM {3}",
                                &[
                                    format!("{:.2}", __i18n_arg_0),
                                    __i18n_arg_1.to_string(),
                                    format!("{:.2}", __i18n_arg_2),
                                    format!("{:.1}", __i18n_arg_3),
                                ],
                            )
                        })
                        .monospace(),
                    );
                }
                "editor.status.message" => {
                    ui.separator();
                    if ui.available_width() > 128. && ui.ctx().viewport_rect().width() < 810. {
                        let tool = match app.timeline.tool {
                            Tool::Select => "Select",
                            Tool::Place(NoteKind::Tap) => "Tap",
                            Tool::Place(NoteKind::Hold) => "Hold",
                            Tool::Place(NoteKind::Flick) => "Flick",
                            Tool::Place(NoteKind::Drag) => "Drag",
                            Tool::BoxSelect => "Box",
                            Tool::Erase => "Erase",
                            Tool::Event => "+ Event",
                        };
                        let mut label = crate::i18n::tr(tool);
                        if app.advanced.right_mode == crate::advanced_ui::RightMode::Events {
                            label.push_str(&format!(" · L{}", app.events.layer));
                        }
                        ui.small(RichText::new(label).color(accent()));
                        ui.separator();
                    }
                    let count = app.problems().count();
                    if count > 0 {
                        let description =
                            crate::i18n::format("Problems ({0})", &[count.to_string()]);
                        let label = if ui.available_width() < 100. {
                            format!("! {count}")
                        } else {
                            description.clone()
                        };
                        if ui
                            .small_button(RichText::new(label).color(flick()))
                            .on_hover_text(description)
                            .clicked()
                        {
                            app.windows.problems = true;
                        }
                    } else {
                        let message = if !app.files.working_copy
                            && !app.files.saving
                            && let Some(id) = app.selected
                            && let Ok(note) = app.editor.document().note(id.line, id.index)
                        {
                            let kind = match note.kind {
                                NoteKind::Tap => "Tap",
                                NoteKind::Hold => "Hold",
                                NoteKind::Drag => "Drag",
                                NoteKind::Flick => "Flick",
                            };
                            format!(
                                "{} · {} · X {:.1}",
                                crate::i18n::tr(kind),
                                note.start_time,
                                note.x
                            )
                        } else {
                            crate::i18n::tr(app.status_hint())
                        };
                        ui.add(
                            egui::Label::new(RichText::new(&message).color(muted()).size(11.))
                                .truncate(),
                        )
                        .on_hover_text(message);
                    }
                }
                _ => {}
            });
        });
    }

    pub(super) fn tool_strip(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().interact_size.y = 36.;
        if ui.available_width() < 600. {
            ui.spacing_mut().item_spacing.x = 1.;
            ui.spacing_mut().button_padding.x = 3.;
        }
        ui.spacing_mut().scroll.bar_width = 2.;
        ui.spacing_mut().scroll.bar_inner_margin = 0.;
        let tree = self.plugins.composition.tree.clone();
        let Some(nodes) = tree.children.get("editor.toolbar") else {
            return;
        };
        // Keep the stock Edit entry reachable while the rest of the strip scrolls.
        // Never synthesize a replacement for a hidden, customized or moved node.
        let pinned = nodes.iter().position(|node| {
            node.id == "editor.toolbar.edit"
                && node.owner.is_none()
                && node.style == phistudio_sdk::UiStyle::default()
                && (170.0..760.).contains(&ui.available_width())
                && !self.preview.placement.enabled
        });
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 36.),
            egui::Layout::right_to_left(Align::Center),
            |ui| {
                if let Some(i) = pinned {
                    self.ui_child(
                        ui,
                        &tree,
                        "editor.toolbar",
                        &nodes[i],
                        false,
                        &mut |_, _, _| {},
                    );
                }
                ui.allocate_ui_with_layout(
                    ui.available_size(),
                    egui::Layout::top_down(Align::Min),
                    |ui| self.scrolling_tools(ui, &tree, pinned),
                );
            },
        );
    }

    fn scrolling_tools(
        &mut self,
        ui: &mut egui::Ui,
        tree: &phistudio_sdk::UiTree,
        pinned: Option<usize>,
    ) {
        let nodes = &tree.children["editor.toolbar"];
        let output = egui::ScrollArea::horizontal()
            .id_salt("editor-tools-scroll")
            .min_scrolled_width(0.)
            .touch_show_x(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, node) in nodes.iter().enumerate() {
                        if Some(i) == pinned {
                            continue;
                        }
                        self.ui_child(
                            ui,
                            tree,
                            "editor.toolbar",
                            node,
                            false,
                            &mut |app, ui, id| match id {
                                "editor.toolbar.plugins" if !app.preview.placement.enabled => {
                                    app.plugin_tools_toolbar(ui)
                                }
                                "editor.toolbar.divider" => {
                                    ui.separator();
                                }
                                _ => {}
                            },
                        );
                    }
                });
            });
        crate::timeline::scroll_edges(ui, &output);
    }
}
