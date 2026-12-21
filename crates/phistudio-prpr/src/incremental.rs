//! Reuse the live scene for adjacent local edits. Only prpr constructs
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
    /// Source IDs and note onset times are unchanged.
    NoteProperties,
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
        {
            return None;
        }
        let mut check_clock = false;
        for change in &changes {
            check_clock |= touches_terminal(change, self.clock.terminal)?;
        }
        let visual = changes.iter().any(
            |change| matches!(change.track, Track::Events(_, _, kind) if kind != EventType::Speed),
        );
        let clock = self.clock.after_edit(doc, visual, check_clock);
        let terminal = clock.terminal;
        VisualBeziers::check(&mut self.visual_beziers, doc, &changes)?;
        let modern = options.rpe_speed_enabled(doc);
        let update = match changes.as_slice() {
            _ if terminal != self.clock.terminal => None,
            [change] if matches!(change.track, Track::Notes(_)) => {
                self.edit_note(doc, modern, change).await
            }
            [first, ..]
                if matches!(first.track, Track::Notes(_))
                    && changes
                        .iter()
                        .all(|change| change.track == first.track && change.after.is_none()) =>
            {
                self.erase_notes(doc, &changes)
            }
            _ => None,
        };
        let update = match update {
            Some(update) => update,
            None => self.edit_tracks(doc, &changes, modern, terminal).await?,
        };
        self.clock = clock;
        self.needs_seek = true;
        self.clear_particles = true;
        self.last_time = f64::NEG_INFINITY;
        Some(update)
    }

    // Stage every affected track before committing a mixed eraser stroke.
    // Speed and note edits on the same line need just one native projection.
    async fn edit_tracks(
        &mut self,
        doc: &ChartDocument,
        changes: &[TrackChange<'_>],
        modern: bool,
        terminal: Beat,
    ) -> Option<PreviewEdit> {
        let mut lines = std::collections::BTreeSet::new();
        let mut channels = std::collections::BTreeMap::new();
        for change in changes {
            match change.track {
                Track::Notes(line) | Track::Events(line, _, EventType::Speed) => {
                    lines.insert(line);
                }
                Track::Events(line, _, kind) => {
                    channels
                        .entry((line, kind))
                        .or_insert_with(Vec::new)
                        .push(change);
                }
            }
        }
        // A changed global end affects every speed integral. Keep the
        // existing visual tracks and project all speeds and notes together.
        if terminal != self.clock.terminal {
            lines.extend(0..doc.line_count());
        }
        let mut projected = Vec::with_capacity(lines.len());
        for &line in &lines {
            let raw = &doc.as_json()["judgeLineList"][line];
            projected.push((speed_layers(raw, terminal)?, &raw["notes"]));
        }
        let notes = parse_lines(doc, projected, modern).await?;
        if notes.len() != lines.len() {
            return None;
        }
        let mut updates = Vec::new();
        for ((line, kind), edits) in channels {
            let raw = &doc.as_json()["judgeLineList"][line]["eventLayers"];
            let mut anim = channel(&mut self.chart.lines[line], kind).clone();
            edit_channel(doc, raw, kind, &edits, &mut anim).await?;
            updates.push((line, kind, anim));
        }
        for (line, kind, anim) in updates {
            let visual = self.anchors.visual_line(line);
            if kind == EventType::Alpha && visual != line {
                self.chart.lines[visual].object.alpha = anim.clone();
            }
            *channel(&mut self.chart.lines[line], kind) = anim;
        }
        if notes.is_empty() {
            return Some(PreviewEdit::Events);
        }
        self.set_hitsound_lines(None);
        self.replace_notes(doc, lines.into_iter().zip(notes));
        refresh_hints(&mut self.chart);
        self.judge = Judge::new(&self.chart);
        self.sound_schedule.ready = false;
        self.update_track_length();
        Some(PreviewEdit::Notes)
    }

    // Changed lines arrive in source order. Copy each unaffected span of
    // picking IDs once, even when the selection crosses hundreds of lines.
    fn replace_notes(
        &mut self,
        doc: &ChartDocument,
        lines: impl Iterator<Item = (usize, JudgeLine)>,
    ) {
        let old = &self.picking.sources;
        let mut ids = Vec::with_capacity(old.len());
        let mut offset = 0;
        let mut next = 0;
        for (line, parsed) in lines {
            let skipped: usize = self.chart.lines[next..line]
                .iter()
                .map(|l| l.notes.len())
                .sum();
            ids.extend_from_slice(&old[offset..offset + skipped]);
            let target = &mut self.chart.lines[line];
            offset += skipped + target.notes.len();
            next = line + 1;
            target.notes = parsed.notes;
            target.cache = parsed.cache;
            target.height = parsed.height;
            self.note_ends[line] = picking::line_sources(
                doc,
                line,
                target,
                &mut self.chart.bpm_list.borrow_mut(),
                &mut ids,
            );
        }
        ids.extend_from_slice(&old[offset..]);
        self.picking.replace_sources(ids);
    }
}

