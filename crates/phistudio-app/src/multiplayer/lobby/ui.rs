use super::*;
use crate::{
    files::FileRequest,
    i18n::tr,
    scroll::TouchScroll as _,
    theme::{self, rows},
};
use egui::{Context, Frame, RichText, Ui, vec2};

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

    pub(crate) fn multiplayer_home(&mut self, ctx: &Context) {
        self.project_covers
            .get_or_insert_with(crate::covers::Covers::new)
            .update(ctx);
        let short = ctx.screen_rect().height() < 400.;
        let gradient = self.options.theme_gradient.enabled;
        let panel = egui::CentralPanel::default().frame(
            Frame::none()
                .fill(if gradient {
                    egui::Color32::TRANSPARENT
                } else {
                    theme::base()
                })
                .inner_margin(egui::Margin::symmetric(14., if short { 6. } else { 16. })),
        );
        panel.show(ctx, |ui| {
            if gradient {
                theme::gradient::paint(
                    ui.painter(),
                    ctx.screen_rect(),
                    &self.options.theme_gradient,
                );
            }
            ui.style_mut().wrap = Some(true);
            ui.set_enabled(!self.modal_open_except_projects() && !self.files.busy);
            ui.horizontal(|ui| {
                ui.heading(tr("Multiplayer"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_sized([36., 32.], egui::Button::new("×")).clicked() {
                        self.lobby.back();
                    }
                    let settings = egui::Button::new(tr("Settings")).min_size(vec2(36., 32.));
                    if ui
                        .add_enabled(!self.lobby.busy(), settings)
                        .on_hover_text(tr("Room directory"))
                        .clicked()
                    {
                        self.lobby.page = Page::Settings;
                        self.lobby.url = self.lobby.book.endpoint.clone();
                        self.lobby.error = None;
                    }
                });
            });
            if self.lobby.page == Page::Settings {
                egui::ScrollArea::vertical()
                    .id_source("room-settings")
                    .touch_show_y(ui, |ui| self.directory_settings(ui));
                return;
            }
            self.room_actions(ui);
            ui.separator();
            egui::ScrollArea::vertical()
                .id_source(("room-browser", self.lobby.page as u8))
                .min_scrolled_height(0.)
                .touch_show_y(ui, |ui| {
                    if let Some(error) = &self.lobby.error {
                        ui.colored_label(theme::flick(), tr(error));
                    }
                    if self.lobby.busy() {
                        ui.spinner();
                        return;
                    }
                    let query = self.lobby.query.trim().to_lowercase();
                    if self.lobby.page == Page::Create {
                        self.room_projects(ui, &query);
                    } else {
                        self.room_cards(ui, &query);
                    }
                });
        });
    }

    fn directory_settings(&mut self, ui: &mut Ui) {
        ui.heading(tr("Room directory"));
        ui.label(tr("Use a trusted HTTPS directory for public rooms and short codes. Leave blank for direct invitations only."));
        ui.add(
            egui::TextEdit::singleline(&mut self.lobby.url)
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

    fn room_actions(&mut self, ui: &mut Ui) {
        if self.lobby.page == Page::Create {
            if rows::row(ui, "Back").clicked() {
                self.lobby.back();
            }
        } else {
            let ready = !self.lobby.busy();
            let [create, join] = rows::pair(ui, ("Create room", ready), ("Join room", ready));
            if create.clicked() {
                self.lobby.page = Page::Create;
                self.lobby.query.clear();
                self.lobby.error = None;
            }
            if join.clicked() {
                self.join_dialog(String::new());
            }
        }
        if self.lobby.page == Page::Create {
            ui.strong(tr("Choose a project"));
        } else {
            rows::strip(ui, |ui| {
                for page in [Page::Mine, Page::Public, Page::Recent, Page::Favorites] {
                    if ui
                        .selectable_label(self.lobby.page == page, tr(page.title()))
                        .clicked()
                    {
                        self.lobby.query.clear();
                        self.lobby.error = None;
                        self.lobby.forget = None;
                        self.lobby.page = page;
                        if page == Page::Public {
                            self.lobby.refresh();
                        }
                    }
                }
            });
        }
        ui.horizontal(|ui| {
            let public = self.lobby.page == Page::Public;
            let width = (ui.available_width() - if public { 44. } else { 0. }).max(1.);
            crate::form::search(ui, "room-search", &mut self.lobby.query, "Search…", width);
            let reload = egui::Button::new("↻").min_size(vec2(36., 32.));
            if public
                && ui
                    .add_enabled(!self.lobby.busy(), reload)
                    .on_hover_text(tr("Reload list"))
                    .clicked()
            {
                self.lobby.refresh();
            }
        });
    }

    fn room_projects(&mut self, ui: &mut Ui, query: &str) {
        if rows::row(ui, "+ Create chart").clicked() {
            self.lobby.requested = Some((None, None));
            self.files.new_chart = Some(Default::default());
        }
        let mut selected = None;
        if let Some(library) = &self.library {
            for project in &library.projects {
                if !project.name.to_lowercase().contains(query) {
                    continue;
                }
                let name = format!("{} · {} {}", project.name, project.notes, tr("Notes"));
                ui.push_id(&project.workspace, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(cover) = &project.cover
                            && let Some(texture) = self
                                .project_covers
                                .as_mut()
                                .and_then(|covers| covers.texture(ui.ctx(), cover))
                        {
                            ui.image(texture, vec2(60., 36.));
                        }
                        if rows::caption_button(ui, "", name, true, true, ui.available_width())
                            .clicked()
                        {
                            selected = Some(project.workspace.clone());
                        }
                    });
                });
            }
        }
        if let Some(path) = selected {
            self.host_project(path, None);
        }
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
            ui.checkbox(&mut lobby.available_only, tr("Open rooms only"));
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
            let mut action = false;
            let mut toggle = false;
            ui.push_id(i, |ui| {
                Frame::none()
                    .fill(theme::panel())
                    .rounding(6.)
                    .inner_margin(10.)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.strong(&room.title);
                        if !room.description.is_empty() {
                            ui.label(&room.description);
                        }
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
                        ui.label(RichText::new(details.join("  ·  ")).color(theme::muted()));
                        if listed && record.endpoint != self.lobby.book.endpoint {
                            ui.small(&record.endpoint);
                        }
                        if mine.is_some() && self.lobby.forget == mine {
                            let [confirm, cancel] =
                                rows::pair(ui, ("Confirm delete", true), ("Cancel", true));
                            toggle = confirm.clicked();
                            if cancel.clicked() || toggle {
                                self.lobby.forget = None;
                            }
                        } else if mine.is_some() {
                            let [open, forget] =
                                rows::pair(ui, ("Open room", true), ("Forget room", true));
                            action = open.clicked();
                            if forget.clicked() {
                                self.lobby.forget = mine;
                            }
                        } else {
                            let [join, star] = rows::pair(
                                ui,
                                ("Join room", !public || room.players < room.capacity),
                                (
                                    if favorite {
                                        "Remove favorite"
                                    } else {
                                        "Add favorite"
                                    },
                                    true,
                                ),
                            );
                            action = join.clicked();
                            toggle = star.clicked();
                            if !listed && record.direct.is_empty() {
                                ui.small(tr("Paste a new invitation to rejoin."));
                            }
                        }
                    });
            });
            ui.add_space(5.);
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
            egui::TextEdit::singleline(&mut info.title)
                .hint_text(tr("Room name"))
                .desired_width(f32::INFINITY),
        );
        ui.add(
            egui::TextEdit::singleline(&mut info.description)
                .hint_text(tr("Description"))
                .desired_width(f32::INFINITY),
        );
        for (text, max) in [(&mut info.title, 40), (&mut info.description, 120)] {
            if let Some((end, _)) = text.char_indices().nth(max) {
                text.truncate(end);
            }
        }
        if managed && p.owner.is_empty() {
            ui.checkbox(&mut setup.save, tr("Save in My rooms"));
        }
        ui.horizontal(|ui| {
            ui.label(tr("Participants"));
            ui.add(egui::DragValue::new(&mut info.capacity).clamp_range(2..=6));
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
        ui.checkbox(&mut protected, tr("Room password"));
        info.protected = u8::from(protected);
        if protected {
            ui.add(
                egui::TextEdit::singleline(&mut setup.password)
                    .password(true)
                    .desired_width(f32::INFINITY),
            );
        } else {
            setup.password.clear();
        }
        connected && (!protected || !setup.password.is_empty()) && !info.title.trim().is_empty()
    }
}
