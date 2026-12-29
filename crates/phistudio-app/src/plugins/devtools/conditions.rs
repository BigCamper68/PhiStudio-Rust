use super::*;
use crate::{advanced_ui::RightMode, workbench::Panel as DockPage};
use designer::{choice, reference};
use phistudio_sdk::{
    Condition, Conditions, EditorPage as Page, EditorTool, GridMode, Predicate as P, UiNode,
};

impl Workbench {
    pub(crate) fn node_visible(&self, s: &UiStyle, size: egui::Vec2) -> bool {
        s.hidden != Some(true)
            && s.visible_when
                .as_ref()
                .is_none_or(|r| r.matches(|p| self.test_condition(p, size)))
    }
    pub(crate) fn node_enabled(&self, s: &UiStyle, size: egui::Vec2) -> bool {
        s.disabled != Some(true)
            && s.enabled_when
                .as_ref()
                .is_none_or(|r| r.matches(|p| self.test_condition(p, size)))
    }
    fn test_condition(&self, p: &P, size: egui::Vec2) -> bool {
        match p {
            P::Playing => self.transport.playing,
            P::NoteSelected => self.selection_counts().notes > 0,
            P::EventSelected => self.selection_counts().events > 0,
            P::Multiple => {
                let s = self.selection_counts();
                s.notes + s.events + s.story > 1
                    || self.shaders.selection_len() > 1
                    || self.noise.selection.len() > 1
            }
            P::Notes => {
                matches!(self.timeline.tool, crate::workbench::Tool::Place(_))
                    && !self.plugin_tool_active()
                    && !self.advanced.right_mode.dedicated()
            }
            P::Mode(m) => {
                self.advanced.right_mode
                    == match m {
                        GridMode::Events => RightMode::Events,
                        GridMode::Storyboard => RightMode::Storyboard,
                        GridMode::Shaders => RightMode::Shaders,
                        GridMode::NoiseFields => RightMode::NoiseFields,
                    }
            }
            P::Tool(t) => !self.plugin_tool_active() && *t == EditorTool::from(self.timeline.tool),
            P::Sidebar => self.windows.sidebar,
            P::Plugin(id) => self
                .plugins
                .registry
                .plugins
                .iter()
                .any(|p| p.manifest.id == *id),
            P::MinWidth(w) => size.x >= f32::from(*w),
            P::MinHeight(h) => size.y >= f32::from(*h),
            P::Panel(page) => {
                let panel = match page {
                    Page::Tools => DockPage::Tools,
                    Page::Line => DockPage::Line,
                    Page::Inspector => DockPage::Properties,
                    Page::Clipboard => DockPage::Clipboard,
                    Page::Selection => DockPage::Selection,
                    Page::Bpm => DockPage::Bpm,
                    Page::Edit => DockPage::Edit,
                    Page::Monitor => DockPage::Monitor,
                    Page::Settings => return self.windows.settings,
                    Page::Grid => return self.windows.grid,
                    Page::Sidebar => return self.windows.sidebar,
                    Page::Help => return self.windows.help,
                    Page::History => return self.advanced.history,
                    Page::AudioGuide => return self.audio_guide.show,
                    Page::MultiLine => return self.multi_line.show,
                    Page::Preview => return self.preview.expanded(),
                    Page::FullscreenPreview => return self.preview.fullscreen,
                    Page::Timeline => {
                        return !self.preview.expanded() && self.plugins.workspace_panel.is_none();
                    }
                    Page::Playtest => return self.playtest.setup || self.playtest.active(),
                    Page::Video => return self.video.open,
                    Page::ChartProperties => return self.advanced.metadata.is_some(),
                    Page::Resources => {
                        return matches!(
                            self.workspace.view,
                            Some(crate::workspace_ui::View::Resources)
                        );
                    }
                    Page::Patterns => {
                        return matches!(
                            self.workspace.view,
                            Some(crate::workspace_ui::View::Patterns)
                        );
                    }
                    Page::Versions => {
                        return matches!(
                            self.workspace.view,
                            Some(crate::workspace_ui::View::Versions(_))
                        );
                    }
                };
                self.windows.dock.contains(panel)
            }
        }
    }
}

