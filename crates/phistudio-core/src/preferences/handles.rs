//! Grid overlays belong to editor preferences, never to chart documents.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Anchor {
    First,
    #[default]
    Center,
    Last,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Handles {
    pub general: Visibility,
    pub notes: NoteControls,
    pub events: EventControls,
    pub style: HandleStyle,
    pub input: HandleInput,
}

// Each section can be restored independently.
macro_rules! section {
    ($name:ident { $($field:ident : $ty:ty = $value:expr),* $(,)? }) => {
        #[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
        #[serde(default)]
        pub struct $name {$(pub $field:$ty,)*}
        impl Default for $name {fn default()->Self {Self{$($field:$value,)*}}}
    }
}
section!(Visibility {
    single: bool = true,
    group: bool = true,
    mixed: bool = true,
    select: bool = true,
    box_select: bool = true,
    playback: bool = false,
    idle: f32 = 0.,
    smart: bool = true,
});
section!(NoteControls {
    show: [bool; 3] = [true; 3],
    x: bool = true,
    time: bool = true,
    lock: bool = false,
    snap_x: bool = true,
    snap_time: bool = true,
    scale: f32 = 1.,
    anchor: Anchor = Anchor::Center,
    negative: bool = true,
    snap: bool = false,
    step: f32 = 0.05,
    frame: u8 = 1,
    axis: bool = true,
    ghost: bool = true,
});
section!(EventControls {
    show:[bool;3]=[true;3],values:bool=true,lines:bool=true,link:bool=false,snap:Option<bool> =None,
    scale:f32=1.,direction:f32=8.,step:f32=0.05,ruler:bool=true,snap_axes:bool=true,
    kinds:[bool;5]=[true;5],axes:bool=false,
});
section!(HandleStyle {
    radius: f32 = 10.,
    touch: f32 = 44.,
    spacing: f32 = 44.,
    gap: f32 = 26.,
    opacity: f32 = 1.,
    side: u8 = 0,
    horizontal: bool = false,
    shape: u8 = 0,
    display: u8 = 0,
    border: bool = true,
    appear: bool = true,
    spring: bool = true,
    order: [[usize; 3]; 2] = [[0, 1, 2]; 2],
    colors: [[[u8; 4]; 3]; 2] = [
        [[255, 0, 136, 255], [0, 170, 187, 255], [172, 46, 242, 255]],
        [[239, 69, 69, 255], [0, 170, 187, 255], [172, 46, 242, 255]]
    ],
    position: [u8; 2] = [0; 2],
    offset: [[f32; 2]; 2] = [[0., 0.]; 2],
    fixed: [[f32; 2]; 2] = [[0.85, 0.5]; 2],
});
section!(HandleInput {
    sensitivity: f32 = 1.,
    slop: f32 = 8.,
    line_step: f32 = 50.,
    event_threshold: f32 = 75.,
    edge: bool = true,
    zone: f32 = 40.,
    delay: f32 = 0.45,
    rate: f32 = 5.,
    sound: bool = true,
    haptic: bool = false,
    cancel: bool = true,
    info: u8 = 1,
    dx: f32 = 64.,
    dy: f32 = 82.,
    font: f32 = 14.,
    hold: f32 = 0.4,
});

impl Handles {
    pub fn normalize(&mut self) {
        let s = &mut self.style;
        for i in 0..2 {
            let mut order = s.order[i];
            order.sort_unstable();
            if order != [0, 1, 2] {
                s.order[i] = [0, 1, 2];
            }
            for p in &mut s.fixed[i] {
                *p = p.clamp(0., 1.);
            }
        }
        s.radius = s.radius.clamp(6., 24.);
        s.spacing = s.spacing.clamp(24., 80.);
        s.touch = s.touch.clamp(24., 72.);
        s.opacity = s.opacity.clamp(0.1, 1.);
        self.general.idle = self.general.idle.clamp(0., 30.);
        self.notes.scale = self.notes.scale.clamp(0.1, 5.);
        self.events.scale = self.events.scale.clamp(0.1, 5.);
        self.notes.step = self.notes.step.clamp(0.01, 1.);
        self.events.step = self.events.step.clamp(0.01, 1.);
        let t = &mut self.input;
        t.font = t.font.clamp(10., 28.);
        t.line_step = t.line_step.clamp(12., 180.);
        t.event_threshold = t.event_threshold.clamp(12., 240.);
        t.slop = t.slop.clamp(2., 36.);
        t.hold = t.hold.clamp(0.2, 1.5);
        t.rate = t.rate.clamp(1., 15.);
    }
}
