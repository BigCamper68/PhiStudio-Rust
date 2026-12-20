//! Draw the composed semantic tree with the same native handlers as the stock editor.
use super::*;
use crate::i18n::tr;
use egui::{Color32, Ui};
use phistudio_sdk::{Axis, UiContent, UiNode, UiStyle, UiTree};

fn color([r, g, b, a]: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

impl Workbench {
    pub(super) fn ui_overlays(&mut self, ctx: &egui::Context) {
        if self.modal_open() || self.preview.expanded() || self.plugins.workspace_panel.is_some() {
            return;
        }
        let tree = self.plugins.composition.tree.clone();
        let screen = ctx.screen_rect();
        for node in &tree.children["editor.overlay"] {
            let UiContent::Overlay { position, width } = node.content else {
                continue;
            };
            if node.style.hidden == Some(true) {
                continue;
            }
            let width = width.min(screen.width());
            let start = screen.min
                + Vec2::new(
                    (screen.width() - width) * position[0],
                    (screen.height() - 40.).max(0.) * position[1],
                );
            egui::Area::new(egui::Id::new(("plugin-overlay", &node.id)))
                .default_pos(start)
                .movable(true)
                .constrain(true)
                .show(ctx, |ui| {
                    ui.set_enabled(node.style.disabled != Some(true));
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
            let style = &node.style;
            if style.hidden == Some(true) {
                continue;
            }
            // Leave native layout, IDs and touch regions untouched on the common path.
            if node.owner.is_none() && style == &UiStyle::default() {
                if matches!(node.content, UiContent::Section) {
                    section(self, ui, &node.id);
                } else {
                    self.ui_leaf(ui, node, tree, menu);
                }
                continue;
            }
            let response = ui.push_id(("ui-node", &node.id), |ui| {
                ui.set_enabled(!self.modal_open() && style.disabled != Some(true));
                if let Some(size) = style.min_size {
                    ui.spacing_mut().interact_size = size.into();
                    ui.set_min_size(size.into());
                }
                if let Some(gap) = style.spacing {
                    ui.spacing_mut().item_spacing = Vec2::splat(gap);
                }
                if let Some(size) = style.font_size {
                    ui.style_mut().override_font_id = Some(egui::FontId::proportional(size));
                }
                if let Some(rgba) = style.color {
                    ui.visuals_mut().override_text_color = Some(color(rgba));
                }
                let draw = |ui: &mut Ui| {
                    if matches!(node.content, UiContent::Section) {
                        section(self, ui, &node.id);
                    } else {
                        self.ui_leaf(ui, node, tree, menu);
                    }
                };
                if let Some(rgba) = style.background {
                    ui.visuals_mut().widgets.inactive.bg_fill = color(rgba);
                    Frame::none().fill(color(rgba)).show(ui, draw);
                } else {
                    let mut draw = draw;
                    draw(ui);
                }
            });
            if let Some(tip) = &style.tooltip {
                response.response.on_hover_text(tr(tip));
            }
        }
    }

    fn ui_leaf(&mut self, ui: &mut Ui, node: &UiNode, tree: &UiTree, menu: bool) {
        let title = node.style.title.as_deref();
        let owner = node.owner.as_deref().unwrap_or_default();
        match &node.content {
            UiContent::Native { control } => {
                let Some((parent, key)) = control.rsplit_once('.') else {
                    return;
                };
                match parent {
                    "editor.toolbar" => {
                        self.toolbar_control(ui, key, title, node.style.color.map(color), menu)
                    }
                    "editor.header" => self.header_control(ui, key, title, menu),
                    "editor.file" => self.file_control(ui, key, title, menu),
                    "editor.windows" => self.windows_control(ui, key, title, menu),
                    "editor.sidebar" => self.sidebar_control(ui, key, title, menu),
                    _ => {}
                }
            }
            UiContent::Button {
                title: label,
                target,
            } => self.plugin_tree_button(ui, owner, title.unwrap_or(label), target, menu),
            UiContent::Panel { id } => {
                self.plugin_page(ui, (owner.into(), id.clone()));
            }
            UiContent::Label { text } => {
                ui.label(tr(title.unwrap_or(text)));
            }
            UiContent::Group { axis } => {
                let draw =
                    |ui: &mut Ui| self.ui_children(ui, tree, &node.id, menu, &mut |_, _, _| {});
                match axis {
                    Axis::Horizontal => {
                        ui.horizontal_wrapped(draw);
                    }
                    Axis::Vertical => {
                        ui.vertical(draw);
                    }
                }
            }
            UiContent::Menu { title: label } => {
                ui.menu_button(tr(title.unwrap_or(label)), |ui| {
                    self.ui_children(ui, tree, &node.id, true, &mut |_, _, _| {});
                });
            }
            UiContent::Separator => {
                ui.separator();
            }
            UiContent::Space { points } => ui.add_space(*points),
            UiContent::Section | UiContent::Overlay { .. } => {}
        }
    }

    fn toolbar_control(
        &mut self,
        ui: &mut Ui,
        key: &str,
        title: Option<&str>,
        tint: Option<Color32>,
        menu: bool,
    ) {
        let noise = self.advanced.right_mode == crate::advanced_ui::RightMode::NoiseFields;
        let shaders = self.advanced.right_mode.dedicated();
        let mut clicked = false;
        match key {
            "grid" => {
                clicked = ui.button(tr(title.unwrap_or("Grid"))).clicked();
                if clicked {
                    self.windows.grid = !self.windows.grid;
                }
            }
            "edit" => {
                clicked = ui.button(tr(title.unwrap_or("Edit"))).clicked();
                if clicked {
                    self.toggle_panel(Panel::Edit);
                }
            }
            "tools" if noise => self.noise_toolbar(ui),
            "tools" if shaders => self.shader_toolbar(ui),
            "tools" => {
                clicked = ui.button(tr(title.unwrap_or("Tools"))).clicked();
                if clicked {
                    self.toggle_panel(Panel::Tools);
                }
            }
            "add" => {
                clicked = ui
                    .selectable_label(self.tools.additive, tr(title.unwrap_or("Add")))
                    .on_hover_text(tr(
                        "Add or remove objects by tapping; hold Shift on desktop",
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
                let color = tint.unwrap_or(default_color);
                let response = ui.add_enabled(
                    shaders || tool != Tool::Event || self.events.layer < 4,
                    egui::SelectableLabel::new(
                        selected,
                        RichText::new(tr(title.unwrap_or(label))).color(color),
                    ),
                );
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
            ui.close_menu();
        }
    }
}
