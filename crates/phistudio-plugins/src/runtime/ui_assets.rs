//! Decode package resources off the rendering thread.
use super::*;

pub enum UiAsset {
    Icon([usize; 2], Vec<u8>),
    Font(Vec<u8>),
}

impl Worker {
    pub(super) fn prepare_ui_assets(
        &self,
        plugin: &str,
        patch: &UiPatch,
        assets: &mut BTreeMap<String, UiAsset>,
    ) -> Result<(), String> {
        if !patch.edits.iter().any(
            |e| matches!(e,UiEdit::Style{style,..} if style.font.is_some()||style.icon.is_some()),
        ) {
            return Ok(());
        }
        let root = self.package_roots.get(plugin).ok_or("Missing UI package")?;
        crate::Package::open(root)?.prepare_patch_assets(patch, assets)
    }
}
impl crate::Package {
    pub(crate) fn prepare_patch_assets(
        &self,
        patch: &UiPatch,
        assets: &mut BTreeMap<String, UiAsset>,
    ) -> Result<(), String> {
        let plugin = &self.manifest.id;
        for edit in &patch.edits {
            let UiEdit::Style { style, .. } = edit else {
                continue;
            };
            for (file, font) in [(&style.font, true), (&style.icon, false)] {
                let Some(path) = file else { continue };
                let key = ui_node_id(plugin, path);
                if let Some(asset) = assets.get(&key) {
                    if matches!(asset, UiAsset::Font(_)) != font {
                        return Err("Ambiguous UI resource type".into());
                    }
                    continue;
                }
                if assets.len() >= 32
                    || (font
                        && assets
                            .values()
                            .filter(|a| matches!(a, UiAsset::Font(_)))
                            .count()
                            >= 4)
                {
                    return Err("Too many UI resources".into());
                }
                let data = self.asset(path, 1 << 20)?;
                let asset = if font {
                    ab_glyph::FontRef::try_from_slice(&data).map_err(|_| "Invalid UI font")?;
                    UiAsset::Font(data)
                } else {
                    let mut reader = image::ImageReader::with_format(
                        std::io::Cursor::new(data),
                        image::ImageFormat::Png,
                    );
                    let mut limits = image::Limits::default();
                    limits.max_image_width = Some(256);
                    limits.max_image_height = Some(256);
                    limits.max_alloc = Some(4 << 20);
                    reader.limits(limits);
                    let icon = reader.decode().map_err(|e| e.to_string())?.into_rgba8();
                    UiAsset::Icon(
                        [icon.width() as usize, icon.height() as usize],
                        icon.into_raw(),
                    )
                };
                assets.insert(key, asset);
            }
        }
        Ok(())
    }
}
