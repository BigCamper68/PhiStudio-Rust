//! VUI-2. Canonical navigation for docked and detached editor panels.
//! Navigation is separate from the chart and its undo history. A page and its
//! floating window share one draft and the same command handlers.
use super::*;
use crate::{creation_defaults_ui::Defaults, i18n::tr};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Panel {
    Properties,
    ShaderLibrary,
    NoiseGenerator,
    Edit,
    Paste,
    Selection,
    Clipboard,
    Participants,
    Tools,
    Plugin,
    Line,
    Monitor,
    Bpm,
    Groups,
    Controls,
    Sounds,
    Notes,
    Lines,
}

#[derive(Default)]
pub(crate) struct Dock {
    stack: Vec<(Panel, bool)>,
    detached: Vec<Panel>,
    pub(super) return_to_preview: bool,
    pub(super) pending_jump: Option<Action>,
    properties_visible: bool,
    pub(super) leave: Option<super::inspector_edits::PendingLeave>,
    pub(super) validation_error: Option<String>,
    pub(super) draft_focus: Option<egui::Id>,
}

impl Dock {
    pub(crate) fn current(&self) -> Option<Panel> {
        self.stack.last().map(|entry| entry.0)
    }
    pub(crate) fn contains(&self, page: Panel) -> bool {
        self.stack.iter().any(|entry| entry.0 == page) || self.detached.contains(&page)
    }
    pub(super) fn pinned(&self) -> bool {
        self.stack.last().is_some_and(|entry| entry.1)
    }
    fn remove(&mut self, page: Panel) {
        self.stack.retain(|entry| entry.0 != page);
    }
    pub(crate) fn discard_inspector_drafts(&mut self) {
        let keep = |p: Panel| !matches!(p, Panel::Groups | Panel::Controls | Panel::Sounds);
        self.stack.retain(|entry| keep(entry.0));
        self.detached.retain(|page| keep(*page));
    }

    pub(super) fn home(&mut self) {
        self.stack.clear();
    }
}

impl Panel {
    fn title(self) -> &'static str {
        match self {
            Self::Properties => "Properties",
            Self::ShaderLibrary => "GLSL library",
            Self::NoiseGenerator => "Noise Field generators",
            Self::Edit => "Edit",
            Self::Paste => "Paste options",
            Self::Selection => "Selection",
            Self::Clipboard => "Clipboard history",
            Self::Participants => "Participants",
            Self::Tools => "Tools",
            Self::Plugin => "Plugins",
            Self::Line => "Line properties",
            Self::Monitor => "Line monitor",
            Self::Bpm => "BPM",
            Self::Groups => "Groups",
            Self::Controls => "Controls",
            Self::Sounds => "Hitsounds",
            Self::Notes => "New note defaults",
            Self::Lines => "New line defaults",
        }
    }
}

impl Workbench {
    pub(crate) fn reset_dedicated_form(&mut self) {
        use crate::advanced_ui::RightMode;
        match self.advanced.right_mode {
            RightMode::Shaders => self.reset_shader_form(),
            RightMode::NoiseFields
                if self.noise.preview_original.is_none() && self.noise.sample_target.is_none() =>
            {
                self.reset_noise_form()
            }
            _ => {}
        }
    }

    pub(crate) fn reveal_grid_selection(&mut self, selected: bool) {
        self.windows.scroll_to_properties = selected;
        if selected {
            self.windows.sidebar = true;
        } else if self.windows.dock.current() == Some(Panel::Properties) {
            self.windows.dock.home();
            self.windows.dock.return_to_preview = true;
        }
    }

    fn dedicated_selection_count(&self) -> usize {
        use crate::advanced_ui::RightMode;
        match self.advanced.right_mode {
            RightMode::Shaders => self.shaders.selection_len(),
            RightMode::NoiseFields => self.noise.selection.len(),
            _ => 0,
        }
    }

