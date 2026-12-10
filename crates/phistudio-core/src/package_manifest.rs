use super::{invalid, relative};
use crate::{ChartDocument, ChartError, ProjectOptions};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub(super) struct Manifest {
    pub path: PathBuf,
    format: Format,
    fields: BTreeMap<String, Option<String>>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Format {
    Csv,
    Text,
    Yaml,
}
impl Manifest {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields
            .get(key)?
            .as_deref()
            .filter(|v| !v.trim().is_empty())
    }
    pub fn resolve(&self, value: &str) -> Result<PathBuf, ChartError> {
        Ok(self
            .path
            .parent()
            .unwrap_or(Path::new(""))
            .join(relative(value.trim())?))
    }
}
fn indent(line: &str) -> usize {
    line.bytes().take_while(|c| *c == b' ').count()
}
fn comment(value: &str) -> &str {
    let mut single = false;
    let mut double = false;
    let mut chars = value.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' if double => {
                chars.next();
            }
            '\'' if !double && (single || i == 0) => {
                if single && chars.peek().is_some_and(|(_, c)| *c == '\'') {
                    chars.next();
                } else {
                    single = !single;
                }
            }
            '"' if !single && (double || i == 0) => double = !double,
            '#' if !single && !double && (i == 0 || value[..i].ends_with(char::is_whitespace)) => {
                return value[..i].trim_end();
            }
            _ => {}
        }
    }
    value
}
fn scalar(value: &str) -> Option<String> {
    if value.eq_ignore_ascii_case("null") || value == "~" {
        return None;
    }
    if (value.starts_with('"') && value.ends_with('"'))
        || (value.starts_with('\'') && value.ends_with('\''))
    {
        return Some(
            serde_yaml::from_str::<String>(value)
                .unwrap_or_else(|_| value[1..value.len() - 1].to_owned()),
        );
    }
    Some(value.to_owned())
}
fn field_key(key: &str) -> String {
    let key = key.trim().to_ascii_lowercase();
    match key.as_str() {
        "song" => "music".into(),
        "image" | "picture" => "illustration".into(),
        "artist" | "musician" => "composer".into(),
        "designer" => "charter".into(),
        _ => key,
    }
}

fn parse(path: PathBuf, format: Format, source: &str) -> Option<Manifest> {
    let source = source.trim_start_matches('\u{feff}');
    if format == Format::Csv {
        let mut reader = csv::ReaderBuilder::new()
            .flexible(true)
            .from_reader(source.as_bytes());
        let keys = reader.headers().ok()?.clone();
        let last = reader.records().last()?.ok()?;
        let fields = keys
            .iter()
            .zip(&last)
            .filter(|(key, value)| !key.trim().is_empty() && !value.trim().is_empty())
            .map(|(key, value)| (field_key(key), Some(value.to_owned())))
            .collect();
        return Some(Manifest {
            path,
            format,
            fields,
        });
    }
    let yaml = format == Format::Yaml;
    let lines: Vec<_> = source.lines().collect();
    let root = if yaml {
        lines
            .iter()
            .filter(|line| !line.trim_start().starts_with('#') && line.contains(':'))
            .map(|line| indent(line))
            .min()
            .unwrap_or(0)
    } else {
        0
    };
    let mut fields = BTreeMap::new();
    for (i, line) in lines.iter().enumerate() {
        if yaml && indent(line) != root {
            continue;
        }
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = field_key(key);
        if key.is_empty() || fields.contains_key(&key) {
            continue;
        }
        let value = if yaml {
            comment(value.trim()).trim()
        } else {
            value.trim()
        };
        let parsed = if yaml && (value.starts_with('|') || value.starts_with('>')) {
            let body = lines[i + 1..]
                .iter()
                .take_while(|line| line.trim().is_empty() || indent(line) > root)
                .map(|line| line.get(root..).unwrap_or(""))
                .collect::<Vec<_>>()
                .join("\n");
            let literal = format!("value: {value}\n{body}\n");
            serde_yaml::from_str::<BTreeMap<String, String>>(&literal)
                .ok()
                .and_then(|m| m.get("value").cloned())
        } else {
            scalar(value)
        };
        fields.insert(key, parsed);
    }
    Some(Manifest {
        path,
        format,
        fields,
    })
}
pub(super) fn read(base: &Path, files: &[PathBuf]) -> Result<Vec<Manifest>, ChartError> {
    let mut result = Vec::new();
    for path in files {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let format = match name.as_str() {
            "info.yml" | "info.yaml" => Format::Yaml,
            "info.txt" => Format::Text,
            "info.csv" => Format::Csv,
            _ => continue,
        };
        let full = base.join(path);
        if full.metadata()?.len() > 1024 * 1024 {
            continue;
        }
        let source = fs::read_to_string(full)
            .map_err(|e| invalid(format!("Could not read {}: {e}", path.display())))?;
        result.extend(parse(path.clone(), format, &source));
    }
    result.sort_by(|a, b| b.format.cmp(&a.format).then_with(|| a.path.cmp(&b.path)));
    Ok(result)
}
pub(super) const PRESENTATION_FIELDS: [&str; 2] = ["illustrator", "difficulty"];

