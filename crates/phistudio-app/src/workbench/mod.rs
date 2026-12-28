mod dock;
pub(crate) use dock::Panel;
mod document_view;
mod state;
use state::{FileWorkflow, TimelineState, TransportState, Windows};
mod dialogs;
mod document;
mod editing;
mod header;
mod layout;
pub(crate) use layout::EditorShell;
mod navigation;
mod properties;
mod resize;
mod sidebar;
mod summaries;
mod toolbar;
mod transport;
pub(crate) mod ui_tree;
use crate::scroll::{TouchCombo, TouchScroll as _};
use crate::theme::*;
#[cfg(test)]
use crate::timeline;
use egui::{self, Align, Frame, RichText, Sense, Vec2};
use phistudio_core::{
    Beat, ChartDocument, Command, Editor, Note, NoteId, NoteKind, load_chart, save_chart,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod project_dialogs;

#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Select,
    Place(NoteKind),
    Event,
    BoxSelect,
    Erase,
}
pub struct NoteDraft {
    pub id: NoteId,
    pub note: Note,
    pub start: String,
    pub end: String,
    pub volume: f64,
    revision: u64,
}

pub struct Workbench {
    pub(crate) lobby: crate::multiplayer::Lobby,
    pub(crate) multiplayer: crate::multiplayer::State,
    pub(crate) editor_focused: bool,
    pub(crate) updates: crate::updates::State,
    pub(crate) sounds: crate::editor_sounds::State,
    pub(crate) speed_curve: crate::speed_curve_ui::State,
    pub(crate) custom_easing: crate::custom_easing_ui::State,
    pub(crate) curve_templates: crate::custom_easing_ui::library::State,
    pub(crate) hitsound_audition: crate::hitsound_ui::HitsoundAudition,
    pub(crate) plugins: crate::plugins::State,
    pub(crate) timeline: TimelineState,
    pub(crate) transport: TransportState,
    pub(crate) windows: Windows,
    pub(crate) files: FileWorkflow,
    pub(crate) line_tools: crate::line_tools::State,
    pub(crate) multi_line: crate::multi_line::MultiLine,
    pub(crate) audio_guide: crate::audio_guide::Guide,
    pub(crate) audio_notes: crate::audio_notes_ui::State,
    pub(crate) preview: crate::preview_ui::PreviewState,
    pub(crate) video: crate::video_ui::VideoState,
    pub(crate) text_composition: crate::text_composition_ui::TextState,
    pub(crate) clipboard_history: crate::clipboard_ui::ClipboardState,
    pub(crate) presets: crate::tool_presets_ui::PresetsState,
    pub(crate) trajectory: crate::trajectory_ui::TrajectoryState,
    pub(crate) note_tracing: crate::note_tracing_ui::State,
    pub(crate) note_creation: crate::note_creation::State,
    pub(crate) noise: crate::noise_ui::State,
    pub(crate) shaders: crate::shader_ui::ShaderState,
    pub(crate) line_activity: crate::line_activity::ActivityCache,
    pub(crate) workspace: crate::workspace_ui::WorkspaceState,
    pub(crate) asset_revision: u64,
    pub(crate) playtest: crate::playtest_ui::PlaytestState,
    pub(crate) theme_role: usize,
    pub(crate) palette: Option<crate::color_ui::ColorPicker>,
    pub(crate) skins: crate::skins_ui::SkinsState,
    pub(crate) advanced: crate::advanced_ui::AdvancedState,
    pub(crate) story_tools: crate::story_tools::StoryToolsState,
    pub editor: Editor,
    pub(crate) options: phistudio_core::EditorOptions,
    pub(crate) inspector: crate::inspector::InspectorState,
    pub project_options: phistudio_core::ProjectOptions,
    pub line: usize,
    pub selected: Option<NoteId>,
    pub(crate) tools: crate::toolkit::ToolsState,
    pub skin: Option<phistudio_prpr::EditorSkin>,
    pub(crate) note_highlights: phistudio_prpr::NoteHighlights,
    pub draft: Option<NoteDraft>,
    pub events: crate::authoring_ui::EventState,
    pub(crate) line_draft: Option<crate::authoring_ui::LineDraft>,
    pub(crate) bpm_draft: Option<crate::authoring_ui::BpmDraft>,
    pub file: Option<PathBuf>,
    pub status: String,
    pub error: Option<String>,
    pub render_error: Option<String>,
    pub resource_warning: Option<String>,
    numeric_reset: Option<f64>,
    pub pixels_per_point: f32,
    pub session: u64,
    pub close_requested: bool,
    pub close_confirmed: bool,
    pub managed_storage: bool,
    pub library: Option<phistudio_core::ProjectLibrary>,
    pub(crate) project_covers: Option<crate::covers::Covers>,
    pub show_projects: bool,
    asset_directory: Option<PathBuf>,
    view: document_view::DocumentView,
}

