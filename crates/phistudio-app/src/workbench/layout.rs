//! Layouts are scoped to one activation and project. Only the host paints and handles input.
use super::*;
use crate::{i18n::tr, workspace_ui::View};
use egui::{Id, Rect, Ui};
use phistudio_plugins::Origin;
use phistudio_sdk::{
    Axis, EditorAction, EditorLayout, EditorPage, LayoutNode, LayoutTarget, NativeView,
};

pub(crate) struct EditorShell {
    owner: Origin,
    editor_id: Option<String>,
    session: u64,
    tree: Arc<EditorLayout>,
    viewport: Option<Rect>,
    jump: Option<Action>,
    sidebar: bool,
}

impl Workbench {
    pub(crate) fn install_editor_layout(
        &mut self,
        owner: Origin,
        layout: Option<Box<EditorLayout>>,
    ) {
        if self
            .plugins
            .layout
            .as_ref()
            .is_some_and(|s| s.owner != owner)
        {
            self.status = "Another plugin controls the editor layout".into();
            return;
        }
        let existed = self.reset_editor_layout();
        if let Some(tree) = layout {
            if !existed {
                self.cancel_layout_input();
            }
            self.plugins.workspace_panel = None;
            self.plugins.layout = Some(EditorShell {
                owner,
                editor_id: None,
                session: self.session,
                tree: tree.into(),
                viewport: None,
                jump: None,
                sidebar: true,
            });
        }
    }

    pub(crate) fn open_custom_editor(&mut self, owner: Origin, id: &str) {
        let Some(layout) = self
            .plugins
            .registry
            .plugins
            .iter()
            .filter(|info| info.origin.as_ref() == Some(&owner))
            .flat_map(|info| &info.contributions)
            .find_map(|c| match c {
                phistudio_sdk::Contribution::Editor {
                    id: key, layout, ..
                } if key == id => Some(layout.clone()),
                _ => None,
            })
        else {
            return;
        };
        self.install_editor_layout(owner.clone(), Some(layout));
        if let Some(shell) = self.plugins.layout.as_mut()
            && shell.owner == owner
        {
            shell.editor_id = Some(id.into());
            self.custom_editor_event(&owner, id, phistudio_sdk::ON_EDITOR_MOUNTED);
        }
    }

    #[cfg(any(target_os = "android", test))]
    pub(crate) fn shell_allows_portrait(&self) -> bool {
        !self.show_projects
            && self
                .plugins
                .layout
                .as_ref()
                .is_some_and(|shell| shell.session == self.session && shell.tree.portrait.is_some())
    }

    pub(crate) fn shell_without_sidebar(&self) -> bool {
        !self.preview.expanded()
            && self.plugins.workspace_panel.is_none()
            && self
                .plugins
                .layout
                .as_ref()
                .is_some_and(|shell| !shell.sidebar)
    }

    fn layout_button(
        &self,
        ui: &mut Ui,
        owner: &Origin,
        button: &phistudio_sdk::LayoutButton,
    ) -> bool {
        if let LayoutTarget::Tool { id } = &button.target {
            ui.selectable_label(
                self.plugin_tool_selected(owner, id),
                self.plugin_caption(owner, &button.title),
            )
            .clicked()
        } else {
            ui.button(self.plugin_caption(owner, &button.title))
                .clicked()
        }
    }
    fn layout_target(&mut self, owner: &Origin, target: &LayoutTarget) {
        if self.modal_open()
            || self
                .plugins
                .runtime
                .as_ref()
                .is_none_or(|runtime| !runtime.is_current(owner))
        {
            return;
        }
        match target {
            LayoutTarget::Tool { id } => {
                let selected = self.plugin_tool_selected(owner, id);
                self.select_plugin_tool(owner, (!selected).then_some(id.as_str()));
            }
            LayoutTarget::Command { id } => {
                self.plugin_command(&owner.plugin, id, serde_json::Value::Null)
            }
            LayoutTarget::Action { action } => self.request_editor_action(action.clone()),
            LayoutTarget::Navigate { page } => {
                self.request_editor_action(EditorAction::Navigate { page: *page })
            }
            LayoutTarget::Save => self.save_action(),
            LayoutTarget::TogglePlayback => self.request_editor_playback(!self.transport.playing),
            LayoutTarget::Reset => {
                self.reset_editor_layout();
            }
        }
    }
    pub(crate) fn layout_shortcut(&mut self, key: &str) -> bool {
        if self.preview.expanded() || self.plugins.workspace_panel.is_some() {
            return false;
        }
        let Some(shell) = self.plugins.layout.as_ref() else {
            return false;
        };
        let Some((_, command)) = shell
            .tree
            .shortcuts
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
        else {
            return false;
        };
        let (plugin, command) = (shell.owner.plugin.clone(), command.clone());
        self.plugin_command(&plugin, &command, serde_json::Value::Null);
        true
    }
    fn cancel_layout_input(&mut self) {
        self.preview.pick = None;
        self.preview.cancel_gesture();
        self.cancel_plugin_editor_action();
        self.cancel_plugin_input();
        self.timeline.cancel_gesture();
        self.transport.scrubbing = false;
        self.timeline.area = Rect::NOTHING;
        self.preview.rect = Rect::NOTHING;
    }

