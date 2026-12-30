use crate::{
    files::FileRequest,
    media::{MediaFile, MediaKind},
    scroll::TouchCombo,
    workbench::Workbench,
};
#[derive(Default)]
pub(crate) struct SkinsState {
    pub root: Option<std::path::PathBuf>,
    pub entries: Vec<phistudio_core::skins::SkinEntry>,
    pub loaded: bool,
    delete: Option<String>,
}
impl Workbench {
    pub(crate) fn accept_skin_file(&mut self, file: MediaFile) {
        self.files.request = Some(FileRequest::ImportSkin(file));
    }
    pub(crate) fn skins_ui(&mut self, ui: &mut egui::Ui) {
        ui.strong(crate::i18n::tr("Resource skins"));
        let selected = self
            .options
            .skin
            .as_ref()
            .and_then(|id| self.skins.entries.iter().find(|e| &e.id == id));
        TouchCombo::from_id_salt("resource-skin")
            .width(ui.available_width())
            .selected_text(crate::theme::rows::combo(
                ui,
                selected.map_or_else(
                    || crate::i18n::tr("Phigros Official · Default"),
                    |e| e.name.clone(),
                ),
            ))
            .touch_show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut self.options.skin,
                    None,
                    crate::i18n::tr("Phigros Official · Default"),
                );
                for skin in &self.skins.entries {
                    ui.selectable_value(
                        &mut self.options.skin,
                        Some(skin.id.clone()),
                        format!("{} · {}", skin.name, skin.author),
                    );
                }
            });
        if let Some(skin) = self
            .options
            .skin
            .as_ref()
            .and_then(|id| self.skins.entries.iter().find(|e| &e.id == id))
        {
            ui.label(format!("{} · {}", skin.name, skin.author));
            if !skin.description.is_empty() {
                ui.small(&skin.description);
            }
        } else {
            ui.small(crate::i18n::tr("Phigros Official by PigeonGames"));
        }
        let [left, right] = crate::theme::rows::pair(
            ui,
            ("Import skin ZIP…", true),
            ("Delete skin…", self.options.skin.is_some()),
        );
        if left.clicked() {
            self.open_media_picker(MediaKind::Skin);
        }
        if right.clicked() {
            self.skins.delete = self.options.skin.clone();
        }
        if let Some(id) = self.skins.delete.clone() {
            ui.label(crate::i18n::tr(
                "Delete this imported skin from the library?",
            ));
            let [left, right] =
                crate::theme::rows::pair(ui, ("Delete skin", true), ("Cancel", true));
            if left.clicked() {
                self.files.request = Some(FileRequest::DeleteSkin(id));
                self.skins.delete = None;
            }
            if right.clicked() {
                self.skins.delete = None;
            }
        }
        ui.small(crate::i18n::tr("One skin supplies Preview and the note grid: normal/highlighted notes, Hold atlases, hitsounds, hit effects and line colors. Imported files remain unchanged."));
    }
}
