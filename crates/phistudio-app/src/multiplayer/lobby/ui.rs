use super::*;
use crate::{
    files::FileRequest,
    i18n::tr,
    scroll::TouchScroll as _,
    theme::{self, rows},
};
use egui::{RichText, Ui, vec2};

// Keep the same 64-point rhythm and single-line clipping as Projects.
fn room_row(
    ui: &mut Ui,
    room: &Summary,
    detail: &str,
    left: &str,
    right: &str,
    enabled: bool,
) -> (bool, bool) {
    let width = ui.available_width();
    let gap = ui.spacing().item_spacing.x;
    let button_width = |label: &str| {
        ui.painter()
            .layout_no_wrap(
                tr(label),
                egui::TextStyle::Button.resolve(ui.style()),
                theme::text(),
            )
            .size()
            .x
            .max(64.)
            + 2. * ui.spacing().button_padding.x
    };
    let (a, b) = (button_width(left), button_width(right));
    let inline = width >= a + b + 2. * gap + 300.;
    let info = |ui: &mut Ui, width: f32| {
        let (rect, response) = ui.allocate_exact_size(vec2(width, 64.), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        let style = ui.style().interact(&response);
        painter.rect_filled(rect, style.corner_radius, style.bg_fill);
        let caption = |text: &str, y: f32, size: f32, color| {
            let mut job = egui::text::LayoutJob::simple(
                text.to_owned(),
                egui::FontId::proportional(size),
                color,
                (width - 20.).max(1.),
            );
            job.wrap.max_rows = 1;
            let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
            painter.galley(
                rect.left_top() + vec2(10., y - galley.size().y * 0.5),
                galley,
                egui::Color32::WHITE,
            );
        };
        if room.description.is_empty() {
            caption(&room.title, 20., 14., style.text_color());
            caption(detail, 42., 12., theme::muted());
        } else {
            caption(&room.title, 13., 14., style.text_color());
            caption(&room.description, 32., 12., style.text_color());
            caption(detail, 51., 12., theme::muted());
        }
        response.on_hover_text(format!("{}\n{}\n{}", room.title, room.description, detail));
    };
    if !inline {
        info(ui, width);
    }
    ui.horizontal(|ui| {
        let (a, b, height) = if inline {
            info(ui, width - a - b - 2. * gap);
            (a, b, 64.)
        } else {
            ((width - gap) * 0.5, (width - gap) * 0.5, 32.)
        };
        let primary = ui
            .add_enabled_ui(enabled, |ui| {
                ui.add_sized([a, height], egui::Button::new(tr(left)))
                    .clicked()
            })
            .inner;
        let role = if right == "Confirm delete" {
            theme::ButtonKind::Danger
        } else {
            theme::ButtonKind::Secondary
        };
        let secondary = role.sized(ui, right, vec2(b, height), true).clicked();
        (primary, secondary)
    })
    .inner
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Mine => "My rooms",
            Self::Public => "Public",
            Self::Recent => "Recent",
            Self::Favorites => "Favorites",
            Self::Create => "Choose a project",
            Self::Settings => "Room directory",
        }
    }
}

impl Workbench {
    pub(crate) fn open_room_browser(&mut self) {
        self.lobby.load(self.workspace.root.as_ref());
        self.lobby.open = true;
        self.lobby.page = Page::Mine;
        self.lobby.forget = None;
        self.lobby.query.clear();
        self.lobby.error = None;
        self.lobby.requested = None;
    }

    fn join_dialog(&mut self, invite: String) {
        self.multiplayer.error = None;
        self.multiplayer.invite = invite;
        self.multiplayer.setup.join_password.clear();
        self.multiplayer.open = true;
    }

