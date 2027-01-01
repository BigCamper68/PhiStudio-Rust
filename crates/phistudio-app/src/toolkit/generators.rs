use super::*;

impl Workbench {
    pub(super) fn profile_values(&self) -> Result<Vec<f64>, ChartError> {
        self.profile_samples(usize::MAX)
    }

    pub(super) fn profile_counts(&self) -> (usize, usize) {
        let selection = &self.tools.selection;
        let (notes, events) = if selection.is_empty() {
            (
                usize::from(self.selected.is_some()),
                usize::from(self.events.selected.is_some()),
            )
        } else {
            (selection.notes.len(), selection.events.len())
        };
        let stories = self
            .advanced
            .story_selection
            .len()
            .max(usize::from(self.advanced.story_selected.is_some()));
        (
            if self.tools.field.targets_events() {
                events
            } else {
                notes
            },
            notes + events + stories,
        )
    }

    pub(super) fn profile_samples(&self, limit: usize) -> Result<Vec<f64>, ChartError> {
        let s = &self.tools;
        let chain = s.field == ValueField::ChainEventValues;
        let (count, _) = self.profile_counts();
        if count == 0 {
            return Err(ChartError::Invalid(
                "Select objects matching the chosen field".into(),
            ));
        }
        if count > tools::MAX_OBJECTS
            || !s.disturbance.is_finite()
            || (s.profile == Profile::Sine && (!s.cycles.is_finite() || s.cycles <= 0.))
        {
            return Err(ChartError::Invalid(
                "Use positive cycles and finite disturbance".into(),
            ));
        }
        let sequence = if s.uses_sequence() {
            let sequence: Vec<f64> = s
                .sequence
                .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
                .filter(|s| !s.is_empty())
                .map(str::parse::<f64>)
                .collect::<Result<_, _>>()
                .map_err(|_| {
                    ChartError::Invalid("Enter a numeric sequence separated by commas".into())
                })?;
            if sequence.is_empty()
                || sequence.len() > 256
                || sequence.iter().any(|v| !v.is_finite())
            {
                return Err(ChartError::Invalid(
                    "A sequence needs 1–256 finite values".into(),
                ));
            }
            sequence
        } else {
            Vec::new()
        };
        let count = count + usize::from(chain);
        let curve = phistudio_prpr::EventCurve::new(
            EventType::MoveX,
            &LineEvent {
                end: 1.,
                easing_type: s.easing,
                ..Default::default()
            },
        );
        let sample = |t: f64| {
            // Preserve exact linear junctions such as 150 → -143.75 on 24 pieces.
            if chain && s.easing == 1 {
                t
            } else {
                f64::from(curve.sample(t as f32))
            }
        };
        if s.uses_multipliers() {
            return tools::ValueProfile {
                from: s.values[0],
                to: s.values[1],
                easing: s.easing,
                sequence,
                disturbance: s.disturbance,
                seed: s.seed,
            }
            .values_prefix(count, limit, |_, t| sample(t));
        }
        let mut random = tools::Random(s.seed);
        (0..count.min(limit))
            .map(|i| {
                let t = if count < 2 {
                    0.
                } else {
                    i as f64 / (count - 1) as f64
                };
                let value = match s.profile {
                    Profile::Sequence => sequence[i % sequence.len()],
                    Profile::Constant => s.values[0],
                    Profile::Ramp => s.values[0] + (s.values[1] - s.values[0]) * sample(t),
                    Profile::Sine => {
                        s.values[0]
                            + (s.values[1] - s.values[0])
                                * (0.5 - 0.5 * (t * s.cycles * std::f64::consts::TAU).cos())
                    }
                    Profile::Random => {
                        s.values[0] + (s.values[1] - s.values[0]) * random.next_f64()
                    }
                };
                let value = value + (random.next_f64() * 2. - 1.) * s.disturbance;
                if value.is_finite() {
                    Ok(value)
                } else {
                    Err(ChartError::Invalid("Value profile overflow".into()))
                }
            })
            .collect()
    }

    pub(super) fn generated_notes(&mut self) -> Result<Arc<Vec<phistudio_core::Note>>, ChartError> {
        let s = &self.tools;
        let pattern = tools::NotePattern {
            start: s.start.parse()?,
            end: s.end.parse()?,
            step: s.step.parse()?,
            hold_length: ToolsState::hold_duration(s.note_kind, &s.hold_length)?,
            kind: s.note_kind,
            from_x: s.pattern_x[0],
            to_x: s.pattern_x[1],
            pattern: s.pattern,
            cycles: if s.pattern.uses_cycles() {
                s.generator_cycles
            } else {
                1.
            },
            control: if s.pattern == tools::Pattern::Bezier {
                s.controls
            } else {
                [0.; 2]
            },
            seed: if s.pattern == tools::Pattern::Random {
                s.generator_seed
            } else {
                0
            },
            lanes: self.timeline.lanes,
            include_endpoints: s.include_ends,
        };
        let easing = if s.pattern == tools::Pattern::Line {
            s.generator_easing
        } else {
            1
        };
        if self.tools.note_preview.as_ref().is_none_or(|cache| {
            cache.pattern != pattern
                || cache.easing != easing
                || cache.defaults != self.options.new_note_defaults
        }) {
            let curve = phistudio_prpr::EventCurve::new(
                EventType::MoveX,
                &LineEvent {
                    end: 1.,
                    easing_type: easing,
                    ..Default::default()
                },
            );
            let result = pattern
                .notes(|t| f64::from(curve.sample(t as f32)))
                .map(|mut notes| {
                    for note in &mut notes {
                        self.options
                            .new_note_defaults
                            .apply_style(note, phistudio_core::NoteCreationPolicy::Regular);
                    }
                    notes
                })
                .map(Arc::new)
                .map_err(|e| e.to_string());
            self.tools.note_preview = Some(NotePreview {
                defaults: self.options.new_note_defaults.clone(),
                pattern,
                easing,
                result,
            });
        }
        self.tools
            .note_preview
            .as_ref()
            .unwrap()
            .result
            .clone()
            .map_err(ChartError::Invalid)
    }
}
