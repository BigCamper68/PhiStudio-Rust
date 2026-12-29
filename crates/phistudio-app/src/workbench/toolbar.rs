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
        use crate::advanced_ui::RightMode;
        if self.status != "Select a note or a placement tool" {
            return &self.status;
        }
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
            _ => &self.status,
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
                        ui.add(
                            egui::Label::new(
                                RichText::new(crate::i18n::tr(app.status_hint()))
                                    .color(muted())
                                    .size(11.),
                            )
                            .truncate(),
                        )
                        .on_hover_text(crate::i18n::tr(app.status_hint()));
                    }
                }
                _ => {}
            });
        });
    }

    pub(super) fn tool_strip(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().interact_size.y = 36.;
        if ui.available_width() < 600. {
            ui.spacing_mut().item_spacing.x = 3.;
        }
        ui.spacing_mut().scroll.bar_width = 2.;
        ui.spacing_mut().scroll.bar_inner_margin = 0.;
        let tree = self.plugins.composition.tree.clone();
        let Some(nodes) = tree.children.get("editor.toolbar") else {
            return;
        };
        let width = ui.available_width();
        // Measure the real translated tools once per layout. Custom trees keep their
        // chosen order and scroll as a whole, including plugin-owned gestures.
        let divider = nodes
            .iter()
            .position(|node| node.id == "editor.toolbar.divider");
        let native = nodes
            .iter()
            .all(|node| node.owner.is_none() && node.style == Default::default());
        let key = ui.make_persistent_id((
            "toolbar-width",
            self.options.language,
            self.advanced.right_mode as u8,
            self.options.toolbar_note_textures,
            self.noise.animation,
            self.shader_placement_label(),
            self.preview.placement.enabled,
            ui.ctx().viewport_rect().width() >= 960.,
            width < 600.,
        ));
        let measured = ui.data_mut(|data| data.get_temp::<f32>(key));
        let compact = native && divider.is_some() && measured.is_some_and(|w| w > width);
        let mut section = |app: &mut Self, ui: &mut egui::Ui, id: &str| match id {
            "editor.toolbar.plugins" if !app.preview.placement.enabled => {
                app.plugin_tools_toolbar(ui)
            }
            "editor.toolbar.divider" => {
                ui.separator();
            }
            _ => {}
        };
        ui.horizontal(|ui| {
            let max = if compact {
                (width - 46.).max(1.)
            } else {
                width
            };
            let strip = egui::ScrollArea::horizontal()
                .id_salt("editor-tools-scroll")
                .min_scrolled_width(0.)
                .max_width(max)
                .touch_show_x(ui, |ui| {
                    ui.horizontal(|ui| {
                        for node in nodes.iter().take(if compact {
                            divider.unwrap_or(nodes.len())
                        } else {
                            nodes.len()
                        }) {
                            self.ui_child(ui, &tree, "editor.toolbar", node, false, &mut section);
                        }
                    });
                });
            if compact {
                crate::scroll::menu(
                    ui,
                    "…",
                    240.,
                    egui::PopupCloseBehavior::CloseOnClick,
                    |ui| {
                        ui.spacing_mut().interact_size.y = 32.;
                        for node in nodes.iter().skip(divider.unwrap_or_default() + 1) {
                            self.ui_child(ui, &tree, "editor.toolbar", node, true, &mut section);
                        }
                    },
                )
                .response
                .on_hover_text(crate::i18n::tr("More…"));
            } else if native {
                ui.data_mut(|data| data.insert_temp(key, strip.content_size.x));
                if strip.content_size.x > width {
                    ui.ctx().request_repaint();
                }
            }
        });
    }
}
