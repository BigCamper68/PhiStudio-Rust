//! Editor-only line views; object IDs always retain their source line.
use crate::theme::rows;
use crate::{grid_input::Grid, scroll::TouchScroll as _, workbench::Workbench};
use egui::{Pos2, Rect, pos2};

pub(crate) struct LineRemap {
    destinations: Vec<Option<usize>>,
    focus: Option<usize>,
}

pub(crate) struct LineViewChange {
    pub before: Vec<usize>,
    pub after: Vec<usize>,
    pub before_line: usize,
    pub after_line: usize,
}

pub(crate) struct MultiLine {
    pub show: bool,
    pub enabled: bool,
    pub events: bool,
    pub merged: bool,
    pub lines: Vec<usize>,
    pub widths: [f32; 2],
    pub offsets: [f32; 2],
    pub expression: String,
    pub error: Option<String>,
    pub base: Option<Grid>,
    pub line_history: std::collections::BTreeMap<u64, LineViewChange>,
}

impl Default for MultiLine {
    fn default() -> Self {
        Self {
            show: false,
            enabled: false,
            events: false,
            merged: false,
            lines: Vec::new(),
            widths: [280., 360.],
            offsets: [0.; 2],
            expression: String::new(),
            error: None,
            base: None,
            line_history: Default::default(),
        }
    }
}
impl MultiLine {
    fn column_metrics(&self, events: bool, viewport: f32, count: usize) -> (f32, f32) {
        let width = self.widths[usize::from(events)];
        let width = if width > 0. {
            width.clamp(80., 2400.)
        } else {
            viewport.max(80.)
        };
        let overflow = count as f32 * (width + 8.) - 8. - viewport;
        (width, if overflow > 0.5 { overflow } else { 0. })
    }

    pub(crate) fn reveal_target(&mut self, events: bool, focus: usize, viewport: f32) {
        let index = self
            .lines
            .iter()
            .position(|&line| line == focus)
            .unwrap_or_else(|| {
                self.lines.push(focus);
                self.lines.len() - 1
            });
        if !events && self.merged {
            return;
        }
        let (width, max) = self.column_metrics(events, viewport, self.lines.len());
        let left = index as f32 * (width + 8.);
        let offset = &mut self.offsets[usize::from(events)];
        *offset = offset
            .clamp(left - (viewport - width).max(0.), left)
            .clamp(0., max);
    }

    pub fn preferences(&self, count: usize) -> phistudio_core::MultiLinePreferences {
        phistudio_core::MultiLinePreferences {
            all: self.lines.len() == count,
            enabled: self.enabled,
            events: self.events,
            merged: self.merged,
            lines: if self.lines.len() == count {
                vec![]
            } else {
                self.lines.clone()
            },
            widths: self.widths,
        }
    }
    pub fn apply_preferences(&mut self, p: &phistudio_core::MultiLinePreferences, count: usize) {
        self.enabled = p.enabled;
        self.events = p.events;
        self.merged = p.merged;
        self.lines = if p.all {
            (0..count).collect()
        } else {
            p.lines.clone()
        };
        self.widths = p.widths;
    }
}