fn rules(ui: &mut egui::Ui, set: &mut Conditions) {
    choice(ui, "Match", &mut set.any, &[(false, "All"), (true, "Any")]);
    let mut remove = None;
    for (i, r) in set.rules.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            let mut options = vec![
                (P::Playing, "Playing"),
                (P::NoteSelected, "Note selected"),
                (P::EventSelected, "Event selected"),
                (P::Multiple, "Multiple selection"),
                (P::Sidebar, "Sidebar"),
                (P::Notes, "Notes"),
                (P::Mode(GridMode::Events), "Events"),
                (P::Mode(GridMode::Storyboard), "Storyboard"),
                (P::Mode(GridMode::Shaders), "Shaders"),
                (P::Mode(GridMode::NoiseFields), "Noise Fields"),
                (P::MinWidth(600), "Width"),
                (P::MinHeight(400), "Height"),
                (P::Plugin(String::new()), "Plugin"),
                (P::Tool(EditorTool::Tap), "Tool"),
                (P::Panel(Page::Tools), "Panel"),
            ];
            for (p, _) in &mut options {
                if std::mem::discriminant(p) == std::mem::discriminant(&r.test)
                    && !matches!(p, P::Mode(_))
                {
                    *p = r.test.clone();
                }
            }
            choice(ui, "Condition", &mut r.test, &options);
            match &mut r.test {
                P::MinWidth(v) | P::MinHeight(v) => {
                    ui.add(egui::DragValue::new(v).prefix("≥ ").suffix(" pt"));
                }
                P::Plugin(id) => {
                    ui.text_edit_singleline(id);
                }
                P::Tool(t) => {
                    use EditorTool::*;
                    choice(
                        ui,
                        "Tool",
                        t,
                        &[
                            (Tap, "Tap"),
                            (Hold, "Hold"),
                            (Drag, "Drag"),
                            (Flick, "Flick"),
                            (Box, "Box"),
                            (Select, "Select"),
                            (Event, "+ Event"),
                            (Erase, "Erase"),
                        ],
                    );
                }
                P::Panel(p) => {
                    use Page::*;
                    choice(
                        ui,
                        "Panel",
                        p,
                        &[
                            (Tools, "Tools"),
                            (Line, "Line properties"),
                            (Bpm, "BPM"),
                            (Inspector, "Properties"),
                            (Monitor, "Line monitor"),
                            (Edit, "Edit"),
                            (Clipboard, "Clipboard"),
                            (Selection, "Selection"),
                            (Settings, "Settings"),
                            (Grid, "Grid"),
                            (Preview, "Preview"),
                            (History, "History"),
                            (AudioGuide, "Audio guide"),
                            (MultiLine, "Multiple lines"),
                        ],
                    );
                }
                _ => {}
            }
            crate::theme::checkbox(ui, &mut r.invert, tr("Invert"));
            if rows::row(ui, "Remove").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        set.rules.remove(i);
    }
    if rows::enabled_row(ui, "Add condition", set.rules.len() < 16).clicked() {
        set.rules.push(Condition {
            test: P::Playing,
            invert: false,
        });
    }
}

impl DevTools {
    pub(super) fn condition_editor(
        &mut self,
        ui: &mut egui::Ui,
        c: &mut tree::Composition,
        n: &UiNode,
    ) {
        ui.collapsing(tr("Conditions"), |ui| {
            let (visible, enabled) = self.conditions.get_or_insert_with(|| {
                (
                    *n.style.visible_when.clone().unwrap_or_default(),
                    *n.style.enabled_when.clone().unwrap_or_default(),
                )
            });
            ui.collapsing(tr("Visible when"), |ui| rules(ui, visible));
            ui.collapsing(tr("Enabled when"), |ui| rules(ui, enabled));
            if rows::row(ui, "Apply").clicked() {
                let style = UiStyle {
                    visible_when: Some(Box::new(visible.clone())),
                    enabled_when: Some(Box::new(enabled.clone())),
                    ..Default::default()
                };
                self.add(
                    c,
                    UiEdit::Style {
                        id: reference(&n.id),
                        style,
                    },
                );
            }
        });
    }
}

#[test]
fn any_all_and_negation() {
    let mut set = Conditions::default();
    assert!(set.matches(|_| false));
    set.rules = vec![
        Condition {
            test: P::Playing,
            invert: false,
        },
        Condition {
            test: P::Sidebar,
            invert: true,
        },
    ];
    assert!(set.matches(|p| *p == P::Playing));
    assert!(!set.matches(|_| true));
    set.any = true;
    assert!(set.matches(|_| true));
    assert!(!set.matches(|p| *p == P::Sidebar));
}
