//! Private project creation and reversible removal.
mod trash;
use crate::{ChartDocument, ChartError, ProjectLocation, save_chart};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
pub use trash::{
    TrashedProject, clean_project_trash, discard_trashed_project, restore_project, trash_project,
};
const MIB: u64 = 1024 * 1024;
fn invalid(message: impl Into<String>) -> ChartError {
    ChartError::Invalid(message.into())
}
fn directory(root: &Path, name: &str) -> Result<PathBuf, ChartError> {
    let root = root.canonicalize()?;
    let path = root.join(name);
    fs::create_dir_all(&path)?;
    let path = path.canonicalize()?;
    if !path.starts_with(&root) {
        return Err(invalid("Project storage is outside private storage"));
    }
    Ok(path)
}
#[derive(Clone, Debug)]
pub struct NewProjectMedia {
    pub audio: PathBuf,
    pub audio_name: String,
    pub illustration: PathBuf,
    pub illustration_name: String,
}
fn filename(name: &str, stem: &str, fallback: &str) -> String {
    let extension = Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty() && s.len() <= 10 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or(fallback);
    format!("{stem}.{}", extension.to_ascii_lowercase())
}
fn copy_media(source: &Path, destination: &Path, limit: u64) -> Result<(), ChartError> {
    let input = File::open(source)?;
    let metadata = input.metadata()?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > limit {
        return Err(invalid(
            "Media must be a nonempty file within the size limit",
        ));
    }
    let mut output = File::create(destination)?;
    let copied = io::copy(&mut input.take(limit + 1), &mut output)?;
    if copied == 0 || copied > limit {
        return Err(invalid("Media exceeds the size limit"));
    }
    output.flush()?;
    output.sync_all()?;
    Ok(())
}
pub fn create_project_with_media(
    root: &Path,
    document: &ChartDocument,
    media: &NewProjectMedia,
) -> Result<ProjectLocation, ChartError> {
    let projects = crate::library::projects_root(root)?;
    let staged = tempfile::Builder::new()
        .prefix("project-")
        .tempdir_in(directory(root, "staging")?)?;
    let audio = filename(&media.audio_name, "audio", "audio");
    let illustration = filename(&media.illustration_name, "illustration", "image");
    copy_media(&media.audio, &staged.path().join(&audio), 128 * MIB)?;
    copy_media(
        &media.illustration,
        &staged.path().join(&illustration),
        32 * MIB,
    )?;
    let mut value = document.as_json().clone();
    value["META"]["song"] = audio.clone().into();
    value["META"]["background"] = illustration.clone().into();
    let document = ChartDocument::from_value(value)?;
    save_chart(&document, &staged.path().join("chart.json"))?;
    let manifest = serde_yaml::to_string(&serde_json::json!({"name": document.name(), "chart": "chart.json", "music": &audio, "illustration": &illustration})).map_err(|e| invalid(e.to_string()))?;
    let mut file = File::create(staged.path().join("info.yml"))?;
    file.write_all(manifest.as_bytes())?;
    file.sync_all()?;
    crate::package::describe_created_project(staged.path(), &document, &audio, &illustration)?;
    let workspace = projects.join(staged.path().file_name().unwrap());
    fs::rename(staged.path(), &workspace)?;
    let _ = staged.keep();
    Ok(ProjectLocation {
        chart: workspace.join("chart.json"),
        assets: Some(workspace),
    })
}