pub(crate) fn parse_lines(
    text: &str,
    doc: &phistudio_core::ChartDocument,
) -> Result<Vec<usize>, String> {
    if text.len() > 4096 {
        return Err("Invalid line selection".into());
    }
    let groups = doc.group_names().map_err(|e| e.to_string())?;
    let mut result = std::collections::BTreeSet::new();
    // Quotes allow group names containing spaces; numbers are zero based.
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut quoted = false;
    for ch in text.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if !quoted && (c.is_whitespace() || c == ',') => {
                if !token.is_empty() {
                    tokens.push(std::mem::take(&mut token));
                }
            }
            c => token.push(c),
        }
    }
    if quoted {
        return Err("Invalid line selection".into());
    }
    if !token.is_empty() {
        tokens.push(token);
    }
    for token in tokens {
        if token.eq_ignore_ascii_case("all") {
            result.extend(0..doc.line_count());
        } else if let Some(group) = groups.iter().position(|g| *g == token) {
            result.extend((0..doc.line_count()).filter(|i| doc.line_group(*i) == group));
        } else if let Ok(line) = token.parse::<usize>() {
            if line >= doc.line_count() {
                return Err("Invalid line selection".into());
            }
            result.insert(line);
        } else if let Some((a, b)) = token.split_once(':').or_else(|| token.split_once('-')) {
            let a = a.parse::<usize>().map_err(|_| "Invalid line selection")?;
            let b = b.parse::<usize>().map_err(|_| "Invalid line selection")?;
            if a > b || b >= doc.line_count() {
                return Err("Invalid line selection".into());
            }
            result.extend(a..=b);
        } else {
            return Err("Invalid line selection".into());
        }
    }
    if result.is_empty() {
        return Err("Choose at least one line".into());
    }
    Ok(result.into_iter().collect())
}

impl Workbench {
    pub(crate) fn reconcile_multi_selection(&mut self) {
        let notes = self.target_lines(false);
        let events = self.target_lines(true);
        let mut selected = self.selection();
        selected.notes.retain(|id| notes.contains(&id.line));
        selected.events.retain(|id| events.contains(&id.line));
        let stories = self
            .story_selection()
            .into_iter()
            .filter(|id| events.contains(&id.line))
            .collect();
        self.set_object_selection(selected, stories);
    }