    pub(crate) fn multiplayer_home(&mut self, ui: &mut Ui, width: f32, short: bool) {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        if self.modal_open_except_projects() {
            ui.disable()
        };
        let settings = self.lobby.page == Page::Settings;
        let mut reset = false;
        ui.scope(|ui| {
            ui.set_max_width(width);
            reset = self.room_header(ui, width);
            ui.add_space(if short { 2. } else { 12. });
            if !settings {
                reset |= self.room_actions(ui, width, short);
            }
            ui.separator();
        });
        if settings {
            egui::ScrollArea::vertical()
                .id_salt("room-settings")
                .touch_show_y(ui, |ui| {
                    ui.set_max_width(width);
                    self.directory_settings(ui);
                });
            return;
        }
        let mut list = egui::ScrollArea::vertical()
            .id_salt(("room-browser", self.lobby.page as u8))
            .min_scrolled_height(0.);
        if reset {
            list = list.vertical_scroll_offset(0.);
        }
        list.touch_show_y(ui, |ui| {
            ui.set_max_width(width);
            if let Some(error) = &self.lobby.error {
                ui.colored_label(theme::flick(), tr(error));
            }
            if self.lobby.busy() {
                ui.spinner();
                return;
            }
            let query = self.lobby.query.trim().to_lowercase();
            self.room_cards(ui, &query);
        });
    }

    fn directory_settings(&mut self, ui: &mut Ui) {
        ui.label(tr("Use a trusted HTTPS directory for public rooms and short codes. Leave blank for direct invitations only."));
        ui.add(
            crate::form::text_field(ui, &mut self.lobby.url)
                .desired_width(f32::INFINITY)
                .hint_text("https://…"),
        );
        let [save, back] = rows::pair(ui, ("Save", true), ("Back", true));
        if save.clicked() {
            let raw = self.lobby.url.trim();
            let result = if raw.is_empty() {
                Ok(String::new())
            } else {
                directory::origin(raw)
            };
            match result {
                Ok(url) => {
                    self.lobby.book.endpoint = url;
                    self.lobby.public.clear();
                    self.lobby.save();
                    self.lobby.back();
                }
                Err(_) => self.lobby.error = Some(directory::INVALID.into()),
            }
        } else if back.clicked() {
            self.lobby.back();
        }
        if let Some(error) = &self.lobby.error {
            ui.colored_label(theme::flick(), tr(error));
        }
    }

    fn room_actions(&mut self, ui: &mut Ui, width: f32, short: bool) -> bool {
        let ready = !self.lobby.busy();
        let mut reset = false;
        ui.add_enabled_ui(ready, |ui| {
            let half = (width - ui.spacing().item_spacing.x) * 0.5;
            ui.horizontal(|ui| {
                if theme::ButtonKind::Primary
                    .sized(ui, "Create room", vec2(half, 32.), true)
                    .clicked()
                {
                    self.lobby.page = Page::Create;
                    self.lobby.project_query.clear();
                    self.lobby.error = None;
                    self.lobby.forget = None;
                }
                if theme::ButtonKind::Secondary
                    .sized(ui, "Join room", vec2(half, 32.), true)
                    .clicked()
                {
                    self.join_dialog(String::new());
                }
            });
        });
        ui.add_space(if short { 2. } else { 12. });
        rows::strip(ui, |ui| {
            for page in [Page::Mine, Page::Public, Page::Recent, Page::Favorites] {
                if theme::tab(ui, tr(page.title()), 0., self.lobby.page == page).clicked() {
                    self.lobby.query.clear();
                    self.lobby.error = None;
                    self.lobby.forget = None;
                    self.lobby.page = page;
                    reset = true;
                    if page == Page::Public {
                        self.lobby.refresh();
                    }
                }
            }
        });
        reset
    }

