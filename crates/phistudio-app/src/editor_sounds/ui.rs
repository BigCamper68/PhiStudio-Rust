use super::*;
use crate::{
    form::Form,
    i18n::{format, tr},
    media::{MediaFile, MediaKind},
    scroll::{TouchCombo, TouchScroll as _},
    settings_ui::controls::{pages, percent, slider, slider_form},
    theme::{self, rows},
};
use phistudio_core::{EditorSoundCategory as Category, EditorSoundPack, EditorSoundTone};

impl Workbench {
    pub(crate) fn editor_sounds_ui(&mut self, ui: &mut egui::Ui) {
        let options = &mut self.options.editor_sounds;
        let form = slider_form(ui, &["Editor sound volume", "Sound pack"]);
        ui.strong(tr("Editor sounds"));
        theme::checkbox(ui, &mut options.enabled, tr("Enable editor sounds"));
        theme::checkbox(
            ui,
            &mut options.mute_during_playback,
            tr("Mute editor sounds during playback"),
        );
        slider(
            ui,
            &form,
            "Editor sound volume",
            percent(&mut options.volume),
        );
        form.field(ui, "Sound pack", |ui| pack_selector(ui, options));
        if rows::link(ui, "Editor Sounds Manager").clicked() {
            self.sounds.open = true;
            self.sounds.delete_confirm = false;
        }
    }
    pub(crate) fn accept_editor_sound(&mut self, event: Event, file: MediaFile) {
        let target = self.sounds.import_target.take();
        let Some(pack) = self
            .options
            .editor_sounds
            .packs
            .iter_mut()
            .find(|p| Some(&p.id) == target.as_ref())
        else {
            self.error = Some("The target sound pack no longer exists".into());
            return;
        };
        let mut rule = pack.rule(event);
        if rule.files.len() >= 4 {
            self.error = Some("An action supports up to four sound variants".into());
            return;
        }
        rule.files.push(file.path().to_string_lossy().into_owned());
        pack.events.insert(event, rule);
        self.sounds.warning = None;
    }
    pub(crate) fn editor_sounds_window(&mut self, ctx: &egui::Context) {
        self.poll_sound_pack_export();
        if !self.sounds.open {
            return;
        }
        let enabled = !self.modal_open_except_editor_sounds() && !self.files.busy;
        let mut open = !enabled || !ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let screen = ctx.viewport_rect();
        let size = egui::vec2(
            (screen.width() - 32.).clamp(180., 740.),
            (screen.height() - 52.).clamp(150., 600.),
        );
        crate::i18n::window("Editor Sounds Manager")
            .open(&mut open)
            .default_size(size)
            .default_pos(screen.center() - size * 0.5)
            .resize(|r| {
                r.min_size(egui::vec2(180., 220.).min(size))
                    .max_size((screen.size() - egui::vec2(16., 32.)).max(size))
            })
            .show(ctx, |ui| {
                if !enabled {
                    ui.disable()
                }
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                self.sound_manager_contents(ui);
            });
        self.sounds.open &= open;
    }

