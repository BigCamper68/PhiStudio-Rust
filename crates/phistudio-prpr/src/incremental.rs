//! Reuse the live scene for adjacent single-track edits. Only prpr constructs
//! keyframes, speed integrals, notes and their native render ordering.
use super::*;
use phistudio_core::{
    Beat, Editor, EventType, TrackChange, custom_easing::CURVE_KEY, tools::Track,
};
use prpr::core::{AnimFloat, ChartExtra, JudgeLine};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PreviewEdit {
    Notes,
    Events,
}

impl Preview {
    /// The caller must own the same project, file and assets at `revision`.
    /// Return None without changing the scene when a full parse is required.
    pub async fn try_apply_edit(
        &mut self,
        editor: &Editor,
        revision: u64,
        options: &ProjectOptions,
    ) -> Option<PreviewEdit> {
        let doc = editor.document();
        let changes = editor.track_changes_since(revision)?;
        if self.playtest.is_some()
            || self.line_count() != doc.line_count()
            || self
                .chart
                .lines
                .iter()
                .any(|line| matches!(line.kind, prpr::core::JudgeLineKind::Paint(..)))
            || !doc.as_json()["META"]["phiPecHeights"].is_null()
            || !changes
                .iter()
                .all(|change| local(change, self.clock.terminal))
        {
            return None;
        }
        let modern = options.rpe_speed_enabled(doc);
        let update = match changes.as_slice() {
            [
                TrackChange {
                    track: Track::Notes(line) | Track::Events(line, _, EventType::Speed),
                    ..
                },
            ] => {
                let change = &changes[0];
                let append = matches!(change.track, Track::Notes(_))
                    && change.before.is_none()
                    && change
                        .after
                        .is_some_and(|(index, _)| index == self.chart.lines[*line].notes.len());
                let notes = &doc.as_json()["judgeLineList"][*line]["notes"];
                let added;
                let input = if append {
                    added = json!([change.after?.1]);
                    &added
                } else {
                    notes
                };
                let parsed = parse_notes(doc, *line, self.clock.terminal, modern, input).await?;
                self.replace_notes(doc, *line, parsed, append);
                PreviewEdit::Notes
            }
            _ => {
                let mut updates = Vec::new();
                for change in changes {
                    let Track::Events(line, layer, kind) = change.track else {
                        return None;
                    };
                    if kind == EventType::Speed
                        || updates.iter().any(|(l, k, _)| (*l, *k) == (line, kind))
                    {
                        return None;
                    }
                    let mut anim = channel(&mut self.chart.lines[line], kind).clone();
                    let raw = &doc.as_json()["judgeLineList"][line]["eventLayers"];
                    edit_channel(doc, raw, layer, kind, &change, &mut anim).await?;
                    updates.push((line, kind, anim));
                }
                for (line, kind, anim) in updates {
                    let visual = self.anchors.visual_line(line);
                    if kind == EventType::Alpha && visual != line {
                        self.chart.lines[visual].object.alpha = anim.clone();
                    }
                    *channel(&mut self.chart.lines[line], kind) = anim;
                }
                PreviewEdit::Events
            }
        };
        self.needs_seek = true;
        self.clear_particles = true;
        self.last_time = f64::NEG_INFINITY;
        Some(update)
    }

