use super::*;
pub(super) fn animation_draft(effect: &Value, name: &str, index: usize) -> Option<AnimationDraft> {
    let raw = effect["vars"][name].as_array()?.get(index)?.clone();
    let start: Beat = serde_json::from_value(raw["startTime"].clone()).ok()?;
    let end: Beat = serde_json::from_value(raw["endTime"].clone()).ok()?;
    Some(AnimationDraft {
        name: name.into(),
        index,
        raw,
        start: start.to_string(),
        end: end.to_string(),
    })
}
