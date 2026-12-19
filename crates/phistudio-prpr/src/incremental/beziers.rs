//! prpr shares one visual tween for every rounded RPE control-point key.
//! Splicing a row is safe only when its key has one exact meaning.
use super::*;
use std::collections::HashMap;

type Points = [f32; 4];
type Key = (i16, i16, i16);

#[derive(Default)]
pub(crate) struct VisualBeziers {
    points: HashMap<Key, Option<Points>>,
}

// Match RPEEvent::bezier_key in prpr. The native parser still constructs
// and evaluates all tweens, including the ones inserted on Undo.
fn curve(row: &Value) -> Option<(Key, Points)> {
    let points = Points::deserialize(&row["bezierPoints"]).ok()?;
    let [a, b, c, d] = points.map(|p| (p * 100.).round() as i16);
    Some(((a.wrapping_mul(100).wrapping_add(b), c, d), points))
}

fn bezier(row: &Value) -> bool {
    row["bezier"].as_u64().unwrap_or_default() != 0
}

impl VisualBeziers {
    fn record(&mut self, row: &Value) -> Option<bool> {
        let (key, points) = curve(row)?;
        let existing = self.points.entry(key).or_insert(Some(points));
        if *existing != Some(points) {
            *existing = None;
        }
        Some(existing.is_some())
    }

    fn scan(doc: &ChartDocument) -> Option<Self> {
        let mut index = Self::default();
        for line in doc.as_json()["judgeLineList"].as_array()? {
            let layers = line["eventLayers"].as_array().into_iter().flatten();
            let tracks = layers.flat_map(|layer| {
                EventType::ALL
                    .into_iter()
                    .filter(|kind| *kind != EventType::Speed)
                    .map(move |kind| &layer[kind.key()])
            });
            let extended = phistudio_core::StoryKind::ALL
                .into_iter()
                .map(|kind| &line["extended"][kind.key()]);
            for row in tracks.chain(extended).filter_map(Value::as_array).flatten() {
                if !row[CURVE_KEY].is_null() {
                    return None;
                }
                if bezier(row) {
                    index.record(row)?;
                }
            }
        }
        Some(index)
    }

    // Build the index only on the first visual Bezier edit. Include removed
    // rows too, since a deletion can change which tween wins a collision.
    pub(super) fn check(
        index: &mut Option<Self>,
        doc: &ChartDocument,
        changes: &[TrackChange<'_>],
    ) -> Option<()> {
        for change in changes {
            if matches!(
                change.track,
                Track::Notes(_) | Track::Events(_, _, EventType::Speed)
            ) {
                continue;
            }
            for (_, row) in change.before.into_iter().chain(change.after) {
                if bezier(row) {
                    if index.is_none() {
                        *index = Self::scan(doc);
                    }
                    if !index.as_mut()?.record(row)? {
                        return None;
                    }
                }
            }
        }
        Some(())
    }
}