fn sidebar_widths(screen_width: f32) -> std::ops::RangeInclusive<f32> {
    let maximum = (screen_width - 260.).clamp(140., 400.);
    190_f32.min(maximum)..=maximum
}
impl Workbench {
    pub fn new(document: ChartDocument, file: Option<PathBuf>) -> Self {
        let options = file
            .as_deref()
            .map(phistudio_core::load_project_options)
            .transpose();
        let (project_options, error) = match options {
            Ok(options) => (options.unwrap_or_default(), None),
            Err(error) => (
                phistudio_core::ProjectOptions::default(),
                Some(format!("Could not load package settings: {error}")),
            ),
        };
        Self {
            lobby: Default::default(),
            multiplayer: Default::default(),
            plugins: Default::default(),
            timeline: TimelineState::default(),
            transport: TransportState::default(),
            windows: Windows::default(),
            files: FileWorkflow::default(),
            multi_line: Default::default(),
            sounds: Default::default(),
            speed_curve: Default::default(),
            custom_easing: Default::default(),
            curve_templates: Default::default(),
            hitsound_audition: Default::default(),
            editor_focused: false,
            updates: Default::default(),
            audio_guide: Default::default(),
            audio_notes: Default::default(),
            preview: Default::default(),
            video: Default::default(),
            shaders: Default::default(),
            noise: Default::default(),
            line_activity: Default::default(),
            workspace: Default::default(),
            asset_revision: 0,
            playtest: Default::default(),
            theme_role: 0,
            palette: None,
            skins: Default::default(),
            advanced: crate::advanced_ui::AdvancedState {
                playback_rate: 1.,
                ..Default::default()
            },
            story_tools: Default::default(),
            text_composition: Default::default(),
            clipboard_history: Default::default(),
            presets: Default::default(),
            trajectory: Default::default(),
            note_tracing: Default::default(),
            note_creation: Default::default(),
            editor: Editor::new(document),
            options: phistudio_core::EditorOptions::default(),
            inspector: crate::inspector::InspectorState::default(),
            project_options,
            line: 0,
            selected: None,
            tools: crate::toolkit::ToolsState::default(),
            skin: None,
            note_highlights: Default::default(),
            draft: None,
            events: crate::authoring_ui::EventState::default(),
            line_draft: None,
            line_tools: crate::line_tools::State::default(),
            bpm_draft: None,
            file,
            status: "Select a note or a placement tool".into(),
            error,
            render_error: None,
            resource_warning: None,
            numeric_reset: None,
            pixels_per_point: 1.,
            session: 0,
            close_requested: false,
            close_confirmed: false,
            managed_storage: false,
            library: None,
            project_covers: None,
            show_projects: false,
            asset_directory: None,
            view: Default::default(),
        }
    }

    // Tests and desktop probes can render without collecting sound cues.
    #[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
    pub fn ui(&mut self, ctx: &egui::Context, canceled: bool) {
        self.poll_multiplayer(ctx);
        self.local_ui(ctx, canceled);
    }

