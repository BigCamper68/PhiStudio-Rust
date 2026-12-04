//! Optional sound timing keeps the original Judge/effects and original SFX player.
use crate::Preview;
use phistudio_core::EditorOptions;
use prpr::core::NoteKind;

pub(crate) fn hitsound_delay(options: &EditorOptions, kind: &NoteKind) -> f64 {
    let index = match kind {
        NoteKind::Click => 0,
        NoteKind::Hold { .. } => 1,
        NoteKind::Flick => 2,
        NoteKind::Drag => 3,
    };
    f64::from(options.hitsound_delays_ms()[index]) / 1000.
}

#[derive(Default)]
pub(crate) struct SoundSchedule {
    pub due: Vec<(f64, usize, usize)>,
    pub cursor: usize,
    pub ready: bool,
}
impl Preview {
    pub(crate) fn rebuild_sound_schedule(&mut self) {
        if self.editor_options.hitsound_delays_ms() == [0.; 4] {
            self.sound_schedule = SoundSchedule {
                ready: true,
                ..Default::default()
            };
            return;
        }
        let mut due = Vec::new();
        for (l, line) in self.chart.lines.iter().enumerate() {
            for (i, n) in line.notes.iter().enumerate() {
                if n.fake {
                    continue;
                }
                due.push((n.time + hitsound_delay(&self.editor_options, &n.kind), l, i));
            }
        }
        due.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.sound_schedule = SoundSchedule {
            cursor: due.partition_point(|(t, _, _)| *t <= self.last_time),
            due,
            ready: true,
        };
    }
    pub(crate) fn seek_sound_schedule(&mut self, time: f64) {
        self.sound_schedule.cursor = self
            .sound_schedule
            .due
            .partition_point(|(t, _, _)| *t <= time);
    }
}
pub(crate) fn play_due(
    schedule: &mut SoundSchedule,
    chart: &prpr::core::Chart,
    resource: &mut prpr::core::Resource,
    time: f64,
) {
    while let Some((at, line, note)) = schedule.due.get(schedule.cursor).copied() {
        if at > time {
            break;
        }
        schedule.cursor += 1;
        chart.lines[line].notes[note].hitsound.play(resource);
    }
}
