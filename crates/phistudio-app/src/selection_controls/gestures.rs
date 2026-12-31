use super::*;
use egui::Key;

pub(crate) struct Scale {
    pub dx: f32,
    mode: Anchor,
    first: f64,
    center: f64,
    last: f64,
}

impl Scale {
    pub fn result(&self) -> (f64, f64) {
        let d = f64::from(self.dx) / 300.;
        match self.mode {
            Anchor::First => (self.first, 1. + d),
            Anchor::Center => (self.center, 1. + d),
            Anchor::Last => (self.last, 1. - d),
        }
    }
}

pub(crate) fn key(app: &mut Workbench, k: Key) -> bool {
    if k == Key::Escape
        && matches!(
            app.timeline.drag,
            Some(
                Gesture::Batch(_)
                    | Gesture::SelectionScale {
                        control: Some(_),
                        ..
                    }
            )
        )
    {
        app.timeline.cancel_gesture();
        return true;
    }
    if let Some(Gesture::SelectionScale {
        control: Some(s),
        anchor,
        factor,
        ..
    }) = &mut app.timeline.drag
    {
        s.mode = match k {
            Key::Num1 => Anchor::First,
            Key::Num2 => Anchor::Last,
            Key::Num0 => Anchor::Center,
            _ => return false,
        };
        (*anchor, *factor) = s.result();
        return true;
    }
    k == Key::Escape
        && app.timeline.drag.is_none()
        && app.options.selection_handles
        && !app.selection().events.is_empty()
        && std::mem::take(&mut app.tools.axes.visible)
}

pub(crate) struct Drag {
    pub(super) action: Action,
    pub(super) origin: Pos2,
    pub(super) current: Pos2,
    pub(super) change: Option<BatchChange>,
    pub(super) axis: Option<f64>,
    selection: Selection,
    linked: Selection,
    revision: u64,
    session: u64,
    grid: Grid,
    earliest: Beat,
    limits: [isize; 2],
    locked: bool,
}

pub(crate) fn begin(app: &mut Workbench, grid: Grid, pos: Pos2) -> Option<Gesture> {
    if !enabled(app, grid) {
        return None;
    }
    let events = grid.event_rect.contains(pos);
    let mut selection = app.selection();
    let action = layout::hit(app, grid, &selection, events, pos)?;
    // All columns use the same scale. Keep focus on the original line.
    let grid = if app.multi_active(events) {
        app.line_panels(grid, events).first()?.1
    } else {
        grid
    };
    if events {
        selection.notes.clear()
    } else {
        selection.events.clear()
    }
    let doc = app.editor.document();
    if action == Action::MoveNotes {
        return Some(crate::grid_input::move_group(
            app,
            grid,
            pos,
            true,
            selection,
            Default::default(),
        ));
    }
    if action == Action::ScaleNotes {
        let mut rows = selection
            .notes
            .iter()
            .filter_map(|id| {
                doc.note(id.line, id.index)
                    .ok()
                    .map(|n| (n.start_time, n.x))
            })
            .collect::<Vec<_>>();
        rows.sort_by_key(|r| r.0);
        let (lo, hi) = rows
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), r| {
                (a.min(r.1), b.max(r.1))
            });
        let scale = Scale {
            dx: 0.,
            mode: app.tools.scale_anchor,
            first: rows.first()?.1,
            last: rows.last()?.1,
            center: (lo + hi) / 2.,
        };
        return Some(Gesture::SelectionScale {
            selection,
            grid,
            origin: pos,
            anchor: scale.result().0,
            factor: 1.,
            moved: false,
            control: Some(scale),
        });
    }
    let linked = app
        .link_selection(&selection)
        .map_err(|e| app.error = Some(e.to_string()))
        .ok()?;
    let earliest = linked
        .events
        .iter()
        .filter_map(|id| doc.event(*id).ok().map(|e| e.start_time))
        .min()
        .unwrap_or(Beat::ZERO);
    let lines = linked
        .notes
        .iter()
        .map(|id| id.line)
        .chain(linked.events.iter().map(|id| id.line));
    let limits = [
        -(lines.clone().min()? as isize),
        doc.line_count().checked_sub(1 + lines.max()?)? as isize,
    ];
    Some(Gesture::Batch(Box::new(Drag {
        action,
        selection,
        linked,
        origin: pos,
        current: pos,
        grid,
        revision: app.editor.revision(),
        session: app.session,
        earliest,
        limits,
        locked: false,
        change: None,
        axis: None,
    })))
}

