pub(crate) mod controls;
use crate::{form::Form, theme::rows};
use crate::{
    i18n::tr,
    scroll::{TouchCombo, TouchScroll as _},
    workbench::Workbench,
};
use controls::{percent, slider, slider_form};
use phistudio_core::{ComboLabel, HudStyle};

pub(crate) fn combo_label_field(ui: &mut egui::Ui, form: &Form, value: &mut ComboLabel) {
    form.field(ui, "Combo label", |ui| {
        TouchCombo::from_id_salt("combo-label")
            .width(ui.available_width())
            .selected_text(rows::combo(ui, value.text()))
            .touch_show_ui(ui, |ui| {
                for label in ComboLabel::ALL {
                    ui.selectable_value(value, label, label.text());
                }
            });
    });
}

pub(crate) fn hud_style_combo(
    ui: &mut egui::Ui,
    style: &mut HudStyle,
    width: f32,
) -> egui::Response {
    TouchCombo::from_id_salt("hud-style")
        .width(width)
        .selected_text(crate::theme::rows::combo(ui, tr(style.label())))
        .touch_show_ui(ui, |ui| {
            for choice in HudStyle::ALL {
                ui.selectable_value(style, choice, tr(choice.label()));
            }
        })
        .response
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Category {
    #[default]
    General,
    Appearance,
    Editing,
    Preview,
    Audio,
    Input,
    Multiplayer,
    Storage,
    About,
}

#[derive(Default)]
pub(crate) struct Navigation {
    pub(crate) category: Category,
    query: String,
}

impl Navigation {
    pub(crate) fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }
}

struct Group {
    draw: fn(&mut Workbench, &mut egui::Ui),
    labels: &'static [&'static str],
}

impl Category {
    const ALL: [Self; 9] = [
        Self::General,
        Self::Appearance,
        Self::Editing,
        Self::Preview,
        Self::Audio,
        Self::Input,
        Self::Multiplayer,
        Self::Storage,
        Self::About,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Editing => "Editing",
            Self::Preview => "Preview",
            Self::Audio => "Audio",
            Self::Input => "Input and shortcuts",
            Self::Multiplayer => "Multiplayer",
            Self::Storage => "Storage and recovery",
            Self::About => "About the project",
        }
    }

    fn groups(self) -> &'static [Group] {
        match self {
            Self::General => &[
                Group {
                    draw: Workbench::settings_language,
                    labels: &["Language"],
                },
                Group {
                    draw: Workbench::settings_interface,
                    labels: &["Fullscreen application", "Interface size"],
                },
                Group {
                    draw: Workbench::settings_reset,
                    labels: &["Reset editor preferences"],
                },
            ],
            Self::Appearance => &[
                Group {
                    draw: Workbench::theme_settings,
                    labels: &["Theme", "Theme color…", "Customize…", "Reset theme"],
                },
                Group {
                    draw: Workbench::gradient_settings,
                    labels: &[
                        "Background gradient",
                        "Enable gradient",
                        "Gradient fill",
                        "Gradient angle",
                        "Color stops",
                        "Center X",
                        "Center Y",
                        "Reverse gradient direction",
                        "Edit stop color…",
                        "Stop position",
                        "Add color stop",
                        "Remove color stop",
                        "Reverse color animation",
                        "Gradient opacity",
                        "Stop opacity",
                        "Animate gradient",
                        "Color animation",
                        "Cycle duration",
                        "Hue range",
                    ],
                },
                Group {
                    draw: Workbench::skins_ui,
                    labels: &["Resource skins", "Import skin ZIP…", "Delete skin…"],
                },
            ],
            Self::Editing => &[
                Group {
                    draw: Workbench::settings_handles,
                    labels: &["Selection handles", "Presets"],
                },
                Group {
                    draw: Workbench::creation_defaults_buttons,
                    labels: &[
                        "New note defaults",
                        "New line defaults",
                        "Use selected note as defaults",
                    ],
                },
                Group {
                    draw: Workbench::settings_grid,
                    labels: &[
                        "Snap time to grid",
                        "Snap note X to lanes",
                        "Grid note width",
                        "Subdivision lines",
                        "Beat labels",
                    ],
                },
                Group {
                    draw: Workbench::settings_editor,
                    labels: &[
                        "Show note textures instead of text on the toolbar",
                        "Jump to changed objects on Undo / Redo",
                        "Connect following event after value edits",
                        "Warn before discarding event edits",
                        "Copy multi-selection automatically",
                    ],
                },
            ],
            Self::Preview => &[
                Group {
                    draw: Workbench::settings_preview_layout,
                    labels: &[
                        "Preview behind grids",
                        "Grid preview brightness",
                        "Note scale",
                    ],
                },
                Group {
                    draw: Workbench::settings_preview_effects,
                    labels: &[
                        "Mark active line ID",
                        "Highlight current line preview",
                        "Show HUD",
                        "HUD style",
                        "Combo label",
                        "Enable chart shaders",
                        "Lightweight Noise Fields",
                        "Hit effects",
                        "Simultaneous note highlight",
                        "Show accuracy",
                    ],
                },
            ],
            Self::Audio => &[
                Group {
                    draw: Workbench::settings_playback,
                    labels: &[
                        "Music volume",
                        "Hitsound volume",
                        "Tap delay (ms)",
                        "Hold delay (ms)",
                        "Flick delay (ms)",
                        "Tap / Flick delay (ms)",
                        "Drag delay (ms)",
                    ],
                },
                Group {
                    draw: Workbench::editor_sounds_ui,
                    labels: &[
                        "Editor sounds",
                        "Enable editor sounds",
                        "Editor sound volume",
                        "Mute editor sounds during playback",
                        "Editor Sounds Manager",
                        "Sound pack",
                    ],
                },
                Group {
                    draw: Workbench::settings_audio_guide,
                    labels: &[
                        "Audio guide",
                        "Waveform behind notes",
                        "Waveform opacity",
                        "Waveform gain",
                        "Sound attack markers",
                        "Attack sensitivity",
                        "Minimum attack gap (ms)",
                        "Frequency focus",
                        "Generate notes from markers…",
                        "Reset audio guide settings",
                    ],
                },
            ],
            Self::Input => &[
                Group {
                    draw: Workbench::settings_shortcuts,
                    labels: &["Keyboard shortcuts…"],
                },
                Group {
                    draw: Workbench::settings_numeric,
                    labels: &[
                        "Swipe numeric fields",
                        "Numeric swipe sensitivity",
                        "Snap numeric swipes to a step",
                        "Numeric swipe step",
                    ],
                },
                Group {
                    draw: Workbench::settings_scroll_speed,
                    labels: &["Scroll speed"],
                },
            ],
            Self::Multiplayer => &[
                Group {
                    draw: Workbench::settings_presence,
                    labels: &[
                        "Presence",
                        "Show participants",
                        "Participant lines",
                        "Nicknames",
                        "Seek bar markers",
                        "Show other judge lines",
                        "Line opacity",
                        "Smooth movement",
                        "Hide during playback",
                        "Hide inactive participants",
                    ],
                },
                Group {
                    draw: Workbench::settings_cursors,
                    labels: &[
                        "Cursors and selections",
                        "Show cursors",
                        "Show touches",
                        "Cursor opacity",
                        "Show selections",
                        "Show editing previews",
                        "Object authorship",
                    ],
                },
                Group {
                    draw: Workbench::settings_sharing,
                    labels: &["What I share", "Share my cursor", "Share my selection"],
                },
                Group {
                    draw: Workbench::settings_chat,
                    labels: &[
                        "Chat",
                        "Chat overlay",
                        "Chat opacity",
                        "Message duration",
                        "Visible messages",
                        "Hide chat during playback",
                    ],
                },
                Group {
                    draw: Workbench::settings_room_copies,
                    labels: &["Save joined projects locally"],
                },
                Group {
                    draw: Workbench::settings_host,
                    labels: &[
                        "Host controls",
                        "Confirm guest deletions from (0 = off)",
                        "Messages per participant in 2 seconds",
                    ],
                },
            ],
            Self::Storage => &[
                Group {
                    draw: Workbench::settings_storage,
                    labels: &[
                        "Storage usage",
                        "Clear cache",
                        "Temporary files",
                        "Unused working copies",
                        "Removed plugins",
                        "Separation models",
                        "Unused editor sounds",
                        "Automatic cleanup",
                        "Scan project resources",
                        "Version history",
                        "Room cache limit (MiB)",
                        "Keep downloads (days)",
                        "Keep partial files (hours)",
                        "Keep removed plugins (days)",
                    ],
                },
                Group {
                    draw: Workbench::settings_recovery,
                    labels: &[
                        "Recovery interval (s)",
                        "Automatic versions",
                        "Interval (min)",
                        "Versions to keep",
                        "Preferences are saved automatically, separately from chart data.",
                    ],
                },
            ],
            Self::About => &[Group {
                draw: Workbench::about_ui,
                labels: &[
                    "PhiStudio Rust",
                    "Project on GitHub",
                    "Check for updates now",
                    "Check for updates on startup",
                    "Release notes",
                    "BigCamper68",
                ],
            }],
        }
    }
}

