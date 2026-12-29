use super::*;

impl Workbench {
    pub(super) fn capture_sidebar_resize(&self, ctx: &egui::Context, canceled: bool) -> bool {
        if canceled || self.modal_open() {
            return false;
        }
        let id = egui::ViewportId::ROOT.root_ui_id().with("context");
        let Some(panel) = egui::containers::panel::PanelState::load(ctx, id) else {
            return false;
        };
        let (presses, origin, first_release, last_release) = ctx.input(|i| {
            let mut presses = 0;
            let mut origin = None;
            let mut first_release = None;
            let mut last_release = None;
            for event in &i.events {
                if let egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    ..
                } = event
                {
                    if *pressed {
                        presses += 1;
                        origin = Some(*pos);
                    } else {
                        first_release.get_or_insert(*pos);
                        last_release = Some(*pos);
                    }
                }
            }
            (presses, origin, first_release, last_release)
        });
        // A MOVE batched with DOWN can already be beyond the resize strip.
        let capture = presses == 1
            && origin.is_some_and(|pos| {
                panel.outer_rect.y_range().contains(pos.y)
                    && (pos.x - panel.outer_rect.left()).abs()
                        <= ctx.global_style().interaction.resize_grab_radius_side
                    && ctx.layer_id_at(pos) == Some(egui::LayerId::background())
            });
        let resize_id = id.with("__resize");
        // egui can capture the handle just outside the painted panel. Include
        // the press before the drag threshold and the final release frame.
        let owned = ctx.read_response(resize_id).is_some_and(|response| {
            response.is_pointer_button_down_on() || response.dragged() || response.drag_stopped()
        });
        if !capture && !owned {
            return false;
        }
        let release = if owned && !capture {
            first_release
        } else {
            last_release
        };
        if let Some(pos) = release {
            // PointerGone on touch release removes egui's latest position.
            // Apply the actual UP coordinate before the panel reads its state.
            let available = ctx.content_rect();
            let limits = sidebar_widths(ctx.viewport_rect().width());
            let width = (available.right() - pos.x)
                .clamp(*limits.start(), *limits.end())
                .min(available.width());
            let rect = egui::Rect::from_min_max(
                egui::pos2(available.right() - width, panel.outer_rect.top()),
                egui::pos2(available.right(), panel.outer_rect.bottom()),
            );
            ctx.data_mut(|d| {
                d.insert_persisted(id, egui::containers::panel::PanelState { outer_rect: rect })
            });
        } else if capture {
            ctx.set_dragged_id(resize_id);
        }
        true
    }
}