    fn room_header(&mut self, ui: &mut Ui, width: f32) -> bool {
        let page = self.lobby.page;
        let picking = page == Page::Create;
        let settings = page == Page::Settings;
        let refresh = page == Page::Public && !self.lobby.book.endpoint.is_empty();
        let ready = !self.lobby.busy();
        let search = match page {
            Page::Settings => false,
            Page::Create => {
                !self.lobby.project_query.is_empty()
                    || self
                        .library
                        .as_ref()
                        .is_some_and(|l| !l.projects.is_empty())
            }
            Page::Mine => !self.lobby.query.is_empty() || !self.lobby.book.mine.is_empty(),
            Page::Public => !self.lobby.query.is_empty() || refresh,
            _ => !self.lobby.query.is_empty() || !self.lobby.book.visited.is_empty(),
        };
        let title = tr(if picking || settings {
            page.title()
        } else {
            "Multiplayer"
        });
        let measure = |text, style: egui::TextStyle| {
            ui.painter()
                .layout_no_wrap(text, style.resolve(ui.style()), theme::text())
                .size()
                .x
                .ceil()
        };
        let gap = ui.spacing().item_spacing.x;
        let action = tr(if picking { "Back" } else { "Settings" });
        let button = (measure(action.clone(), egui::TextStyle::Button)
            + 2. * ui.spacing().button_padding.x)
            .max(76.);
        let mut controls = if picking { button } else { 36. };
        if !picking && !settings {
            controls += gap + button;
        }
        if refresh {
            controls += gap + 36.;
        }
        let available =
            width - measure(title.clone(), egui::TextStyle::Heading) - controls - 2. * gap;
        let inline = search && available >= 130.;
        let mut reset = false;
        ui.horizontal(|ui| {
            ui.heading(title);
            if inline {
                reset = self.room_search(ui, picking, available.min(380.));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if picking {
                    if ui
                        .add_sized(
                            [button, 32.],
                            egui::Button::new(action).frame_when_inactive(false),
                        )
                        .clicked()
                    {
                        self.lobby.back();
                    }
                    return;
                }
                if ui
                    .add_sized(
                        [36., 32.],
                        egui::Button::new("×").frame_when_inactive(false),
                    )
                    .clicked()
                {
                    self.lobby.back();
                }
                if settings {
                    return;
                }
                if ui
                    .add_enabled(
                        ready,
                        egui::Button::new(action)
                            .frame_when_inactive(false)
                            .min_size(vec2(button, 32.)),
                    )
                    .on_hover_text(tr("Room directory"))
                    .clicked()
                {
                    self.lobby.page = Page::Settings;
                    self.lobby.url = self.lobby.book.endpoint.clone();
                    self.lobby.error = None;
                }
                if refresh
                    && ui
                        .add_enabled(
                            ready,
                            egui::Button::new("↻")
                                .frame_when_inactive(false)
                                .min_size(vec2(36., 32.)),
                        )
                        .on_hover_text(tr("Reload list"))
                        .clicked()
                {
                    reset = true;
                    self.lobby.refresh();
                }
            });
        });
        if search && !inline {
            reset |= ui
                .horizontal(|ui| self.room_search(ui, picking, width))
                .inner;
        }
        reset
    }

    fn room_search(&mut self, ui: &mut Ui, picking: bool, width: f32) -> bool {
        if picking {
            crate::form::search(
                ui,
                "room-project-search",
                &mut self.lobby.project_query,
                "Search projects…",
                width,
            )
        } else {
            crate::form::search(ui, "room-search", &mut self.lobby.query, "Search…", width)
        }
    }

    pub(crate) fn room_picker_header(&mut self, ui: &mut Ui, width: f32, short: bool) -> bool {
        let changed = self.room_header(ui, width);
        ui.add_space(if short { 2. } else { 12. });
        if theme::ButtonKind::Primary
            .sized(ui, "+ Create chart", vec2(width, 32.), true)
            .clicked()
        {
            self.lobby.requested = Some((None, None));
            self.files.new_chart = Some(Default::default());
        }
        ui.add_space(if short { 2. } else { 12. });
        ui.separator();
        if self.files.busy {
            ui.label(RichText::new(tr(&self.status)).color(theme::muted()));
        }
        if let Some(error) = &self.error {
            ui.colored_label(theme::flick(), tr(error));
        }
        changed
    }

    pub(crate) fn choose_room_project(&mut self, path: PathBuf) {
        self.host_project(path, None);
    }

    fn host_project(&mut self, path: PathBuf, profile: Option<Profile>) {
        if self.current_workspace().as_ref() == Some(&path) {
            self.open_host_setup(profile);
        } else {
            self.lobby.requested = Some((Some(path.clone()), profile));
            self.files.request = Some(FileRequest::OpenProject(path));
        }
    }

    fn room_cards(&mut self, ui: &mut Ui, query: &str) {
        let lobby = &mut self.lobby;
        if lobby.page == Page::Public {
            if lobby.book.endpoint.is_empty() {
                ui.label(tr("Set a directory URL to use short codes"));
                if rows::row(ui, "Room directory").clicked() {
                    lobby.page = Page::Settings;
                    lobby.url.clear();
                }
                return;
            }
            crate::theme::checkbox(ui, &mut lobby.available_only, tr("Open rooms only"));
        }
        let records: Vec<_> = match lobby.page {
            Page::Mine => lobby
                .book
                .mine
                .iter()
                .enumerate()
                .map(|(i, p)| (Some(i), p.record.clone()))
                .collect(),
            Page::Public => lobby
                .public
                .iter()
                .filter(|r| !lobby.available_only || (r.locked == 0 && r.players < r.capacity))
                .map(|r| {
                    (
                        None,
                        Record {
                            info: r.clone(),
                            endpoint: lobby.book.endpoint.clone(),
                            ..Default::default()
                        },
                    )
                })
                .collect(),
            _ => lobby
                .book
                .visited
                .iter()
                .filter(|r| lobby.page == Page::Recent || r.favorite)
                .map(|r| (None, r.clone()))
                .collect(),
        };
        let mut found = false;
        for (i, (mine, record)) in records.into_iter().enumerate() {
            let room = &record.info;
            if ![&room.title, &room.host, &room.description, &room.code]
                .iter()
                .any(|v| v.to_lowercase().contains(query))
            {
                continue;
            }
            found = true;
            let listed = !record.endpoint.is_empty();
            let public = self.lobby.page == Page::Public;
            let favorite = self
                .lobby
                .book
                .visited
                .iter()
                .any(|r| r.same(&record) && r.favorite);
            let mut details = vec![room.host.clone()];
            if listed {
                details.push(room.code.clone());
            }
            if public {
                details.push(format!("{}/{}", room.players, room.capacity));
                if room.locked != 0 {
                    details.push(tr("Locked"));
                }
                if room.viewers != 0 {
                    details.push(tr("Viewer"));
                }
            }
            if room.protected != 0 {
                details.push(tr("Room password"));
            }
            let mut detail = details.join("  ·  ");
            if listed && record.endpoint != self.lobby.book.endpoint {
                detail.push_str(&format!("  ·  {}", record.endpoint));
            }
            if !listed && mine.is_none() && record.direct.is_empty() {
                detail.push_str(&format!("  ·  {}", tr("Paste a new invitation to rejoin.")));
            }
            let confirming = mine.is_some() && self.lobby.forget == mine;
            let (left, right) = if confirming {
                ("Cancel", "Confirm delete")
            } else if mine.is_some() {
                ("Open room", "Forget room")
            } else {
                (
                    "Join room",
                    if favorite {
                        "Remove favorite"
                    } else {
                        "Add favorite"
                    },
                )
            };
            let (mut action, mut toggle) = ui
                .push_id(i, |ui| {
                    let enabled = !public || room.players < room.capacity;
                    room_row(ui, room, &detail, left, right, enabled)
                })
                .inner;
            ui.add_space(4.);
            if confirming {
                if action || toggle {
                    self.lobby.forget = None;
                }
                action = false;
            } else if toggle && mine.is_some() {
                self.lobby.forget = mine;
                toggle = false;
            }
            if toggle {
                if let Some(index) = mine {
                    self.lobby.book.mine.remove(index);
                } else if let Some(r) = self.lobby.book.visited.iter_mut().find(|r| r.same(&record))
                {
                    r.favorite = !r.favorite;
                } else {
                    self.lobby.book.remember(Record {
                        favorite: true,
                        ..record
                    });
                }
                self.lobby.save();
                break;
            }
            if action {
                if listed && record.endpoint != self.lobby.book.endpoint {
                    self.lobby.error = Some("Select this room’s directory first".into());
                } else if let Some(index) = mine {
                    let profile = self.lobby.book.mine[index].clone();
                    if let Some(path) = self.library.as_ref().and_then(|lib| {
                        lib.projects
                            .iter()
                            .find(|p| p.workspace.file_name() == profile.project.file_name())
                            .map(|p| p.workspace.clone())
                    }) {
                        self.host_project(path, Some(profile));
                    } else {
                        self.lobby.error = Some("Project not found".into());
                    }
                } else {
                    self.join_dialog(if listed {
                        room.code.clone()
                    } else {
                        record.direct
                    });
                }
                break;
            }
        }
        if !found {
            ui.label(tr(if self.lobby.page == Page::Mine {
                "Create a room from a project to see it here."
            } else {
                "No rooms found"
            }));
        }
    }

    pub(in crate::multiplayer) fn host_settings(&mut self, ui: &mut Ui) -> bool {
        let managed = self.current_workspace().is_some();
        let s = &mut self.multiplayer;
        let setup = &mut s.setup;
        let p = &mut setup.profile;
        let info = &mut p.record.info;
        if info.capacity == 0 {
            info.capacity = 6;
            info.title = self.editor.document().name().chars().take(40).collect();
            setup.save = managed;
        }
        ui.add(
            crate::form::text_field(ui, &mut info.title)
                .hint_text(tr("Room name"))
                .desired_width(f32::INFINITY),
        );
        ui.add(
            crate::form::text_field(ui, &mut info.description)
                .hint_text(tr("Description"))
                .desired_width(f32::INFINITY),
        );
        for (text, max) in [(&mut info.title, 40), (&mut info.description, 120)] {
            if let Some((end, _)) = text.char_indices().nth(max) {
                text.truncate(end);
            }
        }
        crate::theme::checkbox(
            ui,
            &mut p.allow_copies,
            tr("Allow guests to save local copies"),
        );
        if managed && p.owner.is_empty() {
            crate::theme::checkbox(ui, &mut setup.save, tr("Save in My rooms"));
        }
        ui.horizontal(|ui| {
            ui.label(tr("Participants"));
            ui.add(egui::DragValue::new(&mut info.capacity).range(2..=6));
        });
        let previous = p.visibility;
        let connected = !self.lobby.book.endpoint.is_empty();
        rows::strip(ui, |ui| {
            for (value, label) in [
                (Visibility::Private, "Private"),
                (Visibility::Unlisted, "Unlisted"),
                (Visibility::Public, "Public room"),
            ] {
                ui.add_enabled_ui(value == Visibility::Private || connected, |ui| {
                    ui.selectable_value(&mut p.visibility, value, tr(label));
                });
            }
        });
        if !connected {
            ui.small(tr("Set a directory URL to use short codes"));
        }
        if p.visibility == Visibility::Private {
            info.protected = 0;
            setup.password.clear();
            return true;
        }
        if previous == Visibility::Private && s.settings.relay.trim().is_empty() {
            s.settings.p2p = true;
        }
        if previous != p.visibility && p.visibility == Visibility::Public {
            s.policy.viewers = true;
        }
        ui.small(&self.lobby.book.endpoint);
        ui.small(tr("Joining shares your network address and project resources. Public rooms are visible to everyone."));
        let mut protected = info.protected != 0;
        crate::theme::checkbox(ui, &mut protected, tr("Room password"));
        info.protected = u8::from(protected);
        if protected {
            ui.add(
                crate::form::text_field(ui, &mut setup.password)
                    .password(true)
                    .desired_width(f32::INFINITY),
            );
        } else {
            setup.password.clear();
        }
        connected && (!protected || !setup.password.is_empty()) && !info.title.trim().is_empty()
    }
}
