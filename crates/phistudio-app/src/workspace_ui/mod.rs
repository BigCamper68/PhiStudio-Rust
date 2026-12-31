//! Private library operations share one file worker and a compact touch window.
mod actions;
mod patterns_panel;
pub(crate) mod repository;
mod resources_panel;
mod version_tools;
mod versions_panel;
mod window;
mod worker;
use crate::{
    files::FileRequest,
    media::{MediaFile, MediaKind},
    scroll::TouchScroll as _,
    workbench::Workbench,
};
use egui::{RichText, TextureHandle};
use phistudio_core::{
    self as core, Beat, ChartDocument, ChartError, ProjectLocation, ProjectOptions,
    objects::ObjectClipboard, patterns, resources, versions,
};
use std::{
    borrow::Cow,
    path::{Path, PathBuf},
    sync::Arc,
};
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum View {
    Patterns,
    Resources,
    Versions(PathBuf),
    Project(PathBuf),
}
/// No request, stop playback, or play a decoded clip from the given second.
type Audition = Option<Option<(phistudio_prpr::ResourceAudioClip, f64)>>;
pub(crate) struct WorkspaceState {
    #[cfg(test)]
    rect: egui::Rect,
    pub storage: crate::storage_ui::Storage,
    pub root: Option<PathBuf>,
    pub view: Option<View>,
    pub patterns: Vec<patterns::PatternSummary>,
    pub resources: Vec<resources::Resource>,
    pub loading: bool,
    pub repository: repository::State,
    pub name: String,
    pub selected_pattern: Option<String>,
    pub browser: resources_panel::Browser,
    pub confirm_delete: Option<String>,
    pub confirm_restore: bool,
    pub line: usize,
    pub layer: usize,
    pub scale: f64,
    pub offset: [f64; 2],
    pub mirrored: bool,
    pub resource_target: Option<String>,
    pub renamed_state: Option<u64>,
    pub resource_undo: Option<Arc<resources::ResourceUndo>>,
    pub audition: Audition,
}
impl Default for WorkspaceState {
    fn default() -> Self {
        Self {
            #[cfg(test)]
            rect: egui::Rect::NOTHING,
            storage: Default::default(),
            root: None,
            view: None,
            patterns: vec![],
            resources: vec![],
            loading: false,
            repository: Default::default(),
            name: String::new(),
            selected_pattern: None,
            browser: Default::default(),
            confirm_delete: None,
            confirm_restore: false,
            line: 0,
            layer: 0,
            scale: 1.,
            offset: [0.; 2],
            mirrored: false,
            resource_target: None,
            renamed_state: None,
            resource_undo: None,
            audition: None,
        }
    }
}
#[derive(Clone)]
pub(crate) struct Insertion {
    line: usize,
    layer: usize,
    beat: Beat,
    scale: Beat,
    offset: [f64; 2],
    mirror: phistudio_core::tools::Mirror,
}
pub(crate) enum WorkspaceJob {
    Repository {
        workspace: PathBuf,
        revision: Option<u64>,
        action: repository::Action,
    },
    Patterns,
    SavePattern {
        name: String,
        clipboard: Arc<ObjectClipboard>,
    },
    Favorite {
        id: String,
        value: bool,
    },
    DeletePattern(String),
    InsertPattern {
        id: String,
        settings: Insertion,
    },
    Resources,
    ReviewResources,
    RemoveReviewed(Vec<resources::ReviewedFile>),
    RelinkResource {
        old: String,
        new: String,
    },
    InspectResource(String),
    ExportResource(String),
    RenameResource {
        name: String,
        filename: String,
    },
    ImportResources(Vec<MediaFile>),
    ImportResource {
        file: MediaFile,
        replace: Option<String>,
    },
    DeleteResource(String),
    UndoResource(Arc<resources::ResourceUndo>),
    Rename {
        workspace: PathBuf,
        name: String,
    },
    Duplicate {
        workspace: PathBuf,
        name: String,
    },
}
impl WorkspaceJob {
    pub fn read_only(&self) -> bool {
        matches!(
            self,
            Self::Patterns | Self::Resources | Self::ReviewResources | Self::InspectResource(_)
        )
    }
    pub fn needs_document(&self) -> bool {
        matches!(
            self,
            Self::Repository { .. }
                | Self::Resources
                | Self::InspectResource(_)
                | Self::ReviewResources
                | Self::RemoveReviewed(_)
                | Self::RelinkResource { .. }
                | Self::RenameResource { .. }
                | Self::ImportResources(_)
                | Self::ImportResource { .. }
                | Self::DeleteResource(_)
                | Self::UndoResource(_)
                | Self::Duplicate { .. }
        )
    }
    pub fn restoring(&self) -> bool {
        matches!(
            self,
            Self::Repository {
                action: repository::Action::Restore { .. },
                ..
            }
        )
    }
}
pub(crate) struct WorkspaceContext {
    pub revision: u64,
    pub root: PathBuf,
    pub document: Option<Arc<ChartDocument>>,
    pub location: Option<ProjectLocation>,
    pub options: ProjectOptions,
    pub session: u64,
}
pub(crate) enum WorkspaceResult {
    Repository {
        workspace: PathBuf,
        status: repository::History,
        notice: String,
    },
    ConfirmRestore(PathBuf, String),
    RepositoryWorking {
        workspace: PathBuf,
        copy: Box<core::vcs::WorkingCopy>,
        status: repository::History,
    },
    Comparison(PathBuf, Box<repository::Comparison>),
    HistoryStorage(PathBuf, u64, core::vcs::HistoryStorage),
    RepositoryExport(core::ProjectExport),
    Patterns(Vec<patterns::PatternSummary>),
    Insert(ObjectClipboard, Insertion),
    Resources {
        entries: Vec<resources::Resource>,
        undo: Option<resources::ResourceUndo>,
        changed: bool,
    },
    Reviewed(u64, resources::Review),
    Inspected {
        name: String,
        revision: u64,
        usages: Vec<resources::Usage>,
        preview: Result<resources_panel::Preview, String>,
    },
    ResourceExport(core::ProjectExport),
    ResourceRename(Box<resources::PreparedRename>),
    Library(core::ProjectLibrary),
}
fn invalid(s: &str) -> ChartError {
    ChartError::Invalid(s.into())
}
type ProjectSnapshot<'a> = (
    Cow<'a, ChartDocument>,
    ProjectLocation,
    ProjectOptions,
    bool,
);

fn core_path(name: &str) -> Result<PathBuf, ChartError> {
    let p = Path::new(name);
    if p.components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(invalid("Invalid resource path"));
    }
    Ok(p.to_owned())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod close_regressions;

pub(crate) fn size(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} B"),
        1024..=1048575 => format!("{:.1} KiB", bytes as f64 / 1024.),
        _ => format!("{:.2} MiB", bytes as f64 / 1048576.),
    }
}