    pub(super) fn reset_editor_layout(&mut self) -> bool {
        let Some(shell) = self.plugins.layout.take() else {
            return false;
        };
        if let Some(id) = shell.editor_id {
            if shell.session == self.session {
                self.custom_editor_event(&shell.owner, &id, phistudio_sdk::ON_EDITOR_UNMOUNTED);
            }
            self.select_plugin_tool(&shell.owner, None);
        }
        self.cancel_layout_input();
        true
    }

    pub(super) fn maintain_editor_layout(&mut self) {
        if self.plugins.layout.as_ref().is_some_and(|s| {
            self.show_projects
                || s.session != self.session
                || self
                    .plugins
                    .runtime
                    .as_ref()
                    .is_none_or(|r| !r.is_current(&s.owner))
        }) {
            self.reset_editor_layout();
        }
    }

    pub(super) fn layout_colors(&self) -> phistudio_core::ThemeColors {
        if !self.preview.expanded()
            && !self.playtest.active()
            && !self.modal_open()
            && let Some(colors) = self.plugins.layout.as_ref().and_then(|s| s.tree.palette)
        {
            return phistudio_core::ThemeColors { colors };
        }
        self.options.theme
    }

    pub(crate) fn navigate_editor(&mut self, page: EditorPage) {
        use EditorPage as P;
        let panel = match page {
            P::Inspector => Panel::Properties,
            P::Line => Panel::Line,
            P::Clipboard => Panel::Clipboard,
            P::Selection => Panel::Selection,
            P::Bpm => Panel::Bpm,
            P::Tools => Panel::Tools,
            P::Edit => Panel::Edit,
            P::Monitor => Panel::Monitor,
            _ => {
                match page {
                    P::Settings => self.windows.settings = true,
                    P::Grid => self.windows.grid = true,
                    P::Help => self.windows.help = true,
                    P::History => self.advanced.history = true,
                    P::AudioGuide => self.audio_guide.show = true,
                    P::MultiLine => self.open_multi_line(),
                    P::Preview | P::FullscreenPreview => {
                        self.open_expanded_preview(page == P::FullscreenPreview)
                    }
                    P::Timeline => {
                        if self.preview.expanded() {
                            self.close_expanded_preview()
                        }
                        self.plugins.workspace_panel = None;
                        self.reset_editor_layout();
                    }
                    P::Sidebar => self.windows.sidebar = !self.windows.sidebar,
                    P::ChartProperties => self.open_chart_properties(),
                    P::Resources => self.open_workspace(View::Resources),
                    P::Patterns => self.open_workspace(View::Patterns),
                    P::Versions => {
                        if let Some(root) = self.current_workspace() {
                            self.open_workspace(View::Versions(root))
                        }
                    }
                    P::Video => self.open_video(),
                    P::Playtest => self.playtest.setup = true,
                    _ => {}
                }
                return;
            }
        };
        if self.plugins.layout.is_some() {
            self.set_floating(panel, true)
        } else {
            self.open_panel(panel)
        }
    }

