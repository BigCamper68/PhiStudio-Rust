use super::*;

pub(crate) fn note_width_scale(note: &Note) -> f32 {
    (note.size.abs() as f32).min(f32::MAX / 1024.)
}

#[derive(Clone, Copy)]
pub struct Grid {
    pub rect: Rect,
    pub event_rect: Rect,
    pub beat: f64,
    pub zoom: f32,
    pub division: i32,
    pub lanes: usize,
    pub snap_x_enabled: bool,
    pub scroll_speed: f32,
    pub note_width: f32,
    pub camera_x: f64,
    pub placement: Option<f32>,
}

impl Grid {
    pub fn events(self) -> Self {
        Self {
            rect: self.event_rect,
            ..self
        }
    }
    pub fn full_rect(self) -> Rect {
        self.rect.union(self.event_rect)
    }
    pub fn baseline(self) -> f32 {
        if self.placement.is_some() {
            0.
        } else {
            self.rect.bottom() - 24.
        }
    }
    pub fn y(self, beat: f64) -> f32 {
        self.baseline() - ((beat - self.beat) as f32) * self.zoom
    }
    pub fn x(self, x: f64) -> f32 {
        if let Some(scale) = self.placement {
            return x as f32 * scale;
        }
        self.rect.center().x + (x - self.camera_x) as f32 / 1350. * self.rect.width()
    }
    pub fn raw_beat(self, y: f32) -> f64 {
        self.beat + ((self.baseline() - y) / self.zoom) as f64
    }
    pub fn beat(self, y: f32) -> Beat {
        Beat::from_grid(self.raw_beat(y).max(0.), self.division).unwrap_or(Beat::ZERO)
    }
    pub fn snap_x(self, x: f64) -> f64 {
        if !self.snap_x_enabled {
            return x;
        }
        let step = 1350. / (self.lanes.max(2) - 1) as f64;
        -675. + ((x + 675.) / step).round() * step
    }
    pub fn note_x(self, x: f32) -> f64 {
        self.snap_x(self.placement.map_or_else(
            || self.camera_x + self.x_delta(x - self.rect.center().x),
            |scale| f64::from(x / scale),
        ))
    }

    pub fn x_delta(self, pixels: f32) -> f64 {
        self.placement.map_or_else(
            || f64::from(pixels) / f64::from(self.rect.width()) * 1350.,
            |scale| f64::from(pixels / scale),
        )
    }
    pub(crate) fn active_hold(self, note: &Note, ghost: bool) -> bool {
        self.placement.is_some()
            && !ghost
            && note.kind == NoteKind::Hold
            && self.beat >= note.start_time.as_f64()
    }
    pub fn note_rect(self, note: &Note) -> Rect {
        let start = self.y(note.start_time.as_f64());
        let end = if note.kind == NoteKind::Hold {
            self.y(note.end_time.as_f64())
        } else {
            start
        };
        let x = self.x(note.x);
        let half_width = self.note_width * 19. / 46. * note_width_scale(note);
        Rect::from_min_max(
            pos2(x - half_width, start.min(end) - 6.),
            pos2(x + half_width, start.max(end) + 6.),
        )
    }
}

pub fn geometry(area: Rect, app: &Workbench) -> Grid {
    let full = Rect::from_min_max(area.min + vec2(38., 22.), area.max - vec2(14., 0.));
    let split = full.left() + full.width() * app.timeline.split.clamp(0.35, 0.7);
    Grid {
        rect: Rect::from_min_max(full.min, pos2(split - 6., full.bottom())),
        event_rect: Rect::from_min_max(pos2(split + 6., full.top()), full.max),
        beat: app.grid_beat(),
        zoom: app.timeline.zoom,
        division: if app.options.snap_time {
            app.timeline.division
        } else {
            1920
        },
        lanes: app.timeline.lanes,
        snap_x_enabled: app.options.snap_x,
        scroll_speed: app.options.scroll_speed,
        note_width: app.options.grid_note_width,
        camera_x: app.timeline.camera_x,
        placement: None,
    }
}

pub(crate) fn visible_segment([start, end]: [Pos2; 2], clip: Rect) -> Option<[Pos2; 2]> {
    let delta = end - start;
    let mut first = 0_f32;
    let mut last = 1_f32;
    for (origin, direction, min, max) in [
        (start.x, delta.x, clip.left(), clip.right()),
        (start.y, delta.y, clip.top(), clip.bottom()),
    ] {
        if direction.abs() < 1e-5 {
            if origin < min || origin > max {
                return None;
            }
        } else {
            let a = (min - origin) / direction;
            let b = (max - origin) / direction;
            first = first.max(a.min(b));
            last = last.min(a.max(b));
        }
    }
    (first <= last).then(|| [start + delta * first, start + delta * last])
}
