//! Package identity is resolved in private storage. The UI only receives
//! opaque workspace names and chart indices, never filesystem paths.
use super::{Result, Session, Value, ensure, json};
use phistudio_core::{
    ChartDocument, ImportedProject, ProjectLocation, ProjectOptions, import_project, list_projects,
    load_chart, load_project_options_with_assets, open_project, prepare_project_export,
    refresh_project_record,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Origin {
    key: String,
    index: usize,
}

#[derive(Default)]
pub(super) struct Project {
    pub options: ProjectOptions,
    pub origin: Option<Origin>,
    assets: Option<PathBuf>,
    chart: Option<PathBuf>,
}

pub struct Snapshot {
    pub revision: u64,
    pub doc: Arc<ChartDocument>,
    pub assets: Option<PathBuf>,
    pub options: ProjectOptions,
    pub generation: u64,
}

fn key(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub(super) fn packages(root: &Path) -> Result<Vec<Value>> {
    Ok(list_projects(root)?
        .projects
        .into_iter()
        .map(|p| {
            json!({
                "key":key(&p.workspace),"name":p.name,"notes":p.notes,"events":p.events
            })
        })
        .collect())
}

impl Session {
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            revision: self.editor.revision(),
            doc: self.editor.document_snapshot(),
            assets: self.project.assets.clone(),
            options: self.project.options.clone(),
            generation: self.generation,
        }
    }

    fn fetch(&self, id: &str) -> Result<ImportedProject> {
        ensure!(
            self.packages.iter().any(|p| p["key"] == id),
            "Unknown package"
        );
        Ok(open_project(
            &self.root,
            &self.root.join("projects").join(id),
        )?)
    }

    pub(super) fn browse(&mut self, id: Option<String>, name: Option<String>) -> Result<Value> {
        let project = if let Some(id) = id {
            self.fetch(&id)?
        } else {
            let name = name
                .as_deref()
                .filter(|s| !s.trim().is_empty() && s.len() <= 256)
                .unwrap_or("Imported package");
            let project = import_project(
                &self.root.join("incoming.zip"),
                &self.root.join("projects"),
                name,
                true,
            )?;
            self.packages = packages(&self.root)?;
            project
        };
        let choices = project
            .charts
            .iter()
            .map(|c| {
                json!({
                    "name":c.name,"notes":c.notes,"events":c.events,"source":key(&c.source),
                    "format":c.format.label()
                })
            })
            .collect::<Vec<_>>();
        Ok(json!({"key":key(&project.workspace),"suggested":project.suggested,"choices":choices}))
    }

    fn resolve(&self, origin: Origin) -> Result<Project> {
        let project = self.fetch(&origin.key)?;
        let chart = &project
            .charts
            .get(origin.index)
            .ok_or_else(|| anyhow::anyhow!("Unknown chart"))?
            .path;
        let options = load_project_options_with_assets(chart, Some(&project.assets))?;
        Ok(Project {
            options,
            origin: Some(origin),
            assets: Some(project.assets),
            chart: Some(chart.clone()),
        })
    }

    pub(super) fn activate(&mut self, origin: Origin) -> Result<()> {
        let project = self.resolve(origin)?;
        let chart = project.chart.as_ref().unwrap();
        self.replace(load_chart(chart)?)?;
        let _ = refresh_project_record(
            &self.root,
            &ProjectLocation {
                chart: chart.clone(),
                assets: project.assets.clone(),
            },
        );
        self.project = project;
        Ok(())
    }

    pub(super) fn reopen(&mut self, path: &Path) -> Result<()> {
        let project = match std::fs::read(path.with_extension("origin")) {
            Ok(raw) => self.resolve(serde_json::from_slice(&raw)?)?,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Project::default(),
            Err(err) => return Err(err.into()),
        };
        self.replace(load_chart(path)?)?;
        self.project = project;
        Ok(())
    }

    pub(super) fn export_zip(&self) -> Result<()> {
        let export = prepare_project_export(
            self.editor.document(),
            &self.project.options,
            self.project.assets.as_deref(),
            self.project.chart.as_deref(),
        )?;
        export.write_to(&self.root.join("outgoing.zip"))?;
        Ok(())
    }
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
pub(super) struct View {
    pub beat: f64,
    pub line: usize,
}

impl Session {
    // All writes run on the command worker. An edit remains usable when a
    // checkpoint fails (for example on a full disk), with a visible warning.
    pub(super) fn checkpoint(&self, view: View) -> Result<()> {
        if self.editor.is_dirty() {
            let location = self.project.chart.as_ref().map(|chart| ProjectLocation {
                chart: chart.clone(),
                assets: self.project.assets.clone(),
            });
            phistudio_core::save_recovery_view(
                &self.root,
                self.editor.document(),
                location,
                view.beat,
                view.line,
            )?;
        } else {
            phistudio_core::clear_recovery(&self.root)?;
        }
        Ok(())
    }

    pub(super) fn restore(&mut self) -> Result<()> {
        let Some(data) = phistudio_core::load_recovery(&self.root)? else {
            return Ok(());
        };
        let project = if let Some(location) = data.location {
            let root = self.root.join("projects").canonicalize()?;
            let relative = location.chart.strip_prefix(root)?;
            let workspace = relative
                .iter()
                .next()
                .ok_or_else(|| anyhow::anyhow!("Missing project"))?;
            let id = workspace.to_string_lossy().to_string();
            let package = self.fetch(&id)?;
            let index = package
                .charts
                .iter()
                .position(|c| c.path == location.chart)
                .ok_or_else(|| anyhow::anyhow!("Missing chart"))?;
            self.resolve(Origin { key: id, index })?
        } else {
            Project::default()
        };
        Self::validate(&data.document)?;
        self.editor = phistudio_core::Editor::recovered(data.document);
        self.project = project;
        self.generation += 1;
        self.revision += 1;
        self.restored = Some(View {
            beat: data.beat,
            line: data.line,
        });
        Ok(())
    }
}

#[derive(Serialize)]
struct Input {
    name: String,
    details: String,
}

#[derive(Default, Serialize)]
pub(super) struct Inputs {
    audio: Option<Input>,
    image: Option<Input>,
}
impl Session {
    pub(super) fn stage(&mut self, audio: bool, name: String) -> Result<Value> {
        ensure!(
            !name.trim().is_empty() && name.len() <= 1024,
            "Missing file name"
        );
        let incoming = self.root.join("incoming.media");
        ensure!(
            incoming.metadata()?.len() <= if audio { 64 } else { 32 } * 1024 * 1024,
            "File exceeds the preview limit"
        );
        let info = phistudio_prpr::inspect_media(&incoming, &name)?;
        ensure!(
            if audio {
                info.audio.is_some()
            } else {
                info.image.is_some()
            },
            "Choose a supported music or illustration file"
        );
        let input = Some(Input {
            name,
            details: info.details,
        });
        if audio {
            std::fs::rename(incoming, self.root.join("new.audio"))?;
            self.inputs.audio = input;
        } else {
            std::fs::rename(incoming, self.root.join("new.image"))?;
            self.inputs.image = input;
        }
        Ok(json!({"inputs":self.inputs}))
    }
    pub(super) fn create_with_media(&mut self, blank: Option<ChartDocument>) -> Result<()> {
        ensure!(
            blank.is_some() || self.project.origin.is_none(),
            "Use a standalone chart or create a blank project"
        );
        let (Some(audio), Some(image)) = (&self.inputs.audio, &self.inputs.image) else {
            anyhow::bail!("Choose music and an illustration first")
        };
        let media = phistudio_core::NewProjectMedia {
            audio: self.root.join("new.audio"),
            audio_name: audio.name.clone(),
            illustration: self.root.join("new.image"),
            illustration_name: image.name.clone(),
        };
        let location = phistudio_core::create_project_with_media(
            &self.root,
            blank.as_ref().unwrap_or_else(|| self.editor.document()),
            &media,
        )?;
        let workspace = location
            .assets
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Missing project resources"))?;
        self.packages = packages(&self.root)?;
        self.activate(Origin {
            key: key(workspace),
            index: 0,
        })?;
        self.inputs = Default::default();
        for path in [media.audio, media.illustration] {
            let _ = std::fs::remove_file(path);
        }
        Ok(())
    }
}
