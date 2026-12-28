//! Bridge the current line and layer to the same selection transactions as Workbench.
use super::{events, snapped};
use anyhow::{Context, Result, ensure};
use phistudio_core::tools::{self, ChartClipboard, Selection, Transform, ValueField, ValueMode};
use phistudio_core::{Beat, ChartDocument, Editor, EventId, EventType, NoteId, NoteKind};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::VecDeque;

#[derive(Deserialize)]
pub(super) struct Request {
    line: usize,
    layer: usize,
    grid: i32,
    #[serde(default)]
    notes: Vec<usize>,
    #[serde(default)]
    events: Vec<(usize, usize)>,
    command: Operation,
}

#[derive(Deserialize)]
#[serde(tag = "name", rename_all = "camelCase")]
enum Operation {
    Copy,
    Cut,
    Paste {
        slot: usize,
        beat: f64,
        mirrored: bool,
        original: bool,
    },
    Duplicate,
    Delete,
    Repeat {
        count: usize,
        spacing: f64,
    },
    Relocate {
        destination: usize,
        track: usize,
        copy: bool,
    },
    Mirror {
        center: f64,
    },
    Shift {
        beats: f64,
        x: f64,
    },
    ScaleX {
        anchor: f64,
        factor: f64,
    },
    ScaleTime {
        numerator: i32,
        denominator: i32,
    },
    Reverse,
    Quantize,
    Align,
    Arrange {
        from: f64,
        to: f64,
    },
    Flip,
    Side {
        side: u8,
    },
    Fake {
        fake: bool,
    },
    Type {
        kind: NoteKind,
        length: f64,
    },
    Easing {
        easing: i32,
    },
    ReverseValues,
    Values {
        field: ValueField,
        mode: ValueMode,
        values: Vec<f64>,
    },
    Split {
        beat: f64,
    },
    Subdivide {
        parts: usize,
    },
    Join,
    Connect,
    Deduplicate,
    Thin {
        step: usize,
    },
}

struct Entry {
    data: ChartClipboard,
    notes: usize,
    bytes: usize,
}

#[derive(Default)]
pub(super) struct Clipboard(VecDeque<Entry>);

impl Clipboard {
    pub fn summary(&self) -> Vec<Value> {
        self.0.iter().map(|e|json!({
            "notes":e.notes,"events":e.data.len()-e.notes,"first":e.data.first.as_f64(),"last":e.data.last.as_f64()
        })).collect()
    }
    fn push(&mut self, entry: Entry) {
        self.0.push_front(entry);
        while self.0.len() > 8
            || (self.0.len() > 1
                && self.0.iter().map(|e| e.bytes).sum::<usize>() > 12 * 1024 * 1024)
        {
            self.0.pop_back();
        }
    }
}

fn capacity(doc: &ChartDocument, notes: usize, events: usize, times: usize) -> Result<()> {
    ensure!(
        doc.note_count().saturating_add(notes.saturating_mul(times)) <= 20000,
        "Alpha note limit reached"
    );
    ensure!(
        events::count(doc)?.saturating_add(events.saturating_mul(times)) <= events::LIMIT,
        "Alpha event limit reached"
    );
    Ok(())
}

pub(super) fn project(selected: &Selection) -> Value {
    let line = selected
        .notes
        .first()
        .map(|n| n.line)
        .or_else(|| selected.events.first().map(|e| e.line));
    let layer = selected.events.first().map(|e| e.layer);
    json!({
        "line":line,"layer":layer,
        "notes":selected.notes.iter().map(|n|n.index).collect::<Vec<_>>(),
        "events":selected.events.iter().map(|e|[e.kind as usize,e.index]).collect::<Vec<_>>()
    })
}

