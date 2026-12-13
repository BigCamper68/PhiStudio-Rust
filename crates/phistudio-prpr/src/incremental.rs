//! Parse only edited native tracks. The renderer, judge, picking and sound
//! schedule still observe one atomic revision on the graphics thread.
use super::*;
use phistudio_core::{Beat, Editor, EventType, TrackChanges};
use prpr::{core::ChartExtra, judge::HitSound};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};

impl Preview {
    /// Pass the last successfully rendered revision only for the same project,
    /// resources and options. A missed revision or structural edit needs a full load.
    pub async fn sync_editor(
        &mut self,
        editor: &Editor,
        previous: Option<u64>,
        root: Option<&Path>,
        options: &ProjectOptions,
    ) -> Result<()> {
        let doc = editor.document();
        if let Some(changes) = previous.and_then(|r| editor.track_changes_since(r))
            && doc.line_count() == self.anchors.source_lines
            && doc.as_json()["META"]["phiPecHeights"]["signature"].is_null()
            && changes.lines.iter().all(|&i| {
                let line = &doc.as_json()["judgeLineList"][i];
                // Switching a paint layer to an ordinary line can create an anchor visual.
                line["Texture"] == "line.png"
                    && (0..2).all(|axis| line["anchor"][axis].as_f64().unwrap_or(0.5) == 0.5)
            })
            && let Some(ends) = self.track_ends.updated(doc, &changes)
        {
            let headers = changes.lines.clone();
            let tracks = affected(doc, changes, ends.last != self.track_ends.last);
            if !tracks
                .iter()
                .any(|(&i, kinds)| kinds.contains(&EventType::Speed) && ends.speed_bezier(i))
            {
                let patch = if tracks.is_empty() {
                    None
                } else {
                    Some(parse(doc, &tracks, &headers, ends.last, root, options).await?)
                };
                self.noise_fields.load(doc).await?;
                if let Some(patch) = patch {
                    self.merge_tracks(doc, tracks, &headers, patch);
                }
                self.track_ends = ends;
                self.finish_edit(doc, root, options).await;
                return Ok(());
            }
        }
        self.replace_chart(doc, root, options).await
    }

    fn merge_tracks(
        &mut self,
        doc: &ChartDocument,
        tracks: Tracks,
        headers: &BTreeSet<usize>,
        patch: Chart,
    ) {
        let notes_changed = tracks.values().any(|k| k.contains(&EventType::Speed));
        let mut sources = Vec::new();
        if notes_changed {
            self.set_hitsound_lines(None);
            let mut offset = 0;
            let mut bpm = patch.bpm_list.borrow_mut();
            let mut replacements = tracks.keys().copied().zip(&patch.lines).peekable();
            for (i, line) in self.chart.lines.iter().enumerate() {
                if let Some((_, new)) = replacements.next_if(|(index, _)| *index == i)
                    && tracks[&i].contains(&EventType::Speed)
                {
                    picking::map_line(doc, i, new, &mut bpm, &mut sources);
                } else {
                    sources.extend_from_slice(
                        &self.picking.sources[offset..offset + line.notes.len()],
                    );
                }
                offset += line.notes.len();
            }
        }
        for ((i, kinds), mut new) in tracks.into_iter().zip(patch.lines) {
            if headers.contains(&i) {
                let old = &mut self.chart.lines[i];
                old.kind = new.kind;
                old.color = new.color;
                old.object.scale = new.object.scale;
                old.incline = new.incline;
                old.ctrl_obj = new.ctrl_obj;
                old.rot_with_parent = new.rot_with_parent;
                old.show_below = new.show_below;
                // The compact parser input has no parent links. Keep source indices.
                old.parent = doc.as_json()["judgeLineList"][i]["father"]
                    .as_u64()
                    .map(|id| id as usize);
            }
            for kind in kinds {
                let old = &mut self.chart.lines[i];
                match kind {
                    EventType::MoveX => {
                        std::mem::swap(&mut old.object.translation.0, &mut new.object.translation.0)
                    }
                    EventType::MoveY => {
                        std::mem::swap(&mut old.object.translation.1, &mut new.object.translation.1)
                    }
                    EventType::Rotate => {
                        std::mem::swap(&mut old.object.rotation, &mut new.object.rotation)
                    }
                    EventType::Alpha => {
                        std::mem::swap(&mut old.object.alpha, &mut new.object.alpha);
                        let visual = self.anchors.visual_line(i);
                        if visual != i {
                            self.chart.lines[visual].object.alpha = old.object.alpha.clone();
                        }
                    }
                    EventType::Speed => {
                        std::mem::swap(&mut old.height, &mut new.height);
                        std::mem::swap(&mut old.cache, &mut new.cache);
                        std::mem::swap(&mut old.notes, &mut new.notes);
                    }
                }
            }
        }
        if notes_changed {
            self.chart.hitsounds.extend(patch.hitsounds);
            refresh_notes(&mut self.chart);
            self.picking.replace_sources(sources);
            self.sound_schedule.ready = false;
            self.judge = Judge::new(&self.chart);
        }
    }
}

