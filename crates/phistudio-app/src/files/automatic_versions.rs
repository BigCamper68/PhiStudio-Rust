//! Automatic versions run independently of crash recovery and explicit Save.
use super::*;
use phistudio_core::{
    ProjectLocation, ProjectOptions,
    vcs::{Repository, Working},
};
use std::time::{Duration, Instant};

#[derive(PartialEq)]
struct Stamp {
    session: u64,
    chart: PathBuf,
    revision: u64,
    assets: u64,
    options: ProjectOptions,
    limit: usize,
}

#[derive(Default)]
pub(super) struct AutomaticVersions {
    timer: Option<(u64, Instant)>,
    previous: Option<Stamp>,
    pending: Option<(Stamp, Receiver<Result<(), String>>)>,
}

impl AutomaticVersions {
    pub(super) fn update(&mut self, app: &mut Workbench, now: Instant) {
        if let Some((_, rx)) = &self.pending {
            let result = match rx.try_recv() {
                Ok(value) => value,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => Err("File operation interrupted".into()),
            };
            if let Some((stamp, _)) = self.pending.take()
                && stamp.session == app.session
            {
                match result {
                    Ok(()) => self.previous = Some(stamp),
                    Err(message) => app.error = Some(message),
                }
            }
        }
        if app.multiplayer.temporary() || !app.options.automatic_versions {
            self.timer = None;
            self.previous = None;
            return;
        }
        if !app.editor_focused
            || app.modal_open()
            || app.transport.playing
            || app.files.busy
            || app.files.request.is_some()
            || app.files.recovery_loading
            || app.files.recovery.is_some()
        {
            return;
        }
        let Some((session, started)) = self.timer else {
            self.timer = Some((app.session, now));
            return;
        };
        if session != app.session {
            self.timer = Some((app.session, now));
            return;
        }
        if now.saturating_duration_since(started)
            < Duration::from_secs(
                60 * u64::from(app.options.version_interval_minutes.clamp(1, 120)),
            )
        {
            return;
        }
        self.timer = Some((session, now));
        let (Some(root), Some(workspace), Some(chart)) = (
            app.workspace.root.clone(),
            app.current_workspace(),
            app.file.clone(),
        ) else {
            return;
        };
        let stamp = Stamp {
            session,
            chart: chart.clone(),
            revision: app.editor.revision(),
            assets: app.asset_revision,
            options: app.project_options.clone(),
            limit: app.options.version_limit,
        };
        if self.previous.as_ref() == Some(&stamp) {
            return;
        }
        let location = ProjectLocation {
            chart,
            assets: app.asset_root().map(ToOwned::to_owned),
        };
        let doc = app.editor.document_snapshot();
        let options = stamp.options.clone();
        let limit = stamp.limit;
        let (tx, rx) = mpsc::channel();
        self.pending = Some((stamp, rx));
        std::thread::spawn(move || {
            let working = Working {
                document: &doc,
                location: &location,
                options: &options,
            };
            let _ = tx.send(
                Repository::scheduled_version(&root, &workspace, &working, limit)
                    .map_err(|e| e.to_string()),
            );
        });
    }
}

#[test]
fn timer_respects_preferences_playback_and_edits_without_saving() {
    use phistudio_core::{ChartDocument, Command, create_project, load_chart};
    let root = tempfile::tempdir().unwrap();
    let doc = ChartDocument::empty("Automatic", 120.).unwrap();
    let location = create_project(root.path(), &doc).unwrap();
    let mut app = Workbench::new(doc, Some(location.chart.clone()));
    app.editor_focused = true;
    app.workspace.root = Some(root.path().into());
    app.show_projects = false;
    let mut timer = AutomaticVersions::default();
    let start = Instant::now();
    timer.update(&mut app, start);
    assert!(timer.timer.is_none());
    app.options.automatic_versions = true;
    app.options.version_interval_minutes = 1;
    timer.update(&mut app, start);
    app.editor
        .execute(Command::AddNote {
            line: 0,
            note: Default::default(),
        })
        .unwrap();
    timer.update(&mut app, start + Duration::from_secs(59));
    assert!(timer.pending.is_none());
    app.transport.playing = true;
    let due = start + Duration::from_secs(60);
    timer.update(&mut app, due);
    assert!(timer.pending.is_none());
    app.transport.playing = false;
    timer.update(&mut app, due);
    assert!(timer.pending.is_some());
    let deadline = Instant::now() + Duration::from_secs(10);
    while timer.pending.is_some() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
        timer.update(&mut app, due);
    }
    assert!(app.error.is_none(), "{:?}", app.error);
    assert!(app.editor.is_dirty() && app.editor.can_undo());
    assert_eq!(load_chart(&location.chart).unwrap().note_count(), 0);
    timer.update(&mut app, due + Duration::from_secs(60));
    assert!(timer.pending.is_none());
    let working = Working {
        document: app.editor.document(),
        location: &location,
        options: &app.project_options,
    };
    let repo = Repository::open(root.path(), &app.current_workspace().unwrap(), &working).unwrap();
    assert_eq!(repo.history_storage().unwrap().automatic, 1);
}