fn matches(terms: &[String], labels: &[&str]) -> bool {
    terms.is_empty()
        || labels.iter().any(|label| {
            let source = label.to_lowercase();
            let local = tr(label).to_lowercase();
            terms
                .iter()
                .all(|term| source.contains(term) || local.contains(term))
        })
}

// Keep the same rail length across cards. Allow space for the editable
// value, including units, and move captions above the rail on narrow screens.
const SLIDER_VALUE_WIDTH: f32 = 76.;

fn labeled_slider(ui: &mut egui::Ui, label: &str, slider: egui::Slider<'_>) -> egui::Response {
    let caption = tr(label);
    let width = ui
        .painter()
        .layout_no_wrap(
            caption.clone(),
            egui::TextStyle::Body.resolve(ui.style()),
            ui.visuals().text_color(),
        )
        .size()
        .x;
    if ui.available_width() >= ui.spacing().slider_width + SLIDER_VALUE_WIDTH + width {
        ui.add(slider.text(caption))
    } else {
        let label = ui.label(caption);
        ui.add(slider).labelled_by(label.id)
    }
}

fn multiplayer_slider(
    ui: &mut egui::Ui,
    form: &crate::form::Form,
    label: &str,
    slider: egui::Slider<'_>,
) {
    if ui.available_width() < ui.spacing().slider_width + SLIDER_VALUE_WIDTH + 128. {
        let label = ui.label(tr(label));
        ui.add(slider).labelled_by(label.id);
    } else {
        form.field(ui, label, |ui| ui.add(slider));
    }
}

