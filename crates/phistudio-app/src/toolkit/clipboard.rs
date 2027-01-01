use super::*;

fn duplicate_spacing(first: Beat, last: Beat) -> Result<Beat, ChartError> {
    let span = last.checked_sub(first)?.as_f64();
    Beat::from_grid(((span + 1e-7) / 4.).ceil().max(1.) * 4., 1)
}

struct OffsetPreview {
    stamp: (u64, u64, bool),
    normal: Selection,
    stories: Vec<crate::advanced_ui::StoryId>,
    offset: Beat,
}

impl Workbench {
    pub(super) fn duplicate_offset(&self, ctx: &egui::Context) -> Result<Beat, ChartError> {
        let normal = self.selection();
        let stories = self.story_selection();
        let key = egui::Id::unique("duplicate-offset");
        let stamp = (self.session, self.editor.revision(), self.options.xy_link);
        if let Some(cache) = ctx.data(|data| data.get_temp::<Arc<OffsetPreview>>(key))
            && cache.stamp == stamp
            && cache.normal == normal
            && cache.stories == stories
        {
            return Ok(cache.offset);
        }
        let copy = phistudio_core::objects::ObjectClipboard::copy(
            self.editor.document(),
            &self.link_selection(&normal)?,
            &stories,
        )?;
        let offset = duplicate_spacing(copy.first, copy.last)?;
        ctx.data_mut(|data| {
            data.insert_temp(
                key,
                Arc::new(OffsetPreview {
                    stamp,
                    normal,
                    stories,
                    offset,
                }),
            )
        });
        Ok(offset)
    }

    pub(crate) fn copy_selection(&mut self, cut: bool) {
        self.request_editor_action(if cut {
            phistudio_sdk::EditorAction::Cut
        } else {
            phistudio_sdk::EditorAction::Copy
        });
    }

    pub(crate) fn copy_selection_now(&mut self, cut: bool) {
        let result = self.timing_selection().and_then(|normal| {
            phistudio_core::objects::ObjectClipboard::copy(
                self.editor.document(),
                &normal,
                &self.story_selection(),
            )
        });
        match result {
            Ok(clipboard) => {
                if cut {
                    let edit = self.timing_selection().and_then(|normal| {
                        phistudio_core::objects::delete(
                            self.editor.document(),
                            &normal,
                            &self.story_selection(),
                        )
                    });
                    if !self.apply_object_tool(edit) {
                        return;
                    }
                }
                self.status = if cut {
                    format!("Cut {} objects", clipboard.len())
                } else {
                    format!("Copied {} objects", clipboard.len())
                };
                self.sounds.emit(if cut {
                    phistudio_core::EditorSoundEvent::Delete
                } else {
                    phistudio_core::EditorSoundEvent::Copy
                });
                self.tools.clipboard = Some(Arc::new(clipboard));
                self.error = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    pub(crate) fn paste_selection(&mut self, mirrored: bool, original_time: bool) {
        if mirrored {
            let options = self.tools.mirror_options();
            if options.is_empty() {
                self.error = Some("Choose at least one mirror option".into());
                return;
            }
            self.request_mirrored_paste(options, original_time);
        } else {
            self.request_editor_action(phistudio_sdk::EditorAction::Paste {
                mirrored,
                original_time,
            });
        }
    }

    pub(crate) fn paste_selection_now(&mut self, mirror: tools::Mirror, original_time: bool) {
        let Some(clipboard) = self.tools.clipboard.clone() else {
            return;
        };
        let beat = if original_time {
            Ok(clipboard.first)
        } else if let Some(beat) = self.direct_paste_beat() {
            Ok(beat)
        } else {
            Beat::from_grid(self.transport.beat, self.timeline.division)
        };
        let edit = beat.and_then(|beat| {
            clipboard.paste(
                self.editor.document(),
                if clipboard.required_lines() > 1 && self.multi_line.enabled {
                    clipboard.origin_line
                } else {
                    self.line
                },
                self.events.layer,
                beat,
                mirror,
            )
        });
        if self.apply_object_tool(edit) {
            self.sounds.emit(phistudio_core::EditorSoundEvent::Paste);
        }
    }

    pub(crate) fn duplicate_selection(&mut self) {
        self.request_editor_action(phistudio_sdk::EditorAction::Duplicate);
    }

    pub(crate) fn duplicate_selection_now(&mut self) {
        if !self.story_selection().is_empty() {
            let edit = self
                .timing_selection()
                .and_then(|normal| {
                    phistudio_core::objects::ObjectClipboard::copy(
                        self.editor.document(),
                        &normal,
                        &self.story_selection(),
                    )
                })
                .and_then(|c| {
                    let spacing = duplicate_spacing(c.first, c.last)?;
                    c.paste(
                        self.editor.document(),
                        c.origin_line,
                        c.origin_layer,
                        c.first.checked_add(spacing)?,
                        false,
                    )
                });
            self.apply_object_tool(edit);
            return;
        }
        let selection = match self.timing_selection() {
            Ok(s) => s,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        let edit = ChartClipboard::copy(self.editor.document(), &selection).and_then(|c| {
            let spacing = duplicate_spacing(c.first, c.last)?;
            tools::repeat(self.editor.document(), &selection, 1, spacing)
        });
        self.apply_tool(edit);
    }
}
