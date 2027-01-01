//! Draw the composed semantic tree with the same native handlers as the stock editor.
use super::*;
use crate::i18n::tr;
use egui::{Color32, Ui};
use phistudio_sdk::{Axis, Presentation, UiContent, UiNode, UiStyle, UiTree};

mod face;
mod groups;
pub(super) mod icons;
pub(crate) use face::Face;
fn color([r, g, b, a]: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

impl Workbench {
    pub(super) fn ui_overlays(&mut self, ctx: &egui::Context) {
        if self.modal_open() || self.preview.expanded() || self.plugins.workspace_panel.is_some() {
            return;
        }
        let tree = self.plugins.composition.tree.clone();
        let screen = ctx.viewport_rect();
        for node in &tree.children["editor.overlay"] {
            let UiContent::Overlay { position, width } = node.content else {
                continue;
            };
            if !self.node_visible(&node.style, screen.size()) {
                continue;
            }
            let width = width.min(screen.width());
            let start = screen.min
                + Vec2::new(
                    (screen.width() - width) * position[0],
                    (screen.height() - 40.).max(0.) * position[1],
                );
            let overlay = egui::Area::new(egui::Id::unique(("plugin-overlay", &node.id)))
                .default_pos(start)
                .movable(true)
                .constrain(true)
                .show(ctx, |ui| {
                    if !(self.node_enabled(&node.style, screen.size())) {
                        ui.disable()
                    };
                    ui.set_max_width(width);
                    let mut frame = Frame::window(ui.style());
                    if let Some(bg) = node.style.background {
                        frame.fill = color(bg);
                    }
                    frame.show(ui, |ui| {
                        ui.set_width((width - 16.).max(24.));
                        if let Some(title) = &node.style.title {
                            ui.strong(tr(title));
                        }
                        egui::ScrollArea::vertical()
                            .max_height((screen.height() - 64.).max(40.))
                            .touch_show_y(ui, |ui| {
                                self.ui_children(ui, &tree, &node.id, false, &mut |_, _, _| {});
                            });
                    });
                });
            self.plugins.composition.record(
                "editor.overlay",
                &node.id,
                overlay.response.rect.intersect(screen),
                overlay.response.enabled(),
            );
        }
    }

    pub(crate) fn ui_section_title(&self, id: &str, fallback: &str) -> String {
        tr(self
            .plugins
            .composition
            .tree
            .get(id)
            .and_then(|n| n.style.title.as_deref())
            .unwrap_or(fallback))
    }

    pub(crate) fn ui_region(
        &mut self,
        ui: &mut Ui,
        region: &str,
        mut section: impl FnMut(&mut Self, &mut Ui, &str),
    ) {
        let tree = self.plugins.composition.tree.clone();
        let menu = matches!(region, "editor.file" | "editor.windows");
        self.ui_children(ui, &tree, region, menu, &mut section);
    }

    fn ui_children(
        &mut self,
        ui: &mut Ui,
        tree: &UiTree,
        parent: &str,
        menu: bool,
        section: &mut dyn FnMut(&mut Self, &mut Ui, &str),
    ) {
        let Some(nodes) = tree.children.get(parent) else {
            return;
        };
        for node in nodes {
            self.ui_child(ui, tree, parent, node, menu, section);
        }
    }

    pub(super) fn ui_child(
        &mut self,
        ui: &mut Ui,
        tree: &UiTree,
        parent: &str,
        node: &UiNode,
        menu: bool,
        section: &mut dyn FnMut(&mut Self, &mut Ui, &str),
    ) {
        let style = &node.style;
        if !self.node_visible(style, ui.ctx().viewport_rect().size()) {
            return;
        }
        let sidebar = parent == "editor.sidebar"
            || (parent.starts_with("plugin:") && ui.layout().main_dir().is_vertical());
        let face = Face::new(node, sidebar && !menu);
        // Leave native layout, IDs and touch regions untouched on the common path.
        if node.owner.is_none() && style == &UiStyle::default() {
            let start = ui.cursor();
            if matches!(node.content, UiContent::Section) {
                section(self, ui, &node.id);
            } else {
                self.ui_leaf(ui, node, tree, menu, face, 1.);
            }
            let end = ui.cursor();
            let mut rect = ui.min_rect();
            let gap = ui.spacing().item_spacing;
            match ui.layout().main_dir() {
                egui::Direction::TopDown => {
                    rect.min.y = start.top();
                    rect.max.y = end.top() - gap.y;
                }
                egui::Direction::BottomUp => {
                    rect.max.y = start.bottom();
                    rect.min.y = end.bottom() + gap.y;
                }
                egui::Direction::LeftToRight => {
                    rect.min.x = start.left();
                    rect.max.x = end.left() - gap.x;
                    rect.min.y = start.top();
                    rect.max.y = end.bottom();
                }
                egui::Direction::RightToLeft => {
                    rect.max.x = start.right();
                    rect.min.x = end.right() + gap.x;
                    rect.min.y = start.top();
                    rect.max.y = end.bottom();
                }
            }
            self.plugins.composition.record(
                parent,
                &node.id,
                rect.intersect(ui.clip_rect()),
                ui.is_enabled(),
            );
            return;
        }
        let enabled = self.node_enabled(style, ui.ctx().viewport_rect().size());
        let response = ui.push_id(("ui-node", &node.id), |ui| {
            if !((!self.modal_open() || matches!(node.content, UiContent::Section)) && enabled) {
                ui.disable()
            };
            if let Some(group) = &style.drag_group {
                self.plugins.composition.handle(ui, &node.id, group);
            }
            let alpha = decorate(ui, style);
            if let Some(texture) = style
                .icon
                .as_ref()
                .and_then(|key| self.plugins.composition.icons.get(key))
            {
                ui.add(
                    egui::Image::new(texture)
                        .fit_to_exact_size(Vec2::splat(ui.spacing().interact_size.y))
                        .tint(Color32::WHITE.linear_multiply(alpha)),
                );
            }
            if let Some(size) = style.min_size {
                ui.spacing_mut().interact_size = size.into();
                ui.set_min_size(size.into());
            }
            if let Some(gap) = style.spacing {
                ui.spacing_mut().item_spacing = Vec2::splat(gap);
            }
            let draw = |ui: &mut Ui| {
                if matches!(node.content, UiContent::Section) {
                    section(self, ui, &node.id);
                } else {
                    self.ui_leaf(ui, node, tree, menu, face, alpha);
                }
            };
            if style.background.is_some() || style.margin.is_some() {
                let rgba = style.background.unwrap_or([0; 4]);
                Frame::new()
                    .outer_margin(style.margin.unwrap_or_default())
                    .corner_radius(style.rounding.unwrap_or_default())
                    .fill(color(rgba).linear_multiply(alpha))
                    .show(ui, draw);
            } else {
                let mut draw = draw;
                draw(ui);
            }
            if style.animation.is_some() {
                let rect = ui.min_rect();
                let id = ui.scope_id().with("last-rect");
                ui.data_mut(|d| d.insert_temp(id, rect));
            }
        });
        self.plugins.composition.record(
            parent,
            &node.id,
            response.response.rect.intersect(ui.clip_rect()),
            response.response.enabled() && enabled,
        );
        if let Some(tip) = &style.tooltip {
            response
                .response
                .on_hover_text(self.tree_caption(node.owner.as_deref().unwrap_or_default(), tip));
        }
    }

    fn ui_leaf(
        &mut self,
        ui: &mut Ui,
        node: &UiNode,
        tree: &UiTree,
        menu: bool,
        face: Face,
        alpha: f32,
    ) {
        let title = node.style.title.as_deref();
        let owner = node.owner.as_deref().unwrap_or_default();

        match &node.content {
            UiContent::Macro {
                title: label,
                gestures,
            } => {
                let response = face.draw(
                    ui,
                    self.tree_caption(owner, title.unwrap_or(label)),
                    !self.modal_open(),
                    false,
                );
                if self.macro_input(&response, &node.id, gestures) && menu {
                    ui.close();
                }
            }
            UiContent::Native { control } => {
                let Some((parent, key)) = control.rsplit_once('.') else {
                    return;
                };
                match parent {
                    "editor.toolbar" => self.toolbar_control(ui, key, title, face, menu, alpha),
                    "editor.header" => self.header_control(ui, key, title, menu, face),
                    "editor.file" => self.file_control(ui, key, title, menu, face),
                    "editor.windows" => self.windows_control(ui, key, title, menu, face),
                    "editor.sidebar" => self.sidebar_control(ui, key, title, menu, face),
                    _ => {}
                }
            }
            UiContent::Button {
                title: label,
                target,
            } => self.plugin_tree_button(ui, owner, title.unwrap_or(label), target, menu, face),
            UiContent::Panel { id } => {
                self.plugin_page(ui, (owner.into(), id.clone()));
            }
            UiContent::Label { text } => {
                ui.label(self.tree_caption(owner, title.unwrap_or(text)));
            }
            UiContent::Group { axis } => {
                self.group(ui, tree, node, menu, *axis);
            }
            UiContent::Menu { title: label } => {
                crate::scroll::menu(
                    ui,
                    self.tree_caption(owner, title.unwrap_or(label)),
                    200.,
                    egui::PopupCloseBehavior::CloseOnClick,
                    |ui| {
                        self.ui_children(ui, tree, &node.id, true, &mut |_, _, _| {});
                    },
                );
            }
            UiContent::Separator => {
                ui.separator();
            }
            UiContent::Space { points } => ui.add_space(*points),
            UiContent::Section | UiContent::Overlay { .. } => {}
        }
    }

    fn tree_caption(&self, owner: &str, text: &str) -> String {
        self.plugins
            .registry
            .plugins
            .iter()
            .find(|p| p.manifest.id == owner)
            .and_then(|p| p.origin.as_ref())
            .map_or_else(|| tr(text), |origin| self.plugin_caption(origin, text))
    }

    fn toolbar_control(
        &mut self,
        ui: &mut Ui,
        key: &str,
        title: Option<&str>,
        face: Face,
        menu: bool,
        alpha: f32,
    ) {
        let noise = self.advanced.right_mode == crate::advanced_ui::RightMode::NoiseFields;
        let shaders = self.advanced.right_mode.dedicated();
        let mut clicked = false;
        let command = |ui: &mut Ui, fallback: &str, active: bool| {
            face.select(ui, tr(title.unwrap_or(fallback)), true, active)
        };
        match key {
            "grid" => {
                clicked = command(ui, "Grid", self.windows.grid).clicked();
                if clicked {
                    self.windows.grid = !self.windows.grid;
                }
            }
            "edit" => {
                clicked = command(
                    ui,
                    "Edit",
                    self.windows.edit
                        || (self.windows.sidebar
                            && self.windows.dock.current() == Some(Panel::Edit)),
                )
                .clicked();
                if clicked {
                    self.toggle_panel(Panel::Edit);
                }
            }
            "tools" if noise => self.noise_toolbar(ui, face, title),
            "tools" if shaders => self.shader_toolbar(ui, face, title),
            "tools" => {
                clicked = command(ui, "Tools", self.tools_visible()).clicked();
                if clicked {
                    self.toggle_panel(Panel::Tools);
                }
            }
            "add" => {
                clicked = face
                    .select(
                        ui,
                        tr(title.unwrap_or(if self.tools.additive {
                            "Multi-select · On"
                        } else {
                            "Multi-select"
                        })),
                        true,
                        self.tools.additive,
                    )
                    .on_hover_text(tr(
                        "Tap to add or remove objects. Shift or Ctrl also works on desktop.",
                    ))
                    .clicked();
                if clicked {
                    self.tools.additive = !self.tools.additive;
                }
            }
            _ => {
                let (tool, label, default_color) = match key {
                    "select" => (Tool::Select, "Select", text()),
                    "tap" => (Tool::Place(NoteKind::Tap), "Tap", tap()),
                    "hold" => (Tool::Place(NoteKind::Hold), "Hold", hold()),
                    "flick" => (Tool::Place(NoteKind::Flick), "Flick", flick()),
                    "drag" => (Tool::Place(NoteKind::Drag), "Drag", drag()),
                    "event" => (
                        Tool::Event,
                        if noise {
                            self.noise_placement_label()
                        } else if shaders {
                            self.shader_placement_label()
                        } else {
                            "+ Event"
                        },
                        accent(),
                    ),
                    "box" => (Tool::BoxSelect, "Box", text()),
                    "erase" => (Tool::Erase, "Erase", flick()),
                    _ => return,
                };
                if (shaders && matches!(tool, Tool::Place(_)))
                    || (self.preview.placement.enabled && tool == Tool::Event)
                {
                    return;
                }
                let selected = self.timeline.tool == tool && !self.plugin_tool_active();
                // The global text override belongs to the theme. Only an explicit
                // node tint replaces a tool's semantic color.
                let color = face.tint.unwrap_or(default_color).linear_multiply(alpha);
                let enabled = shaders || tool != Tool::Event || self.events.layer < 4;
                let stock = face.stock() && !menu;
                let response = if stock
                    && self.options.toolbar_note_textures
                    && let Tool::Place(kind) = tool
                    && let Some(skin) = self.skin.as_ref()
                {
                    let caption = tr(label);
                    let response = ui.add_enabled(enabled, |ui: &mut Ui| {
                        icons::note_button(ui, kind, skin, selected, &caption)
                    });
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::Button,
                            ui.is_enabled() && enabled,
                            selected,
                            &caption,
                        )
                    });
                    response
                } else if stock
                    && matches!(tool, Tool::BoxSelect | Tool::Erase)
                    && ui.ctx().viewport_rect().width() >= 960.
                {
                    let icon = icons::tool_icon(tool == Tool::Erase, color);
                    let text = RichText::new(tr(label)).color(color);
                    ui.add_enabled(enabled, egui::Button::selectable(selected, (icon, text)))
                } else {
                    Face {
                        tint: Some(color),
                        ..face
                    }
                    .select(ui, tr(title.unwrap_or(label)), enabled, selected)
                };
                let response = if stock {
                    response.on_hover_text(self.shortcut_hint(label))
                } else {
                    response
                };
                if selected {
                    let bar = response.rect.shrink2(egui::vec2(6., 2.));
                    ui.painter().line_segment(
                        [bar.left_bottom(), bar.right_bottom()],
                        egui::Stroke::new(2_f32, color),
                    );
                }
                clicked = response.clicked();
                if clicked {
                    self.set_tool(tool);
                }
            }
        }
        if menu && clicked {
            ui.close();
        }
    }
}