pub(super) fn presentation_fields(
    base: &Path,
    common: &Path,
    chart: &Path,
) -> Result<BTreeMap<String, String>, ChartError> {
    let mut files = BTreeSet::new();
    for dir in [Some(common), chart.parent()].into_iter().flatten() {
        for entry in fs::read_dir(base.join(dir))? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                files.insert(dir.join(entry.file_name()));
            }
        }
    }
    let manifests = read(base, &files.into_iter().collect::<Vec<_>>())?;
    let active = relevant(&manifests, common, chart);
    Ok(PRESENTATION_FIELDS
        .into_iter()
        .filter_map(|key| first(&active, key).map(|value| (key.to_owned(), value.to_owned())))
        .collect())
}

pub(super) fn relevant<'a>(all: &'a [Manifest], common: &Path, chart: &Path) -> Vec<&'a Manifest> {
    let mut active: Vec<_> = all
        .iter()
        .filter(|m| m.path.parent() == Some(common) || m.path.parent() == chart.parent())
        .collect();
    active.sort_by(|a, b| {
        (a.path.parent() != Some(common))
            .cmp(&(b.path.parent() != Some(common)))
            .then_with(|| b.format.cmp(&a.format))
            .then_with(|| a.path.cmp(&b.path))
    });
    active
}

