use crate::{Error, Result};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
};

pub const JSON: &str = include_str!("../manifest.json");
pub type Manifest = BTreeMap<String, Entry>;

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Entry {
    Direct(Direct),
    Addressable(Addressable),
}

#[derive(Debug, Deserialize)]
pub struct AssetId {
    pub file: String,
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct Direct {
    #[serde(flatten)]
    pub object: AssetId,
    pub filename_stem: Option<String>,
    #[serde(default)]
    pub groups: Vec<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct Addressable {
    pub object: AssetId,
    pub export_stem: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub seconds: Option<f64>,
    pub frequency: Option<u32>,
    pub channels: Option<u32>,
}

impl Entry {
    pub fn object(&self) -> &AssetId {
        match self {
            Self::Direct(x) => &x.object,
            Self::Addressable(x) => &x.object,
        }
    }
}

pub fn embedded() -> Result<Manifest> {
    serde_json::from_str(JSON).map_err(|error| Error::new(error.to_string()))
}

pub fn resolve<'a>(manifest: &'a Manifest, key: &str) -> Option<&'a Entry> {
    let item = manifest.get(key)?;
    match item {
        Entry::Direct(x) if x.filename_stem.is_none() => Some(
            manifest
                .get(&format!("{}#{}", x.object.file, x.object.id))
                .unwrap_or(item),
        ),
        _ => Some(item),
    }
}

pub fn candidates(asset_dir: &Path, item: &Entry) -> Vec<PathBuf> {
    let kind = item.object().kind.as_str();
    let (stem, dir) = match item {
        Entry::Direct(x) => (x.filename_stem.as_deref(), asset_dir.join(kind)),
        Entry::Addressable(x) if kind == "AudioClip" => (
            Some(x.export_stem.as_str()),
            asset_dir
                .parent()
                .unwrap_or_else(|| Path::new(""))
                .join("audio/results"),
        ),
        Entry::Addressable(x) if kind == "Texture2D" => {
            (Some(x.export_stem.as_str()), asset_dir.join("Profile"))
        }
        Entry::Addressable(x) => (Some(x.export_stem.as_str()), asset_dir.join(kind)),
    };
    let Some(stem) = stem else { return vec![] };
    fn leaf(s: &str) -> bool {
        !s.contains(['/', '\\', ':'])
            && matches!(
                Path::new(s).components().collect::<Vec<_>>().as_slice(),
                [Component::Normal(_)]
            )
    }
    if !leaf(stem) || !leaf(kind) {
        return vec![];
    }
    let extensions: &[&str] = match kind {
        "Sprite" | "Texture2D" => &["png", "webp", "jpg", "jpeg"],
        "Font" => &["ttf", "otf"],
        "AudioClip" => &["wav", "ogg", "mp3", "flac"],
        "Shader" => &["shader"],
        "AnimationClip" | "AnimatorController" | "Material" => &["json"],
        _ => &[],
    };
    extensions
        .iter()
        .map(|ext| dir.join(format!("{stem}.{ext}")))
        .collect()
}
