use super::*;
use egui::{Align2, FontId, Rect, RichText, Sense, Ui, pos2, vec2};

impl Workbench {
    pub(super) fn plugin_row(&mut self, ui: &mut Ui, m: &Manifest, info: Option<&PluginInfo>) {
        ui.push_id(&m.id, |ui| {
            let gap = ui.spacing().item_spacing.x;
            let more = button_width(ui, "More…").max(76.);
            let action = [
                "Install plugin",
                "Update plugin",
                "Enable plugin",
                "Disable plugin",
            ]
            .map(|s| button_width(ui, s))
            .into_iter()
            .fold(100., f32::max);
            let space = ui.available_width() - more - gap;
            let compact = space - action - gap < 166.;
            ui.horizontal(|ui| {
                let width = if compact { space } else { space - action - gap };
                let (rect, response) =
                    ui.allocate_exact_size(vec2(width.max(1.), 64.), Sense::click());
                if ui.is_rect_visible(rect) {
                    let visuals = ui.style().interact(&response);
                    ui.painter()
                        .rect_filled(rect, visuals.corner_radius, visuals.bg_fill);
                    identity(
                        ui,
                        rect,
                        m,
                        info,
                        false,
                        self.plugins.community.find(&m.id).as_deref(),
                    );
                }
                if response.clicked() {
                    self.plugins.manager.page = Some(m.id.clone());
                }
                if !compact {
                    self.plugin_primary(ui, m, info, vec2(action, 64.));
                }
                self.plugin_more(ui, m, info, more, compact);
            });
            if let Some(info) = info {
                self.plugin_errors(ui, info);
            }
        });
    }

    pub(super) fn plugin_errors(&self, ui: &mut Ui, info: &PluginInfo) {
        if let Status::Failed(error) = &info.status {
            ui.colored_label(theme::flick(), error);
        }
        for (key, error) in &self.plugins.effect_errors {
            if key.plugin == info.manifest.id
                && info
                    .origin
                    .as_ref()
                    .is_some_and(|o| o.generation == key.generation)
            {
                ui.colored_label(
                    theme::flick(),
                    format!(
                        "{} · {} / {}: {error}",
                        tr("Preview effect error"),
                        key.contribution,
                        key.pass
                    ),
                );
            }
        }
    }

    pub(super) fn plugin_primary(
        &mut self,
        ui: &mut Ui,
        m: &Manifest,
        info: Option<&PluginInfo>,
        size: egui::Vec2,
    ) {
        let enabled = info.is_some_and(|p| p.status == Status::Enabled);
        let community = &self.plugins.community;
        let online = community
            .find(&m.id)
            .filter(|e| info.is_none_or(|p| e.upgrades(&p.manifest)));
        let install = online.is_some();
        let title = match (info, install) {
            _ if community.downloading.as_ref() == Some(&m.id) => "Downloading…",
            (None, _) => "Install plugin",
            (_, true) => "Update plugin",
            _ if enabled => "Disable plugin",
            _ => "Enable plugin",
        };
        let color = if enabled && !install {
            theme::text()
        } else {
            theme::accent()
        };
        let button = egui::Button::new(RichText::new(tr(title)).color(color)).min_size(size);
        let ready = !self.plugins.busy() && (online.is_none() || !community.busy());
        if ui.add_enabled(ready, button).clicked() {
            if let Some(online) = online {
                self.plugins
                    .community
                    .download(online, info.map(|p| &p.manifest));
            } else if let Some(info) = info {
                self.toggle_plugin(info);
            }
            egui::Popup::close_all(ui.ctx());
        }
    }

