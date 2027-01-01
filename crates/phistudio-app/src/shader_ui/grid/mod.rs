//! Shader tracks use the ordinary vertical grid and its ordered touch router.
mod hit_test;
use super::commands::interval_fields;
use hit_test::{at, hit, interval, row_column, rows, rows_for};
pub(crate) use hit_test::{cycle_hits, selected_hit};
use serde::Deserialize;
mod gestures;
pub(crate) use gestures::{begin_dual, finish, inspect_tap, select, tap, toggle, update};
mod paint;
mod selection;
mod view;
use super::*;
use crate::{
    grid_input::{Gesture, Grid, Intent, IntervalDrag},
    workbench::Tool,
};
use egui::{Align2, Pos2, Stroke, pos2};
pub(super) use gestures::select_all;
pub(crate) use paint::paint;
use phistudio_core::{StoryEvent, StoryKind};
pub(super) use selection::{Item, selection_key};
use std::collections::BTreeSet;

pub(crate) enum ShaderGesture {
    Edit(Box<Edit>),
    Navigate {
        grid: Grid,
        origin: Pos2,
        offset: f64,
        horizontal: Option<bool>,
    },
    Box {
        grid: Grid,
        keys: bool,
        origin: Pos2,
        current: Pos2,
        additive: bool,
    },
    Erase {
        ids: BTreeSet<Item>,
        keys: bool,
        grid: Grid,
        last: Pos2,
    },
}
impl ShaderGesture {
    pub(crate) fn edits_existing(&self) -> bool {
        matches!(self, Self::Edit(edit) if !edit.creating && edit.moved)
    }
}
pub(crate) struct Edit {
    effect: usize,
    keyframe: Option<(String, usize)>,
    creating: bool,
    original: Value,
    current: Value,
    origin: Pos2,
    grid: Grid,
    interval: IntervalDrag,
    moved: bool,
    lane: f64,
    group: Vec<(Item, Value)>,
}

impl ShaderGesture {
    pub(crate) fn creation(&self, app: &Workbench) -> Option<crate::multiplayer::Interval> {
        let Self::Edit(d) = self else { return None };
        if !d.creating {
            return None;
        }
        let (lane, parent) = if let Some((name, _)) = &d.keyframe {
            let lane = app
                .shaders
                .parameters
                .iter()
                .position(|p| p.name == *name)?;
            (lane as f64, Some(d.effect))
        } else {
            (layout::lane(&d.current, d.effect), None)
        };
        Some(crate::multiplayer::Interval {
            lane,
            parent,
            range: d.interval.current,
        })
    }
}

pub(crate) fn paint_creation(
    app: &Workbench,
    ui: &egui::Ui,
    grid: Grid,
    d: &crate::multiplayer::Interval,
    color: egui::Color32,
) {
    if let Some(effect) = d.parent
        && (Some(effect) != app.shaders.selected || d.lane as usize >= app.shaders.parameters.len())
    {
        return;
    }
    let keys = d.parent.is_some();
    let grid = if keys { grid.events() } else { grid };
    let col = layout::column(app, grid, keys, d.lane);
    let r = hit_test::interval_rect(grid, col, d.range);
    crate::story_grid::paint_block_shape(
        &ui.painter_at(grid.rect),
        grid.rect,
        r,
        true,
        color,
        |_| {},
    );
}
