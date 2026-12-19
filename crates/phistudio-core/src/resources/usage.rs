//! Explicit RPE media fields. Arbitrary strings are still counted for deletion
//! protection, but are never treated as editable paths.
use super::*;
use crate::{NoteId, note_extras::SOUND_GAIN_KEY};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Usage {
    Texture(usize),
    Hitsound(NoteId),
    GainSource(NoteId),
    GainRendered(NoteId),
    Music,
    Background,
    PackageMusic,
    PackageIllustration,
}

impl Usage {
    pub(super) fn pointer(self) -> Option<String> {
        Some(match self {
            Self::Texture(line) => format!("/judgeLineList/{line}/Texture"),
            Self::Hitsound(id) | Self::GainSource(id) | Self::GainRendered(id) => {
                let field = match self {
                    Self::Hitsound(_) => "hitsound".to_owned(),
                    Self::GainSource(_) => format!("{SOUND_GAIN_KEY}/source"),
                    _ => format!("{SOUND_GAIN_KEY}/rendered"),
                };
                format!("/judgeLineList/{}/notes/{}/{field}", id.line, id.index)
            }
            Self::Music => "/META/song".into(),
            Self::Background => "/META/background".into(),
            Self::PackageMusic | Self::PackageIllustration => return None,
        })
    }
}

pub fn usages(doc: &ChartDocument, options: &ProjectOptions, name: &str) -> Vec<Usage> {
    let mut found = Vec::new();
    visit(doc, options, |path, usage| {
        if path == name || (path.contains('\\') && path.replace('\\', "/") == name) {
            found.push(usage);
        }
    });
    found
}

pub(super) fn visit(
    doc: &ChartDocument,
    options: &ProjectOptions,
    mut visit: impl FnMut(&str, Usage),
) {
    let mut check = |value: Option<&str>, usage| {
        if let Some(path) = value.filter(|s| !s.is_empty()) {
            visit(path, usage);
        }
    };
    let root = doc.as_json();
    check(root["META"]["song"].as_str(), Usage::Music);
    check(root["META"]["background"].as_str(), Usage::Background);
    check(options.music.as_deref(), Usage::PackageMusic);
    check(options.illustration.as_deref(), Usage::PackageIllustration);
    for (line, raw) in root["judgeLineList"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        check(raw["Texture"].as_str(), Usage::Texture(line));
        for (index, note) in raw["notes"].as_array().into_iter().flatten().enumerate() {
            let id = NoteId { line, index };
            check(
                note.get("hitsound").and_then(Value::as_str),
                Usage::Hitsound(id),
            );
            if let Some(gain) = note.get(SOUND_GAIN_KEY) {
                check(gain["source"].as_str(), Usage::GainSource(id));
                check(gain["rendered"].as_str(), Usage::GainRendered(id));
            }
        }
    }
}