    pub(super) fn draw_editor_layout(&mut self, ctx: &egui::Context, canceled: bool) -> bool {
        if self.preview.in_workspace || self.plugins.workspace_panel.is_some() {
            return false;
        }
        let Some(shell) = self.plugins.layout.as_ref() else {
            return false;
        };
        let owner = shell.owner.clone();
        let tree = shell.tree.clone();
        let screen = ctx.viewport_rect();
        let portrait = screen.height() > screen.width();
        let root = tree
            .portrait
            .as_ref()
            .filter(|_| portrait)
            .unwrap_or(&tree.root);
        let id = Id::unique((
            "editor-layout",
            &owner.plugin,
            owner.generation,
            &shell.editor_id,
            portrait,
        ));
        if shell.viewport != Some(screen) {
            self.cancel_layout_input();
            if let Some(shell) = &mut self.plugins.layout {
                shell.sidebar = root.contains(NativeView::Sidebar);
                shell.viewport = Some(screen);
            }
        }
        // This escape hatch stays outside the guest tree, even with an empty root.
        let mut reset = false;
        egui::Area::new(egui::Id::unique("editor-layout-restore"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_TOP, [-2., 2.])
            .movable(false)
            .show(ctx, |ui| {
                reset = ui
                    .add_enabled(
                        !self.modal_open(),
                        egui::Button::new(RichText::new("×").size(21.).color(egui::Color32::WHITE))
                            .fill(egui::Color32::BLACK)
                            .min_size(Vec2::splat(32.)),
                    )
                    .on_hover_text(tr("Restore editor layout"))
                    .clicked();
            });
        if reset {
            self.reset_editor_layout();
            ctx.request_repaint();
            return false;
        }
        self.timeline.area = Rect::NOTHING;
        if !self.preview.floating {
            self.preview.rect = Rect::NOTHING;
        }
        ctx.root_ui(|root_ui| {
            egui::CentralPanel::default_margins()
                .frame(Frame::new().fill(base()))
                .show(root_ui, |ui| {
                    let rect = ui.available_rect_before_wrap();
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt(id)
                            .max_rect(rect)
                            .layout(egui::Layout::top_down(Align::Min)),
                    );
                    if self.modal_open() {
                        child.disable()
                    };
                    self.layout_node(&mut child, root, &owner, canceled);
                })
        });
        true
    }