impl Workbench {
    pub(crate) fn settings_window(&mut self, ctx: &egui::Context) {
        if self.show_projects || !self.windows.settings {
            return;
        }
        let mut open = true;
        let screen = ctx.viewport_rect();
        let width = (screen.width() - 34.).clamp(170., 740.);
        let height = (screen.height() - 65.).clamp(90., 570.);
        crate::i18n::window("Settings")
            .open(&mut open)
            .default_size([width, height])
            .default_pos([screen.center().x - width / 2., screen.top() + 16.])
            .min_width(170.)
            .resize(|resize| resize.max_size(egui::vec2(width, height)))
            .show(ctx, |ui| {
                if self.modal_open() {
                    ui.disable()
                };
                self.settings_ui(ui);
            });
        self.windows.settings &= open;
    }

    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        let nav = &mut self.windows.settings_navigation;
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        let split = ui.available_width() >= 470.;
        let query_changed = ui
            .horizontal(|ui| {
                crate::form::search(
                    ui,
                    "settings-search",
                    &mut nav.query,
                    "Search settings…",
                    ui.available_width(),
                )
            })
            .inner;
        ui.separator();
        if !split {
            let previous = nav.category;
            TouchCombo::from_id_salt("settings-category")
                .width(ui.available_width())
                .selected_text(tr(nav.category.label()))
                .touch_show_ui(ui, |ui| {
                    for category in Category::ALL {
                        ui.selectable_value(&mut nav.category, category, tr(category.label()));
                    }
                });
            if previous != nav.category {
                nav.query.clear();
            }
        }
        let height = ui.available_height().max(42.);
        if split {
            ui.horizontal_top(|ui| {
                let rail = (ui.available_width() * 0.25).clamp(130., 173.);
                let nav = &mut self.windows.settings_navigation;
                ui.allocate_ui_with_layout(
                    egui::vec2(rail, height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("settings-categories")
                            .max_height(height)
                            .touch_show_y(ui, |ui| {
                                ui.with_layout(
                                    egui::Layout::top_down(egui::Align::Min)
                                        .with_cross_justify(true),
                                    |ui| {
                                        for category in Category::ALL {
                                            let item = egui::Button::selectable(
                                                nav.query.is_empty() && nav.category == category,
                                                tr(category.label()),
                                            );
                                            if ui.add(item).clicked() {
                                                nav.category = category;
                                                nav.query.clear();
                                            }
                                        }
                                    },
                                );
                            });
                    },
                );
                ui.separator();
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| self.settings_content(ui, height, query_changed),
                );
            });
        } else {
            self.settings_content(ui, height, query_changed);
        }
    }

    fn settings_content(&mut self, ui: &mut egui::Ui, height: f32, query_changed: bool) {
        let nav = &self.windows.settings_navigation;
        let current = nav.category;
        let terms: Vec<_> = nav
            .query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let searching = !terms.is_empty();
        let width = ui.available_width().max(1.);
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(("settings-content", (!searching).then_some(current)))
            .max_height(height)
            .max_width(width)
            .auto_shrink([false, false]);
        if searching && query_changed {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        scroll.touch_show(ui, |ui| {
            let mut found = false;
            for category in Category::ALL {
                if !searching && category != current {
                    continue;
                }
                let category_match = matches(&terms, &[category.label()]);
                let groups = category
                    .groups()
                    .iter()
                    .enumerate()
                    .filter(|(_, group)| category_match || matches(&terms, group.labels));
                if groups.clone().next().is_none() {
                    continue;
                }
                found = true;
                ui.push_id(category, |ui| {
                    if category != Category::About {
                        ui.heading(tr(category.label()));
                    }
                    for (index, group) in groups {
                        ui.push_id(index, |ui| {
                            if category == Category::About {
                                (group.draw)(self, ui);
                            } else {
                                egui::Frame::new()
                                    .fill(crate::theme::panel())
                                    .stroke(egui::Stroke::new(1_f32, crate::theme::border()))
                                    .corner_radius(6.)
                                    .inner_margin(10.)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.spacing_mut().slider_width = (ui.available_width()
                                            - SLIDER_VALUE_WIDTH)
                                            .clamp(36., 240.);
                                        (group.draw)(self, ui);
                                    });
                            }
                        });
                        ui.add_space(5.);
                    }
                });
            }
            if !found {
                ui.label(tr("No matching settings"));
            }
        });
    }

    fn settings_handles(&mut self, ui: &mut egui::Ui) {
        if rows::link(ui, "Selection handles").clicked() {
            self.timeline.cancel_gesture();
            self.tools.axes.open = true;
        }
    }

    fn settings_presence(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.options.presence;
        ui.strong(tr("Presence"));
        crate::theme::checkbox(ui, &mut p.enabled, tr("Show participants"));
        ui.add_enabled_ui(p.enabled, |ui| {
            crate::theme::checkbox(ui, &mut p.names, tr("Nicknames"));
            crate::theme::checkbox(ui, &mut p.smooth, tr("Smooth movement"));
            crate::theme::checkbox(ui, &mut p.hide_playing, tr("Hide during playback"));
            ui.separator();
            crate::theme::checkbox(ui, &mut p.lines, tr("Participant lines"));
            crate::theme::checkbox(ui, &mut p.other_lines, tr("Show other judge lines"));
            crate::theme::checkbox(ui, &mut p.seek_bar, tr("Seek bar markers"));
            let form = crate::form::Form::new(ui, &["Line opacity", "Hide inactive participants"]);
            ui.add_enabled_ui(p.lines, |ui| {
                multiplayer_slider(
                    ui,
                    &form,
                    "Line opacity",
                    egui::Slider::new(&mut p.opacity, 0..=100).suffix("%"),
                );
            });
            multiplayer_slider(
                ui,
                &form,
                "Hide inactive participants",
                egui::Slider::new(&mut p.idle_seconds, 0..=300).custom_formatter(|n, _| {
                    if n == 0. {
                        tr("Never")
                    } else {
                        crate::i18n::format("{0} s", &[format!("{n:.0}")])
                    }
                }),
            );
        });
    }

    fn settings_cursors(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.options.presence;
        ui.strong(tr("Cursors and selections"));
        ui.add_enabled_ui(p.enabled, |ui| {
            crate::theme::checkbox(ui, &mut p.cursors, tr("Show cursors"));
            crate::theme::checkbox(ui, &mut p.touches, tr("Show touches"));
            crate::theme::checkbox(ui, &mut p.selections, tr("Show selections"));
            crate::theme::checkbox(ui, &mut p.previews, tr("Show editing previews"));
            let form = crate::form::Form::new(ui, &["Cursor opacity"]);
            multiplayer_slider(
                ui,
                &form,
                "Cursor opacity",
                egui::Slider::new(&mut p.cursor_opacity, 0..=100).suffix("%"),
            );
        });
        crate::theme::checkbox(ui, &mut p.authorship, tr("Object authorship"));
    }

    fn settings_sharing(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.options.presence;
        ui.strong(tr("What I share"));
        crate::theme::checkbox(ui, &mut p.share_cursor, tr("Share my cursor"));
        crate::theme::checkbox(ui, &mut p.share_selection, tr("Share my selection"));
    }

    fn settings_chat(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.options.presence;
        crate::theme::checkbox(ui, &mut p.chat, egui::RichText::new(tr("Chat")).strong());
        ui.add_enabled_ui(p.chat, |ui| {
            crate::theme::checkbox(ui, &mut p.chat_overlay, tr("Chat overlay"));
        });
        ui.add_enabled_ui(p.chat && p.chat_overlay, |ui| {
            crate::theme::checkbox(
                ui,
                &mut p.chat_hide_playing,
                tr("Hide chat during playback"),
            );
            let form = crate::form::Form::new(
                ui,
                &["Visible messages", "Message duration", "Chat opacity"],
            );
            multiplayer_slider(
                ui,
                &form,
                "Visible messages",
                egui::Slider::new(&mut p.chat_rows, 1..=6),
            );
            multiplayer_slider(
                ui,
                &form,
                "Message duration",
                egui::Slider::new(&mut p.chat_seconds, 1..=30)
                    .custom_formatter(|n, _| crate::i18n::format("{0} s", &[format!("{n:.0}")])),
            );
            multiplayer_slider(
                ui,
                &form,
                "Chat opacity",
                egui::Slider::new(&mut p.chat_opacity, 0..=100).suffix("%"),
            );
        });
    }

    fn settings_room_copies(&mut self, ui: &mut egui::Ui) {
        crate::theme::checkbox(
            ui,
            &mut self.options.presence.save_joined_projects,
            tr("Save joined projects locally"),
        );
        ui.small(tr(
            "Add a copy to Projects when joining, if the host allows it.",
        ));
    }

    fn settings_host(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.options.presence;
        ui.strong(tr("Host controls"));
        ui.label(tr("Confirm guest deletions from (0 = off)"));
        ui.add(egui::Slider::new(&mut p.deletion_limit, 0..=1000));
        ui.label(tr("Messages per participant in 2 seconds"));
        ui.add(egui::Slider::new(&mut p.chat_limit, 1..=20));
    }

    fn settings_language(&mut self, ui: &mut egui::Ui) {
        Form::new(ui, &["Language", "Interface size"]).field(ui, "Language", |ui| {
            TouchCombo::from_id_salt("interface-language")
                .width(ui.available_width())
                .selected_text(rows::combo(ui, self.options.language.native_name()))
                .touch_show_ui(ui, |ui| {
                    for language in phistudio_core::Language::ALL {
                        if ui
                            .selectable_value(
                                &mut self.options.language,
                                language,
                                language.native_name(),
                            )
                            .changed()
                        {
                            ui.ctx().request_repaint();
                        }
                    }
                });
        });
    }

    fn settings_interface(&mut self, ui: &mut egui::Ui) {
        #[cfg(not(target_os = "ios"))]
        crate::theme::checkbox(
            ui,
            &mut self.options.fullscreen_app,
            crate::i18n::tr("Fullscreen application"),
        )
        .on_hover_text(crate::i18n::tr(
            "Use the whole display, including the camera cutout area on Android.",
        ));
        Form::new(ui, &["Language", "Interface size"]).field(ui, "Interface size", |ui| {
            TouchCombo::from_id_salt("editor-ui-scale")
                .width(ui.available_width())
                .selected_text(format!("{:.0}%", self.options.ui_scale * 100.))
                .touch_show_ui(ui, |ui| {
                    for scale in [0.75, 0.9, 1., 1.1, 1.25, 1.5] {
                        ui.selectable_value(
                            &mut self.options.ui_scale,
                            scale,
                            format!("{:.0}%", scale * 100.),
                        );
                    }
                });
        });
    }

    fn settings_reset(&mut self, ui: &mut egui::Ui) {
        if rows::row(ui, "Reset editor preferences").clicked() {
            self.apply_preferences(&Default::default());
        }
    }

    fn settings_preview_layout(&mut self, ui: &mut egui::Ui) {
        crate::theme::checkbox(ui, &mut self.options.preview_behind_grid, crate::i18n::tr("Preview behind grids"))
            .on_hover_text(crate::i18n::tr("Show the chart behind the note and event grids. Replace the sidebar preview with a launch button."));
        let form = slider_form(ui, &["Grid preview brightness", "Note scale"]);
        ui.add_enabled_ui(self.options.preview_behind_grid, |ui| {
            slider(
                ui,
                &form,
                "Grid preview brightness",
                percent(&mut self.options.preview_grid_brightness),
            );
        });
        slider(
            ui,
            &form,
            "Note scale",
            egui::Slider::new(&mut self.options.preview_note_scale, 0.800..=1.200)
                .step_by(0.001)
                .fixed_decimals(3),
        )
        .on_hover_text(crate::i18n::tr(
            "Phira note_scale: scales notes and hit effects. Default: 1.000.",
        ));
    }

    fn settings_preview_effects(&mut self, ui: &mut egui::Ui) {
        crate::theme::checkbox(
            ui,
            &mut self.options.mark_active_line_id,
            crate::i18n::tr("Mark active line ID"),
        )
        .on_hover_text(crate::i18n::tr(
            "Show line IDs in preview and the active ID in the editor header.",
        ));
        crate::theme::checkbox(
            ui,
            &mut self.options.highlight_current_line,
            crate::i18n::tr("Highlight current line preview"),
        );
        crate::theme::checkbox(
            ui,
            &mut self.options.preview_hud,
            crate::i18n::tr("Show HUD"),
        );
        let form = Form::with_value_width(ui, &["HUD style", "Combo label"], 110.);
        form.field(ui, "HUD style", |ui| {
            hud_style_combo(
                ui,
                &mut self.options.preview_hud_style,
                ui.available_width(),
            );
        });
        combo_label_field(ui, &form, &mut self.options.combo_label);
        let phira = self.options.preview_hud_style == HudStyle::Phira;
        ui.add_enabled_ui(phira, |ui| {
            crate::theme::checkbox(ui, &mut self.options.preview_accuracy, tr("Show accuracy"));
        });
        ui.separator();
        crate::theme::checkbox(
            ui,
            &mut self.options.preview_shaders,
            crate::i18n::tr("Enable chart shaders"),
        );
        crate::theme::checkbox(ui, &mut self.options.lightweight_noise_fields, tr("Lightweight Noise Fields"))
            .on_hover_text(tr("Simplify Noise Field visuals to improve performance. Touch blocking and playback rules stay the same."));
        crate::theme::checkbox(
            ui,
            &mut self.options.preview_particles,
            crate::i18n::tr("Hit effects"),
        );
        crate::theme::checkbox(
            ui,
            &mut self.options.preview_double_hint,
            crate::i18n::tr("Simultaneous note highlight"),
        );
    }

    fn settings_numeric(&mut self, ui: &mut egui::Ui) {
        crate::theme::checkbox(
            ui,
            &mut self.options.numeric_drag.enabled,
            crate::i18n::tr("Swipe numeric fields"),
        );
        let form = Form::with_value_width(
            ui,
            &["Numeric swipe sensitivity", "Numeric swipe step"],
            104.,
        );
        form.field(ui, "Numeric swipe sensitivity", |ui| {
            ui.add(
                crate::numeric::Value::field(&mut self.options.numeric_drag.sensitivity)
                    .speed(0.01)
                    .range(0.01..=100.)
                    .unconfigured(),
            );
        });
        crate::theme::checkbox(
            ui,
            &mut self.options.numeric_drag.snap,
            crate::i18n::tr("Snap numeric swipes to a step"),
        );
        form.field(ui, "Numeric swipe step", |ui| {
            ui.add(
                crate::numeric::Value::field(&mut self.options.numeric_drag.step)
                    .speed(0.05)
                    .range(0.000001..=1e9)
                    .unconfigured(),
            );
        });
        ui.small(crate::i18n::tr("Step 5 gives values ending in 0 or 5. Use any positive step, such as 0.05. Typed numbers and formulas keep their precision."));
    }

    fn settings_grid(&mut self, ui: &mut egui::Ui) {
        ui.strong(tr("Grid"));
        self.ui_region(ui, "editor.settings.grid", |app, ui, id| match id {
            "editor.settings.grid.snap-time" => {
                crate::theme::checkbox(
                    ui,
                    &mut app.options.snap_time,
                    crate::i18n::tr("Snap time to grid"),
                );
            }
            "editor.settings.grid.snap-x" => {
                crate::theme::checkbox(
                    ui,
                    &mut app.options.snap_x,
                    crate::i18n::tr("Snap note X to lanes"),
                );
            }
            "editor.settings.grid.width" => {
                slider(
                    ui,
                    &slider_form(ui, &["Grid note width"]),
                    "Grid note width",
                    egui::Slider::new(&mut app.options.grid_note_width, 24. ..=90.),
                );
            }
            "editor.settings.grid.minor" => {
                crate::theme::checkbox(
                    ui,
                    &mut app.options.minor_grid,
                    crate::i18n::tr("Subdivision lines"),
                );
            }
            "editor.settings.grid.labels" => {
                crate::theme::checkbox(
                    ui,
                    &mut app.options.beat_labels,
                    crate::i18n::tr("Beat labels"),
                );
            }
            _ => {}
        });
    }

    fn settings_scroll_speed(&mut self, ui: &mut egui::Ui) {
        slider(
            ui,
            &slider_form(ui, &["Scroll speed"]),
            "Scroll speed",
            egui::Slider::new(&mut self.options.scroll_speed, 0.25..=3.),
        );
    }

    fn settings_playback(&mut self, ui: &mut egui::Ui) {
        ui.strong(tr("Playback"));
        let form = slider_form(
            ui,
            &[
                "Music volume",
                "Hitsound volume",
                "Tap delay (ms)",
                "Hold delay (ms)",
                "Flick delay (ms)",
                "Drag delay (ms)",
            ],
        );
        slider(
            ui,
            &form,
            "Music volume",
            percent(&mut self.transport.music_volume),
        );
        slider(
            ui,
            &form,
            "Hitsound volume",
            percent(&mut self.transport.hitsound_volume),
        );
        ui.separator();
        let current = self.options.hitsound_delays_ms();
        let mut delays = current;
        for (delay, label) in delays.iter_mut().zip([
            "Tap delay (ms)",
            "Hold delay (ms)",
            "Flick delay (ms)",
            "Drag delay (ms)",
        ]) {
            slider(ui, &form, label, egui::Slider::new(delay, -200. ..=200.));
        }
        if delays != current {
            self.options.set_hitsound_delays_ms(delays);
        }
    }

    fn settings_editor(&mut self, ui: &mut egui::Ui) {
        ui.strong(tr("Editor"));
        crate::theme::checkbox(
            ui,
            &mut self.options.toolbar_note_textures,
            tr("Show note textures instead of text on the toolbar"),
        );
        crate::theme::checkbox(
            ui,
            &mut self.options.history_jump,
            crate::i18n::tr("Jump to changed objects on Undo / Redo"),
        );
        crate::theme::checkbox(
            ui,
            &mut self.options.auto_connect_events,
            crate::i18n::tr("Connect following event after value edits"),
        );
        crate::theme::checkbox(
            ui,
            &mut self.options.warn_event_drafts,
            tr("Warn before discarding event edits"),
        );
        crate::theme::checkbox(
            ui,
            &mut self.options.auto_copy_selection,
            crate::i18n::tr("Copy multi-selection automatically"),
        );
    }

    fn settings_recovery(&mut self, ui: &mut egui::Ui) {
        labeled_slider(
            ui,
            "Recovery interval (s)",
            egui::Slider::new(&mut self.options.recovery_seconds, 1..=60),
        );
        ui.separator();
        self.automatic_versions_ui(ui);
        ui.small(crate::i18n::tr(
            "Preferences are saved automatically, separately from chart data.",
        ));
    }

    pub(crate) fn automatic_versions_ui(&mut self, ui: &mut egui::Ui) {
        crate::theme::checkbox(
            ui,
            &mut self.options.automatic_versions,
            tr("Automatic versions"),
        );
        if self.options.automatic_versions {
            labeled_slider(
                ui,
                "Interval (min)",
                egui::Slider::new(&mut self.options.version_interval_minutes, 1..=120),
            );
            labeled_slider(
                ui,
                "Versions to keep",
                egui::Slider::new(&mut self.options.version_limit, 1..=100),
            );
            ui.small(tr(
                "Only changed projects are captured. Pin or edit a version to keep it.",
            ));
        }
    }

    fn settings_shortcuts(&mut self, ui: &mut egui::Ui) {
        if rows::link(ui, "Keyboard shortcuts…").clicked() {
            self.advanced.shortcuts_window = true;
        }
    }

    fn settings_audio_guide(&mut self, ui: &mut egui::Ui) {
        ui.visuals_mut().collapsing_header_frame = true;
        egui::CollapsingHeader::new(tr("Audio guide"))
            .open(self.windows.settings_navigation.searching().then_some(true))
            .show(ui, |ui| {
                if self.audio_guide.controls(
                    ui,
                    &mut self.options.audio_guide,
                    Some(ui.spacing().slider_width),
                ) {
                    self.open_audio_notes();
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creation_defaults_ui::Defaults;
    use egui::{Context, Event, FullOutput, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape};

    fn draw(
        app: &mut Workbench,
        ctx: &Context,
        size: egui::Vec2,
        events: Vec<Event>,
    ) -> FullOutput {
        crate::gui::run_headless(
            ctx.clone(),
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ctx| app.ui(ctx, false),
        )
    }

    fn label(output: &FullOutput, value: &str) -> Option<Pos2> {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.job.text == value => {
                let point = text.pos + text.galley.size() * 0.5;
                shape.clip_rect.contains(point).then_some(point)
            }
            _ => None,
        })
    }

    fn click(app: &mut Workbench, ctx: &Context, size: egui::Vec2, point: Pos2) {
        for pressed in [true, false] {
            draw(
                app,
                ctx,
                size,
                vec![
                    Event::PointerMoved(point),
                    Event::PointerButton {
                        pos: point,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    }

    #[test]
    fn editing_and_localized_search_open_selection_handles_and_presets() {
        for search in [false, true] {
            let mut app = Workbench::new(
                phistudio_core::ChartDocument::empty("Handles", 120.).unwrap(),
                None,
            );
            app.windows.settings = true;
            app.options.selection_handles = false;
            app.options.language = phistudio_core::Language::Russian;
            let _language = crate::i18n::Scope::enter(app.options.language);
            if search {
                app.windows.settings_navigation.query = tr("Presets").to_lowercase();
            } else {
                app.windows.settings_navigation.category = Category::Editing;
            }
            let ctx = Context::default();
            ctx.set_fonts(crate::fonts::definitions());
            let size = egui::vec2(900., 640.);
            for key in ["Selection handles", "Presets"] {
                for _ in 0..3 {
                    draw(&mut app, &ctx, size, vec![]);
                }
                let output = draw(&mut app, &ctx, size, vec![]);
                let point = label(&output, &tr(key)).unwrap_or_else(|| panic!("Missing {key}"));
                click(&mut app, &ctx, size, point);
                assert!(app.tools.axes.open && app.windows.settings);
            }
            let output = draw(&mut app, &ctx, size, vec![]);
            assert!(label(&output, &tr("Compact")).is_some());
            app.back();
            assert!(!app.tools.axes.open && app.windows.settings);
            assert!(!app.options.selection_handles && !app.editor.is_dirty());
        }
    }

    #[test]
    fn storage_actions_return_to_the_same_settings_search() {
        use crate::workspace_ui::View;
        use phistudio_core::storage_cleanup::Session;

        for key in ["Version history", "Scan project resources"] {
            let dir = tempfile::tempdir().unwrap();
            let project = dir.path().join("projects/test");
            std::fs::create_dir_all(&project).unwrap();
            let mut app = Workbench::new(
                phistudio_core::ChartDocument::empty("Storage", 120.).unwrap(),
                None,
            );
            app.workspace.root = Some(dir.path().to_owned());
            app.workspace
                .storage
                .attach(Some(Session::open(dir.path()).unwrap()));
            app.options.storage_cleanup.automatic = false;
            app.file = Some(project.join("chart.json"));
            app.windows.settings = true;
            app.windows.settings_navigation.query = key.to_lowercase();
            let ctx = Context::default();
            let size = egui::vec2(1040., 900.);
            for _ in 0..4 {
                draw(&mut app, &ctx, size, vec![]);
            }
            let output = draw(&mut app, &ctx, size, vec![]);
            let point = label(&output, key).unwrap();
            click(&mut app, &ctx, size, point);
            for _ in 0..3 {
                draw(&mut app, &ctx, size, vec![]);
            }
            let expected = if key == "Version history" {
                View::Versions(project)
            } else {
                View::Resources
            };
            assert_eq!(app.workspace.view, Some(expected));
            assert!(app.windows.settings);
            app.back();
            if app.workspace.view == Some(View::Resources) {
                app.back();
            }
            assert!(app.workspace.view.is_none() && app.windows.settings);
            assert_eq!(app.windows.settings_navigation.query, key.to_lowercase());
        }
    }

    #[test]
    fn note_toolbar_setting_is_searchable_and_persists() {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Toolbar", 120.).unwrap(),
            None,
        );
        app.windows.settings = true;
        app.windows.settings_navigation.query = "note textures".into();
        let ctx = Context::default();
        ctx.set_fonts(crate::fonts::definitions());
        let size = egui::vec2(873., 580.);
        for _ in 0..4 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let output = draw(&mut app, &ctx, size, vec![]);
        assert!(label(&output, "Editor").is_some());
        let point = label(&output, "Show note textures instead of text on the toolbar").unwrap();
        click(&mut app, &ctx, size, point);
        let bytes = serde_json::to_vec(&app.preferences()).unwrap();
        let restored: phistudio_core::EditorPreferences = serde_json::from_slice(&bytes).unwrap();
        assert!(restored.options.toolbar_note_textures);
        assert!(!app.editor.is_dirty());
    }

    #[test]
    fn settings_sliders_match_multiplayer_on_narrow_and_wide_screens() {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Settings", 120.).unwrap(),
            None,
        );
        app.options.automatic_versions = true;
        let ctx = Context::default();
        ctx.set_global_style(crate::theme::style());
        ctx.set_fonts(crate::fonts::definitions());
        for width in [245., 360., 540.] {
            let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 1200.));
            let mut reference = None;
            for (query, count) in [
                ("Chat opacity", 3),
                ("Gradient angle", 5),
                ("Grid note width", 1),
                ("Grid preview brightness", 2),
                ("Music volume", 6),
                ("Editor sound volume", 1),
                ("Waveform opacity", 4),
                ("Scroll speed", 1),
                ("Recovery interval (s)", 3),
            ] {
                app.windows.settings_navigation.query = query.into();
                let out = crate::gui::run_headless(
                    ctx.clone(),
                    RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ctx| {
                        ctx.root_ui(|root| {
                            egui::CentralPanel::default_margins().show(root, |ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                app.settings_content(ui, ui.available_height(), true);
                            })
                        });
                    },
                );
                let rails: Vec<_> = out
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        Shape::Rect(r) if r.rect.height() == 16. && r.rect.width() >= 36. => {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(rails.len(), count, "{width} {query} {rails:?}");
                let expected = *reference.get_or_insert(rails[0].width());
                if width == 540. {
                    assert_eq!(expected, 240.);
                }
                for rail in rails {
                    assert!(
                        (rail.width() - expected).abs() < 0.1 && screen.contains_rect(rail),
                        "{width} {query} {rail:?} {expected}"
                    );
                }
            }
        }
    }

    #[test]
    fn multiplayer_cards_fit_translations_and_search_independently() {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Settings", 120.).unwrap(),
            None,
        );
        let ctx = Context::default();
        ctx.set_global_style(crate::theme::style());
        ctx.set_fonts(crate::fonts::definitions());
        let groups = Category::Multiplayer.groups();
        for language in phistudio_core::Language::ALL {
            let _scope = crate::i18n::Scope::enter(language);
            for width in [245., 540.] {
                for group in groups {
                    let query = tr(group.labels.last().unwrap());
                    app.windows.settings_navigation.query = query.clone();
                    let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 650.));
                    let output = crate::gui::run_headless(
                        ctx.clone(),
                        RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |ctx| {
                            ctx.root_ui(|root| {
                                egui::CentralPanel::default_margins().show(root, |ui| {
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                    app.settings_content(ui, ui.available_height(), true);
                                })
                            });
                        },
                    );
                    for section in groups {
                        let name = tr(section.labels[0]);
                        assert_eq!(
                            label(&output, &name).is_some(),
                            section.labels == group.labels,
                            "{language:?} {width} {query} {name}"
                        );
                    }
                    for shape in &output.shapes {
                        if let Shape::Text(text) = &shape.shape {
                            let rect = Rect::from_min_size(text.pos, text.galley.size());
                            assert!(
                                shape
                                    .clip_rect
                                    .intersect(screen)
                                    .expand(1.)
                                    .contains_rect(rect),
                                "{language:?} {width} {query} {} {rect:?}",
                                text.galley.job.text
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn disabling_chat_overlay_keeps_preferences_and_chat_access() {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Settings", 120.).unwrap(),
            None,
        );
        app.windows.settings = true;
        app.windows.settings_navigation.query = "Chat opacity".into();
        app.options.presence.chat_opacity = 67;
        let original = app.options.presence.clone();
        let ctx = Context::default();
        ctx.set_global_style(crate::theme::style());
        ctx.set_fonts(crate::fonts::definitions());
        let size = egui::vec2(873., 580.);
        for _ in 0..4 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let out = draw(&mut app, &ctx, size, vec![]);
        let overlay = label(&out, "Chat overlay").unwrap();
        click(&mut app, &ctx, size, overlay);
        assert!(app.options.presence.chat && !app.options.presence.chat_overlay);
        click(
            &mut app,
            &ctx,
            size,
            label(&out, "Hide chat during playback").unwrap(),
        );
        click(&mut app, &ctx, size, overlay);
        assert_eq!(app.options.presence, original);
    }

    fn search_rect(out: &FullOutput, hint: Pos2) -> Rect {
        out.shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(rect)
                    if rect.fill == crate::theme::field() && rect.rect.contains(hint) =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .min_by(|a, b| a.area().total_cmp(&b.area()))
            .unwrap()
    }

    #[test]
    fn settings_content_tracks_the_frame_from_the_first_resize_event() {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Resize", 120.).unwrap(),
            None,
        );
        app.windows.settings = true;
        let ctx = Context::default();
        ctx.set_fonts(crate::fonts::definitions());
        let size = egui::vec2(1100., 760.);
        let window = || crate::window::visible_rect(&ctx, egui::Id::unique("Settings")).unwrap();
        for _ in 0..4 {
            draw(&mut app, &ctx, size, vec![]);
        }
        for (corner, delta) in [
            (false, egui::vec2(-100., 0.)),
            (true, egui::vec2(65., -40.)),
        ] {
            let before = window();
            let start = if corner {
                before.shrink(1.).right_bottom()
            } else {
                before.shrink(1.).right_center()
            };
            let press = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            let end = start + delta;
            for events in [
                vec![Event::PointerMoved(start)],
                vec![press(start, true)],
                vec![Event::PointerMoved(start + delta * 0.25)],
                vec![Event::PointerMoved(end)],
                vec![press(end, false)],
            ] {
                let out = draw(&mut app, &ctx, size, events);
                let search = search_rect(&out, label(&out, "Search settings…").unwrap());
                let frame = window();
                assert!(
                    (search.width() - frame.width()).abs() < 24.,
                    "{search:?} {frame:?}"
                );
            }
            assert!(
                (window().width() - before.width() - delta.x).abs() < 3.,
                "{before:?} -> {:?}",
                window()
            );
        }
    }

    #[test]
    fn settings_search_has_balanced_padding_and_controls_have_a_visible_frame() {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Settings", 120.).unwrap(),
            None,
        );
        app.windows.settings = true;
        app.windows.settings_navigation.category = Category::Editing;
        let ctx = Context::default();
        ctx.set_global_style(crate::theme::style());
        ctx.set_fonts(crate::fonts::definitions());
        let size = egui::vec2(873., 580.);
        for _ in 0..4 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let out = draw(&mut app, &ctx, size, vec![]);
        let hint = label(&out, "Search settings…").unwrap();
        let search = search_rect(&out, hint);
        assert!(
            (hint.y - search.center().y).abs() <= 1.,
            "{hint:?} {search:?}"
        );
        let window = crate::window::visible_rect(&ctx, egui::Id::unique("Settings")).unwrap();
        assert!(
            (search.center().x - window.center().x).abs() <= 1.,
            "{search:?} {window:?}"
        );
        assert!(search.width() > window.width() - 24.);
        let hint_color = out.shapes.iter().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.job.text == "Search settings…" => t
                .override_text_color
                .or_else(|| t.galley.job.sections.first().map(|s| s.format.color)),
            _ => None,
        });
        assert_eq!(
            hint_color,
            Some(ctx.global_style().visuals.weak_text_color())
        );
        assert_ne!(hint_color, Some(crate::theme::text()));
        let button = ctx
            .data_mut(|d| d.get_temp::<Rect>(egui::Id::unique("new-note-defaults-header")))
            .unwrap();
        let frame = out
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(rect) if rect.rect.contains_rect(button) => Some(rect),
                _ => None,
            })
            .min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()))
            .unwrap();
        assert_eq!(frame.fill, crate::theme::raised(), "{frame:?}");
        assert_eq!(frame.stroke.color, crate::theme::border(), "{frame:?}");
    }

    #[test]
    fn gradient_pages_keep_the_selected_stop_and_edit_only_preferences() {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Gradient", 120.).unwrap(),
            None,
        );
        app.windows.settings = true;
        app.windows.settings_navigation.category = Category::Appearance;
        app.options.theme_gradient.enabled = true;
        let original = app.options.theme_gradient.stops.clone();
        let ctx = Context::default();
        ctx.set_fonts(crate::fonts::definitions());
        let size = egui::vec2(1040., 720.);
        for _ in 0..3 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let frame = draw(&mut app, &ctx, size, vec![]);
        let theme = label(&frame, "Theme").unwrap();
        let gradient = label(&frame, "Background gradient").unwrap();
        assert!(theme.y < gradient.y);
        let zone = crate::scroll::at(&ctx, gradient).unwrap();
        crate::scroll::move_by(&ctx, zone, theme.y - gradient.y);
        for caption in [
            "Color stops",
            "Add color stop",
            "Animation",
            "Animate gradient",
            "Color stops",
            "Remove color stop",
        ] {
            for _ in 0..3 {
                draw(&mut app, &ctx, size, vec![]);
            }
            let frame = draw(&mut app, &ctx, size, vec![]);
            let point = label(&frame, caption).unwrap_or_else(|| panic!("missing {caption}"));
            click(&mut app, &ctx, size, point);
            if caption == "Add color stop" {
                assert_eq!(app.options.theme_gradient.stops.len(), 3);
            }
        }
        assert_eq!(app.options.theme_gradient.stops, original);
        assert!(app.options.theme_gradient.animation.enabled);
        assert!(!app.editor.is_dirty());
        assert!(!app.editor.can_undo());
    }

    #[test]
    fn compact_settings_enable_and_animate_the_gradient_without_chart_edits() {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Gradient", 120.).unwrap(),
            None,
        );
        app.windows.settings = true;
        app.windows.settings_navigation.query = "Gradient fill".into();
        let ctx = Context::default();
        ctx.set_fonts(crate::fonts::definitions());
        let size = egui::vec2(360., 640.);
        for _ in 0..4 {
            draw(&mut app, &ctx, size, vec![]);
        }

        for (caption, enabled, animated) in [
            ("Enable gradient", true, false),
            ("Animate gradient", true, true),
            ("Stop gradient animation", true, false),
            ("Enable gradient", false, false),
        ] {
            let frame = draw(&mut app, &ctx, size, vec![]);
            click(&mut app, &ctx, size, label(&frame, caption).unwrap());
            assert_eq!(app.options.theme_gradient.enabled, enabled);
            assert_eq!(app.options.theme_gradient.animation.enabled, animated);
        }
        assert!(!app.editor.is_dirty());
        assert!(!app.editor.can_undo());
    }

    #[test]
    fn settings_can_find_localized_controls_in_other_categories_and_open_shared_defaults() {
        let mut app = Workbench::new(
            phistudio_core::ChartDocument::empty("Settings", 120.).unwrap(),
            None,
        );
        app.windows.settings = true;
        let ctx = Context::default();
        ctx.set_global_style(crate::theme::style());
        ctx.set_fonts(crate::fonts::definitions());
        let size = egui::vec2(873., 393.);
        for _ in 0..4 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let output = draw(&mut app, &ctx, size, vec![]);
        assert!(label(&output, "Editing").unwrap().x < label(&output, "Language").unwrap().x);
        let search = label(&output, "Search settings…").unwrap();
        click(&mut app, &ctx, size, search);
        for _ in 0..4 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let output = draw(
            &mut app,
            &ctx,
            size,
            vec![Event::Text("music volume".into())],
        );
        assert!(label(&output, "Music volume").is_some());
        assert!(label(&output, "Language").is_none());
        app.options.language = phistudio_core::Language::Russian;
        let _language = crate::i18n::Scope::enter(app.options.language);
        app.windows.settings_navigation.query = tr("New note defaults");
        for _ in 0..3 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let output = draw(&mut app, &ctx, size, vec![]);
        let button = ctx
            .data_mut(|d| d.get_temp::<Rect>(egui::Id::unique("new-note-defaults-header")))
            .unwrap();
        assert!(label(&output, &tr("New note defaults")).is_some());
        click(&mut app, &ctx, size, button.center());
        assert!(app.windows.creation_defaults == Some(Defaults::Notes));
        app.back();
        assert!(app.windows.creation_defaults.is_none() && app.windows.settings);
        app.windows.settings = false;

        let size = egui::vec2(1120., 780.);
        for _ in 0..3 {
            draw(&mut app, &ctx, size, vec![]);
        }
        let output = draw(&mut app, &ctx, size, vec![]);
        let button = label(&output, &tr("New line defaults")).unwrap();
        click(&mut app, &ctx, size, button);
        assert_eq!(
            app.windows.dock.current(),
            Some(crate::workbench::Panel::Lines)
        );
    }
}