pub(crate) fn export_manifest(
    base: &Path,
    files: &[PathBuf],
    chart: Option<&Path>,
) -> Result<serde_yaml::Mapping, ChartError> {
    let all = read(base, files)?;
    let nearby = relevant(
        &all,
        Path::new(""),
        chart.unwrap_or(Path::new("chart.json")),
    );
    let selected = nearby
        .iter()
        .copied()
        .find(|manifest| {
            manifest
                .get("chart")
                .and_then(|path| manifest.resolve(path).ok())
                .as_deref()
                == chart
                && chart.is_some()
        })
        .or_else(|| {
            nearby
                .iter()
                .copied()
                .find(|manifest| manifest.path.parent() == chart.and_then(Path::parent))
        })
        .or_else(|| nearby.first().copied());
    let Some(manifest) = selected else {
        return Ok(serde_yaml::Mapping::new());
    };
    if manifest.format == Format::Yaml {
        let bytes = fs::read(base.join(&manifest.path))?;
        if let Ok(mapping) = serde_yaml::from_slice::<serde_yaml::Mapping>(&bytes) {
            return Ok(mapping);
        }
    }
    Ok(manifest
        .fields
        .iter()
        .filter_map(|(key, value)| {
            let key = match key.as_str() {
                "illustrator" | "intro" | "description" | "id" => key.as_str(),
                "previewstart" => "previewStart",
                "previewend" => "previewEnd",
                _ => return None,
            };
            let value = value.as_deref()?;
            let value = if matches!(key, "previewStart" | "previewEnd") {
                serde_yaml::from_str(value).ok()?
            } else {
                serde_yaml::Value::String(value.to_owned())
            };
            Some((serde_yaml::Value::String(key.to_owned()), value))
        })
        .collect())
}
fn first<'a>(manifests: &[&'a Manifest], key: &str) -> Option<&'a str> {
    manifests.iter().find_map(|m| m.get(key))
}
fn resource(
    manifests: &[&Manifest],
    files: &[PathBuf],
    chart: &Path,
    keys: &[&str],
    extensions: &[&str],
    meta: &str,
) -> Result<Option<PathBuf>, ChartError> {
    let paths: HashSet<_> = files.iter().collect();
    for manifest in manifests {
        for key in keys {
            if let Some(value) = manifest.get(key) {
                let path = manifest.resolve(value).map_err(|_| {
                    invalid(format!(
                        "Unsafe {} resource path: {value}",
                        manifest.path.display()
                    ))
                })?;
                if paths.contains(&path) {
                    return Ok(Some(path));
                }
            }
        }
    }
    if !meta.trim().is_empty()
        && let Ok(path) = relative(meta.trim())
    {
        if paths.contains(&path) {
            return Ok(Some(path));
        }
        let path = chart.parent().unwrap_or(Path::new("")).join(path);
        if paths.contains(&path) {
            return Ok(Some(path));
        }
    }
    let candidates: Vec<_> = files
        .iter()
        .filter(|p| {
            p.extension()
                .is_some_and(|e| extensions.iter().any(|ext| e.eq_ignore_ascii_case(ext)))
        })
        .collect();
    Ok(if candidates.len() == 1 {
        Some(candidates[0].clone())
    } else {
        None
    })
}
fn milliseconds(text: &str) -> Option<i64> {
    let (mantissa, exponent) = text
        .split_once(['e', 'E'])
        .map_or((text, Some(0)), |(a, b)| (a, b.parse::<i32>().ok()));
    let negative = mantissa.starts_with('-');
    let mantissa = mantissa.trim_start_matches(['-', '+']);
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if whole.is_empty() && fraction.is_empty()
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let mut n = format!("{whole}{fraction}").parse::<i128>().ok()?;
    let shift = 3_i32
        .checked_add(exponent?)?
        .checked_sub(fraction.len().try_into().ok()?)?;
    if shift >= 0 {
        n = n.checked_mul(10_i128.checked_pow(shift as u32)?)?;
    } else if shift >= -38 {
        let d = 10_i128.checked_pow((-shift) as u32)?;
        let q = n / d;
        n = q + i128::from(n % d >= (d + 1) / 2);
    } else {
        n = 0;
    }
    if negative {
        n = -n;
    }
    n.try_into().ok()
}
pub(super) fn options(
    manifests: &[&Manifest],
    files: &[PathBuf],
    chart: &Path,
    assets: &Path,
    document: &ChartDocument,
    source_name: &str,
) -> Result<ProjectOptions, ChartError> {
    let meta = &document.as_json()["META"];
    let relative_asset = |path: Option<PathBuf>| {
        path.map(|p| {
            p.strip_prefix(assets)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .map_err(|_| invalid("Resource is outside the package asset root"))
        })
        .transpose()
    };
    let mut options = ProjectOptions {
        music: relative_asset(resource(
            manifests,
            files,
            chart,
            &["music", "song"],
            &["ogg", "mp3", "wav", "flac", "m4a", "aac"],
            meta["song"].as_str().unwrap_or(""),
        )?)?,
        illustration: relative_asset(resource(
            manifests,
            files,
            chart,
            &["illustration", "picture", "background"],
            &["png", "jpg", "jpeg", "webp", "bmp"],
            meta["background"].as_str().unwrap_or(""),
        )?)?,
        ..ProjectOptions::default()
    };
    for key in ["name", "composer", "charter", "level"]
        .into_iter()
        .chain(PRESENTATION_FIELDS)
    {
        let authored = meta[key]
            .as_str()
            .unwrap_or(if key == "name" { "Untitled" } else { "" })
            .to_owned();
        let display = first(manifests, key).map(str::to_owned).unwrap_or_else(|| {
            if key == "name" && (authored.trim().is_empty() || authored == "Untitled") {
                let lower = source_name.to_ascii_lowercase();
                if lower.ends_with(".zip") || lower.ends_with(".pez") {
                    source_name[..source_name.len() - 4].to_owned()
                } else {
                    source_name.to_owned()
                }
            } else {
                authored.clone()
            }
        });
        options.authored.insert(key.into(), authored);
        options.display.insert(key.into(), display);
    }
    let yaml: Vec<_> = manifests
        .iter()
        .copied()
        .filter(|m| m.format == Format::Yaml)
        .collect();
    options.manifest_offset_ms = first(&yaml, "offset")
        .and_then(|v| milliseconds(v.trim()))
        .unwrap_or(0);
    options.background_dim = first(manifests, "backgrounddim")
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite() && (0. ..=1.).contains(v));
    options.use_rpe_170_speed =
        first(&yaml, "userpe170speed").is_some_and(|v| v.eq_ignore_ascii_case("true"));
    options.note_uniform_scale =
        first(&yaml, "noteuniformscale").is_some_and(|v| v.eq_ignore_ascii_case("true"));
    options.hold_partial_cover =
        first(&yaml, "holdpartialcover").is_some_and(|v| v.eq_ignore_ascii_case("true"));
    options.force_aspect_ratio =
        first(&yaml, "forceaspectratio").is_some_and(|v| v.eq_ignore_ascii_case("true"));
    options.use_attach_ui_fix =
        first(&yaml, "useattachuifix").map(|v| v.eq_ignore_ascii_case("true"));
    options.aspect_ratio = first(manifests, "aspectratio")
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|v| v.is_finite() && *v > 0.);
    Ok(options)
}