    fn layout_node(&mut self, ui: &mut Ui, node: &LayoutNode, owner: &Origin, canceled: bool) {
        let rect = ui.max_rect();
        if rect.width() < 1. || rect.height() < 1. {
            return;
        }
        let id = ui.scope_id();
        let draw = |app: &mut Self,
                    ui: &mut Ui,
                    index: usize,
                    area: Rect,
                    child: &LayoutNode,
                    enabled: bool| {
            let mut inner = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(index)
                    .max_rect(area)
                    .layout(egui::Layout::top_down(Align::Min)),
            );
            inner.set_clip_rect(area.intersect(ui.clip_rect()));
            if !(enabled && ui.is_enabled()) {
                inner.disable()
            };
            app.layout_node(&mut inner, child, owner, canceled);
        };
        use LayoutNode::*;
        match node {
            Space => {}
            Native { view } => self.layout_native(ui, *view, canceled),
            Surface { id } => self.editor_surface(ui, owner, id),
            Panel { id } => {
                let key = (owner.plugin.clone(), id.clone());
                if !self.plugin_dialog_modal()
                    && let Some(panel) = self.plugins.panels.get_mut(&key)
                    && panel.origin == *owner
                {
                    panel.open = false;
                    self.plugin_page(ui, key);
                }
            }
            Row { children } | Column { children } => {
                let horizontal = matches!(node, Row { .. });
                let length = if horizontal {
                    rect.width()
                } else {
                    rect.height()
                };
                let fixed = children.iter().filter_map(|s| s.size).sum::<f32>();
                let fills = children.iter().filter(|s| s.size.is_none()).count() as f32;
                let scale = ((length - fills * 16.).max(length * 0.5) / fixed.max(1.)).min(1.);
                let share = (length - fixed * scale) / fills.max(1.);
                let mut start = 0.;
                for (i, s) in children.iter().enumerate() {
                    let end = start + s.size.map_or(share, |size| size * scale);
                    draw(
                        self,
                        ui,
                        i,
                        strip(rect, horizontal, start, end),
                        &s.child,
                        true,
                    );
                    start = end;
                }
            }
            Split {
                axis,
                fraction,
                first,
                second,
            } => {
                let hidden = |n: &LayoutNode| {
                    matches!(
                        n,
                        Native {
                            view: NativeView::Sidebar
                        }
                    ) && !self.windows.sidebar
                };
                if hidden(first) {
                    draw(self, ui, 1, rect, second, true);
                    return;
                }
                if hidden(second) {
                    draw(self, ui, 0, rect, first, true);
                    return;
                }
                let horizontal = *axis == Axis::Horizontal;
                let length = if horizontal {
                    rect.width()
                } else {
                    rect.height()
                };
                if length < 32. {
                    return;
                }
                let mut ratio = ui.data_mut(|d| d.get_temp::<f32>(id)).unwrap_or(*fraction);
                let mut center = length * ratio;
                let divider = ui.interact(
                    strip(rect, horizontal, center - 5., center + 5.),
                    id.with("divider"),
                    Sense::drag(),
                );
                if divider.dragged()
                    && let Some(pos) = divider.interact_pointer_pos()
                {
                    let d = pos - rect.min;
                    ratio = ((if horizontal { d.x } else { d.y }) / length).clamp(0.05, 0.95);
                    ui.data_mut(|d| d.insert_temp(id, ratio));
                    center = length * ratio;
                    self.cancel_layout_input();
                }
                ui.painter().rect_filled(
                    strip(rect, horizontal, center - 1., center + 1.),
                    0.,
                    border(),
                );
                draw(
                    self,
                    ui,
                    0,
                    strip(rect, horizontal, 0., center - 5.),
                    first,
                    true,
                );
                draw(
                    self,
                    ui,
                    1,
                    strip(rect, horizontal, center + 5., length),
                    second,
                    true,
                );
            }
            Grid { columns, children } => {
                let size = rect.size()
                    / egui::vec2(*columns as f32, children.len().div_ceil(*columns) as f32);
                for (i, child) in children.iter().enumerate() {
                    let min =
                        rect.min + size * egui::vec2((i % columns) as f32, (i / columns) as f32);
                    draw(self, ui, i, Rect::from_min_size(min, size), child, true);
                }
            }
            Stack { children } => {
                for (i, child) in children.iter().enumerate() {
                    draw(self, ui, i, rect, child, i + 1 == children.len());
                }
            }
            Tabs { pages } => {
                let mut selected = ui
                    .data_mut(|d| d.get_temp::<usize>(id))
                    .unwrap_or(0)
                    .min(pages.len() - 1);
                egui::ScrollArea::horizontal()
                    .id_salt(id)
                    .touch_show_x(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (i, page) in pages.iter().enumerate() {
                                if ui
                                    .selectable_label(
                                        selected == i,
                                        self.plugin_caption(owner, &page.title),
                                    )
                                    .clicked()
                                {
                                    selected = i;
                                    ui.data_mut(|d| d.insert_temp(id, i));
                                    self.cancel_layout_input();
                                }
                            }
                        })
                    });
                draw(
                    self,
                    ui,
                    selected,
                    ui.available_rect_before_wrap(),
                    &pages[selected].child,
                    true,
                );
            }
            Scroll { height, child } => {
                egui::ScrollArea::vertical()
                    .id_salt(id)
                    .touch_show_y(ui, |ui| {
                        let (area, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), *height),
                            Sense::hover(),
                        );
                        draw(self, ui, 0, area, child, true);
                    });
            }
            Floating { title, size, child } => {
                let enabled = ui.is_enabled();
                crate::window::Window::new(self.plugin_caption(owner, title), id.with("window"))
                    .default_size(*size)
                    .show(ui.ctx(), |ui| {
                        let area = ui.available_rect_before_wrap();
                        draw(self, ui, 0, area, child, enabled);
                        ui.allocate_space(area.size());
                    });
            }
            Menu { title, buttons } => {
                ui.painter().rect_filled(rect, 0., panel());
                ui.add_space(4.);
                ui.menu_button(self.plugin_caption(owner, title), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height((ui.ctx().viewport_rect().height() - 72.).max(40.))
                        .touch_show(ui, |ui| {
                            for button in buttons {
                                if self.layout_button(ui, owner, button) {
                                    self.layout_target(owner, &button.target);
                                    ui.close();
                                }
                            }
                        });
                });
            }
            Bar { buttons } => {
                ui.painter().rect_filled(rect, 0., panel());
                ui.add_space(4.);
                egui::ScrollArea::horizontal()
                    .id_salt(id)
                    .touch_show_x(ui, |ui| {
                        ui.horizontal(|ui| {
                            for button in buttons {
                                if self.layout_button(ui, owner, button) {
                                    self.layout_target(owner, &button.target);
                                }
                            }
                        })
                    });
            }
        }
    }
}

