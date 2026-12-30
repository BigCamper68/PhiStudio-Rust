//! A shared curve workspace for inspector drafts and batch event edits.
mod batch;
mod graph;
mod input;
mod inspector;
pub(crate) mod library;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) mod probe;
#[cfg(test)]
mod tests;
mod toolbar;
mod ui;

use crate::workbench::Workbench;
use phistudio_core::{
    Beat, EventId, LineEvent, StoryEvent, TempoMap,
    custom_easing::{Curve, Edit, Mode, Snapshot},
};
use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DraftKey {
    pub session: u64,
    pub revision: u64,
    pub id: EventId,
    pub event: LineEvent,
    pub times: [String; 2],
}
struct Request {
    owner: Owner,
    domain: [f64; 2],
}
enum Owner {
    Event(DraftKey, Snapshot),
    Batch(batch::Key, Snapshot),
    Noise(NoiseKey),
    Story(StoryKey, TempoMap),
    Shader(ShaderKey, TempoMap),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShaderKey {
    pub session: u64,
    pub revision: u64,
    pub effect: usize,
    pub uniform: String,
    pub index: usize,
    pub event: serde_json::Value,
    pub times: [String; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StoryKey {
    pub session: u64,
    pub revision: u64,
    pub id: phistudio_core::story_tools::StoryId,
    pub event: StoryEvent,
    pub times: [String; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NoiseKey {
    pub session: u64,
    pub revision: u64,
    pub field: usize,
    pub track: phistudio_core::noise_fields::Track,
    pub format: phistudio_core::noise_fields::Format,
    pub index: usize,
    pub event: serde_json::Value,
    pub times: [String; 2],
}
impl Owner {
    fn stamp(&self) -> (u64, u64) {
        match self {
            Self::Event(key, _) => (key.session, key.revision),
            Self::Batch(key, _) => (key.session, key.revision),
            Self::Noise(key) => (key.session, key.revision),
            Self::Story(key, _) => (key.session, key.revision),
            Self::Shader(key, _) => (key.session, key.revision),
        }
    }

    fn prepare(
        &self,
        curve: Curve,
        preserve_domain: bool,
        canceled: impl Fn() -> bool,
    ) -> Result<Prepared, phistudio_core::ChartError> {
        let (snapshot, kind) = match self {
            Self::Event(key, snapshot) => (snapshot, Some(key.id.kind)),
            Self::Batch(_, snapshot) => (snapshot, None),
            Self::Story(key, tempo) => {
                let mut event = key.event.clone().with_curve(curve, preserve_domain);
                event.start_time = key.times[0].parse()?;
                event.end_time = key.times[1].parse()?;
                event.validate_curve_projection(key.id.kind, tempo, canceled)?;
                return Ok(Prepared::Story(Box::new(event)));
            }
            Self::Noise(key) => {
                let raw = timed_key(&key.event, &key.times)?;
                return phistudio_core::noise_fields::with_key_curve(
                    &raw, key.format, key.track, curve,
                )
                .map(Prepared::Noise);
            }
            Self::Shader(key, tempo) => {
                let raw = timed_key(&key.event, &key.times)?;
                return phistudio_core::shaders::with_shader_curve(&raw, tempo, curve, canceled)
                    .map(Prepared::Shader);
            }
        };
        let edit = if preserve_domain {
            snapshot
                .clone()
                .prepare_preserving_domains(&curve, canceled)?
        } else {
            snapshot.clone().prepare(&curve, canceled)?
        };
        let Some(kind) = kind else {
            return Ok(Prepared::Batch(edit));
        };
        let (_, _, _, raw) = edit.authored_events().next().ok_or_else(|| {
            phistudio_core::ChartError::Invalid("The curve draft has no source event".into())
        })?;
        LineEvent::read(kind, raw).map(|event| Prepared::Event(Box::new(event)))
    }
}
fn timed_key(
    raw: &serde_json::Value,
    times: &[String; 2],
) -> Result<serde_json::Value, phistudio_core::ChartError> {
    let mut raw = raw.clone();
    for (field, text) in ["startTime", "endTime"].into_iter().zip(times) {
        let beat: Beat = text.parse()?;
        raw[field] = serde_json::to_value(beat)?;
    }
    Ok(raw)
}
impl NoiseKey {
    fn seed(&self) -> Result<Curve, phistudio_core::ChartError> {
        if self.times[0].parse::<Beat>()? >= self.times[1].parse::<Beat>()? {
            return Err(phistudio_core::ChartError::Invalid(
                "Choose an interpolated Noise Field keyframe".into(),
            ));
        }
        phistudio_core::noise_fields::editable_curve(&self.event)
    }
}
enum Prepared {
    Event(Box<LineEvent>),
    Batch(Edit),
    Noise(serde_json::Value),
    Story(Box<StoryEvent>),
    Shader(serde_json::Value),
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tool {
    #[default]
    Edit,
    Add,
    Pan,
}
#[derive(Clone)]
struct Draft {
    curve: Curve,
    selected: BTreeSet<usize>,
    preserve_domain: bool,
}
impl Default for Draft {
    fn default() -> Self {
        Self {
            curve: Curve::default(),
            selected: BTreeSet::from([0]),
            preserve_domain: true,
        }
    }
}
struct Pending {
    serial: u64,
    cancel: Arc<AtomicBool>,
    receiver: Receiver<Result<Prepared, String>>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
#[derive(Default)]
pub(crate) struct State {
    pub open: bool,
    pub input_canceled: bool,
    request: Option<Arc<Request>>,
    draft: Draft,
    undo: Vec<Draft>,
    redo: Vec<Draft>,
    numeric_before: Option<Draft>,
    tool: Tool,
    multiple: bool,
    details: bool,
    inspector_hidden: bool,
    reveal_point: bool,
    library_view: bool,
    view: graph::Bounds,
    pointer: Option<input::Pointer>,
    navigation: input::Navigation,
    serial: u64,
    pending: Option<Pending>,
    completed: Option<(DraftKey, LineEvent)>,
    completed_noise: Option<(NoiseKey, serde_json::Value)>,
    completed_story: Option<(StoryKey, StoryEvent)>,
    completed_shader: Option<(ShaderKey, serde_json::Value)>,
    error: Option<String>,
    preview: f64,
    animate: bool,
}
impl State {
    pub(crate) fn back(&mut self) {
        if self.library_view {
            self.library_view = false;
        } else {
            self.close();
        }
    }
    pub(crate) fn close(&mut self) {
        self.cancel_gesture();
        self.pending = None;
        self.request = None;
        self.completed = None;
        self.completed_noise = None;
        self.completed_story = None;
        self.completed_shader = None;
        self.navigation = Default::default();
        self.open = false;
        self.serial = self.serial.wrapping_add(1);
    }
    pub(crate) fn cancel_gesture(&mut self) {
        if let Some(pointer) = self.pointer.take() {
            self.draft = pointer.before;
        }
        if let Some(before) = self.numeric_before.take() {
            self.draft = before;
        }
    }
    pub(crate) fn take_completed(&mut self, key: &DraftKey) -> Option<LineEvent> {
        let (expected, event) = self.completed.take()?;
        (expected == *key).then_some(event)
    }
    pub(crate) fn take_noise(&mut self, key: &NoiseKey) -> Option<serde_json::Value> {
        let (expected, event) = self.completed_noise.take()?;
        (expected == *key).then_some(event)
    }

    pub(crate) fn take_story(&mut self, key: &StoryKey) -> Option<StoryEvent> {
        let (expected, event) = self.completed_story.take()?;
        (expected == *key).then_some(event)
    }

    pub(crate) fn take_shader(&mut self, key: &ShaderKey) -> Option<serde_json::Value> {
        let (expected, event) = self.completed_shader.take()?;
        (expected == *key).then_some(event)
    }
    fn remember(&mut self, before: Draft) {
        if before.curve == self.draft.curve && before.preserve_domain == self.draft.preserve_domain
        {
            return;
        }
        if self.undo.len() == 128 {
            self.undo.remove(0);
        }
        self.undo.push(before);
        self.redo.clear();
        self.error = None;
    }
    fn edit(&mut self, next: Result<Curve, phistudio_core::ChartError>) {
        match next {
            Ok(curve) => {
                let before = self.draft.clone();
                self.draft.curve = curve;
                self.remember(before);
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }
    fn history(&mut self, redo: bool) {
        self.cancel_gesture();
        let source = if redo { &mut self.redo } else { &mut self.undo };
        let Some(next) = source.pop() else { return };
        let before = std::mem::replace(&mut self.draft, next);
        if redo {
            self.undo.push(before);
        } else {
            self.redo.push(before);
        }
        self.error = None;
    }
    fn indices(&self) -> Vec<usize> {
        self.draft.selected.iter().copied().collect()
    }
    fn insert(&mut self, x: f64) {
        match self.draft.curve.insert(x) {
            Ok((curve, index)) => {
                let before = self.draft.clone();
                self.draft.curve = curve;
                self.draft.selected = BTreeSet::from([index]);
                self.reveal_point = true;
                self.remember(before);
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }
    fn active_index(&self) -> Option<usize> {
        self.draft
            .selected
            .iter()
            .copied()
            .find(|&i| i > 0 && i + 1 < self.draft.curve.nodes.len())
            .or_else(|| self.draft.selected.first().copied())
    }
    fn removable(&self) -> bool {
        self.active_index()
            .is_some_and(|i| i > 0 && i + 1 < self.draft.curve.nodes.len())
    }
    fn select_point(&mut self, index: usize, shift: bool) {
        if self.multiple || shift {
            if !self.draft.selected.insert(index) {
                self.draft.selected.remove(&index);
            }
        } else {
            self.draft.selected = BTreeSet::from([index]);
            self.reveal_point = true;
        }
    }
    fn delete(&mut self) {
        if !self.removable() {
            return;
        }
        self.finish_numeric();
        let before = self.draft.clone();
        let next = self.draft.curve.delete_nodes(&self.indices());
        match next {
            Ok(curve) => {
                self.draft.curve = curve;
                self.draft.selected.clear();
                self.remember(before);
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }
    fn set_mode(&mut self, mode: Mode) {
        self.edit(self.draft.curve.set_mode(&self.indices(), mode));
    }
    fn load_template(&mut self, curve: Curve) {
        self.finish_numeric();
        let before = self.draft.clone();
        self.reveal_point = true;
        self.view = graph::Bounds::fit(&curve);
        self.draft = Draft {
            curve,
            selected: BTreeSet::from([0]),
            preserve_domain: false,
        };
        self.remember(before);
        self.library_view = false;
    }
    fn prepare(&mut self) {
        if self.pending.is_some() {
            return;
        }
        self.finish_numeric();
        let Some(request) = self.request.clone() else {
            return;
        };
        let curve = self.draft.curve.clone();
        let preserve_domain = self.draft.preserve_domain;
        self.serial = self.serial.wrapping_add(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let canceled = cancel.clone();
        let (sender, receiver) = mpsc::channel();
        self.pending = Some(Pending {
            serial: self.serial,
            cancel,
            receiver,
        });
        self.error = None;
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let active = || canceled.load(Ordering::Relaxed);
                if active() {
                    return Err("Custom easing preparation canceled".to_owned());
                }
                request
                    .owner
                    .prepare(curve, preserve_domain, active)
                    .map_err(|e| e.to_string())
            }))
            .unwrap_or_else(|_| Err("Custom easing preparation failed".into()));
            // Return sole ownership to the window before it consumes the reply.
            drop(request);
            let _ = sender.send(result);
        });
    }
    fn poll(&mut self) -> Option<(batch::Key, Edit)> {
        let pending = self.pending.as_ref()?;
        let result = match pending.receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("Custom easing preparation interrupted".into())
            }
        };
        let serial = pending.serial;
        self.pending = None;
        if !self.open || serial != self.serial {
            return None;
        }
        match result {
            Ok(prepared) => {
                let request = Arc::into_inner(self.request.take()?)?;
                match (request.owner, prepared) {
                    (Owner::Event(key, _), Prepared::Event(event)) => {
                        self.completed = Some((key, *event));
                    }
                    (Owner::Batch(key, _), Prepared::Batch(edit)) => {
                        self.open = false;
                        return Some((key, edit));
                    }
                    (Owner::Noise(key), Prepared::Noise(event)) => {
                        self.completed_noise = Some((key, event));
                    }
                    (Owner::Story(key, _), Prepared::Story(event)) => {
                        self.completed_story = Some((key, *event));
                    }
                    (Owner::Shader(key, _), Prepared::Shader(event)) => {
                        self.completed_shader = Some((key, event));
                    }
                    _ => self.error = Some("Custom easing preparation failed".into()),
                }
                self.open = false;
            }
            Err(error) => self.error = Some(error),
        }
        None
    }
    fn finish_numeric(&mut self) {
        if let Some(before) = self.numeric_before.take() {
            self.remember(before);
        }
    }
}

impl Workbench {
    pub(crate) fn custom_easing_back(&mut self) {
        self.curve_templates.confirm = None;
        self.custom_easing.back();
    }
    pub(crate) fn open_custom_easing(&mut self, key: DraftKey) {
        let result = (|| {
            let mut event = key.event.clone();
            event.start_time = key.times[0].parse::<Beat>()?;
            event.end_time = key.times[1].parse::<Beat>()?;
            let snapshot =
                Snapshot::capture_draft(self.editor.document(), key.id, key.revision, &event)?;
            event = snapshot.sources[0].event.clone();
            let curve = phistudio_prpr::editable_easing(key.id.kind, &event)?;
            let domain = event.custom_easing.as_ref().map_or([0., 1.], |b| b.domain);
            Ok::<_, phistudio_core::ChartError>((snapshot, curve, domain))
        })();
        match result {
            Ok((snapshot, curve, domain)) => {
                self.start_custom_easing(Owner::Event(key, snapshot), curve, domain);
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    pub(crate) fn open_noise_easing(&mut self, key: NoiseKey) {
        match key.seed() {
            Ok(curve) => self.start_custom_easing(Owner::Noise(key), curve, [0., 1.]),
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    pub(crate) fn open_story_easing(&mut self, key: StoryKey) {
        let result = (|| {
            let mut event = key.event.clone();
            event.start_time = key.times[0].parse()?;
            event.end_time = key.times[1].parse()?;
            event.validate(key.id.kind)?;
            let (curve, domain) = if let Some(binding) = event.custom_easing {
                (binding.curve, binding.domain)
            } else {
                (
                    phistudio_prpr::editable_native_easing(
                        event.easing_type,
                        [event.easing_left, event.easing_right],
                        (event.bezier != 0).then_some(event.bezier_points),
                    )?,
                    [0., 1.],
                )
            };
            Ok::<_, phistudio_core::ChartError>((curve, domain))
        })();
        match result {
            Ok((curve, domain)) => {
                let tempo = self.editor.document().tempo().clone();
                self.start_custom_easing(Owner::Story(key, tempo), curve, domain);
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    pub(crate) fn open_shader_easing(&mut self, key: ShaderKey, tempo: TempoMap) {
        let seed = (|| {
            if key.times[0].parse::<Beat>()? >= key.times[1].parse::<Beat>()? {
                return Err(phistudio_core::ChartError::Invalid(
                    "Invalid uniform keyframe interval or value".into(),
                ));
            }
            let raw = &key.event;
            if let Some(binding) = raw
                .get(phistudio_core::custom_easing::CURVE_KEY)
                .filter(|v| !v.is_null())
            {
                let binding: phistudio_core::custom_easing::Binding =
                    serde_json::from_value(binding.clone())?;
                binding.validate()?;
                Ok(binding.curve)
            } else {
                let (easing, window) = crate::authoring_ui::key_easing_settings(raw);
                phistudio_prpr::editable_native_easing(easing, window, None)
            }
        })();
        match seed {
            Ok(curve) => self.start_custom_easing(Owner::Shader(key, tempo), curve, [0., 1.]),
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn start_custom_easing(&mut self, owner: Owner, curve: Curve, domain: [f64; 2]) {
        let preserve_domain = matches!(owner, Owner::Event(..) | Owner::Story(..));
        self.curve_templates.clear_confirmation();
        self.custom_easing = State {
            open: true,
            reveal_point: true,
            request: Some(Arc::new(Request { owner, domain })),
            view: graph::Bounds::fit(&curve),
            draft: Draft {
                curve,
                preserve_domain,
                ..Default::default()
            },
            ..Default::default()
        };
        self.timeline.cancel_gesture();
    }
}
