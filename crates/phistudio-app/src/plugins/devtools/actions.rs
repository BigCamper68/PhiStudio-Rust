use super::*;
use designer::{choice, reference};
use phistudio_sdk::{
    EditorAction as A, EditorPage as P, EditorTool as T, Gestures, GridMode as G, UiContent,
    UiNode, UiStep as S,
};

fn list(ui: &mut egui::Ui, steps: &mut Vec<S>, cmds: &[(String, String)]) {
    let mut options = vec![
        (S::Save, "Save"),
        (S::Editor(A::SetPlayback { playing: true }), "Play"),
        (S::Editor(A::SetPlayback { playing: false }), "Pause"),
        (S::Sidebar(true), "Show sidebar"),
        (S::Sidebar(false), "Hide sidebar"),
        (S::Toolbar(true), "Show toolbar"),
        (S::Toolbar(false), "Hide toolbar"),
        (S::Wait(250), "Wait"),
    ];
    for (page, key) in [
        (P::Tools, "Tools"),
        (P::Edit, "Edit"),
        (P::Line, "Line properties"),
        (P::Bpm, "BPM"),
        (P::Monitor, "Line monitor"),
        (P::Inspector, "Properties"),
        (P::Selection, "Selection"),
        (P::Clipboard, "Clipboard"),
        (P::Preview, "Preview"),
        (P::FullscreenPreview, "Fullscreen preview"),
        (P::Timeline, "Timeline"),
        (P::Settings, "Settings"),
        (P::Grid, "Grid"),
        (P::History, "History"),
        (P::MultiLine, "Multiple lines"),
        (P::AudioGuide, "Audio guide"),
        (P::Help, "Help"),
        (P::Video, "Export MP4…"),
        (P::Resources, "Project resources…"),
        (P::Playtest, "Playtest…"),
        (P::Patterns, "Patterns…"),
        (P::Versions, "Version history"),
        (P::ChartProperties, "Chart properties…"),
    ] {
        options.push((S::Editor(A::Navigate { page }), key));
    }
    for (tool, key) in [
        (T::Tap, "Tap"),
        (T::Hold, "Hold"),
        (T::Drag, "Drag"),
        (T::Flick, "Flick"),
        (T::Event, "+ Event"),
        (T::Select, "Select"),
        (T::Box, "Box"),
        (T::Erase, "Erase"),
    ] {
        options.push((S::Editor(A::SetTool { tool }), key));
    }
    for (mode, key) in [
        (G::Events, "Events"),
        (G::Storyboard, "Storyboard"),
        (G::Shaders, "Shaders"),
        (G::NoiseFields, "Noise Fields"),
    ] {
        options.push((S::Editor(A::SetMode { mode }), key));
    }
    let labels: Vec<_> = cmds.iter().map(|(p, id)| format!("{p} / {id}")).collect();
    for ((plugin, id), key) in cmds.iter().zip(&labels) {
        options.push((
            S::Command {
                plugin: plugin.clone(),
                id: id.clone(),
            },
            key,
        ));
    }
    let mut remove = None;
    let mut up = None;
    for (i, s) in steps.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            if matches!(s, S::Wait(_))
                && let Some((wait, _)) = options
                    .iter_mut()
                    .find(|(step, _)| matches!(step, S::Wait(_)))
            {
                *wait = s.clone();
            }
            choice(ui, "Action", s, &options);
            if let S::Wait(v) = s {
                ui.add(egui::Slider::new(v, 0..=5000).suffix(" ms"));
            }
            let [move_up, delete] = rows::pair(ui, ("Move up", i > 0), ("Remove", true));
            if delete.clicked() {
                remove = Some(i);
            }
            if move_up.clicked() {
                up = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        steps.remove(i);
    } else if let Some(i) = up {
        steps.swap(i, i - 1);
    }
    if rows::enabled_row(ui, "Add action", steps.len() < 16).clicked() {
        steps.push(S::Editor(A::Navigate { page: P::Tools }));
    }
}

pub(super) fn editor(ui: &mut egui::Ui, g: &mut Gestures, cmds: &[(String, String)]) {
    ui.label(tr("On tap"));
    list(ui, &mut g.tap, cmds);
    ui.collapsing(tr("Long press"), |ui| list(ui, &mut g.hold, cmds));
    ui.collapsing(tr("Double tap"), |ui| list(ui, &mut g.double, cmds));
}

impl DevTools {
    pub(super) fn actions_editor(
        &mut self,
        ui: &mut egui::Ui,
        c: &mut tree::Composition,
        n: &UiNode,
    ) {
        if !designer::action(n) {
            return;
        }
        ui.collapsing(tr("Macro"), |ui| {
            let gestures = self.actions.get_or_insert_with(|| match &n.content {
                UiContent::Macro { gestures, .. } => *gestures.clone(),
                _ => Gestures::default(),
            });
            editor(ui, gestures, &self.commands);
            if rows::enabled_row(ui, "Replace action", gestures.valid()).clicked() {
                let name = n.style.title.clone().unwrap_or_else(|| match &n.content {
                    UiContent::Macro { title, .. } | UiContent::Button { title, .. } => {
                        title.clone()
                    }
                    _ => n.id.rsplit('.').next().unwrap_or("Macro").to_string(),
                });
                let id = reference(&n.id);
                let mut patch = c.draft.clone();
                patch.edits.push(UiEdit::Replace {
                    id: id.clone(),
                    content: UiContent::Macro {
                        title: name,
                        gestures: Box::new(gestures.clone()),
                    },
                });
                let mut style = n.style.clone();
                style.icon = None;
                style.font = None;
                if style != UiStyle::default() {
                    patch.edits.push(UiEdit::Style { id, style });
                }
                self.apply(c, patch);
                self.actions = None;
            }
        });
    }
}