fn strip(rect: Rect, horizontal: bool, start: f32, end: f32) -> Rect {
    if horizontal {
        Rect::from_min_max(
            rect.min + egui::vec2(start, 0.),
            egui::pos2(rect.left() + end, rect.bottom()),
        )
    } else {
        Rect::from_min_max(
            rect.min + egui::vec2(0., start),
            egui::pos2(rect.right(), rect.top() + end),
        )
    }
}

impl Workbench {
    fn layout_native(&mut self, ui: &mut Ui, view: NativeView, canceled: bool) {
        use NativeView as V;
        let area = ui.max_rect();
        let ctx = ui.ctx().clone();
        match view {
            V::Timeline => {
                if area.width() < 80. || area.height() < 90. {
                    return;
                }
                self.plugin_timeline(ui, canceled || !ui.is_enabled(), false);
                self.paint_staged_notes(ui);
            }
            V::Preview => {
                let rect = self.preview_rect_in(area);
                let response = ui.allocate_rect(rect, Sense::click());
                let captured =
                    ui.is_enabled() && self.plugin_preview_input(ui, rect, Rect::NOTHING).is_some();
                self.paint_preview(ui, rect);
                if response.clicked() && !captured {
                    self.open_expanded_preview(!self.options.preview_in_workspace);
                }
            }
            V::Sidebar => {
                if !self.windows.sidebar {
                    return;
                }
                let jump = self
                    .plugins
                    .layout
                    .as_mut()
                    .and_then(|shell| shell.jump.take());
                if matches!(jump, Some(Action::Preview | Action::Line(_))) {
                    self.windows.dock.home()
                }
                self.reveal_properties(jump);
                Frame::new()
                    .fill(panel())
                    .inner_margin(8.)
                    .show(ui, |ui| self.sidebar_content(&ctx, ui, jump));
            }
            _ => {
                Frame::new()
                    .fill(panel())
                    .inner_margin(egui::Margin::symmetric(6, 4))
                    .show(ui, |ui| match view {
                        V::Header => self.header_contents(ui),
                        V::Menus => {
                            let dismiss = std::mem::take(&mut self.windows.header_menu)
                                == state::HeaderMenu::Dismiss;
                            ui.horizontal(|ui| self.editor_menus(ui, true, dismiss));
                        }
                        V::Toolbar => {
                            let jump = self.toolbar_contents(ui);
                            if self.shell_without_sidebar() {
                                match jump {
                                    Some(Action::Preview) => self
                                        .open_expanded_preview(!self.options.preview_in_workspace),
                                    Some(Action::Properties) => self.open_panel(Panel::Properties),
                                    Some(Action::Line(_)) => self.open_panel(Panel::Line),
                                    _ => {}
                                }
                            } else if let Some(shell) = self.plugins.layout.as_mut()
                                && jump.is_some()
                            {
                                shell.jump = jump;
                            }
                        }
                        V::Tools => self.tool_strip(ui),
                        V::LineSelector => {
                            self.line_selector(ui);
                        }
                        V::Status => self.status_contents(ui),
                        V::Transport => {
                            ui.horizontal(|ui| {
                                if ui
                                    .button(if self.transport.playing { "Ⅱ" } else { "▶" })
                                    .clicked()
                                {
                                    self.request_editor_playback(!self.transport.playing);
                                }
                                self.seek_bar(ui, ui.available_width().max(32.));
                            });
                        }
                        _ => {
                            let page = match view {
                                V::Inspector => Panel::Properties,
                                V::Line => Panel::Line,
                                V::Selection => Panel::Selection,
                                V::Clipboard => Panel::Clipboard,
                                V::Bpm => Panel::Bpm,
                                V::Edit => Panel::Edit,
                                V::Monitor => Panel::Monitor,
                                _ => return,
                            };
                            egui::ScrollArea::vertical()
                                .id_salt(view as u8)
                                .touch_show_y(ui, |ui| self.panel_content(ui, page));
                        }
                    });
            }
        }
    }
}
