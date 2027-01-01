use super::*;
use crate::{creation_defaults_ui::Defaults, i18n::tr};

impl Workbench {
    pub(super) fn sidebar_control(
        &mut self,
        ui: &mut egui::Ui,
        key: &str,
        title: Option<&str>,
        menu: bool,
        face: super::ui_tree::Face,
    ) {
        let (page, label) = match key {
            "participants" if self.multiplayer.active() => (Panel::Participants, "Participants"),
            "properties" if !self.windows.floating_properties => {
                (Panel::Properties, self.panel_title(Panel::Properties))
            }
            "notes" => (Panel::Notes, Defaults::Notes.label()),
            "defaults" => (Panel::Lines, Defaults::Lines.label()),
            _ if self.advanced.right_mode.dedicated() => return,
            "line" => (Panel::Line, "Line properties"),
            "monitor" => (Panel::Monitor, "Line monitor"),
            "bpm" => (Panel::Bpm, "BPM"),
            "groups" => (Panel::Groups, "Groups"),
            "controls" => (Panel::Controls, "Controls"),
            _ => return,
        };
        let label = title.unwrap_or(label);
        let hit = face.draw(ui, tr(label), true, false).clicked();
        if !hit {
            return;
        }
        match page {
            Panel::Groups => self.open_groups(),
            Panel::Controls => self.open_controls(phistudio_core::ControlKind::Position),
            _ => {}
        }
        if page != Panel::Controls || self.inspector.control.is_some() {
            self.open_panel(page);
        }
        if menu {
            ui.close();
        }
    }

    pub(super) fn sidebar(
        &mut self,
        ctx: &egui::Context,
        canceled: bool,
        jump: Option<Action>,
    ) -> (bool, Option<egui::Ui>) {
        let mut deferred = None;
        self.line = self.line.min(self.editor.document().line_count() - 1);
        let resizing_sidebar = self.windows.sidebar && self.capture_sidebar_resize(ctx, canceled);
        if self.windows.sidebar {
            let jump = if std::mem::take(&mut self.windows.dock.return_to_preview)
                && self.windows.dock.current().is_none()
                && !self.windows.scroll_to_properties
            {
                jump.or(Some(Action::Preview))
            } else {
                jump
            };
            if matches!(jump, Some(Action::Preview | Action::Line(_))) {
                self.windows.dock.home();
            }
            self.reveal_properties(jump);
            // Reserve the sidebar before laying out the grid. On a grid
            // release, let the gesture router select the object before we
            // paint its inspector in this same frame.
            let selection_area = if self.preview.placement.editing() {
                self.preview.rect
            } else {
                self.timeline.area
            };
            let defer = jump.is_none()
                && !canceled
                && !resizing_sidebar
                && (!self.preview.in_workspace || self.preview.placement.editing())
                && !self.windows.floating_properties
                && !self.windows.dock.pinned()
                && !self.modal_open()
                && !self.advanced.right_mode.dedicated()
                && ctx.input(|i| {
                    i.events.iter().any(|e| {
                        matches!(
                            e,
                            egui::Event::PointerButton {
                                pos, button: egui::PointerButton::Primary, pressed: false, ..
                            } if selection_area.contains(*pos)
                        )
                    })
                });
            let limits = sidebar_widths(ctx.viewport_rect().width());
            let width = (ctx.viewport_rect().width() * 0.30)
                .clamp(210., 330.)
                .clamp(*limits.start(), *limits.end());
            let panel_response = ctx.root_ui(|root| {
                egui::Panel::right("context")
                    .show_separator_line(false)
                    .default_size(width)
                    .size_range(limits)
                    .resizable(true)
                    .frame(Frame::new().fill(panel()))
                    .show(root, |ui| {
                        if self.modal_open() {
                            ui.disable()
                        };
                        let frame = Frame::new().inner_margin(8.);
                        if defer {
                            deferred = Some(frame.begin(ui).content_ui);
                            ui.allocate_space(ui.available_size());
                        } else {
                            frame.show(ui, |ui| self.sidebar_content(ctx, ui, jump));
                        }
                    })
            });
            if resizing_sidebar && ctx.input(|i| i.pointer.primary_down()) {
                // Keep the entire stroke inside the sidebar so the grid cannot cover it.
                let rect = panel_response.response.rect;
                ctx.layer_painter(egui::LayerId::background()).vline(
                    rect.left() + 1.,
                    rect.y_range(),
                    egui::Stroke::new(2., egui::Color32::WHITE),
                );
            }
        }
        (resizing_sidebar, deferred)
    }