    pub(super) fn panel_title(&self, page: Panel) -> &'static str {
        if page != Panel::Properties {
            return page.title();
        }
        if self.dedicated_selection_count() > 1 {
            return "Selection";
        }
        use crate::advanced_ui::RightMode;
        match self.advanced.right_mode {
            RightMode::NoiseFields => "Noise Fields",
            RightMode::Shaders => "Shader properties",
            RightMode::Storyboard
                if self.advanced.story_selected.is_some() || self.selection().is_empty() =>
            {
                "Storyboard"
            }
            _ if self.selection().len() > 1 => "Selection",
            _ if self.events.selected.is_some() => "Event properties",
            _ if self.selected.is_some() => "Note properties",
            _ => "Properties",
        }
    }

    pub(super) fn panel_scroll_key(&self, page: Panel) -> (Panel, &'static str, Option<u8>) {
        (
            page,
            self.panel_title(page),
            match page {
                Panel::Tools => Some(self.tools.page as u8),
                Panel::Properties
                    if self.advanced.right_mode == crate::advanced_ui::RightMode::Shaders =>
                {
                    Some(self.shaders.page_key())
                }
                _ => None,
            },
        )
    }

    pub(crate) fn open_panel(&mut self, page: Panel) {
        if page != Panel::Properties
            && self.windows.dock.current() == Some(Panel::Properties)
            && self.guard_inspector(move |app| app.open_panel(page))
        {
            return;
        }
        if self.shell_without_sidebar() {
            self.set_floating(page, true);
            return;
        }
        self.windows.sidebar = true;
        self.windows.scroll_to_properties = false;
        self.set_floating(page, false);
        let dock = &mut self.windows.dock;
        if dock.current() != Some(page) {
            dock.remove(page);
            dock.stack.push((
                page,
                !matches!(page, Panel::Properties | Panel::ShaderLibrary),
            ));
        }
    }

    pub(crate) fn close_workspace_panels(&mut self) {
        for page in [Panel::ShaderLibrary, Panel::NoiseGenerator] {
            self.windows.dock.remove(page);
            self.set_floating(page, false);
        }
        self.close_shader_source();
        self.close_noise_generator();
    }

    pub(crate) fn retain_dedicated_panels(&mut self) {
        self.windows.scroll_to_properties = false;
        // Edit dispatches to the active workspace. Its note-specific subpages
        // must not be reachable through Back or a detached window.
        self.windows.dock.stack.retain(|(page, _)| {
            matches!(
                page,
                Panel::Properties | Panel::Plugin | Panel::Edit | Panel::Notes | Panel::Lines
            )
        });
        for page in [
            Panel::Paste,
            Panel::Selection,
            Panel::Clipboard,
            Panel::Tools,
        ] {
            self.set_floating(page, false);
        }
    }

    pub(crate) fn toggle_panel(&mut self, page: Panel) {
        if self.windows.sidebar && self.windows.dock.current() == Some(page) {
            self.panel_back();
        } else {
            self.open_panel(page);
        }
    }

    pub(crate) fn panel_escape(&mut self) -> bool {
        if self.windows.dock.current() == Some(Panel::Properties)
            || self.tools.show
            || self.windows.edit
            || self.windows.floating_properties
            || self.windows.settings
            || self.windows.bpm
            || self.windows.line_properties
            || self.windows.creation_defaults.is_some()
            || !self.windows.dock.detached.is_empty()
        {
            return false;
        }
        self.panel_back()
    }
    pub(crate) fn panel_back(&mut self) -> bool {
        if !self.windows.sidebar {
            return false;
        }
        if self.windows.dock.current() == Some(Panel::NoiseGenerator)
            && self.finish_noise_note_pick(None)
        {
            return true;
        }
        if self.windows.dock.current() == Some(Panel::Properties) {
            if self.guard_inspector(|app| {
                app.panel_back();
            }) {
                return true;
            }
            self.reset_dedicated_form();
            self.windows.dock.properties_visible = false;
        }
        self.windows.dock.stack.pop().is_some()
    }

    pub(crate) fn tools_visible(&self) -> bool {
        self.tools.show
            || (self.windows.sidebar && self.windows.dock.current() == Some(Panel::Tools))
    }

    pub(super) fn set_floating(&mut self, page: Panel, visible: bool) {
        match page {
            Panel::Properties => self.windows.floating_properties = visible,
            Panel::Edit => self.windows.edit = visible,
            Panel::Tools => self.tools.show = visible,
            Panel::Line => self.windows.line_properties = visible,
            Panel::Bpm => self.windows.bpm = visible,
            Panel::Monitor => self.advanced.monitor = visible,
            Panel::Plugin => {
                if visible {
                    self.float_plugin_panel();
                }
            }
            Panel::Notes | Panel::Lines => {
                let kind = if page == Panel::Notes {
                    Defaults::Notes
                } else {
                    Defaults::Lines
                };
                if visible || self.windows.creation_defaults == Some(kind) {
                    self.windows.creation_defaults = visible.then_some(kind);
                }
            }
            _ => {
                let detached = &mut self.windows.dock.detached;
                detached.retain(|p| *p != page);
                if visible {
                    detached.push(page);
                }
            }
        }
        if visible {
            self.windows.dock.remove(page);
        }
    }

    pub(crate) fn close_detached_panel(&mut self) -> bool {
        self.windows.dock.detached.pop().is_some()
    }

    pub(super) fn dock_header(&mut self, ui: &mut egui::Ui, page: Panel) {
        let pinned = self.windows.dock.pinned();
        let band =
            egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 34.));
        ui.painter()
            .rect_filled(band, 3., crate::theme::title_fill());
        ui.horizontal(|ui| {
            let side = ui.available_width().min(138.) / 4.;
            let button = |ui: &mut egui::Ui, label: &str, hint: &str, active: bool| {
                ui.add_sized(
                    [side, 34.],
                    egui::Button::new(RichText::new(label).color(if active {
                        accent()
                    } else {
                        text()
                    }))
                    .frame_when_inactive(false)
                    .wrap_mode(egui::TextWrapMode::Extend),
                )
                .on_hover_text(tr(hint))
                .clicked()
            };
            let pinnable = page != Panel::Properties;
            let controls = if pinnable { 3. } else { 2. };
            let room = ui.available_width() - controls * (side + ui.spacing().item_spacing.x);
            if button(ui, "‹", "Back", false) {
                self.panel_back();
            }
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(room.max(1.), 34.), egui::Sense::hover());
            let title = tr(self.panel_title(page));
            let galley = rows::single_line(
                ui,
                &title,
                rect.width(),
                egui::TextStyle::Button.resolve(ui.style()),
                text(),
            );
            ui.painter_at(rect).galley(
                rect.center() - galley.size() * 0.5,
                galley,
                egui::Color32::WHITE,
            );
            response.on_hover_text(title);
            if pinnable {
                let pin = ui
                    .add_sized(
                        [side, 34.],
                        egui::Button::new("").frame_when_inactive(pinned),
                    )
                    .on_hover_text(tr(if pinned { "Unpin panel" } else { "Pin panel" }));
                let c = pin.rect.center();
                let p = |x, y| c + egui::vec2(x, y);
                let color = if pinned { accent() } else { muted() };
                let stroke = egui::Stroke::new(1.5_f32, color);
                let outline = vec![
                    p(-5., -7.),
                    p(5., -7.),
                    p(3., -4.),
                    p(3., 0.),
                    p(6., 3.),
                    p(-6., 3.),
                    p(-3., 0.),
                    p(-3., -4.),
                ];
                if pinned {
                    // Fill the cap, stem and base using the same vertices as the outline.
                    let mut mesh = egui::Mesh::default();
                    for &point in &outline {
                        mesh.colored_vertex(point, color);
                    }
                    for [a, b, d, e] in [[0, 1, 2, 7], [7, 2, 3, 6], [6, 3, 4, 5]] {
                        mesh.add_triangle(a, b, d);
                        mesh.add_triangle(a, d, e);
                    }
                    ui.painter().add(mesh);
                }
                ui.painter().add(egui::Shape::closed_line(outline, stroke));
                ui.painter().line_segment([p(0., 3.), p(0., 8.)], stroke);
                if pin.clicked()
                    && let Some(entry) = self.windows.dock.stack.last_mut()
                {
                    entry.1 = !pinned;
                }
            }
            if button(ui, "↗", "Open in window", false) {
                self.set_floating(page, true);
            }
        });
    }

    pub(super) fn panel_content(&mut self, ui: &mut egui::Ui, page: Panel) {
        ui.spacing_mut().text_edit_width = (ui.available_width() - 16.).max(40.);
        ui.spacing_mut().combo_width = ui.available_width().min(180.);
        ui.spacing_mut().slider_width = (ui.available_width() - 74.).clamp(38., 150.);
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        let region = match page {
            Panel::Properties => "editor.inspector",
            Panel::Edit => "editor.edit",
            Panel::Paste => "editor.paste",
            Panel::Selection => "editor.selection",
            Panel::Clipboard => "editor.clipboard",
            Panel::Line => "editor.line",
            Panel::Monitor => "editor.monitor",
            Panel::Bpm => "editor.bpm",
            Panel::Groups => "editor.groups",
            Panel::Controls => "editor.controls",
            Panel::Sounds => "editor.sounds",
            Panel::Notes => "editor.notes",
            Panel::Lines => "editor.lines",
            _ => return self.panel_body(ui, page),
        };
        self.ui_region(ui, region, |app, ui, id| {
            if id == "editor.inspector.plugins" {
                app.plugin_panels(ui, phistudio_sdk::PanelLocation::Inspector);
            } else {
                app.panel_body(ui, page);
            }
        });
    }

    fn panel_body(&mut self, ui: &mut egui::Ui, page: Panel) {
        match page {
            Panel::Properties => {
                use crate::advanced_ui::RightMode;
                self.object_credit(ui);
                let count = self.dedicated_selection_count();
                if count > 1 {
                    ui.strong(format!("{} · {count}", tr("Selection properties")));
                    self.edit_actions(ui);
                } else if self.advanced.right_mode == RightMode::NoiseFields {
                    self.noise_properties(ui)
                } else if self.advanced.right_mode == RightMode::Shaders {
                    self.shader_properties(ui)
                } else if self.advanced.story_selected.is_some()
                    || (self.advanced.right_mode == RightMode::Storyboard
                        && self.selection().is_empty())
                {
                    self.story_properties(ui)
                } else if self.selection().len() > 1 {
                    self.selection_properties(ui)
                } else if self.events.selected.is_some() {
                    self.event_properties(ui)
                } else {
                    self.properties(ui)
                }
            }
            Panel::ShaderLibrary => self.shader_library_ui(ui),
            Panel::NoiseGenerator => self.noise_generator_ui(ui),
            Panel::Edit => self.edit_actions(ui),
            Panel::Paste => self.paste_actions(ui),
            Panel::Selection => self.selection_tools_ui(ui),
            Panel::Clipboard => self.clipboard_history_ui(ui),
            Panel::Participants => self.participants_panel(ui),
            Panel::Tools => self.tools_content(ui),
            Panel::Plugin => self.docked_plugin_ui(ui),
            Panel::Line => self.line_properties_ui(ui),
            Panel::Monitor => self.monitor_ui(ui),
            Panel::Bpm => self.bpm_ui(ui),
            Panel::Groups => self.groups_ui(ui),
            Panel::Controls => self.controls_ui(ui),
            Panel::Sounds => self.sounds_ui(ui),
            Panel::Notes => self.new_note_defaults_ui(ui),
            Panel::Lines => crate::creation_defaults_ui::line_defaults_controls(
                ui,
                &mut self.options.new_line_defaults,
            ),
        }
    }

    pub(super) fn panel_windows(&mut self, ctx: &egui::Context) {
        if !self.tools_visible() {
            self.tools.nav_context = None;
        }
        if self.show_projects {
            return;
        }
        let mut pages = self.windows.dock.detached.clone();
        for (page, visible) in [
            (Panel::Properties, self.windows.floating_properties),
            (Panel::Bpm, self.windows.bpm),
            (Panel::Line, self.windows.line_properties),
            (Panel::Edit, self.windows.edit),
            (Panel::Tools, self.tools.show),
            (Panel::Monitor, self.advanced.monitor),
            (
                Panel::Notes,
                self.windows.creation_defaults == Some(Defaults::Notes),
            ),
            (
                Panel::Lines,
                self.windows.creation_defaults == Some(Defaults::Lines),
            ),
        ] {
            if visible {
                pages.push(page);
            }
        }
        for page in pages {
            self.windows.dock.remove(page);
            self.panel_window(ctx, page);
        }
        // Check after all dock/float transitions so moving the same panel keeps its draft.
        let line_visible = self.windows.line_properties
            || (self.windows.sidebar && self.windows.dock.current() == Some(Panel::Line));
        if !line_visible {
            self.line_draft = None;
        }
        let visible = self.windows.floating_properties
            || (self.windows.sidebar && self.windows.dock.current() == Some(Panel::Properties));
        if self.windows.dock.properties_visible && !visible && !self.inspector_dirty() {
            self.reset_dedicated_form();
        }
        self.windows.dock.properties_visible = visible;
    }

    fn panel_window(&mut self, ctx: &egui::Context, page: Panel) {
        let mut open = true;
        let mut dock = false;
        let screen = ctx.viewport_rect();
        let max = egui::vec2(
            (screen.width() - 32.).max(140.),
            (screen.height() - 16.).max(80.),
        );
        let (id, width): (&str, f32) = match page {
            Panel::Properties => ("floating-properties", 280.),
            Panel::Edit => ("edit-actions", 290.),
            Panel::Tools => ("authoring-tools", 430.),
            Panel::Line => ("Judge line properties", 520.),
            Panel::Bpm => ("BPM timeline", 330.),
            _ => (page.title(), 420.),
        };
        crate::i18n::window(self.panel_title(page))
            .id(egui::Id::unique(id))
            .open(&mut open)
            .default_width(width.min(max.x))
            .default_height(max.y.min(460.))
            .default_pos([48., 52.])
            .min_width(140.)
            .resize(|r| r.max_size(max))
            .show(ctx, |ui| {
                if self.modal_open() {
                    ui.disable()
                };
                dock = !self.shell_without_sidebar() && rows::row(ui, "Dock in sidebar").clicked();
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt(("panel-window", self.panel_scroll_key(page)))
                    .min_scrolled_height(0.)
                    .max_height(ui.available_height())
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
                if page == Panel::Properties
                    && std::mem::take(&mut self.windows.scroll_to_properties)
                {
                    scroll = scroll.vertical_scroll_offset(0.);
                }
                self.scroll_panel(ui, page, scroll);
            });
        if dock {
            self.open_panel(page);
        } else if !open {
            if page == Panel::Properties
                && self.guard_inspector(move |app| app.set_floating(page, false))
            {
                return;
            }
            self.set_floating(page, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedicated_workspaces_retain_shared_pages_and_sidebar_visibility() {
        let mut app = Workbench::new(ChartDocument::empty("Inspector", 120.).unwrap(), None);
        for page in [
            None,
            Some(Panel::Properties),
            Some(Panel::Notes),
            Some(Panel::Lines),
            Some(Panel::Edit),
        ] {
            if let Some(page) = page {
                app.open_panel(page);
            }
            for visible in [true, false] {
                app.windows.sidebar = visible;
                app.windows.scroll_to_properties = true;
                app.retain_dedicated_panels();
                assert_eq!(app.windows.dock.current(), page);
                assert_eq!(app.windows.sidebar, visible);
                assert!(!app.windows.scroll_to_properties);
            }
        }
    }

    #[test]
    fn changing_workspaces_clears_note_edit_routes_and_detached_paste() {
        let mut app = Workbench::new(ChartDocument::empty("Inspector", 120.).unwrap(), None);
        app.open_panel(Panel::Edit);
        app.open_panel(Panel::Paste);
        app.set_floating(Panel::Paste, true);
        app.open_panel(Panel::Selection);
        app.advanced.right_mode = crate::advanced_ui::RightMode::Shaders;
        app.retain_dedicated_panels();
        assert_eq!(app.windows.dock.current(), Some(Panel::Edit));
        assert!(app.panel_back());
        assert_eq!(app.windows.dock.current(), None);
        assert!(!app.close_detached_panel());
    }
}