    pub(crate) fn open_multi_line(&mut self) {
        self.multi_line.show = true;
        self.multi_line.expression =
            if self.multi_line.lines.len() == self.editor.document().line_count() {
                "all".into()
            } else {
                self.multi_line
                    .lines
                    .iter()
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
    }

    pub(crate) fn pending_line_remap(
        &self,
        command: &phistudio_core::Command,
    ) -> Option<LineRemap> {
        use phistudio_core::Command;
        let count = self.editor.document().line_count();
        let focus = match command {
            Command::AddLines { .. } | Command::DuplicateLine(_) => Some(count),
            Command::MoveLine { .. } | Command::DeleteLine(_) => None,
            _ => return None,
        };
        let destinations = (0..count)
            .map(|old| match *command {
                Command::MoveLine { from, to } => Some(
                    phistudio_core::line_management::moved_line_index(old, from, to),
                ),
                Command::DeleteLine(deleted) if old == deleted => None,
                Command::DeleteLine(deleted) => Some(if old > deleted { old - 1 } else { old }),
                _ => Some(old),
            })
            .collect();
        Some(LineRemap {
            destinations,
            focus,
        })
    }

    pub(crate) fn apply_line_remap(&mut self, remap: LineRemap) {
        let before = self.multi_line.lines.clone();
        let before_line = self.line;
        self.line = remap
            .focus
            .or_else(|| remap.destinations.get(self.line).copied().flatten())
            .unwrap_or(self.line.min(self.editor.document().line_count() - 1));
        self.multi_line.lines = before
            .iter()
            .filter_map(|old| remap.destinations.get(*old).copied().flatten())
            .collect();
        if self.multi_line.lines.is_empty() || (self.multi_line.enabled && remap.focus.is_some()) {
            self.multi_line.lines.push(self.line);
        }
        self.multi_line.lines.sort_unstable();
        self.multi_line.lines.dedup();
        self.multi_line.expression = self
            .multi_line
            .lines
            .iter()
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        if let Some(id) = self.editor.action_id(false) {
            self.multi_line.line_history.insert(
                id,
                LineViewChange {
                    before,
                    after: self.multi_line.lines.clone(),
                    before_line,
                    after_line: self.line,
                },
            );
            while self.multi_line.line_history.len() > 512 {
                self.multi_line.line_history.pop_first();
            }
        }
        self.select(None);
        self.line_draft = None;
        self.timeline.cancel_gesture();
    }

    pub(crate) fn multi_active(&self, events: bool) -> bool {
        !self.preview.placement.enabled
            && self.multi_line.enabled
            && self.multi_line.events == events
            && !self.multi_line.lines.is_empty()
            && if events {
                matches!(
                    self.advanced.right_mode,
                    crate::advanced_ui::RightMode::Events
                        | crate::advanced_ui::RightMode::Storyboard
                )
            } else {
                !self.advanced.right_mode.dedicated()
            }
    }
    pub(crate) fn target_lines(&self, events: bool) -> Vec<usize> {
        if self.multi_active(events) {
            self.multi_line
                .lines
                .iter()
                .copied()
                .filter(|i| *i < self.editor.document().line_count())
                .collect()
        } else {
            vec![self.line]
        }
    }
    pub(crate) fn line_panels(&self, grid: Grid, events: bool) -> Vec<(usize, Grid)> {
        let lines = self.target_lines(events);
        if !self.multi_active(events) {
            return vec![(self.line, grid)];
        }
        if !events && self.multi_line.merged {
            return lines.into_iter().map(|line| (line, grid)).collect();
        }
        let viewport = if events { grid.event_rect } else { grid.rect };
        let (width, max) = self
            .multi_line
            .column_metrics(events, viewport.width(), lines.len());
        let offset = self.multi_line.offsets[usize::from(events)].clamp(0., max);
        lines
            .into_iter()
            .enumerate()
            .skip((offset / (width + 8.)).floor() as usize)
            .take((viewport.width() / (width + 8.)).ceil() as usize + 2)
            .filter_map(|(i, line)| {
                let rect = Rect::from_min_max(
                    pos2(
                        viewport.left() + i as f32 * (width + 8.) - offset,
                        viewport.top(),
                    ),
                    pos2(
                        viewport.left() + i as f32 * (width + 8.) - offset + width,
                        viewport.bottom(),
                    ),
                );
                rect.intersects(viewport).then_some((
                    line,
                    if events {
                        Grid {
                            event_rect: rect,
                            ..grid
                        }
                    } else {
                        Grid { rect, ..grid }
                    },
                ))
            })
            .collect()
    }
    pub(crate) fn multi_base(&self, grid: Grid) -> Grid {
        if grid.placement.is_some() {
            return grid;
        }
        self.multi_line.base.map_or(grid, |base| Grid {
            rect: base.rect,
            event_rect: base.event_rect,
            ..grid
        })
    }
    pub(crate) fn line_grid_at(&self, grid: Grid, pos: Pos2) -> Option<(usize, Grid)> {
        let events = grid.event_rect.contains(pos);
        if (!grid.rect.contains(pos) && !events)
            || !self.multi_active(events)
            || (!events && self.multi_line.merged)
        {
            return Some((self.line, grid));
        }
        self.line_panels(grid, events)
            .into_iter()
            .find(|(_, p)| (if events { p.event_rect } else { p.rect }).contains(pos))
    }

    pub(crate) fn input_line_grid(&mut self, grid: Grid, pos: Pos2) -> Option<Grid> {
        let (line, panel) = self.line_grid_at(grid, pos)?;
        if self.line != line && !self.inspector_dirty() {
            self.line = line;
            self.draft = None;
            self.clear_event_draft();
        }
        Some(panel)
    }

    fn focus_column(&mut self, line: usize) {
        if line == self.line || self.guard_inspector(move |app| app.focus_column(line)) {
            return;
        }
        self.line = line;
        self.select(None);
        self.timeline.cancel_gesture();
        self.unlink_invalid_xy();
    }

    pub(crate) fn multi_header(&mut self, ui: &mut egui::Ui, grid: Grid, top: f32, blocked: bool) {
        let events = self.multi_line.events;
        if !self.multi_active(events) || (!events && self.multi_line.merged) {
            return;
        }
        let viewport = if events { grid.event_rect } else { grid.rect };
        let rect = Rect::from_min_max(pos2(viewport.left(), top), viewport.right_top());
        if !rect.is_positive() {
            return;
        }
        let index = usize::from(events);
        let (width, max) =
            self.multi_line
                .column_metrics(events, rect.width(), self.multi_line.lines.len());
        let mut offset = self.multi_line.offsets[index].clamp(0., max);
        let thumb = (rect.width().powi(2) / (rect.width() + max))
            .max(16.)
            .min(rect.width());
        let travel = rect.width() - thumb;
        let scroll = max > 0. && travel > 0.;
        let id = ui.scope_id().with(("multiple-line-header", events));
        // Keep the hit target registered on cancellation frames as egui uses
        // the previous frame for hit-testing the next press.
        let response = ui.interact(rect, id, egui::Sense::click_and_drag());
        if !blocked && !self.modal_open() {
            // A swipe on the labels pans the columns. The thin rail also allows
            // quick jumps across a large number of lines.
            let on_rail = |p: Pos2| scroll && p.y < rect.top() + 5.;
            if response.clicked()
                && let Some(p) = response
                    .interact_pointer_pos()
                    .filter(|p| rect.contains(*p))
            {
                if on_rail(p) {
                    let center = rect.left() + thumb * 0.5 + travel * offset / max;
                    if (p.x - center).abs() > thumb * 0.5 {
                        offset = ((p.x - rect.left() - thumb * 0.5) / travel).clamp(0., 1.) * max;
                    }
                } else {
                    let x = p.x - rect.left() + offset;
                    let step = width + 8.;
                    if x % step < width
                        && let Some(&line) = self.multi_line.lines.get((x / step) as usize)
                    {
                        self.focus_column(line);
                    }
                }
            }
            if scroll {
                if response.drag_started_by(egui::PointerButton::Primary)
                    && let Some(origin) = ui
                        .input(|i| i.pointer.press_origin())
                        .filter(|p| rect.contains(*p))
                {
                    let scale = if on_rail(origin) { max / travel } else { -1. };
                    ui.data_mut(|d| d.insert_temp(id, (origin.x, offset, scale)));
                }
                if (response.dragged_by(egui::PointerButton::Primary)
                    || response.drag_stopped_by(egui::PointerButton::Primary))
                    && let Some(p) = response.interact_pointer_pos()
                    && let Some((x, start, scale)) = ui.data(|d| d.get_temp::<(f32, f32, f32)>(id))
                {
                    offset = (start + (p.x - x) * scale).clamp(0., max);
                }
                if response.hovered() {
                    let delta = ui.input(|i| i.smooth_scroll_delta.x);
                    offset = (offset - delta).clamp(0., max);
                }
                response.on_hover_cursor(egui::CursorIcon::Grab);
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            ui.data_mut(|d| d.remove::<(f32, f32, f32)>(id));
        }
        self.multi_line.offsets[index] = offset;
        if scroll {
            let rail =
                Rect::from_min_size(rect.min + egui::vec2(0., 1.), egui::vec2(rect.width(), 2.));
            let handle = Rect::from_min_size(
                rail.min + egui::vec2(travel * offset / max, 0.),
                egui::vec2(thumb, rail.height()),
            );
            ui.painter().rect_filled(rail, 1., crate::theme::raised());
            ui.painter()
                .rect_filled(handle, 1., crate::theme::accent().gamma_multiply(0.8));
        }
    }

    pub(crate) fn multi_line_window(&mut self, ctx: &egui::Context) {
        if self.show_projects || !self.multi_line.show {
            return;
        }
        let mut open = true;
        let max_size = egui::vec2(
            (ctx.viewport_rect().width() - 24.).max(180.),
            (ctx.viewport_rect().height() - 24.).max(100.),
        );
        crate::i18n::window("Multiple lines")
            .open(&mut open)
            .default_pos([48., 56.])
            .default_width(600.)
            .default_height(490.)
            .resize(|r| {
                r.min_size([max_size.x.min(490.), max_size.y.min(324.)])
                    .max_size(max_size)
            })
            .show_with_state(ctx, |ui, expanded| {
                if self.modal_open() {
                    ui.disable()
                };
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                let before = (
                    self.multi_line.enabled,
                    self.multi_line.events,
                    self.multi_line.merged,
                    self.multi_line.lines.clone(),
                    self.multi_line.widths,
                );
                let height = ui.available_height();
                // Keep both panes independently scrollable. Fit the list to the
                // settings when restored from a taller window.
                ui.horizontal_top(|ui| {
                    let gap = 16.;
                    let width = ui.available_width() - gap;
                    let settings = width * 0.58;
                    let left = ui
                        .vertical(|ui| {
                            ui.set_width(settings);
                            egui::ScrollArea::vertical()
                                .id_salt("multiple-lines-controls")
                                .max_height(height)
                                .touch_show_y(ui, |ui| self.multi_line_controls(ui));
                        })
                        .response
                        .rect;
                    let list_height = if expanded {
                        height
                    } else {
                        left.height().min(height)
                    };
                    ui.painter().vline(
                        left.right() + gap * 0.5,
                        left.top()..=left.top() + list_height,
                        egui::Stroke::new(1., crate::theme::border()),
                    );
                    ui.add_space(gap - ui.spacing().item_spacing.x);
                    ui.vertical(|ui| {
                        ui.set_width(width - settings);
                        egui::ScrollArea::vertical()
                            .id_salt("multiple-lines-list")
                            .max_height(list_height)
                            .touch_show_y(ui, |ui| self.multi_line_list(ui));
                    });
                });

                self.multi_line.lines.sort_unstable();
                self.multi_line.lines.dedup();
                if self.multi_line.enabled
                    && !self.multi_line.lines.is_empty()
                    && !self.multi_line.lines.contains(&self.line)
                {
                    self.line = self.multi_line.lines[0];
                }
                if self.multi_line.enabled && self.multi_line.lines.is_empty() {
                    self.multi_line.lines.push(self.line);
                }
                let after = (
                    self.multi_line.enabled,
                    self.multi_line.events,
                    self.multi_line.merged,
                    self.multi_line.lines.clone(),
                    self.multi_line.widths,
                );
                if before.3 != after.3 {
                    self.multi_line.expression = self
                        .multi_line
                        .lines
                        .iter()
                        .map(|i| i.to_string())
                        .collect::<Vec<_>>()
                        .join(" ");
                }
                if before.0 != after.0 || before.1 != after.1 || before.3 != after.3 {
                    self.reconcile_multi_selection();
                }
                if before != after {
                    self.timeline.cancel_gesture();
                    self.multi_line.offsets = [0.; 2];
                }
            });
        self.multi_line.show = open;
    }

    fn multi_line_controls(&mut self, ui: &mut egui::Ui) {
        use crate::i18n::tr;
        crate::theme::checkbox(ui, &mut self.multi_line.enabled, tr("Edit multiple lines"));
        ui.horizontal(|ui| {
            let width = ui.available_width() - ui.spacing().item_spacing.x;
            for (events, label, fraction) in
                [(false, "Notes", 0.34), (true, "Events / Storyboard", 0.66)]
            {
                if crate::theme::tab(
                    ui,
                    tr(label),
                    width * fraction,
                    self.multi_line.events == events,
                )
                .clicked()
                {
                    self.multi_line.events = events;
                }
            }
        });
        ui.add_enabled_ui(!self.multi_line.events, |ui| {
            crate::theme::checkbox(ui, &mut self.multi_line.merged, tr("Overlay note lines"));
        });
        ui.small(tr(
            "New objects go to the current line. Select objects to edit their original lines.",
        ));
        ui.separator();
        let index = usize::from(self.multi_line.events);
        ui.collapsing(tr("Groups"), |ui| {
            if let Ok(groups) = self.editor.document().group_names() {
                for (group, name) in groups.iter().enumerate() {
                    if rows::caption_button(
                        ui,
                        "Groups",
                        name.clone(),
                        true,
                        false,
                        ui.available_width(),
                    )
                    .clicked()
                    {
                        self.multi_line.lines = (0..self.editor.document().line_count())
                            .filter(|i| self.editor.document().line_group(*i) == group)
                            .collect();
                        self.multi_line.enabled = !self.multi_line.lines.is_empty();
                        self.multi_line.error = None;
                    }
                }
            }
        });
        let label = ui.label(tr("Line column width"));
        if self.multi_line.widths[index] < 80. {
            self.multi_line.widths[index] = if index == 0 { 280. } else { 360. };
        }
        ui.scope(|ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 72.).max(40.);
            ui.add(
                egui::Slider::new(&mut self.multi_line.widths[index], 80. ..=1200.).suffix(" px"),
            )
            .labelled_by(label.id);
        });
        if rows::row(ui, "Fit line columns").clicked()
            && let Some(base) = self.multi_line.base
        {
            let width = if self.multi_line.events {
                base.event_rect.width()
            } else {
                base.rect.width()
            };
            self.multi_line.widths[index] = ((width
                - 8. * self.multi_line.lines.len().saturating_sub(1) as f32)
                / self.multi_line.lines.len().max(1) as f32)
                .max(80.);
        }
        ui.separator();
        crate::form::wide_text(
            ui,
            "Lines: numbers, ranges, group names or all",
            &mut self.multi_line.expression,
        );
        let [apply, clear] = rows::pair(ui, ("Apply", true), ("Clear", true));
        let [all, current] = rows::pair(ui, ("All lines", true), ("Current line only", true));
        if apply.clicked() {
            match parse_lines(&self.multi_line.expression, self.editor.document()) {
                Ok(lines) => {
                    self.multi_line.lines = lines;
                    self.multi_line.enabled = true;
                    self.multi_line.error = None;
                }
                Err(e) => self.multi_line.error = Some(e),
            }
        }
        if all.clicked() {
            self.multi_line.lines = (0..self.editor.document().line_count()).collect();
            self.multi_line.enabled = true;
        }
        if current.clicked() {
            self.multi_line.lines = vec![self.line];
            self.multi_line.enabled = false;
        }
        if clear.clicked() {
            self.multi_line.lines.clear();
            self.multi_line.enabled = false;
        }
        if clear.clicked() || current.clicked() || all.clicked() {
            self.multi_line.error = None;
        }
        if let Some(error) = &self.multi_line.error {
            ui.colored_label(ui.visuals().error_fg_color, tr(error));
        }
    }