    pub(super) fn reveal_properties(&mut self, jump: Option<Action>) {
        if self.windows.scroll_to_properties
            && !self.windows.floating_properties
            && (!self.preview.in_workspace
                || self.preview.placement.editing()
                || jump == Some(Action::Properties))
        {
            if !self.windows.dock.pinned() || jump == Some(Action::Properties) {
                self.open_panel(Panel::Properties);
            }
            self.windows.scroll_to_properties = false;
        }
    }

    pub(super) fn finish_sidebar(&mut self, ctx: &egui::Context, mut ui: egui::Ui) {
        self.reveal_properties(None);
        self.sidebar_content(ctx, &mut ui, None);
    }

    pub(super) fn line_selector(&mut self, ui: &mut egui::Ui) -> Vec<String> {
        let line_summaries = self.line_summaries();
        let groups = self.editor.document().group_names().unwrap_or_default();
        if self
            .inspector
            .group_filter
            .is_some_and(|i| i >= groups.len())
        {
            self.inspector.group_filter = None;
        }
        let old_line = self.line;
        ui.horizontal(|ui| {
            let add_width = ui.spacing().interact_size.y;
            let combo_width =
                (ui.available_width() - add_width - ui.spacing().item_spacing.x).max(1.);
            ui.allocate_ui_with_layout(
                Vec2::new(combo_width, add_width),
                egui::Layout::top_down(Align::Min),
                |ui| {
                    TouchCombo::from_id_salt("line-selector")
                        .width(combo_width)
                        .selected_text(crate::theme::rows::combo(
                            ui,
                            if self.options.mark_active_line_id {
                                format!("L{} · {}", self.line, line_summaries[self.line].name)
                            } else {
                                line_summaries[self.line].name.clone()
                            },
                        ))
                        .touch_show_ui(ui, |ui| {
                            let activity = (self.advanced.line_filter == 3).then(|| {
                                self.line_activity
                                    .get(self.editor.document(), self.editor.revision())
                            });
                            for line in line_summaries.iter() {
                                if line.index != self.line {
                                    let show = match self.advanced.line_filter {
                                        1 => self
                                            .advanced
                                            .line_states
                                            .get(line.index)
                                            .is_some_and(|s| s.alpha > 0.),
                                        2 => self.advanced.visible_lines.contains(&line.index),
                                        3 => activity.as_ref().is_some_and(|index| {
                                            index.contains(line.index, self.transport.beat)
                                        }),
                                        _ => true,
                                    };
                                    if !show {
                                        continue;
                                    }
                                }
                                if self.inspector.group_filter.is_some_and(|group| {
                                    self.editor.document().line_group(line.index) != group
                                }) && line.index != self.line
                                {
                                    continue;
                                }
                                ui.selectable_value(&mut self.line, line.index, {
                                    let __i18n_arg_0 = &(line.index);
                                    let __i18n_arg_1 = &(line.name);
                                    let __i18n_arg_2 = &(line.note_count);
                                    crate::i18n::format(
                                        "L{0} · {1} · {2}",
                                        &[
                                            __i18n_arg_0.to_string(),
                                            __i18n_arg_1.to_string(),
                                            __i18n_arg_2.to_string(),
                                        ],
                                    )
                                });
                            }
                        });
                },
            );
            if ui
                .add_sized([add_width, add_width], egui::Button::new("+"))
                .on_hover_text(crate::i18n::tr("Add a judge line"))
                .clicked()
            {
                let line = self.editor.document().line_count();
                self.execute(Command::AddLines { count: 1 });
                self.line = line;
            }
        });
        if old_line != self.line {
            self.select(None);
            self.timeline.drag = None;
            self.unlink_invalid_xy();
        }
        groups
    }
    pub(super) fn sidebar_content(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        jump: Option<Action>,
    ) {
        // Let button strokes and hover highlights extend into the sidebar padding.
        let clip = ui.max_rect().expand(2.).intersect(ui.clip_rect());
        ui.set_clip_rect(clip);
        // A tap on the embedded Preview switches the center panel during
        // layout. Repaint only the sidebar in the new mode, with stable IDs
        // so egui can route a tap on Exit even on the very next frame.
        let workspace = self.preview.in_workspace;
        self.sidebar_page(ctx, ui, jump);
        if workspace != self.preview.in_workspace {
            ui.painter().rect_filled(clip, 0., panel());
            self.sidebar_page(ctx, ui, None);
        }
        ui.allocate_space(ui.available_size());
    }