    pub(crate) fn local_ui(&mut self, ctx: &egui::Context, canceled: bool) {
        self.macro_tick(ctx, canceled);
        self.devtools_input(ctx, canceled);
        self.editor_focused = ctx.input(|i| i.raw.focused);
        self.speed_curve.input_canceled = canceled;
        self.custom_easing.input_canceled = canceled;
        if canceled {
            self.speed_curve.cancel();
            self.custom_easing.cancel_gesture();
        }
        if self.speed_curve.open
            && (self.show_projects || self.preview.fullscreen || self.playtest.active())
        {
            self.speed_curve.close();
        }
        if self.custom_easing.open
            && (self.show_projects || self.preview.fullscreen || self.playtest.active())
        {
            self.custom_easing.close();
        }
        if canceled
            || ctx.input(|i| {
                !i.raw.focused
                    || i.events.iter().any(|event| {
                        matches!(
                            event,
                            egui::Event::Touch {
                                phase: egui::TouchPhase::Cancel,
                                ..
                            }
                        )
                    })
            })
        {
            self.cancel_plugin_editor_action();
        }
        self.plugin_editor_action_preflight();
        self.plugin_file_hook_preflight();
        self.plugin_input_preflight(ctx, canceled);
        self.poll_plugins();
        self.plugins.composition.begin_frame(ctx, canceled);
        self.plugin_provider_preflight();
        if self.plugins.working() {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
        if canceled {
            self.cancel_noise_bounds_drag();
        }
        let _language = crate::i18n::Scope::enter(self.options.language);
        crate::numeric::configure(ctx, self.options.numeric_drag);
        if let Some(feedback) = crate::numeric::take_feedback(ctx) {
            self.numeric_reset = match feedback {
                crate::numeric::Feedback::Reset(value) => Some(value),
                crate::numeric::Feedback::Valid => None,
            };
        }
        self.poll_audio_notes();
        self.pixels_per_point = ctx.pixels_per_point();
        self.maintain_editor_layout();
        let colors = self.layout_colors();
        crate::theme::apply_for_screen(ctx, &colors, self.show_projects && !self.plugins.open);
        crate::theme::gradient::update_clock(ctx, &self.options.theme_gradient);
        crate::scroll::begin_frame(ctx);
        crate::beat_input::begin_frame(ctx, canceled);
        crate::plugins::begin_canvas_frame(ctx, self.plugin_version(), canceled);
        self.release_notes_window(ctx);
        if self.playtest.active() {
            self.playtest_ui(ctx);
            return;
        }
        if !self.preview.fullscreen {
            self.update_banner(ctx);
        }
        self.capture_shortcut(ctx);
        self.color_window(ctx);
        if self.preview.expanded()
            && canceled
            && !ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Touch { .. }))
            })
        {
            self.preview.cancel_gesture();
            self.transport.playing = false;
        }
        if self.preview.fullscreen {
            self.expanded_preview_shortcuts(ctx);
        }
        if self.preview.fullscreen {
            self.fullscreen_preview(ctx);
            return;
        }
        self.line = self.line.min(self.editor.document().line_count() - 1);
        if !self.editor.is_dirty()
            && let Some(path) = self.files.pending_open.take()
        {
            self.load(path);
        }
        self.pixels_per_point = ctx.pixels_per_point();
        if canceled {
            if self.transport.scrubbing {
                self.transport.playing = false;
            }
            self.transport.scrubbing = false;
            self.timeline.drag = None;
            self.draft = None;
        }
        if self.show_projects {
            self.plugins.workspace_panel = None;
            if self.plugins.open {
                self.plugin_manager_page(ctx);
            } else {
                self.projects_home(ctx);
            }
            self.dialogs(ctx);
            return;
        }
        if !ctx.egui_wants_keyboard_input()
            && self.windows.header_menu == state::HeaderMenu::Closed
            && !egui::Popup::is_any_open(ctx)
            && !self.modal_open()
            && !self.speed_curve.open
        {
            if self.preview.placement.enabled {
                if ctx
                    .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                {
                    self.close_direct_placement();
                } else if self.preview.placement.editing() {
                    self.tool_shortcuts(ctx);
                }
            } else if self.preview.in_workspace {
                self.expanded_preview_shortcuts(ctx);
            } else {
                self.tool_shortcuts(ctx);
            }
        }
        let workspace_was_open = self.preview.in_workspace;
        // Windows are registered before the grid so an opening window also owns
        // its input on the first frame; painting still follows egui layer order.
        self.dialogs(ctx);
        self.ui_overlays(ctx);
        if self.draw_editor_layout(ctx, canceled) {
            self.devtools_window(ctx);
            return;
        }
        self.header(ctx);
        let jump = self.toolbar(ctx);
        let (resizing_sidebar, sidebar) = self.sidebar(ctx, canceled, jump);
        ctx.root_ui(|root| {
            egui::CentralPanel::default_margins()
                .frame(Frame::new())
                .show(root, |ui| {
                    if self.preview.in_workspace {
                        self.workspace_preview(
                            ui,
                            workspace_was_open && !resizing_sidebar,
                            canceled,
                        );
                    } else {
                        if self.plugins.workspace_panel.is_some() {
                            self.plugin_workspace_ui(ui);
                            return;
                        }
                        self.plugin_timeline(ui, canceled, resizing_sidebar);
                        self.paint_staged_notes(ui);
                    }
                })
        });
        if let Some(sidebar) = sidebar {
            self.finish_sidebar(ctx, sidebar);
        }
        self.devtools_window(ctx);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod performance;