    fn multi_line_list(&mut self, ui: &mut egui::Ui) {
        use crate::i18n::tr;
        let summaries = self.line_summaries();
        let current = tr("Current");
        let button_width = (ui
            .painter()
            .layout_no_wrap(
                current.clone(),
                egui::TextStyle::Button.resolve(ui.style()),
                crate::theme::text(),
            )
            .size()
            .x
            + 16.)
            .min(ui.available_width() * 0.46);
        for summary in summaries.iter() {
            ui.horizontal(|ui| {
                let mut checked = self.multi_line.lines.contains(&summary.index);
                let label = format!("L{} · {}", summary.index, summary.name);
                let width = ui.available_width() - button_width - ui.spacing().item_spacing.x;
                if ui
                    .allocate_ui_with_layout(
                        egui::vec2(width, 32.),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(width);
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                            crate::theme::checkbox(ui, &mut checked, &label).on_hover_text(&label)
                        },
                    )
                    .inner
                    .changed()
                {
                    if checked {
                        self.multi_line.lines.push(summary.index);
                    } else {
                        self.multi_line.lines.retain(|i| *i != summary.index);
                    }
                    self.multi_line.enabled = !self.multi_line.lines.is_empty();
                }
                if ui
                    .add_sized(
                        [button_width, 32.],
                        egui::Button::selectable(self.line == summary.index, &current).truncate(),
                    )
                    .clicked()
                {
                    self.line = summary.index;
                    if self.multi_line.enabled && !self.multi_line.lines.contains(&self.line) {
                        self.multi_line.lines.push(self.line);
                    }
                }
            });
        }
    }
}
