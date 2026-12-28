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