impl Request {
    pub fn apply(self, editor: &mut Editor, clipboard: &mut Clipboard) -> Result<Selection> {
        let doc = editor.document();
        let Self {
            line,
            layer,
            grid,
            notes,
            events,
            command,
        } = self;
        ensure!(
            line < doc.line_count() && layer < 4 && (1..=192).contains(&grid),
            "Invalid target or grid"
        );
        let mut selected = Selection {
            notes: notes
                .into_iter()
                .map(|index| NoteId { line, index })
                .collect(),
            events: Vec::new(),
        };
        for (channel, index) in events {
            let kind = *EventType::ALL.get(channel).context("Unknown channel")?;
            selected.events.push(EventId {
                line,
                layer,
                kind,
                index,
            });
        }
        let mut selected = selected.checked(doc)?;
        let n = selected.notes.len();
        let e = selected.events.len();
        let transform = |op| tools::transform(doc, &selected, op);
        use Operation::*;
        let edit = match command {
            Copy | Cut => {
                let data = ChartClipboard::copy(doc, &selected)?;
                let bytes = serde_json::to_vec(&data)?.len();
                let cut = matches!(command, Cut);
                if cut {
                    tools::delete(doc, &selected)?
                        .apply(editor)?
                        .context("Nothing to cut")?;
                }
                clipboard.push(Entry {
                    data,
                    notes: n,
                    bytes,
                });
                return Ok(if cut { Selection::default() } else { selected });
            }
            Paste {
                slot,
                beat,
                mirrored,
                original,
            } => {
                let entry = clipboard.0.get(slot).context("Clipboard is empty")?;
                let data = &entry.data;
                capacity(doc, entry.notes, data.len() - entry.notes, 1)?;
                let at = if original {
                    data.first
                } else {
                    snapped(beat, grid)?
                };
                data.paste(doc, line, layer, at, mirrored)?
            }
            Duplicate => {
                capacity(doc, n, e, 1)?;
                // Workbench starts a duplicate at the next four-beat boundary relative to the selection.
                let clip = ChartClipboard::copy(doc, &selected)?;
                let span = clip.last.checked_sub(clip.first)?.as_f64();
                let spacing = Beat::from_grid(((span + 1e-7) / 4.).ceil().max(1.) * 4., 1)?;
                tools::repeat(doc, &selected, 1, spacing)?
            }
            Delete => tools::delete(doc, &selected)?,
            Repeat { count, spacing } => {
                capacity(doc, n, e, count)?;
                tools::repeat(doc, &selected, count, snapped(spacing, grid)?)?
            }
            Relocate {
                destination,
                track,
                copy,
            } => {
                ensure!(
                    destination < doc.line_count() && track < 4,
                    "Invalid destination"
                );
                if copy {
                    capacity(doc, n, e, 1)?
                }
                tools::relocate(doc, &selected, destination, track, copy)?
            }
            Mirror { center } => transform(Transform::MirrorX(center))?,
            Shift { beats, x } => transform(Transform::Shift {
                beats: Beat::from_grid(beats, grid)?,
                x,
            })?,
            ScaleX { anchor, factor } => transform(Transform::ScaleX { anchor, factor })?,
            ScaleTime {
                numerator,
                denominator,
            } => transform(Transform::ScaleTime(Beat::new(0, numerator, denominator)?))?,
            Reverse => transform(Transform::ReverseTime)?,
            Quantize => transform(Transform::Quantize(grid))?,
            Align => transform(Transform::AlignTime)?,
            Arrange { from, to } => transform(Transform::ArrangeX { from, to })?,
            Flip => transform(Transform::FlipSide)?,
            Side { side } => {
                ensure!(matches!(side, 1 | 2), "Invalid side");
                transform(Transform::Side(side))?
            }
            Fake { fake } => transform(Transform::Fake(fake))?,
            Type { kind, length } => transform(Transform::NoteType {
                kind,
                hold_length: snapped(length, grid)?,
            })?,
            Easing { easing } => transform(Transform::Easing(easing))?,
            ReverseValues => transform(Transform::ReverseValues)?,
            Values {
                field,
                mode,
                values,
            } => tools::batch_values(doc, &selected, field, mode, &values)?,
            Split { beat } => {
                let at = snapped(beat, grid)?;
                let mut extra = 0;
                for id in &selected.events {
                    let event = doc.event(*id)?;
                    extra += usize::from(event.start_time < at && at < event.end_time);
                }
                capacity(doc, 0, extra, 1)?;
                tools::subdivide_events(doc, &selected, 2, Some(at), phistudio_prpr::slice_event)?
            }
            Subdivide { parts } => {
                capacity(doc, 0, e, parts.saturating_sub(1))?;
                tools::subdivide_events(doc, &selected, parts, None, phistudio_prpr::slice_event)?
            }
            Join => tools::join_events(doc, &selected)?,
            Connect => tools::connect_events(doc, &selected)?,
            Deduplicate => tools::remove_duplicates(doc, &selected)?,
            Thin { step } => {
                ensure!(step > 0, "Step must be positive");
                selected.thin_notes(doc, step, &[]);
                selected.thin_events(doc, step, &[]);
                return Ok(selected);
            }
        };
        Ok(edit.apply(editor)?.unwrap_or(selected))
    }
}