    fn sidebar_page(&mut self, ctx: &egui::Context, parent: &mut egui::Ui, jump: Option<Action>) {
        let ui = &mut parent.new_child(
            egui::UiBuilder::new()
                .scope_id(
                    parent
                        .scope_id()
                        .with(("sidebar", self.preview.in_workspace)),
                )
                .max_rect(parent.max_rect()),
        );
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        let in_workspace = self.preview.in_workspace;
        if in_workspace
            && ui
                .add_sized(
                    [ui.available_width(), 32.],
                    egui::Button::new(tr("Exit to editor")),
                )
                .clicked()
        {
            self.close_expanded_preview();
            return;
        }
        if let Some(page) = self.windows.dock.current() {
            if !self.preview.floating && !self.options.preview_behind_grid && !in_workspace {
                self.preview.rect = egui::Rect::NOTHING;
            }
            self.dock_header(ui, page);
            let scroll = egui::ScrollArea::vertical()
                .id_salt(("sidebar-page", self.panel_scroll_key(page)))
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .max_width(ui.available_width())
                .min_scrolled_height(0.)
                .max_height(ui.available_height());
            self.scroll_panel(ui, page, scroll);
            return;
        }
        // egui 0.21's scroll_to_cursor also sends an X target to the
        // next horizontal scroll area, moving the timeline controls.
        let mut target = None;
        let scroll = egui::ScrollArea::vertical()
            .id_salt(("context-scroll", in_workspace))
            // Reserve space for the first row's strokes inside the viewport.
            .content_margin(egui::Margin {
                top: 2,
                ..Default::default()
            })
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .max_width(ui.available_width())
            .min_scrolled_height(0.)
            .max_height(ui.available_height())
            .touch_show_y(ui, |ui| {
                let top = ui.next_widget_position().y;
                if jump == Some(Action::Preview) {
                    target = Some(0.);
                }
                if !in_workspace && !self.preview.floating && !self.options.preview_behind_grid {
                    self.preview.rect = egui::Rect::NOTHING;
                }
                self.ui_region(ui, "editor.sidebar", |app, ui, id| match id {
                    "editor.sidebar.preview" if in_workspace => {
                        app.direct_placement_controls(ui);
                        ui.separator();
                    }
                    "editor.sidebar.preview" => app.sidebar_preview(ui),
                    "editor.sidebar.plugins" => {
                        app.plugin_panels(ui, phistudio_sdk::PanelLocation::Sidebar)
                    }
                    "editor.sidebar.lines" if !app.advanced.right_mode.dedicated() => {
                        if matches!(jump, Some(Action::Line(_))) {
                            target = Some(ui.next_widget_position().y - top);
                        }
                        let groups = app.line_selector(ui);
                        ui.small(
                            RichText::new({
                                let __i18n_arg_0 = &(app.editor.document().line_count());
                                let __i18n_arg_1 = &(app.editor.document().note_count());
                                crate::i18n::format(
                                    "{0} lines · {1} notes",
                                    &[__i18n_arg_0.to_string(), __i18n_arg_1.to_string()],
                                )
                            })
                            .color(muted()),
                        );
                        TouchCombo::from_id_salt("line-group-filter")
                            .selected_text(crate::theme::rows::combo(
                                ui,
                                app.inspector
                                    .group_filter
                                    .and_then(|i| groups.get(i))
                                    .map_or_else(
                                        || crate::i18n::tr("All line groups"),
                                        String::clone,
                                    ),
                            ))
                            .touch_show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut app.inspector.group_filter,
                                    None,
                                    crate::i18n::tr("All line groups"),
                                );
                                for (i, name) in groups.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut app.inspector.group_filter,
                                        Some(i),
                                        name,
                                    );
                                }
                            });
                        TouchCombo::from_id_salt("line-state-filter")
                            .selected_text(crate::theme::rows::combo(
                                ui,
                                crate::i18n::tr(
                                    [
                                        "All line states",
                                        "Visible lines",
                                        "Visible notes",
                                        "Active events",
                                    ][app.advanced.line_filter],
                                ),
                            ))
                            .touch_show_ui(ui, |ui| {
                                for (i, label) in [
                                    "All line states",
                                    "Visible lines",
                                    "Visible notes",
                                    "Active events",
                                ]
                                .iter()
                                .enumerate()
                                {
                                    ui.selectable_value(
                                        &mut app.advanced.line_filter,
                                        i,
                                        crate::i18n::tr(label),
                                    );
                                }
                            });
                    }
                    _ => {}
                });
            });
        if in_workspace != self.preview.in_workspace {
            crate::scroll::exclude(ctx, scroll.id, scroll.inner_rect);
            return;
        }
        if let Some(y) = target {
            let limit = (scroll.content_size.y - scroll.inner_rect.height()).max(0.);
            let mut position = crate::scroll::Position::from_state(&scroll.state);
            position.offset.y = y.clamp(0., limit);
            position.store(ctx, scroll.id);
            ctx.request_repaint();
        }
    }
}