    fn plugin_more(
        &mut self,
        ui: &mut Ui,
        m: &Manifest,
        info: Option<&PluginInfo>,
        width: f32,
        compact: bool,
    ) {
        let id = ui.make_persistent_id("plugin-more");
        let more = ui.add_sized([width, 64.], egui::Button::new(tr("More…")));
        if more.clicked() {
            egui::Popup::toggle_id(ui.ctx(), id);
        }
        if !ui.is_enabled() || !ui.is_rect_visible(more.rect) {
            if egui::Popup::is_id_open(ui.ctx(), id) {
                egui::Popup::close_all(ui.ctx());
            }
            return;
        }
        let screen = ui.ctx().viewport_rect();
        let below = more.rect.center().y < screen.center().y;
        let (side, space) = if below {
            (
                egui::RectAlign::BOTTOM_START,
                screen.bottom() - more.rect.bottom(),
            )
        } else {
            (egui::RectAlign::TOP_START, more.rect.top() - screen.top())
        };
        egui::Popup::from_response(&more)
            .id(id)
            .open_memory(None)
            .align(side)
            .show(|ui| {
                ui.set_width(210.);
                egui::ScrollArea::vertical()
                    .id_salt("actions")
                    .min_scrolled_height(0.)
                    .max_height((space - 20.).max(40.))
                    .touch_show_y(ui, |ui| {
                        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                            if ui.button(tr("About plugin")).clicked() {
                                self.plugins.manager.page = Some(m.id.clone());
                                ui.close();
                            }
                            if compact {
                                self.plugin_primary(ui, m, info, vec2(0., 32.));
                            }
                            if let Some(info) =
                                info.filter(|p| !matches!(p.manifest.backend, Backend::Builtin))
                            {
                                if ui
                                    .add_enabled(
                                        !self.plugins.busy(),
                                        egui::Button::new(tr("Plugin permissions")),
                                    )
                                    .clicked()
                                {
                                    self.review_plugin_permissions(info);
                                    ui.close();
                                }
                                if ui
                                    .add_enabled(
                                        !self.plugins.busy(),
                                        egui::Button::new(
                                            RichText::new(tr("Remove plugin"))
                                                .color(theme::flick()),
                                        ),
                                    )
                                    .clicked()
                                {
                                    self.plugins.manager.page = Some(m.id.clone());
                                    self.plugins.manager.removing = true;
                                    ui.close();
                                }
                            }
                        });
                    });
            });
    }
}

pub(super) fn identity(
    ui: &Ui,
    rect: Rect,
    m: &Manifest,
    info: Option<&PluginInfo>,
    page: bool,
    online: Option<&community::Listing>,
) {
    let painter = ui.painter_at(rect);
    let mut left = rect.left() + 10.;
    if rect.width() > 180. {
        let icon = Rect::from_min_size(rect.min + vec2(6., 6.), vec2(52., 52.));
        super::icons::paint(&painter, icon, &m.id);
        left = icon.right() + 12.;
    }
    let right = rect.right() - 8.;
    let font = FontId::proportional(if page { 18. } else { 15. });
    let title = theme::rows::single_line(ui, &m.name, right - left, font, theme::text());
    let version_x = left + title.size().x + 8.;
    painter.galley(
        pos2(left, rect.top() + 21. - title.size().y * 0.5),
        title,
        egui::Color32::WHITE,
    );
    let small = FontId::proportional(12.);
    let version = painter.layout_no_wrap(format!("v{}", m.version), small.clone(), theme::muted());
    if version_x + version.size().x < right {
        painter.galley(
            pos2(version_x, rect.top() + 21. - version.size().y * 0.5),
            version,
            egui::Color32::WHITE,
        );
    }
    let y = rect.top() + 43.;
    if let Some(info) = info {
        let (label, color) = match info.status {
            Status::Enabled => ("Enabled", theme::accent()),
            Status::Disabled => ("Disabled", theme::muted()),
            Status::Failed(_) => ("Errors", theme::flick()),
        };
        painter.circle_filled(pos2(left + 3., y), 3., color);
        left = painter
            .text(
                pos2(left + 11., y),
                Align2::LEFT_CENTER,
                tr(label),
                small.clone(),
                color,
            )
            .right()
            + 12.;
    }
    if right - left > 35. {
        let text = if page {
            m.id.clone()
        } else if let Some(entry) = online {
            format!("{} · {}", tr(&entry.category), entry.repository)
        } else {
            m.id.clone()
        };
        let meta = theme::rows::single_line(ui, &text, right - left, small, theme::muted());
        painter.galley(
            pos2(left, y - meta.size().y * 0.5),
            meta,
            egui::Color32::WHITE,
        );
    }
}
