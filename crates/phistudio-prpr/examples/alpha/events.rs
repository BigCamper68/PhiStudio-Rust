use super::{notes::exact, snapped};
use anyhow::{Result, ensure};
use phistudio_core::{ChartDocument, Command, EditTarget, Editor, EventId, EventType};
use phistudio_prpr::EventCurve;
use serde::Deserialize;
use serde_json::{Value, json};

pub(super) const LIMIT: usize = 10000;

#[derive(Deserialize)]
pub(super) struct Change {
    line: usize,
    layer: usize,
    channel: usize,
    index: Option<usize>,
    grid: i32,
    beat: Option<f64>,
    until: Option<f64>,
    start: Option<f64>,
    end: Option<f64>,
    linked: Option<bool>,
    begin: Option<String>,
    finish: Option<String>,
    link_group: Option<i32>,
    left: Option<f64>,
    right: Option<f64>,
    points: Option<[f64; 4]>,
    reset_bezier: Option<bool>,
    easing: Option<i32>,
    remove: Option<bool>,
}

pub(super) fn count(doc: &ChartDocument) -> Result<usize> {
    let mut total = 0;
    for line in 0..doc.line_count() {
        for layer in 0..doc.event_layer_count(line).min(4) {
            for kind in EventType::ALL {
                total += doc.event_values(line, layer, kind)?.len();
            }
        }
    }
    Ok(total)
}

pub(super) fn check(doc: &ChartDocument) -> Result<()> {
    ensure!(
        count(doc)? <= LIMIT,
        "Alpha supports up to 10,000 standard events"
    );
    // Reject unreadable tracks before replacing an open project.
    for line in 0..doc.line_count() {
        for layer in 0..doc.event_layer_count(line).min(4) {
            for kind in EventType::ALL {
                doc.events(line, layer, kind)?;
            }
        }
    }
    Ok(())
}

impl Change {
    pub(super) fn apply(self, editor: &mut Editor) -> Result<Option<(usize, usize)>> {
        let doc = editor.document();
        let kind = *EventType::ALL
            .get(self.channel)
            .ok_or_else(|| anyhow::anyhow!("Unknown channel"))?;
        let (line, layer) = (self.line, self.layer);
        ensure!(layer < 4 && line < doc.line_count(), "Unknown event track");
        let applied = if let Some(index) = self.index {
            let id = EventId {
                line,
                layer,
                kind,
                index,
            };
            if self.remove == Some(true) {
                editor.execute(Command::DeleteEvent(id))?;
                return Ok(None);
            }
            let mut event = doc.event(id)?;
            if let Some(b) = self.beat {
                event.start_time = snapped(b, self.grid)?
            }
            if let Some(b) = self.until {
                event.end_time = snapped(b, self.grid)?
            }
            if let Some(raw) = self.begin {
                event.start_time = exact(&raw)?
            }
            if let Some(raw) = self.finish {
                event.end_time = exact(&raw)?
            }
            if let Some(group) = self.link_group {
                event.link_group = group
            }
            if self.left.is_some()
                || self.right.is_some()
                || self.points.is_some()
                || self.easing.is_some()
                || self.reset_bezier == Some(true)
            {
                ensure!(event.custom_easing.is_none(), "Custom curve is protected");
            }
            if let Some(left) = self.left {
                event.easing_left = left
            }
            if let Some(right) = self.right {
                event.easing_right = right
            }
            if let Some(points) = self.points {
                ensure!(
                    (0. ..=1.).contains(&points[0])
                        && (0. ..=1.).contains(&points[2])
                        && points.iter().all(|v| v.is_finite() && v.abs() <= 1e4),
                    "Bezier X handles must stay between 0 and 1"
                );
                event.bezier = 1;
                event.bezier_points = points;
            }
            if self.reset_bezier == Some(true) {
                event.bezier = 0;
            }
            if let Some(n) = self.easing {
                ensure!(event.bezier == 0, "Disable Bezier before setting easing");
                event.easing_type = n;
            }
            if let Some(link) = self.linked {
                event.constant = link
            }
            if let Some(n) = self.start {
                event.start = n
            }
            if let Some(n) = self.end {
                event.end = n
            }
            if event.constant {
                if self.end.is_some() {
                    event.start = event.end
                } else {
                    event.end = event.start
                }
            }
            editor.execute(Command::UpdateEvent { id, event })?
        } else {
            ensure!(
                self.remove != Some(true) && count(doc)? < LIMIT,
                "Cannot add this event"
            );
            let (Some(a), Some(b)) = (self.beat, self.until) else {
                anyhow::bail!("Draw an event interval")
            };
            let event = doc.event_candidate(
                line,
                layer,
                kind,
                snapped(a, self.grid)?,
                snapped(b, self.grid)?,
            )?;
            editor.execute(Command::AddEvent {
                line,
                layer,
                kind,
                event,
            })?
        };
        // The core may re-sort a track when timing changes.
        if applied && let Some(EditTarget::Event(target)) = editor.last_target() {
            return Ok(Some((self.channel, target.index)));
        }
        Ok(self.index.map(|index| (self.channel, index)))
    }
}

pub(super) fn layers(doc: &ChartDocument, line: usize) -> Result<Vec<Vec<Vec<Value>>>> {
    let mut result = Vec::new();
    for layer in 0..doc.event_layer_count(line).min(4) {
        let mut tracks = Vec::new();
        for kind in EventType::ALL {
            let mut track = Vec::new();
            for (id, event) in doc.events(line, layer, kind)? {
                let curve = EventCurve::new(kind, &event);
                let custom = event.custom_easing.is_some();
                let steps = if custom || event.bezier != 0 || event.easing_type != 1 {
                    32
                } else {
                    1
                };
                let samples: Vec<_> = (0..=steps)
                    .map(|i| {
                        let t = i as f32 / steps as f32;
                        (curve.sample(t) * 10000.).round() as i32
                    })
                    .collect();
                let values = event.custom_easing.as_ref().map(|_| {
                    (0..=steps)
                        .map(|i| curve.value(i as f32 / steps as f32))
                        .collect::<Vec<_>>()
                });
                track.push(
                    json!({"id":id,"beat":event.start_time.as_f64(),"until":event.end_time.as_f64(),
                    "start":event.start,"end":event.end,"linked":event.constant,
                    "begin":event.start_time.to_string(),"finish":event.end_time.to_string(),
                    "left":event.easing_left,"right":event.easing_right,"linkGroup":event.link_group,
                    "bezier":(event.bezier!=0).then_some(event.bezier_points),
                    "easing":event.easing_type,"custom":custom,"samples":samples,"values":values}),
                );
            }
            tracks.push(track);
        }
        result.push(tracks);
    }
    Ok(result)
}
