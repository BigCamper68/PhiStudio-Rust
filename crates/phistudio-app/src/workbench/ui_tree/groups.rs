use super::*;
use phistudio_sdk::GroupLayout::*;

impl Workbench {
    pub(super) fn group(
        &mut self,
        ui: &mut Ui,
        tree: &UiTree,
        node: &UiNode,
        menu: bool,
        axis: Axis,
    ) {
        let Some(children) = tree.children.get(&node.id) else {
            return;
        };
        let owner = node.owner.as_deref().unwrap_or_default();
        let title = self.tree_caption(owner, node.style.title.as_deref().unwrap_or("Group"));
        let visible = children
            .iter()
            .filter(|n| self.node_visible(&n.style, ui.ctx().viewport_rect().size()))
            .collect::<Vec<_>>();
        let draw = |ui: &mut Ui| self.ui_children(ui, tree, &node.id, menu, &mut |_, _, _| {});
        match node.style.layout.unwrap_or(match axis {
            Axis::Vertical => List,
            Axis::Horizontal => Strip,
        }) {
            List => {
                ui.vertical(draw);
            }
            Strip => {
                rows::strip(ui, draw);
            }
            Collapse => {
                egui::CollapsingHeader::new(title)
                    .id_salt(&node.id)
                    .show(ui, draw);
            }
            Tabs => {
                let key = ui.scope_id().with("active-tab");
                let mut active = ui
                    .data_mut(|d| d.get_temp::<String>(key))
                    .unwrap_or_default();
                if !visible.iter().any(|n| n.id == active)
                    && let Some(n) = visible.first()
                {
                    active = n.id.clone();
                }
                rows::strip(ui, |ui| {
                    for n in &visible {
                        let fallback = match &n.content {
                            UiContent::Macro { title, .. }
                            | UiContent::Button { title, .. }
                            | UiContent::Menu { title } => title,
                            UiContent::Label { text } => text,
                            _ => &n.id,
                        };
                        let label = self.tree_caption(
                            n.owner.as_deref().unwrap_or_default(),
                            n.style.title.as_deref().unwrap_or(fallback),
                        );
                        ui.selectable_value(&mut active, n.id.clone(), label);
                    }
                });
                if let Some(n) = visible.iter().find(|n| n.id == active) {
                    ui.data_mut(|d| d.insert_temp(key, active));
                    self.ui_child(ui, tree, &node.id, n, menu, &mut |_, _, _| {});
                }
            }
            layout @ (Grid(_) | Row) => {
                let count = if let Grid(n) = layout {
                    usize::from(n).max(1)
                } else {
                    visible.len().max(1)
                };
                let gap = ui.spacing().item_spacing.x;
                let width = ((ui.available_width() + gap) / count as f32 - gap).max(1.);
                ui.vertical(|ui| {
                    for chunk in visible.chunks(count) {
                        ui.horizontal_top(|ui| {
                            for n in chunk {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(width, 0.),
                                    egui::Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.set_width(width);
                                        let mut clip = ui.clip_rect();
                                        clip.min.x = clip.min.x.max(ui.max_rect().left());
                                        clip.max.x = clip.max.x.min(ui.max_rect().right());
                                        ui.set_clip_rect(clip);
                                        self.ui_child(
                                            ui,
                                            tree,
                                            &node.id,
                                            n,
                                            menu,
                                            &mut |_, _, _| {},
                                        );
                                    },
                                );
                            }
                        });
                    }
                });
            }
        }
    }
}
