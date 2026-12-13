use super::*;
use crate::{creation_defaults_ui::Defaults, i18n::tr};

use crate::theme::rows::link as action_row;

impl Workbench {
    fn sidebar_defaults(&mut self, ui: &mut egui::Ui) {
        for kind in [Defaults::Notes, Defaults::Lines] {
            if action_row(ui, kind.label()).clicked() {
                self.open_panel(if kind == Defaults::Notes {
                    Panel::Notes
                } else {
                    Panel::Lines
                });
            }
        }
    }

    pub(super) fn sidebar(
        &mut self,
        ctx: &egui::Context,
        canceled: bool,
        jump: Option<Action>,
    ) -> bool {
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
            if self.windows.scroll_to_properties
                && !self.windows.floating_properties
                && (!self.preview.in_workspace || jump == Some(Action::Properties))
            {
                if !self.windows.dock.pinned() || jump == Some(Action::Properties) {
                    self.open_panel(Panel::Properties);
                }
                self.windows.scroll_to_properties = false;
            }

            let limits = sidebar_widths(ctx.screen_rect().width());
            let width = (ctx.screen_rect().width() * 0.30)
                .clamp(210., 330.)
                .clamp(*limits.start(), *limits.end());
            egui::SidePanel::right("context")
                .default_width(width)
                .width_range(limits)
                .resizable(true)
                .frame(Frame::none().fill(panel()))
                .show(ctx, |ui| {
                    ui.set_enabled(!self.modal_open());
                    Frame::none().inner_margin(8.).show(ui, |ui| {
                        ui.style_mut().wrap = Some(true);
                        ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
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
                        }
                        if let Some(page) = self.windows.dock.current() {
                            if !self.preview.floating
                                && !self.options.preview_behind_grid
                                && !in_workspace
                            {
                                self.preview.rect = egui::Rect::NOTHING;
                            }
                            self.dock_header(ui, page);
                            egui::ScrollArea::vertical()
                                .id_source(("sidebar-page", self.panel_scroll_key(page)))
                                .always_show_scroll(true)
                                .max_width(ui.available_width())
                                .min_scrolled_height(0.)
                                .max_height(ui.available_height())
                                .touch_show_y(ui, |ui| self.panel_content(ui, page));
                            return;
                        }
                        // egui 0.21's scroll_to_cursor also sends an X target to the
                        // next horizontal scroll area, moving the timeline controls.
                        let mut target = None;
                        let mut scroll = egui::ScrollArea::vertical()
                            .id_source(("context-scroll", in_workspace))
                            .always_show_scroll(true)
                            .max_width(ui.available_width())
                            .min_scrolled_height(0.)
                            .max_height(ui.available_height())
                            .touch_show_y(ui, |ui| {
                                let top = ui.next_widget_position().y;
                                if jump == Some(Action::Preview) {
                                    target = Some(0.);
                                }
                                if in_workspace {
                                    self.direct_placement_controls(ui);
                                    ui.separator();
                                } else {
                                    self.sidebar_preview(ui);
                                }
                                self.plugin_panels(ui, phistudio_sdk::PanelLocation::Sidebar);
                                if self.advanced.right_mode.dedicated() {
                                    if !self.windows.floating_properties
                                        && action_row(ui, self.panel_title(Panel::Properties))
                                            .clicked()
                                    {
                                        self.open_panel(Panel::Properties);
                                    }
                                    self.sidebar_defaults(ui);
                                    return;
                                }
                                if matches!(jump, Some(Action::Line(_))) {
                                    target = Some(ui.next_widget_position().y - top);
                                }
                                let line_summaries = self.line_summaries();
                                let groups =
                                    self.editor.document().group_names().unwrap_or_default();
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
                                    let combo_width = (ui.available_width()
                                        - add_width
                                        - ui.spacing().item_spacing.x)
                                        .max(1.);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(combo_width, add_width),
                                        egui::Layout::top_down(Align::Min),
                                        |ui| {
                                            egui::ComboBox::from_id_source("line-selector")
                                                .width(combo_width)
                                                .selected_text(crate::theme::rows::combo(
                                                    ui,
                                                    if self.options.mark_active_line_id {
                                                        format!(
                                                            "L{} · {}",
                                                            self.line,
                                                            line_summaries[self.line].name
                                                        )
                                                    } else {
                                                        line_summaries[self.line].name.clone()
                                                    },
                                                ))
                                                .touch_show_ui(ui, |ui| {
                                                    let activity = (self.advanced.line_filter == 3)
                                                        .then(|| {
                                                            self.line_activity.get(
                                                                self.editor.document(),
                                                                self.editor.revision(),
                                                            )
                                                        });
                                                    for line in line_summaries.iter() {
                                                        if line.index != self.line {
                                                            let show = match self
                                                                .advanced
                                                                .line_filter
                                                            {
                                                                1 => self
                                                                    .advanced
                                                                    .line_states
                                                                    .get(line.index)
                                                                    .is_some_and(|s| s.alpha > 0.),
                                                                2 => self
                                                                    .advanced
                                                                    .visible_lines
                                                                    .contains(&line.index),
                                                                3 => activity.as_ref().is_some_and(
                                                                    |index| {
                                                                        index.contains(
                                                                            line.index,
                                                                            self.transport.beat,
                                                                        )
                                                                    },
                                                                ),
                                                                _ => true,
                                                            };
                                                            if !show {
                                                                continue;
                                                            }
                                                        }
                                                        if self.inspector.group_filter.is_some_and(
                                                            |group| {
                                                                self.editor
                                                                    .document()
                                                                    .line_group(line.index)
                                                                    != group
                                                            },
                                                        ) && line.index != self.line
                                                        {
                                                            continue;
                                                        }
                                                        ui.selectable_value(
                                                            &mut self.line,
                                                            line.index,
                                                            {
                                                                let __i18n_arg_0 = &(line.index);
                                                                let __i18n_arg_1 = &(line.name);
                                                                let __i18n_arg_2 =
                                                                    &(line.note_count);
                                                                crate::i18n::format(
                                                                    "L{0} · {1} · {2}",
                                                                    &[
                                                                        __i18n_arg_0.to_string(),
                                                                        __i18n_arg_1.to_string(),
                                                                        __i18n_arg_2.to_string(),
                                                                    ],
                                                                )
                                                            },
                                                        );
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
                                ui.small(
                                    RichText::new({
                                        let __i18n_arg_0 = &(self.editor.document().line_count());
                                        let __i18n_arg_1 = &(self.editor.document().note_count());
                                        crate::i18n::format(
                                            "{0} lines · {1} notes",
                                            &[__i18n_arg_0.to_string(), __i18n_arg_1.to_string()],
                                        )
                                    })
                                    .color(muted()),
                                );
                                egui::ComboBox::from_id_source("line-group-filter")
                                    .selected_text(crate::theme::rows::combo(
                                        ui,
                                        self.inspector
                                            .group_filter
                                            .and_then(|i| groups.get(i))
                                            .map_or_else(
                                                || crate::i18n::tr("All line groups"),
                                                String::clone,
                                            ),
                                    ))
                                    .touch_show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut self.inspector.group_filter,
                                            None,
                                            crate::i18n::tr("All line groups"),
                                        );
                                        for (i, name) in groups.iter().enumerate() {
                                            ui.selectable_value(
                                                &mut self.inspector.group_filter,
                                                Some(i),
                                                name,
                                            );
                                        }
                                    });
                                egui::ComboBox::from_id_source("line-state-filter")
                                    .selected_text(crate::theme::rows::combo(
                                        ui,
                                        crate::i18n::tr(
                                            [
                                                "All line states",
                                                "Visible lines",
                                                "Visible notes",
                                                "Active events",
                                            ][self.advanced.line_filter],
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
                                                &mut self.advanced.line_filter,
                                                i,
                                                crate::i18n::tr(label),
                                            );
                                        }
                                    });
                                for (key, page) in [
                                    ("Line properties", Panel::Line),
                                    ("Line monitor", Panel::Monitor),
                                    ("BPM", Panel::Bpm),
                                    ("Groups", Panel::Groups),
                                    ("Controls", Panel::Controls),
                                ] {
                                    if action_row(ui, key).clicked() {
                                        match page {
                                            Panel::Groups => self.open_groups(),
                                            Panel::Controls => self.open_controls(
                                                phistudio_core::ControlKind::Position,
                                            ),
                                            _ => {}
                                        }
                                        if page != Panel::Controls
                                            || self.inspector.control.is_some()
                                        {
                                            self.open_panel(page);
                                        }
                                    }
                                }
                                self.sidebar_defaults(ui);
                                if !self.windows.floating_properties
                                    && action_row(ui, self.panel_title(Panel::Properties)).clicked()
                                {
                                    self.open_panel(Panel::Properties);
                                }
                            });
                        if let Some(y) = target {
                            let limit =
                                (scroll.content_size.y - scroll.inner_rect.height()).max(0.);
                            scroll.state.offset.y = y.clamp(0., limit);
                            scroll.state.store(ctx, scroll.id);
                            ctx.request_repaint();
                        }
                    });
                });
        }

        resizing_sidebar
    }
}
