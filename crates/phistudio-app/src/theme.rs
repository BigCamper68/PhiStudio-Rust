//! Shared editor palette and typography. Start new VUI-2 actions in `theme/rows.rs`.
mod actions;
mod controls;
pub(crate) use controls::{ButtonKind, checkbox, chevron};
pub(crate) mod rows;
pub(crate) use actions::Action;
pub(crate) mod gradient;

use egui::{Color32, CornerRadius, FontId, Stroke, Style, TextStyle, Vec2, Visuals};

thread_local! {
    static COLORS: std::cell::Cell<phistudio_core::ThemeColors> = std::cell::Cell::new(phistudio_core::ThemeColors::default());
}
pub fn apply(ctx: &egui::Context, colors: &phistudio_core::ThemeColors) {
    apply_for_screen(ctx, colors, false);
}

pub(crate) fn apply_for_screen(
    ctx: &egui::Context,
    colors: &phistudio_core::ThemeColors,
    projects: bool,
) {
    COLORS.with(|current| current.set(*colors));
    let key = egui::Id::unique("applied-theme");
    let changed = ctx.data_mut(|d| {
        let changed =
            d.get_temp::<(phistudio_core::ThemeColors, bool)>(key) != Some((*colors, projects));
        d.insert_temp(key, (*colors, projects));
        changed
    });
    if changed {
        ctx.set_global_style(if projects { base_style() } else { style() });
    }
}
pub fn base() -> Color32 {
    COLORS.with(|c| {
        let v = c.get().colors[0];
        Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3])
    })
}
pub fn panel() -> Color32 {
    COLORS.with(|c| {
        let v = c.get().colors[1];
        Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3])
    })
}
pub fn raised() -> Color32 {
    COLORS.with(|c| {
        let v = c.get().colors[2];
        Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3])
    })
}
pub fn border() -> Color32 {
    COLORS.with(|c| {
        let v = c.get().colors[3];
        Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3])
    })
}
pub fn muted() -> Color32 {
    COLORS.with(|c| {
        let v = c.get().colors[4];
        Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3])
    })
}
pub fn text() -> Color32 {
    COLORS.with(|c| {
        let v = c.get().colors[5];
        Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3])
    })
}
pub fn accent() -> Color32 {
    COLORS.with(|c| {
        let v = c.get().colors[6];
        Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3])
    })
}
pub fn tap() -> Color32 {
    COLORS.with(|c| {
        let v = c.get().colors[7];
        Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3])
    })
}
pub fn hold() -> Color32 {
    COLORS.with(|c| {
        let v = c.get().colors[8];
        Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3])
    })
}
pub fn flick() -> Color32 {
    COLORS.with(|c| {
        let v = c.get().colors[9];
        Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3])
    })
}
pub fn drag() -> Color32 {
    COLORS.with(|c| {
        let v = c.get().colors[10];
        Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3])
    })
}

pub fn history_button(ui: &mut egui::Ui, redo: bool, enabled: bool) -> egui::Response {
    let action = if redo { Action::Redo } else { Action::Undo };
    action.button(ui, Vec2::splat(32.), false, enabled)
}

pub(crate) fn field() -> Color32 {
    blend(base(), panel(), 0.17)
}

pub(crate) fn title_fill() -> Color32 {
    blend(panel(), raised(), 0.44)
}

pub(crate) fn caption() -> Color32 {
    blend(muted(), text(), 0.38)
}

pub fn style() -> Style {
    let mut style = base_style();
    style.spacing.slider_rail_height = 5.;
    let v = &mut style.visuals;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.weak_text_color = Some(muted());
    v.text_edit_bg_color = Some(field());
    v.menu_corner_radius = CornerRadius::same(4);
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 5],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(76),
    };
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 3],
        blur: 10,
        ..v.window_shadow
    };
    v.window_highlight_topmost = false;
    v.selection.bg_fill = blend(raised(), accent(), 0.19);
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(3);
        w.expansion = 0.;
    }
    v.widgets.hovered.bg_stroke = Stroke::new(1., blend(border(), accent(), 0.55));
    v.widgets.hovered.weak_bg_fill = blend(raised(), accent(), 0.10);
    v.widgets.active.weak_bg_fill = blend(raised(), accent(), 0.20);
    style
}

// Keep the Projects page on its original metrics and widget treatments.
fn base_style() -> Style {
    let mut style = Style {
        visuals: Visuals::dark(),
        ..Default::default()
    };
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(13.));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(13.));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(16.));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.));
    style.spacing.item_spacing = Vec2::new(5., 5.);
    style.spacing.button_padding = Vec2::new(7., 5.);
    style.spacing.interact_size = Vec2::new(32., 32.);
    style.spacing.slider_rail_height = 16.;
    // A one-point frame stroke is included in the window's outer size.
    style.spacing.window_margin = egui::Margin::same(5);
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    style.spacing.scroll.kinetic.rubber_band = false;
    style.spacing.scroll.bar_width = 6.;
    style.spacing.scroll.bar_inner_margin = 3.;
    // Widget foregrounds below supply the text color. A global override also
    // colors TextEdit hints and prevents egui from dimming empty fields.
    style.visuals.extreme_bg_color = base();
    style.visuals.faint_bg_color = blend(panel(), raised(), 0.5);
    style.visuals.code.bg_color = raised();
    style.visuals.hyperlink_color = accent();
    style.visuals.panel_fill = panel();
    style.visuals.window_fill = panel();
    style.visuals.window_shadow = egui::epaint::Shadow::NONE;
    style.visuals.popup_shadow = egui::epaint::Shadow::NONE;
    style.visuals.window_corner_radius = CornerRadius::same(5);
    style.visuals.window_stroke = Stroke::new(1_f32, border());
    style.visuals.widgets.noninteractive.bg_fill = panel();
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, border());
    style.visuals.widgets.inactive.bg_fill = raised();
    style.visuals.widgets.inactive.weak_bg_fill = raised();
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1_f32, border());
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(5);
    style.visuals.widgets.hovered.bg_fill = blend(raised(), accent(), 0.14);
    style.visuals.widgets.hovered.weak_bg_fill = style.visuals.widgets.hovered.bg_fill;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, accent());
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(5);
    style.visuals.widgets.active.bg_fill = blend(raised(), accent(), 0.30);
    style.visuals.widgets.active.weak_bg_fill = style.visuals.widgets.active.bg_fill;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1_f32, accent());
    style.visuals.widgets.active.corner_radius = CornerRadius::same(5);
    style.visuals.selection.bg_fill = blend(raised(), accent(), 0.27);
    style.visuals.selection.stroke = Stroke::new(1_f32, accent());
    for widget in [
        &mut style.visuals.widgets.noninteractive,
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        widget.fg_stroke = Stroke::new(1_f32, text());
    }
    style.visuals.widgets.open.bg_fill = raised();
    style.visuals.widgets.open.weak_bg_fill = raised();
    style.visuals.widgets.open.bg_stroke = Stroke::new(1_f32, accent());
    style
}

fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    Color32::from_rgb(
        (a.r() as f32 * (1. - t) + b.r() as f32 * t) as u8,
        (a.g() as f32 * (1. - t) + b.g() as f32 * t) as u8,
        (a.b() as f32 * (1. - t) + b.b() as f32 * t) as u8,
    )
}
