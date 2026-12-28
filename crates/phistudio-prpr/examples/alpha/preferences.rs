//! Compact Alpha settings. Native option types own validation, creation
//! policies and renderer behavior. View zoom is stored in visible beats.
use anyhow::Result;
use phistudio_core::{
    ComboLabel, EditorOptions, EditorPreferences, HudStyle, LineCreationDefaults,
    NoteCreationDefaults,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    grid: i32,
    columns: usize,
    zoom: f64,
    split: f64,
    side_width: f64,
    scroll_speed: f32,
    lock: bool,
    snap_x: bool,
    light: bool,
    show_wave: bool,
    music_volume: f32,
    hits_volume: f32,
    pub editor: Controls,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Controls {
    width: f32,
    minor: bool,
    labels: bool,
    scale: f32,
    hud: bool,
    style: HudStyle,
    combo: ComboLabel,
    particles: bool,
    accuracy: bool,
    double_hint: bool,
    highlight: bool,
    mark: bool,
    shaders: bool,
    delays: [f32; 4],
    pub note: NoteCreationDefaults,
    pub line: LineCreationDefaults,
}

impl From<&EditorOptions> for Controls {
    fn from(o: &EditorOptions) -> Self {
        Self {
            width: o.grid_note_width,
            minor: o.minor_grid,
            labels: o.beat_labels,
            scale: o.preview_note_scale,
            hud: o.preview_hud,
            style: o.preview_hud_style,
            combo: o.combo_label,
            particles: o.preview_particles,
            accuracy: o.preview_accuracy,
            double_hint: o.preview_double_hint,
            highlight: o.highlight_current_line,
            mark: o.mark_active_line_id,
            shaders: o.preview_shaders,
            delays: o.hitsound_delays_ms(),
            note: o.new_note_defaults.clone(),
            line: o.new_line_defaults,
        }
    }
}

impl Default for Controls {
    fn default() -> Self {
        Self::from(&EditorOptions {
            mark_active_line_id: false,
            highlight_current_line: false,
            ..Default::default()
        })
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            grid: 4,
            columns: 21,
            zoom: 7.82,
            split: 0.56,
            side_width: 0.,
            scroll_speed: 1.,
            lock: false,
            snap_x: true,
            light: false,
            show_wave: true,
            music_volume: 80.,
            hits_volume: 60.,
            editor: Controls::default(),
        }
    }
}
const FILE: &str = "alpha-settings.json";
impl Preferences {
    pub fn options(&self) -> EditorOptions {
        let c = &self.editor;
        let mut options = EditorOptions {
            grid_note_width: c.width,
            minor_grid: c.minor,
            beat_labels: c.labels,
            preview_note_scale: c.scale,
            preview_hud: c.hud,
            preview_hud_style: c.style,
            combo_label: c.combo,
            preview_particles: c.particles,
            preview_accuracy: c.accuracy,
            preview_double_hint: c.double_hint,
            mark_active_line_id: c.mark,
            highlight_current_line: c.highlight,
            preview_shaders: c.shaders,
            new_line_defaults: c.line,
            new_note_defaults: c.note.clone(),
            scroll_speed: self.scroll_speed,
            lock_horizontal: self.lock,
            snap_x: self.snap_x,
            ..Default::default()
        };
        options.set_hitsound_delays_ms(c.delays);
        options.normalized()
    }
    pub fn normalized(mut self) -> Self {
        self.editor.note.sound = None;
        self.editor.note.volume = 1.;
        self.editor.note.alpha = self.editor.note.alpha.min(255);
        let prefs = EditorPreferences {
            lanes: self.columns,
            division: self.grid,
            options: self.options(),
            ..Default::default()
        }
        .normalized();
        self.editor = Controls::from(&prefs.options);
        self.grid = prefs.division;
        self.columns = prefs.lanes;
        self.scroll_speed = prefs.options.scroll_speed;
        self.split = self.split.clamp(0.35, 0.7);
        self.side_width = self.side_width.clamp(0., 400.);
        self.zoom = self.zoom.clamp(2., 32.);
        self.music_volume = self.music_volume.clamp(0., 100.);
        self.hits_volume = self.hits_volume.clamp(0., 100.);
        self
    }
    pub fn load(root: &Path) -> Self {
        std::fs::read(root.join(FILE))
            .ok()
            .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
            .unwrap_or_default()
            .normalized()
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        let file = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer(file.as_file(), self)?;
        file.as_file().sync_all()?;
        file.persist(root.join(FILE))?;
        Ok(())
    }
}