fn offset(x: f32, events: bool) -> isize {
    let threshold = if events { 75. } else { 50. };
    if x.abs() < threshold {
        0
    } else {
        x.signum() as isize * (1 + ((x.abs() - threshold) / 50.) as isize)
    }
}

impl Drag {
    pub(super) fn targets(&self) -> &Selection {
        if self.action == Action::Values {
            &self.selection
        } else {
            &self.linked
        }
    }
    pub fn update(&mut self, app: &Workbench, pos: Pos2) {
        let d = pos - self.origin;
        self.current = pos;
        if !self.locked {
            if d.length() < 8. {
                return;
            }
            if self.action == Action::End && d.x.abs() > d.y.abs() {
                self.action = Action::Values;
            }
            self.locked = true;
        }
        let delta = Beat::from_grid(-f64::from(d.y / self.grid.zoom), self.grid.division)
            .unwrap_or(Beat::ZERO);
        self.change = Some(match self.action {
            Action::Lines | Action::MoveEvents => {
                let events = self.action == Action::MoveEvents;
                let lines = offset(d.x, events).clamp(self.limits[0], self.limits[1]);
                let beats = if events {
                    delta.max(Beat::ZERO.checked_sub(self.earliest).unwrap_or(Beat::ZERO))
                } else {
                    Beat::ZERO
                };
                BatchChange::Move { lines, beats }
            }
            Action::Start | Action::End => BatchChange::Resize {
                start: self.action == Action::Start,
                delta,
                tick: Beat::new(0, 1, self.grid.division).unwrap(),
            },
            Action::Values => {
                let f = 1. + f64::from(d.x) / 150.;
                let factor = if app.options.snap_event_scale {
                    (f * 20.).round() / 20.
                } else {
                    f
                };
                BatchChange::Values {
                    factor,
                    axes: app.tools.axes.values.clone(),
                }
            }
            Action::Axis(key) => {
                let (lo, hi) = key.2.range();
                let width = self.grid.event_rect.width() / 5.;
                let original = app.tools.axes.values.get(&key).copied().unwrap_or_default();
                let raw = (original + f64::from(d.x / width) * (hi - lo)).clamp(lo, hi);
                let mut value = raw;
                let mut distance = 5.;
                for target in [0., (raw / 10.).round() * 10.].into_iter().chain(
                    self.selection
                        .events
                        .iter()
                        .filter(|id| (id.line, id.layer, id.kind) == key)
                        .filter_map(|id| app.editor.document().event(*id).ok())
                        .flat_map(|e| [e.start, e.end, (e.start + e.end) / 2.]),
                ) {
                    let pixels = ((raw - target) / (hi - lo)).abs() * f64::from(width);
                    if pixels < distance && (lo..=hi).contains(&target) {
                        value = target;
                        distance = pixels;
                    }
                }
                self.axis = Some(value);
                return;
            }
            _ => unreachable!(),
        });
    }

    pub fn preview(&self, id: EventId, event: &LineEvent) -> Option<LineEvent> {
        self.targets().events.binary_search(&id).ok()?;
        let mut e = event.clone();
        self.change
            .as_ref()?
            .preview((id.line, id.layer, id.kind), &mut e)
            .ok()?;
        Some(e)
    }

    pub fn finish(self, app: &mut Workbench) {
        if self.session != app.session || self.revision != app.editor.revision() {
            return;
        }
        if let Action::Axis(key) = self.action {
            if let Some(value) = self.axis {
                app.tools.axes.values.insert(key, value);
            }
            return;
        }
        if self.action == Action::End && !self.locked {
            app.tools.axes.visible = !app.tools.axes.visible;
        }
        if self.action == Action::Values {
            app.tools.axes.visible = true;
        }
        if let Some(change) = &self.change {
            let edit =
                phistudio_core::tools::apply_batch(app.editor.document(), self.targets(), change);
            app.apply_tool(edit);
        }
    }
}