    fn replace_notes(
        &mut self,
        doc: &ChartDocument,
        line: usize,
        mut parsed: JudgeLine,
        append: bool,
    ) {
        self.set_hitsound_lines(None);
        let offset: usize = self.chart.lines[..line].iter().map(|l| l.notes.len()).sum();
        let old_len = self.chart.lines[line].notes.len();
        let added = append.then(|| picking::native_key(&parsed.notes[0]));
        if append {
            // Existing notes are already stably sorted. A source append goes
            // last among ties, exactly as in the full native cache constructor.
            let note = &mut parsed.notes[0];
            for other in self.chart.lines.iter_mut().flat_map(|l| &mut l.notes) {
                if other.time == note.time {
                    other.multiple_hint = true;
                    note.multiple_hint = true;
                }
            }
            let target = &mut self.chart.lines[line];
            target.notes.append(&mut parsed.notes);
            target.cache = prpr::core::JudgeLineCache::new(&mut target.notes);
        } else {
            let target = &mut self.chart.lines[line];
            target.notes = parsed.notes;
            target.cache = parsed.cache;
            target.height = parsed.height;
            refresh_hints(&mut self.chart);
        }
        let mut ids = std::mem::take(&mut self.picking.sources);
        let target = &self.chart.lines[line];
        let mut bpm = self.chart.bpm_list.borrow_mut();
        if let Some(key) = added
            && ids[offset..offset + old_len].iter().all(Option::is_some)
            && let Some((pos, id, end)) = picking::appended_source(doc, line, target, &mut bpm, key)
        {
            ids.insert(offset + pos, Some(id));
            self.note_ends[line] = Some(self.note_ends[line].map_or(end, |last| last.max(end)));
        } else {
            let mut sources = Vec::with_capacity(target.notes.len());
            self.note_ends[line] = picking::line_sources(doc, line, target, &mut bpm, &mut sources);
            ids.splice(offset..offset + old_len, sources);
        }
        drop(bpm);
        self.picking.replace_sources(ids);
        self.judge = Judge::new(&self.chart);
        self.sound_schedule.ready = false;
        self.update_track_length();
    }
}

// The parser's final speed segment depends on the maximum end time across
// the entire chart. Bezier keys on visual tracks also share a global map.
fn local(change: &TrackChange<'_>, terminal: Beat) -> bool {
    let speed = matches!(change.track, Track::Events(_, _, EventType::Speed));
    for (_, row) in change.before.into_iter().chain(change.after) {
        if !row[CURVE_KEY].is_null() || (!speed && row["bezier"].as_u64().unwrap_or(0) != 0) {
            return false;
        }
        if row["hitsound"]
            .as_str()
            .is_some_and(|s| !phistudio_core::builtin_hitsound(s))
        {
            return false;
        }
    }
    if speed {
        return true;
    }
    let end = |row: &Value| Beat::deserialize(&row["endTime"]).ok();
    let before = change.before.and_then(|(_, row)| end(row));
    let after = change.after.and_then(|(_, row)| end(row));
    // Removing the final row may shorten the clock even if only one
    // animation changed. Keep the full parser authoritative in this case.
    (change.before.is_none() || before.is_some())
        && (change.after.is_none() || after.is_some_and(|t| t <= terminal))
        && (before != Some(terminal) || after == before)
}

async fn parse(
    doc: &ChartDocument,
    layers: Value,
    notes: &Value,
    modern: bool,
) -> Option<JudgeLine> {
    let root = doc.as_json();
    let mut tempos = root["BPMList"].as_array()?.iter().collect::<Vec<_>>();
    tempos.sort_by_cached_key(|row| Beat::deserialize(&row["startTime"]).ok());
    // Serialize the notes by reference. In particular, never clone the other
    // lines, their event layers, or the document's project extensions.
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Line<'a> {
        #[serde(rename = "Name")]
        name: &'static str,
        #[serde(rename = "Texture")]
        texture: &'static str,
        is_cover: u8,
        event_layers: Value,
        notes: &'a Value,
    }
    #[derive(serde::Serialize)]
    struct Source<'a> {
        #[serde(rename = "META")]
        meta: Value,
        #[serde(rename = "BPMList")]
        tempos: Vec<&'a Value>,
        #[serde(rename = "judgeLineList")]
        lines: [Line<'a>; 1],
    }
    let source = serde_json::to_string(&Source {
        meta: json!({"offset":0,"RPEVersion":root["META"]["RPEVersion"]}),
        tempos,
        lines: [Line {
            name: "Edit",
            texture: "line.png",
            is_cover: 1,
            event_layers: layers,
            notes,
        }],
    })
    .ok()?;
    let mut fs = assets::ChartAssets::new(None).ok()?;
    prpr::parse::parse_rpe(&source, &mut fs, ChartExtra::default(), modern)
        .await
        .ok()?
        .lines
        .pop()
}