    fn sound_manager_contents(&mut self, ui: &mut egui::Ui) {
        let old_pack = self.options.editor_sounds.selected_pack.clone();
        Form::new(ui, &["Sound pack"]).field(ui, "Sound pack", |ui| {
            pack_selector(ui, &mut self.options.editor_sounds)
        });
        let page = pages(
            ui,
            "sound-manager-page",
            ["Actions", "Manage sound packs", "Playback"],
        );
        if page != 1 || old_pack != self.options.editor_sounds.selected_pack {
            self.sounds.delete_confirm = false;
        }
        ui.separator();
        let mut pack = self.options.editor_sounds.pack().into_owned();
        let builtin = EditorSoundPack::is_builtin_id(&pack.id);
        let height = ui.available_height().max(1.);
        if page == 0 && ui.available_width() >= 520. {
            let width = (ui.available_width() * 0.33).clamp(178., 260.);
            ui.horizontal_top(|ui| {
                ui.set_height(height);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(width);
                        self.sound_action_list(ui, &mut pack, builtin, height);
                    },
                );
                ui.separator();
                ui.vertical(|ui| self.action_scroll(ui, &mut pack, builtin, height));
            });
        } else {
            egui::ScrollArea::vertical()
                .id_salt(("sound-manager-body", page))
                .min_scrolled_height(0.)
                .max_height(height)
                .touch_show_y(ui, |ui| {
                    match page {
                        1 => self.sound_pack_controls(ui),
                        2 => self.playback_settings(ui, &mut pack, builtin),
                        _ => {
                            TouchCombo::from_id_salt("sound-action")
                                .width(ui.available_width())
                                .selected_text(rows::combo(ui, tr(self.sounds.selected.label())))
                                .touch_show_ui(ui, |ui| {
                                    for category in Category::ALL {
                                        ui.strong(tr(category.label()));
                                        for event in Event::ALL
                                            .into_iter()
                                            .filter(|e| e.category() == category)
                                        {
                                            ui.selectable_value(
                                                &mut self.sounds.selected,
                                                event,
                                                tr(event.label()),
                                            );
                                        }
                                    }
                                });
                            self.sound_action_details(ui, &mut pack, builtin);
                        }
                    }
                    self.sound_warning(ui);
                });
        }
        // Pack management acts directly on the selected pack (including its name).
        if page != 1
            && !builtin
            && let Some(saved) = self
                .options
                .editor_sounds
                .packs
                .iter_mut()
                .find(|p| p.id == pack.id)
        {
            *saved = pack;
        }
    }

    fn action_scroll(
        &mut self,
        ui: &mut egui::Ui,
        pack: &mut EditorSoundPack,
        builtin: bool,
        height: f32,
    ) {
        egui::ScrollArea::vertical()
            .id_salt(("sound-action-details", self.sounds.selected as usize))
            .min_scrolled_height(0.)
            .max_height(height)
            .touch_show_y(ui, |ui| {
                ui.strong(tr(self.sounds.selected.label()));
                self.sound_action_details(ui, pack, builtin);
                self.sound_warning(ui);
            });
    }

    fn playback_settings(&mut self, ui: &mut egui::Ui, pack: &mut EditorSoundPack, builtin: bool) {
        theme::checkbox(
            ui,
            &mut self.options.editor_sounds.mute_during_playback,
            tr("Mute editor sounds during playback"),
        );
        if builtin {
            self.builtin_hint(ui);
        }
        ui.separator();
        ui.add_enabled_ui(!builtin, |ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 76.).clamp(36., 240.);
            let form = slider_form(
                ui,
                &[
                    "Built-in sound palette",
                    "Sound pitch",
                    "Repeat interval (ms)",
                ],
            );
            form.field(ui, "Built-in sound palette", |ui| {
                TouchCombo::from_id_salt("sound-pack-palette")
                    .width(ui.available_width())
                    .selected_text(rows::combo(ui, tr(pack.style.label())))
                    .touch_show_ui(ui, |ui| {
                        for style in EditorSoundStyle::ALL {
                            ui.selectable_value(&mut pack.style, style, tr(style.label()));
                        }
                    });
            });
            slider(
                ui,
                &form,
                "Sound pitch",
                egui::Slider::new(&mut pack.pitch, 0.5..=2.),
            );
            slider(
                ui,
                &form,
                "Repeat interval (ms)",
                egui::Slider::new(&mut pack.cooldown_ms, 20..=500),
            );
            ui.separator();
            ui.strong(tr("Custom category repeat interval"));
            for category in Category::ALL {
                ui.push_id(category as usize, |ui| {
                    let mut custom = pack.category_intervals.contains_key(&category);
                    if theme::checkbox(ui, &mut custom, tr(category.label())).changed() {
                        if custom {
                            pack.category_intervals.insert(category, pack.cooldown_ms);
                        } else {
                            pack.category_intervals.remove(&category);
                        }
                    }
                    if let Some(interval) = pack.category_intervals.get_mut(&category) {
                        slider(
                            ui,
                            &form,
                            "Repeat interval (ms)",
                            egui::Slider::new(interval, 20..=500),
                        );
                    }
                });
            }
        });
    }

    fn sound_warning(&self, ui: &mut egui::Ui) {
        if let Some(warning) = &self.sounds.warning {
            ui.colored_label(
                crate::theme::drag(),
                tr("Some custom sounds could not be loaded; using built-in sounds."),
            );
            ui.small(warning);
        }
    }
    fn duplicate_sound_pack(&mut self) {
        let mut pack = self.options.editor_sounds.pack().into_owned();
        pack.name = format("{0} copy", &[pack.name]);
        self.options.editor_sounds.add_pack(pack);
    }

    fn builtin_hint(&mut self, ui: &mut egui::Ui) {
        ui.small(tr("Built-in pack. Duplicate it to customize sounds."));
        let room = self.options.editor_sounds.packs.len() < EditorSoundOptions::MAX_PACKS;
        if rows::enabled_row(ui, "Duplicate sound pack", room).clicked() {
            self.duplicate_sound_pack();
        }
    }
    fn sound_pack_controls(&mut self, ui: &mut egui::Ui) {
        let builtin = EditorSoundPack::is_builtin_id(&self.options.editor_sounds.selected_pack);
        let room = self.options.editor_sounds.packs.len() < EditorSoundOptions::MAX_PACKS;
        if let Some(pack) = self.options.editor_sounds.selected_pack_mut() {
            Form::new(ui, &["Sound pack name"]).text(ui, "Sound pack name", &mut pack.name);
            ui.small(tr("Changes are saved automatically in this sound pack."));
        } else {
            ui.small(tr("Built-in pack. Duplicate it to customize sounds."));
        }
        ui.separator();
        let [new, duplicate] =
            rows::pair(ui, ("New sound pack", room), ("Duplicate sound pack", room));
        if new.clicked() {
            self.options
                .editor_sounds
                .add_pack(EditorSoundPack::default());
            self.sounds.delete_confirm = false;
        }
        if duplicate.clicked() {
            self.duplicate_sound_pack();
            self.sounds.delete_confirm = false;
        }
        let idle = self.sounds.export.is_none();
        let [import, export] = rows::pair(
            ui,
            ("Import sound pack…", room && idle),
            ("Export sound pack…", idle),
        );
        if import.clicked() {
            self.sounds.delete_confirm = false;
            self.open_media_picker(MediaKind::SoundPack);
        }
        if export.clicked() {
            let pack = self.options.editor_sounds.pack().into_owned();
            let (sender, receiver) = mpsc::channel();
            self.sounds.export = Some(receiver);
            std::thread::spawn(move || {
                let _ = sender.send(archive::export(pack).map_err(|e| format!("{e:#}")));
            });
        }
        if !builtin && !self.sounds.delete_confirm {
            ui.separator();
            if rows::row(ui, "Delete sound pack").clicked() {
                self.sounds.delete_confirm = true;
            }
        }
        if self.sounds.export.is_some() {
            ui.spinner();
        }
        if self.sounds.delete_confirm {
            ui.label(tr(
                "Delete this sound pack? Imported audio stays in the library.",
            ));
            let [left, right] = crate::theme::rows::pair(ui, ("Delete", true), ("Cancel", true));
            if left.clicked() {
                let selected = self.options.editor_sounds.selected_pack.clone();
                self.options
                    .editor_sounds
                    .packs
                    .retain(|p| p.id != selected);
                self.options.editor_sounds.selected_pack =
                    EditorSoundPack::builtin(EditorSoundStyle::Soft).id;
                self.sounds.delete_confirm = false;
            }
            if right.clicked() {
                self.sounds.delete_confirm = false;
            }
        }
    }
    fn sound_action_list(
        &mut self,
        ui: &mut egui::Ui,
        pack: &mut EditorSoundPack,
        builtin: bool,
        height: f32,
    ) {
        egui::ScrollArea::vertical()
            .min_scrolled_height(0.)
            .id_salt("sound-action-list")
            .max_height(height)
            .touch_show_y(ui, |ui| {
                for category in Category::ALL {
                    ui.strong(tr(category.label()));
                    for event in Event::ALL.into_iter().filter(|e| e.category() == category) {
                        ui.push_id(event as usize, |ui| {
                            ui.horizontal(|ui| {
                                let mut enabled = pack.rule(event).enabled;
                                if !builtin
                                    && ui.add(egui::Checkbox::without_text(&mut enabled)).changed()
                                {
                                    let mut rule = pack.rule(event);
                                    rule.enabled = enabled;
                                    pack.events.insert(event, rule);
                                }
                                if ui
                                    .add_sized(
                                        [ui.available_width(), 32.],
                                        egui::Button::selectable(
                                            self.sounds.selected == event,
                                            (tr(event.label()), egui::Atom::grow()),
                                        )
                                        .wrap(),
                                    )
                                    .clicked()
                                {
                                    self.sounds.selected = event;
                                }
                            });
                        });
                    }
                    ui.add_space(8.);
                }
            });
    }
    fn sound_action_details(
        &mut self,
        ui: &mut egui::Ui,
        pack: &mut EditorSoundPack,
        builtin: bool,
    ) {
        let event = self.sounds.selected;
        let original = pack.rule(event);
        let mut rule = original.clone();
        ui.spacing_mut().slider_width = (ui.available_width() - 76.).clamp(36., 220.);
        let form = slider_form(
            ui,
            &["Action sound volume", "Action sound pitch", "Sound tone"],
        );
        ui.add_enabled_ui(!builtin, |ui| {
            theme::checkbox(ui, &mut rule.enabled, tr("Enable this action sound"));
            slider(ui, &form, "Action sound volume", percent(&mut rule.volume));
            slider(
                ui,
                &form,
                "Action sound pitch",
                egui::Slider::new(&mut rule.pitch, 0.5..=2.),
            );
            form.field(ui, "Sound tone", |ui| {
                TouchCombo::from_id_salt("editor-sound-tone")
                    .width(ui.available_width())
                    .selected_text(rows::combo(
                        ui,
                        tr(rule.tone.unwrap_or(event.default_tone()).label()),
                    ))
                    .touch_show_ui(ui, |ui| {
                        ui.selectable_value(&mut rule.tone, None, tr("Default sound"));
                        for tone in EditorSoundTone::ALL {
                            ui.selectable_value(&mut rule.tone, Some(tone), tr(tone.label()));
                        }
                    });
            });
        });
        let (test, reset) = if builtin {
            (rows::row(ui, "Test sound").clicked(), false)
        } else {
            let [test, reset] = rows::pair(ui, ("Test sound", true), ("Reset action sound", true));
            (test.clicked(), reset.clicked())
        };
        if test {
            self.sounds.preview = Some(event);
            self.sounds.preview_slot = None;
        }
        ui.separator();
        if builtin {
            self.builtin_hint(ui);
            return;
        }
        ui.strong(format!(
            "{}    {} / 4",
            tr("Sound variants"),
            rule.files.len()
        ));
        ui.small(tr(
            "The built-in tone is used when there are no custom variants or a file is unavailable.",
        ));
        let mut remove = None;
        for (index, path) in rule.files.iter().enumerate() {
            ui.push_id(index, |ui| {
                let name = std::path::Path::new(path)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                ui.label(egui::RichText::new(name.as_ref()).color(theme::caption()));
                if let Some(info) = self.sounds.files.iter().find(|info| &info.path == path) {
                    ui.small(format!(
                        "{:.0} ms · {:.1} KiB",
                        info.duration * 1000.,
                        info.bytes as f32 / 1024.
                    ));
                    waveform(ui, &info.peaks);
                }
                let [left, right] = crate::theme::rows::pair(
                    ui,
                    ("Test sound", true),
                    ("Remove sound variant", !builtin),
                );
                if left.clicked() {
                    self.sounds.preview = Some(event);
                    self.sounds.preview_slot = Some(index);
                }
                if right.clicked() {
                    remove = Some(index);
                }
            });
        }
        if let Some(index) = remove {
            rule.files.remove(index);
        }
        if rule.files.len() > 1 {
            theme::checkbox(
                ui,
                &mut rule.random,
                tr("Random variants without immediate repeats"),
            );
            ui.small(tr("Up to four variants per action. Disable random selection to play them in sequence."));
        }
        if rows::enabled_row(
            ui,
            "Add sound variant…",
            rule.files.len() < 4 && !self.files.busy && self.sounds.export.is_none(),
        )
        .clicked()
        {
            self.sounds.import_target = Some(pack.id.clone());
            self.open_media_picker(MediaKind::EditorSound(event));
        }
        ui.small(tr("WAV, OGG, MP3 or FLAC; up to 2 seconds and 2 MiB. Imported sounds are copied to the app library."));
        if reset {
            pack.events.remove(&event);
        } else if rule != original {
            pack.events.insert(event, rule);
        }
    }
    fn poll_sound_pack_export(&mut self) {
        if self.files.busy || self.files.modal_open() || self.files.request.is_some() {
            return;
        }
        let Some(receiver) = &self.sounds.export else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("Sound pack export interrupted".into()),
        };
        self.sounds.export = None;
        match result {
            Err(error) => self.error = Some(error),
            Ok(package) => {
                #[cfg(any(target_os = "android", target_os = "ios"))]
                {
                    self.files.request = Some(crate::files::FileRequest::ReadyExport(package));
                }
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                {
                    self.files.export_path = package.name.clone();
                    self.files.export_package = Some(package);
                }
            }
        }
    }
}
fn pack_selector(ui: &mut egui::Ui, options: &mut EditorSoundOptions) {
    let pack = options.pack();
    let name = if EditorSoundPack::is_builtin_id(&pack.id) {
        tr(&pack.name)
    } else {
        pack.name.clone()
    };
    TouchCombo::from_id_salt("editor-sound-pack")
        .width(ui.available_width())
        .selected_text(rows::combo(ui, name))
        .touch_show_ui(ui, |ui| {
            for style in EditorSoundStyle::ALL {
                let pack = EditorSoundPack::builtin(style);
                ui.selectable_value(&mut options.selected_pack, pack.id, tr(&pack.name));
            }
            for pack in &options.packs {
                ui.selectable_value(&mut options.selected_pack, pack.id.clone(), &pack.name);
            }
        });
}
pub(crate) fn waveform(ui: &mut egui::Ui, peaks: &[f32]) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.), egui::Sense::hover());
    ui.painter().rect_filled(rect, 4., crate::theme::raised());
    for (index, peak) in peaks.iter().enumerate() {
        let x = rect.left() + (index as f32 + 0.5) / peaks.len() as f32 * rect.width();
        let h = peak * (rect.height() - 4.) * 0.5;
        ui.painter().line_segment(
            [
                egui::pos2(x, rect.center().y - h),
                egui::pos2(x, rect.center().y + h),
            ],
            egui::Stroke::new(1_f32, crate::theme::accent()),
        );
    }
}