type Tracks = BTreeMap<usize, BTreeSet<EventType>>;
fn affected(doc: &ChartDocument, changes: TrackChanges, clock_changed: bool) -> Tracks {
    let mut tracks = changes.events;
    for i in changes.lines {
        tracks.entry(i).or_default();
    }
    // prpr computes note and hold heights from the complete native speed chain.
    for i in changes.notes {
        tracks.entry(i).or_default().insert(EventType::Speed);
    }
    if clock_changed {
        for i in 0..doc.line_count() {
            tracks.entry(i).or_default().insert(EventType::Speed);
        }
    }
    tracks
}

// Borrow ordinary rows directly during serialization. Only custom easing
// expansion and PEC alpha conversion require an owned playback projection.
#[derive(Serialize)]
struct Projection<'a> {
    #[serde(rename = "META")]
    meta: &'a Value,
    #[serde(rename = "BPMList")]
    tempos: Vec<phistudio_core::BpmChange>,
    #[serde(rename = "judgeLineList")]
    lines: Vec<Line<'a>>,
}

#[derive(Serialize)]
struct Line<'a> {
    #[serde(rename = "Name")]
    name: &'a str,
    #[serde(rename = "Texture")]
    texture: &'static str,
    #[serde(rename = "isCover")]
    cover: u8,
    #[serde(rename = "eventLayers")]
    layers: Vec<BTreeMap<&'static str, &'a Value>>,
    notes: Option<&'a Value>,
    #[serde(flatten)]
    header: BTreeMap<&'static str, &'a Value>,
}

async fn parse(
    doc: &ChartDocument,
    tracks: &Tracks,
    headers: &BTreeSet<usize>,
    last: Beat,
    root: Option<&Path>,
    options: &ProjectOptions,
) -> Result<Chart> {
    let source = doc.as_json();
    let mut meta = json!({"META":source["META"]});
    phistudio_core::normalize_rpe_fields(&mut meta);
    let mut expand = meta["META"]["phiPecAlphaExtension"].as_bool() == Some(true);
    let mut lines = Vec::with_capacity(tracks.len() + 1);
    for (&i, kinds) in tracks {
        let raw = &source["judgeLineList"][i];
        let mut layers = Vec::new();
        for layer in raw["eventLayers"].as_array().into_iter().flatten() {
            let mut selected = BTreeMap::new();
            for kind in kinds {
                if let Some(rows) = layer.get(kind.key()) {
                    expand |= rows.as_array().is_some_and(|rows| {
                        rows.iter()
                            .any(|e| e.get(phistudio_core::custom_easing::CURVE_KEY).is_some())
                    });
                    selected.insert(kind.key(), rows);
                }
            }
            layers.push(selected);
        }
        let mut header = BTreeMap::new();
        if headers.contains(&i) {
            expand = true;
            for key in [
                "rotateWithFather",
                "attachUI",
                "extended",
                "posControl",
                "sizeControl",
                "alphaControl",
                "yControl",
            ] {
                if let Some(value) = raw.get(key) {
                    header.insert(key, value);
                }
            }
        }
        lines.push(Line {
            header,
            name: raw["Name"].as_str().unwrap_or_default(),
            texture: "line.png",
            cover: raw["isCover"].as_u64().unwrap_or(1) as u8,
            layers,
            notes: kinds.contains(&EventType::Speed).then_some(&raw["notes"]),
        });
    }
    // A discarded line carries the full chart's end beat, as in the speed graph.
    let clock = json!([{"startTime":[0,0,1],"endTime":last,"start":255,"end":255,"easingType":1}]);
    lines.push(Line {
        header: BTreeMap::new(),
        name: "Clock",
        texture: "line.png",
        cover: 1,
        layers: vec![BTreeMap::from([("alphaEvents", &clock)])],
        notes: None,
    });
    let mut tempos = doc
        .bpm_changes()
        .into_iter()
        .map(|(_, bpm)| bpm)
        .collect::<Vec<_>>();
    tempos.sort_by_key(|bpm| bpm.start);
    let projection = Projection {
        meta: &meta["META"],
        tempos,
        lines,
    };
    let (source, curves) = if expand {
        let partial = ChartDocument::from_value(serde_json::to_value(projection)?)?;
        compatibility::prepare_playback(&partial)?
    } else {
        (
            serde_json::to_string(&projection)?,
            native_curves::NativeCurves::default(),
        )
    };
    let mut fs = assets::ChartAssets::new(root)?;
    let mut chart = prpr::parse::parse_rpe(
        &source,
        &mut fs,
        ChartExtra::default(),
        options.rpe_speed_enabled(doc),
    )
    .await?;
    curves.install(&mut chart)?;
    chart.lines.pop();
    Ok(chart)
}

fn refresh_notes(chart: &mut Chart) {
    // Match prpr's process_lines across both retained and replaced lines.
    // Equal native times include fake notes and duplicates on the same line.
    let mut unique = HashSet::new();
    let mut multiple = HashSet::new();
    let mut sounds = HashSet::new();
    let key = |time: f64| if time == 0. { 0 } else { time.to_bits() };
    for note in chart.lines.iter().flat_map(|l| &l.notes) {
        if !unique.insert(key(note.time)) {
            multiple.insert(key(note.time));
        }
        if let HitSound::Custom(name) = &note.hitsound {
            sounds.insert(name);
        }
    }
    chart.hitsounds.retain(|name, _| sounds.contains(name));
    for note in chart.lines.iter_mut().flat_map(|l| &mut l.notes) {
        note.multiple_hint = multiple.contains(&key(note.time));
    }
}