fn decorate(ui: &mut Ui, style: &UiStyle) -> f32 {
    use phistudio_sdk::UiAnimation;
    if let Some(padding) = style.padding {
        ui.spacing_mut().button_padding = padding.into();
    }
    if style.font_size.is_some() || style.font.is_some() {
        let family = style
            .font
            .as_ref()
            .map(|name| egui::FontFamily::Name(name.clone().into()))
            .filter(|f| ui.ctx().fonts_mut(|fonts| fonts.families().contains(f)))
            .unwrap_or(egui::FontFamily::Proportional);
        ui.style_mut().override_font_id = Some(egui::FontId::new(
            style
                .font_size
                .unwrap_or_else(|| ui.text_style_height(&egui::TextStyle::Body)),
            family,
        ));
    }
    let id = ui.scope_id().with("last-rect");
    let last = ui.data_mut(|d| d.get_temp::<egui::Rect>(id));
    let alpha = style.opacity.unwrap_or(1.)
        * match style.animation {
            Some(UiAnimation::Pulse { seconds, minimum }) => {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(32));
                let t = ui.input(|i| i.time) / seconds as f64;
                minimum + (1. - minimum) * (0.5 + 0.5 * (t * std::f64::consts::TAU).cos() as f32)
            }
            Some(UiAnimation::Hover { seconds, idle }) => {
                let hovered = last.is_some_and(|r| ui.rect_contains_pointer(r));
                idle + (1. - idle) * ui.ctx().animate_bool_with_time(id, hovered, seconds)
            }
            None => 1.,
        };
    if style.color.is_some() || alpha != 1. {
        ui.visuals_mut().override_text_color = Some(
            style
                .color
                .map(color)
                .unwrap_or_else(|| ui.visuals().text_color())
                .linear_multiply(alpha),
        );
    }
    let widgets = &mut ui.visuals_mut().widgets;
    if let Some(bg) = style.background {
        widgets.inactive.weak_bg_fill = color(bg);
    }
    if let Some(bg) = style.pressed {
        widgets.active.weak_bg_fill = color(bg);
    }
    for w in [
        &mut widgets.active,
        &mut widgets.inactive,
        &mut widgets.open,
        &mut widgets.hovered,
        &mut widgets.noninteractive,
    ] {
        if let Some(r) = style.rounding {
            w.corner_radius = r.into();
        }
        w.bg_fill = w.bg_fill.linear_multiply(alpha);
        w.weak_bg_fill = w.weak_bg_fill.linear_multiply(alpha);
        w.bg_stroke.color = w.bg_stroke.color.linear_multiply(alpha);
        w.fg_stroke.color = w.fg_stroke.color.linear_multiply(alpha);
    }
    alpha
}
