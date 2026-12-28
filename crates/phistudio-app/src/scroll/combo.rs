//! A single touch viewport per choice list. The stock ComboBox owns an
//! additional ScrollArea and can move a tall popup to either side.
use super::TouchScroll as _;
use egui::{
    Align2, AsIdSalt, Atom, AtomExt as _, Atoms, IdSalt, InnerResponse, IntoAtoms, Popup,
    RectAlign, Response, Role, ScrollArea, Sense, Shape, TextStyle, TextWrapMode, Ui, Vec2,
    WidgetAtom, WidgetInfo,
    class::{Classes, HasClasses as _},
    widget_style::ButtonStyle,
};

/// Prefer the space below the field. At the bottom edge keep at least
/// one selectable row accessible by opening upwards instead.
pub(crate) fn placement(button: &Response) -> (RectAlign, f32) {
    let screen = button.ctx.content_rect();
    let below = screen.bottom() - button.rect.bottom();
    let above = button.rect.top() - screen.top();
    let (align, space) = if below < 64. && above > below {
        (RectAlign::TOP_START, above)
    } else {
        (RectAlign::BOTTOM_START, below)
    };
    (align, (space - 20.).max(1.))
}

pub(crate) struct TouchCombo<'a> {
    salt: IdSalt,
    width: Option<f32>,
    caption: Atoms<'a>,
    wrap: bool,
}

impl<'a> TouchCombo<'a> {
    pub(crate) fn from_id_salt(salt: impl AsIdSalt) -> Self {
        Self {
            salt: IdSalt::new(salt),
            width: None,
            caption: Atoms::default(),
            wrap: false,
        }
    }
    pub(crate) fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
    pub(crate) fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }
    pub(crate) fn selected_text(mut self, caption: impl IntoAtoms<'a>) -> Self {
        self.caption = caption.into_atoms();
        self
    }

    pub(crate) fn touch_show_ui<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<Option<R>> {
        self.touch_show_list(ui, 0., content)
    }

    pub(crate) fn touch_show_list<R>(
        self,
        ui: &mut Ui,
        min_width: f32,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<Option<R>> {
        let id = ui.make_persistent_id(self.salt);
        let popup = id.with("popup");
        let mut classes = Classes::default().with_class(egui::ComboBox::CLASS);
        classes.add_class_if(
            egui::ComboBox::CLASS_OPEN,
            Popup::is_id_open(ui.ctx(), popup),
        );
        let style: ButtonStyle = ui.widget_style(id, &classes);
        let width = self.width.unwrap_or_else(|| {
            if ui.layout().is_vertical() {
                ui.available_width()
            } else {
                ui.spacing().combo_width
            }
        });
        let mut size = style.atom_layout.min_size;
        size.x = width.max(size.x);
        let caption = self.caption.text().unwrap_or_default().into_owned();
        let icon = Atom::paint(Vec2::splat(ui.spacing().icon_width), |ui, args| {
            let rect = egui::Rect::from_center_size(
                args.rect.center(),
                args.rect.size() * egui::vec2(0.7, 0.45),
            );
            ui.painter()
                .add(Shape::rotated_triangle(rect, 0., ui.visuals().text_color()));
        })
        .atom_grow(true)
        .atom_align(Align2::RIGHT_CENTER);
        let field = WidgetAtom::new((self.caption, icon))
            .id(id)
            .sense(Sense::click())
            .fallback_font(TextStyle::Button)
            .wrap_mode(if self.wrap {
                TextWrapMode::Wrap
            } else {
                TextWrapMode::Truncate
            });
        let response = style
            .atom_layout
            .apply(field)
            .min_size(size)
            .show(ui)
            .response;
        response.widget_info(|| {
            let mut info = WidgetInfo::new(Role::ComboBox);
            info.enabled = ui.is_enabled();
            info.current_text_value = Some(caption.clone());
            info
        });
        let (align, height) = placement(&response);
        let width = response
            .rect
            .width()
            .max(min_width + 24.)
            .min(ui.ctx().content_rect().width());
        let inner = Popup::menu(&response)
            .id(popup)
            .align(align)
            .align_alternatives(&[])
            .width(width)
            .show(|ui| {
                ui.set_max_height(height.min(360.));
                ui.shrink_clip_rect(ui.max_rect().expand(2.));
                ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
                ScrollArea::vertical()
                    .id_salt("combo-touch-list")
                    .min_scrolled_height(0.)
                    .touch_show_y(ui, content)
                    .inner
            })
            .map(|out| out.inner);
        InnerResponse { response, inner }
    }
}

/// Bound root menus independently of egui's default floating area width.
/// Nested plugin submenus retain the native menu navigation.
pub(crate) fn menu<'a, R>(
    ui: &mut Ui,
    title: impl IntoAtoms<'a>,
    width: f32,
    close: egui::PopupCloseBehavior,
    content: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<Option<R>> {
    if egui::containers::menu::is_in_menu(ui) {
        return ui.menu_button(title, content);
    }
    let response = ui.button(title);
    let (align, height) = placement(&response);
    let width = width.min((ui.ctx().content_rect().width() - 24.).max(1.));
    let inner = Popup::menu(&response)
        .align(align)
        .align_alternatives(&[])
        .close_behavior(close)
        .show(|ui| {
            ui.set_width(width);
            ui.set_max_height(height);
            ui.shrink_clip_rect(ui.max_rect().expand(2.));
            ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
            ScrollArea::vertical()
                .min_scrolled_height(0.)
                .touch_show_y(ui, content)
                .inner
        })
        .map(|out| out.inner);
    InnerResponse { response, inner }
}