async fn parse_notes(
    doc: &ChartDocument,
    line: usize,
    terminal: Beat,
    modern: bool,
    notes: &Value,
) -> Option<JudgeLine> {
    let raw = &doc.as_json()["judgeLineList"][line];
    let mut layers = Vec::new();
    for layer in raw["eventLayers"].as_array()? {
        if let Some(events) = layer["speedEvents"].as_array() {
            if events.iter().any(|e| !e[CURVE_KEY].is_null()) {
                return None;
            }
            layers.push(json!({"speedEvents":events}));
        }
    }
    // Supply the same terminal clock as the full chart, including when its
    // final note or visual event belongs to another line.
    layers
        .push(json!({"alphaEvents":[{"startTime":[0,0,1],"endTime":terminal,"start":0,"end":0}]}));
    parse(doc, layers.into(), notes, modern).await
}

fn channel(line: &mut JudgeLine, kind: EventType) -> &mut AnimFloat {
    match kind {
        EventType::MoveX => &mut line.object.translation.0,
        EventType::MoveY => &mut line.object.translation.1,
        EventType::Rotate => &mut line.object.rotation,
        EventType::Alpha => &mut line.object.alpha,
        EventType::Speed => &mut line.height,
    }
}

async fn edit_channel(
    doc: &ChartDocument,
    raw: &Value,
    layer: usize,
    kind: EventType,
    change: &TrackChange<'_>,
    anim: &mut AnimFloat,
) -> Option<()> {
    let key = kind.key();
    let layers = raw.as_array()?;
    let rows = raw[layer][key].as_array().map_or(&[][..], Vec::as_slice);
    if rows.iter().any(|e| !e[CURVE_KEY].is_null())
        || (kind == EventType::Alpha && doc.as_json()["META"]["phiPecAlphaExtension"] == true)
    {
        return None;
    }
    let old_len = (rows.len() + usize::from(change.before.is_some()))
        .checked_sub(usize::from(change.after.is_some()))?;
    // Empty and absent layers have distinct native representations. Refresh
    // the whole channel when a layer appears or disappears.
    if old_len == 0 || rows.is_empty() {
        let mut projected = Vec::new();
        for layer in layers {
            if let Some(values) = layer[key].as_array() {
                if values
                    .iter()
                    .any(|e| !e[CURVE_KEY].is_null() || e["bezier"].as_u64().unwrap_or(0) != 0)
                {
                    return None;
                }
                projected.push(json!({(key):values}));
            }
        }
        let mut parsed = parse(doc, projected.into(), &Value::Null, false).await?;
        *anim = std::mem::take(channel(&mut parsed, kind));
        return Some(());
    }
    // One ordinary RPE event contributes exactly two native keyframes.
    // Preserve all other tweens, including the shared Bezier instances.
    let index = layers
        .iter()
        .take(layer)
        .filter(|l| l[key].is_array())
        .count();
    let mut link = Some(&mut *anim);
    while let Some(node) = link {
        node.time = 0.;
        node.cursor = 0;
        link = node.next.as_deref_mut();
    }
    let mut current = anim;
    for _ in 0..index {
        current = current.next.as_deref_mut()?;
    }
    if current.keyframes.len() != 2 * old_len {
        return None;
    }
    let mut frames = std::mem::take(&mut current.keyframes).into_vec();
    if let Some((i, _)) = change.before {
        frames.drain(2 * i..2 * i + 2);
    }
    if let Some((i, row)) = change.after {
        let mut parsed = parse(doc, json!([{(key):[row]}]), &Value::Null, false).await?;
        let pair = std::mem::take(&mut channel(&mut parsed, kind).keyframes);
        if pair.len() != 2 {
            return None;
        }
        frames.splice(2 * i..2 * i, pair.into_vec());
    }
    current.keyframes = frames.into_boxed_slice();
    Some(())
}

// Upstream process_lines marks all equal native times, including fake notes.
// A local parse sees only one line, so restore cross-line coincidences too.
fn refresh_hints(chart: &mut Chart) {
    let mut counts = std::collections::HashMap::new();
    let key = |t: f64| if t == 0. { 0 } else { t.to_bits() };
    for n in chart.lines.iter().flat_map(|l| &l.notes) {
        *counts.entry(key(n.time)).or_insert(0usize) += 1;
    }
    for n in chart.lines.iter_mut().flat_map(|l| &mut l.notes) {
        n.multiple_hint = counts[&key(n.time)] > 1;
    }
}

#[cfg(test)]
mod tests;