mod beziers;
pub(crate) use beziers::VisualBeziers;
mod notes;

// The parser's final speed segment depends on the maximum end time across
// the entire chart. Bezier keys on visual tracks also share a global map.
fn touches_terminal(change: &TrackChange<'_>, terminal: Beat) -> Option<bool> {
    let speed = matches!(change.track, Track::Events(_, _, EventType::Speed));
    for (_, row) in change.before.into_iter().chain(change.after) {
        if !row[CURVE_KEY].is_null()
            || row["hitsound"]
                .as_str()
                .is_some_and(|s| !phistudio_core::builtin_hitsound(s))
        {
            return None;
        }
    }
    if speed {
        return Some(false);
    }
    let end = |(_, row): (usize, &Value)| Beat::deserialize(&row["endTime"]);
    let before = change.before.map(end).transpose().ok()?;
    let after = change.after.map(end).transpose().ok()?;
    Some(after > Some(terminal) || (before == Some(terminal) && after != before))
}

async fn parse(
    doc: &ChartDocument,
    layers: Value,
    notes: &Value,
    modern: bool,
) -> Option<JudgeLine> {
    parse_lines(doc, vec![(layers, notes)], modern).await?.pop()
}

async fn parse_lines<L: serde::Serialize>(
    doc: &ChartDocument,
    lines: Vec<(L, &Value)>,
    modern: bool,
) -> Option<Vec<JudgeLine>> {
    if lines.is_empty() {
        return Some(Vec::new());
    }
    let root = doc.as_json();
    let mut tempos = root["BPMList"].as_array()?.iter().collect::<Vec<_>>();
    tempos.sort_by_cached_key(|row| Beat::deserialize(&row["startTime"]).ok());
    // Serialize the notes by reference. In particular, never clone the other
    // lines, their event layers, or the document's project extensions.
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Line<'a, L> {
        #[serde(rename = "Name")]
        name: &'static str,
        #[serde(rename = "Texture")]
        texture: &'static str,
        is_cover: u8,
        event_layers: L,
        notes: &'a Value,
    }
    #[derive(serde::Serialize)]
    struct Source<'a, L> {
        #[serde(rename = "META")]
        meta: Value,
        #[serde(rename = "BPMList")]
        tempos: Vec<&'a Value>,
        #[serde(rename = "judgeLineList")]
        lines: Vec<Line<'a, L>>,
    }
    let source = serde_json::to_string(&Source {
        meta: json!({"offset":0,"RPEVersion":root["META"]["RPEVersion"]}),
        tempos,
        lines: lines
            .into_iter()
            .map(|(layers, notes)| Line {
                name: "Edit",
                texture: "line.png",
                is_cover: 1,
                event_layers: layers,
                notes,
            })
            .collect(),
    })
    .ok()?;
    let mut fs = assets::ChartAssets::new(None).ok()?;
    Some(
        prpr::parse::parse_rpe(&source, &mut fs, ChartExtra::default(), modern)
            .await
            .ok()?
            .lines,
    )
}

async fn parse_notes(
    doc: &ChartDocument,
    line: usize,
    terminal: Beat,
    modern: bool,
    notes: &Value,
) -> Option<JudgeLine> {
    let layers = speed_layers(&doc.as_json()["judgeLineList"][line], terminal)?;
    parse_lines(doc, vec![(layers, notes)], modern).await?.pop()
}

