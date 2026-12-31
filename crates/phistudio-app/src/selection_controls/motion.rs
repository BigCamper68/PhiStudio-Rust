use super::*;

pub(crate) fn active(g: &Gesture) -> bool {
    matches!(
        g,
        Gesture::SelectionScale { .. }
            | Gesture::SelectionMove { handle: true, .. }
            | Gesture::Batch(_)
            | Gesture::Position(_)
    )
}

pub(crate) struct PositionDrag {
    pub(super) events: bool,
    pub(super) start: f64,
    pub(super) origin: Pos2,
    placement: layout::Placement,
    pub(super) delta: egui::Vec2,
    pane: Rect,
}
impl PositionDrag {
    pub(super) fn new(
        app: &Workbench,
        origin: Pos2,
        placement: layout::Placement,
        pane: Rect,
        events: bool,
    ) -> Self {
        Self {
            events,
            origin,
            placement,
            pane,
            delta: egui::Vec2::ZERO,
            start: app.tools.axes.clock,
        }
    }
    pub fn update(&mut self, app: &Workbench, pos: Pos2) {
        if app.tools.axes.clock - self.start >= f64::from(app.options.handles.input.hold) {
            self.delta = pos - self.origin;
        }
    }
    pub fn finish(self, app: &mut Workbench) {
        if self.delta.length() < 1. {
            return;
        }
        let style = &mut app.options.handles.style;
        let i = self.events as usize;
        let target = self
            .placement
            .limits
            .clamp(self.placement.center + self.delta);
        if style.position[i] == 1 {
            style.fixed[i] = [
                ((target.x - self.pane.left()) / self.pane.width()).clamp(0., 1.),
                ((target.y - self.pane.top()) / self.pane.height()).clamp(0., 1.),
            ];
        } else {
            style.position[i] = 2;
            let d = target - self.placement.base;
            style.offset[i] = [d.x, d.y];
        }
    }
}

pub(crate) fn released(app: &mut Workbench, g: Option<&Gesture>) {
    let state = &mut app.tools.axes;
    state.pending = None;
    if !app.options.handles.style.spring {
        return;
    }
    let Some((events, at, action)) = (match g {
        Some(Gesture::Batch(d)) if d.change.is_some() => Some((
            d.action != Action::Lines,
            d.current,
            if d.action == Action::Values {
                Action::End
            } else {
                d.action
            },
        )),
        Some(Gesture::SelectionScale {
            origin,
            control,
            moved: true,
            ..
        }) => Some((false, *origin + vec2(control.dx, 0.), Action::ScaleNotes)),
        Some(Gesture::SelectionMove {
            handle: true,
            moved: true,
            origin,
            ..
        }) => Some((
            false,
            app.timeline.hover.unwrap_or(*origin),
            Action::MoveNotes,
        )),
        _ => None,
    }) else {
        return;
    };
    state.returns[events as usize] = Some((state.clock, at, action));
}

impl Drag {
    pub(super) fn lines(&self) -> isize {
        match self.change {
            Some(BatchChange::Move { lines, .. }) => lines,
            _ => 0,
        }
    }
    pub(super) fn focus(&self) -> usize {
        let s = self.targets();
        s.notes
            .first()
            .map(|n| n.line)
            .or_else(|| s.events.first().map(|e| e.line))
            .unwrap_or_default()
            .saturating_add_signed(self.lines())
    }
    fn advance(&mut self, app: &mut Workbench, now: f64) -> bool {
        let h = &app.options.handles;
        if !h.input.edge
            || !matches!(self.change, Some(BatchChange::Move { .. }))
            || (self.action == Action::MoveEvents && !h.events.lines)
        {
            return false;
        }
        let zone = h.input.zone.min(self.pane.width() / 3.).max(1.);
        let left = self.current.x - self.pane.left();
        let right = self.pane.right() - self.current.x;
        let dx = self.current.x - self.origin.x;
        let dir = if left < zone && dx <= -h.input.slop {
            -1
        } else if right < zone && dx >= h.input.slop {
            1
        } else {
            self.edge = None;
            return false;
        };
        let fraction = (1. - left.min(right) / zone).clamp(0.1, 1.);
        let interval = 1. / f64::from((fraction * h.input.rate).max(0.5));
        if let Some((last, next)) = self.edge
            && last == dir
        {
            if now >= next {
                let before = self.lines();
                self.auto += dir;
                self.update(app, self.current);
                if self.lines() == before {
                    self.auto -= dir;
                }
                self.edge = Some((dir, now + interval));
            }
        } else {
            self.edge = Some((dir, now + f64::from(h.input.delay)));
        }
        true
    }
}

pub(crate) fn preview_line(app: &Workbench) -> Option<(bool, usize)> {
    if let Some(Gesture::Batch(d)) = &app.timeline.drag
        && d.lines() != 0
    {
        Some((d.action == Action::MoveEvents, d.focus()))
    } else {
        None
    }
}

pub(crate) fn tick(app: &mut Workbench, ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    let pos = ctx.pointer_hover_pos();
    let selection = app.selection();
    let state = &mut app.tools.axes;
    state.clock = now;
    if state.last_selection != selection {
        state.last_selection = selection;
        state.appeared = now;
        state.last_input = now;
    }
    if state.previous_pointer != pos || app.timeline.drag.is_some() {
        state.previous_pointer = pos;
        state.last_input = now;
    }
    if !app.timeline.drag.as_ref().is_some_and(active) {
        state.pending = None;
    }
    if let Some(hold) = &state.pending {
        let edited = matches!(
            &app.timeline.drag,
            Some(
                Gesture::SelectionScale { moved: true, .. }
                    | Gesture::SelectionMove { moved: true, .. }
            )
        ) || matches!(&app.timeline.drag,Some(Gesture::Batch(d)) if d.change.is_some() || d.axis.is_some());
        if edited
            || pos.is_some_and(|p| p.distance(hold.origin) > app.options.handles.input.slop.max(1.))
        {
            state.pending = None;
        } else if now - hold.start >= f64::from(app.options.handles.input.hold) {
            app.timeline.drag = state.pending.take().map(Gesture::Position);
        } else {
            ctx.request_repaint();
        }
    }
    if let Some(Gesture::Batch(mut d)) = app
        .timeline
        .drag
        .take_if(|g| matches!(g, Gesture::Batch(_)))
    {
        if d.advance(app, now) {
            ctx.request_repaint();
        }
        app.timeline.drag = Some(Gesture::Batch(d));
    }
}

pub(super) fn notify(app: &mut Workbench) {
    if app.options.handles.input.sound {
        app.sounds
            .emit(phistudio_core::EditorSoundEvent::MoveResize);
    }
    if !app.options.handles.input.haptic {
        return;
    }
    #[cfg(target_os = "android")]
    let _ = crate::android::with_bridge(|env, class| {
        env.call_static_method(class, "handleTick", "()V", &[])?;
        Ok(())
    });
    #[cfg(target_os = "ios")]
    crate::ios::handle_tick();
}

impl Drag {
    pub fn hides_note(&self, id: phistudio_core::NoteId) -> bool {
        self.lines() != 0 && self.targets().notes.binary_search(&id).is_ok()
    }
    pub fn hides_event(&self, id: EventId) -> bool {
        self.lines() != 0 && self.targets().events.binary_search(&id).is_ok()
    }
}