// Borrow the authored speed events. Even a note-only projection can include
// thousands of them when the final beat changes across many lines.
#[derive(serde::Serialize)]
#[serde(untagged)]
enum SpeedLayer<'a> {
    Speed {
        #[serde(rename = "speedEvents")]
        events: &'a [Value],
    },
    Terminal(Value),
}

fn speed_layers(raw: &Value, terminal: Beat) -> Option<Vec<SpeedLayer<'_>>> {
    let mut layers = Vec::new();
    for layer in raw["eventLayers"].as_array()? {
        if let Some(events) = layer["speedEvents"].as_array() {
            if events.iter().any(|e| !e[CURVE_KEY].is_null()) {
                return None;
            }
            layers.push(SpeedLayer::Speed { events });
        }
    }
    // Supply the same terminal clock as the full chart, including when its
    // final note or visual event belongs to another line.
    layers.push(SpeedLayer::Terminal(
        json!({"alphaEvents":[{"startTime":[0,0,1],"endTime":terminal,"start":0,"end":0}]}),
    ));
    Some(layers)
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

async fn parse_channel(
    doc: &ChartDocument,
    layers: &[Value],
    kind: EventType,
) -> Option<AnimFloat> {
    if kind == EventType::Alpha && doc.as_json()["META"]["phiPecAlphaExtension"] == true {
        return None;
    }
    let key = kind.key();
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
    Some(std::mem::take(channel(&mut parsed, kind)))
}

async fn edit_channel(
    doc: &ChartDocument,
    raw: &Value,
    kind: EventType,
    changes: &[&TrackChange<'_>],
    anim: &mut AnimFloat,
) -> Option<()> {
    let key = kind.key();
    let layers = raw.as_array()?;
    let track = changes.first()?.track;
    let Track::Events(_, layer, _) = track else {
        return None;
    };
    if changes.iter().any(|change| change.track != track) {
        *anim = parse_channel(doc, layers, kind).await?;
        return Some(());
    }
    let rows = raw[layer][key].as_array().map_or(&[][..], Vec::as_slice);
    if rows.iter().any(|e| !e[CURVE_KEY].is_null())
        || (kind == EventType::Alpha && doc.as_json()["META"]["phiPecAlphaExtension"] == true)
    {
        return None;
    }
    let removed = changes
        .iter()
        .filter(|change| change.before.is_some())
        .count();
    let added = changes
        .iter()
        .filter(|change| change.after.is_some())
        .count();
    let old_len = (rows.len() + removed).checked_sub(added)?;
    // Empty and absent layers have distinct native representations. Refresh
    // the whole channel when a layer appears or disappears.
    if old_len == 0 || rows.is_empty() {
        *anim = parse_channel(doc, layers, kind).await?;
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
    // A batch lists removals in descending source order and additions in
    // ascending destination order, also on Undo. Parse new pairs together
    // and merge the two streams without shifting a suffix per keyframe.
    let mut removed = changes
        .iter()
        .rev()
        .filter_map(|c| c.before.map(|(i, _)| i))
        .peekable();
    let mut inserted = changes
        .iter()
        .filter_map(|c| c.after.map(|(i, _)| i))
        .peekable();
    let mut incoming = if added == 0 {
        Vec::new()
    } else {
        let events: Vec<_> = changes
            .iter()
            .filter_map(|c| c.after.map(|(_, row)| row))
            .collect();
        let mut parsed = parse(doc, json!([{(key):events}]), &Value::Null, false).await?;
        let pairs = std::mem::take(&mut channel(&mut parsed, kind).keyframes);
        if pairs.len() != added * 2 {
            return None;
        }
        pairs.into_vec()
    }
    .into_iter();
    let mut old = std::mem::take(&mut current.keyframes)
        .into_vec()
        .into_iter()
        .enumerate()
        .filter_map(|(i, frame)| {
            if removed.peek() == Some(&(i / 2)) {
                if i % 2 == 1 {
                    removed.next();
                }
                None
            } else {
                Some(frame)
            }
        });
    let mut frames = Vec::with_capacity(rows.len() * 2);
    for index in 0..rows.len() {
        if inserted.next_if_eq(&index).is_some() {
            frames.extend([incoming.next()?, incoming.next()?]);
        } else {
            frames.extend([old.next()?, old.next()?]);
        }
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
