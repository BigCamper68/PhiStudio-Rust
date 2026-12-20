//! An editable four-beat page and a native timeline tool share one plugin.
use phistudio_sdk::*;
use std::collections::{BTreeMap, BTreeSet};

fn workspace(portrait: bool) -> LayoutNode {
    use LayoutNode as N;
    let button = |title: &str, target| LayoutButton {
        title: title.into(),
        target,
    };
    let cmd = |id: &str| LayoutTarget::Command { id: id.into() };
    let tabs = N::Tabs {
        pages: vec![
            LayoutTab {
                title: "Preview".into(),
                child: NativeView::Preview.into(),
            },
            LayoutTab {
                title: "Timeline".into(),
                child: NativeView::Timeline.into(),
            },
            LayoutTab {
                title: "Notes".into(),
                child: NativeView::Inspector.into(),
            },
        ],
    };
    N::Column {
        children: vec![
            LayoutSlot::fixed(
                42.,
                N::Bar {
                    buttons: vec![
                        button("−4", cmd("previous")),
                        button("+4", cmd("next")),
                        button("Here", cmd("here")),
                        button(
                            "Undo",
                            LayoutTarget::Action {
                                action: EditorAction::Undo,
                            },
                        ),
                        button(
                            "Redo",
                            LayoutTarget::Action {
                                action: EditorAction::Redo,
                            },
                        ),
                        button(
                            "Pairs",
                            LayoutTarget::Tool {
                                id: "mirror".into(),
                            },
                        ),
                        button("Save", LayoutTarget::Save),
                        button("Exit", LayoutTarget::Reset),
                    ],
                },
            ),
            LayoutSlot::fill(N::Split {
                axis: if portrait {
                    Axis::Vertical
                } else {
                    Axis::Horizontal
                },
                fraction: if portrait { 0.52 } else { 0.59 },
                first: Box::new(N::Surface { id: "steps".into() }),
                second: Box::new(tabs),
            }),
            LayoutSlot::fixed(42., NativeView::Transport.into()),
        ],
    }
}

#[derive(Default)]
struct Steps {
    active: bool,
    version: DocumentVersion,
    line: usize,
    first: i32,
    playhead: i64,
    sequence: u64,
    ready: bool,
    cells: BTreeMap<usize, usize>,
    stroke: BTreeSet<usize>,
}
fn x(cell: usize) -> f64 {
    (cell % 8) as f64 * 180. - 630.
}
fn start(cell: usize, first: i32) -> [i32; 3] {
    let tick = cell as i32 / 8;
    [
        first + tick / 2,
        tick % 2,
        if tick % 2 == 0 { 1 } else { 2 },
    ]
}
impl Steps {
    fn contributions() -> Vec<Contribution> {
        let mut list = vec![
            Contribution::Editor {
                id: "sequencer".into(),
                title: "Step editor".into(),
                layout: Box::new(EditorLayout {
                    root: workspace(false),
                    portrait: Some(workspace(true)),
                    shortcuts: Default::default(),
                    palette: None,
                }),
            },
            Contribution::Panel {
                id: "steps".into(),
                title: "Steps".into(),
                location: PanelLocation::Window,
                snapshot: false,
            },
            Contribution::Tool {
                id: "mirror".into(),
                title: "Pairs".into(),
                surfaces: vec![InputSurfaceKind::Notes],
                buttons: default_input_buttons(),
                gesture: ToolGesture::Tap,
            },
            Contribution::Buttons { buttons: vec![] },
        ];
        for id in ["previous", "next", "here"] {
            list.push(Contribution::Command {
                id: id.into(),
                title: id.into(),
                shortcut: None,
                snapshot: false,
            });
        }
        for topic in [
            ON_EDITOR_MOUNTED,
            ON_EDITOR_UNMOUNTED,
            ON_SELECTION_CHANGED,
            ON_PREVIEW_FRAME,
            "host.document.changed",
            "host.document.opened",
        ] {
            list.push(Contribution::Event {
                topic: topic.into(),
            });
        }
        list
    }
    fn panel(&self) -> Effect {
        let mut primitives = Vec::new();
        for cell in 0..64 {
            let left = (cell % 8) as f64 / 8.;
            let top = 0.1 + (cell / 8) as f64 * 0.1125;
            let tone = if self.stroke.contains(&cell) {
                ThemeColor::Accent
            } else if self.cells.contains_key(&cell) {
                ThemeColor::Tap
            } else if cell / 8 % 2 == 0 {
                ThemeColor::Raised
            } else {
                ThemeColor::Panel
            };
            primitives.push(DrawPrimitive::Rect {
                min: [left + 0.004, top + 0.005],
                max: [left + 0.121, top + 0.107],
                color: DrawColor::Theme(tone),
            });
        }
        for row in 0..8 {
            let top = 0.1 + row as f64 * 0.1125;
            let tick = i64::from(self.first) * 2 + row;
            let current = tick == self.playhead;
            if current {
                primitives.push(DrawPrimitive::Line {
                    from: [0.005, top + 0.006],
                    to: [0.995, top + 0.006],
                    color: DrawColor::Theme(ThemeColor::Accent),
                    width: 2.,
                });
            }
            if !self.cells.contains_key(&(row as usize * 8))
                && !self.stroke.contains(&(row as usize * 8))
            {
                primitives.push(DrawPrimitive::Text {
                    position: [0.012, top + 0.023],
                    size: 12.,
                    text: if row % 2 == 0 {
                        (tick / 2).to_string()
                    } else {
                        "+½".into()
                    },
                    color: DrawColor::Theme(if current {
                        ThemeColor::Accent
                    } else {
                        ThemeColor::Muted
                    }),
                });
            }
        }
        let text = if self.ready {
            format!(
                "Line {}    ·    {} → {}    ·    ½ beat",
                self.line + 1,
                self.first,
                self.first + 4
            )
        } else {
            "Loading…".into()
        };
        primitives.push(DrawPrimitive::Text {
            position: [0.02, 0.015],
            size: 14.,
            text,
            color: DrawColor::Theme(ThemeColor::Text),
        });
        Effect::Panel {
            id: "steps".into(),
            widgets: vec![Widget::InteractiveCanvas {
                id: "matrix".into(),
                height: 240.,
                fps: 0,
                transform: Default::default(),
                layers: vec![DrawLayer {
                    space: DrawSpace::Normalized,
                    primitives,
                }],
            }],
        }
    }
    fn reload(&mut self, context: &EditorContext, out: &mut Response) {
        self.sequence = self.sequence.wrapping_add(1);
        self.version = context.version;
        self.playhead = (context.beat * 2.).floor() as i64;
        self.line = context.line;
        self.ready = false;
        self.cells.clear();
        self.stroke.clear();
        out.effects.push(self.panel());
        out.effects
            .push(context.note_rows(format!("page-{}", self.sequence), 0));
    }
    fn page(
        &mut self,
        context: &EditorContext,
        reply: &ServiceReply,
        out: &mut Response,
    ) -> Result<(), String> {
        if !self.active
            || context.version != self.version
            || context.line != self.line
            || reply.request_id != format!("page-{}", self.sequence)
        {
            return Ok(());
        }
        let ServiceOutcome::Success { value } = &reply.outcome else {
            out.effects.push(Effect::Notify {
                message: "Step editor needs an accessible note array".into(),
            });
            return Ok(());
        };
        let page: DocumentItems =
            serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
        if page.version != self.version {
            return Ok(());
        }
        for (i, note) in page.items.iter().enumerate() {
            if note["type"] != 1 || note["isFake"] == 1 || note["above"] == 0 {
                continue;
            }
            let (Some(px), Ok([whole, num, den])) = (
                note["positionX"].as_f64(),
                serde_json::from_value::<[i32; 3]>(note["startTime"].clone()),
            ) else {
                continue;
            };
            let tick = ((whole as f64 - self.first as f64) + num as f64 / den as f64) * 2.;
            let lane = (px + 630.) / 180.;
            if (0.0..8.).contains(&tick)
                && (0.0..8.).contains(&lane)
                && tick.fract() == 0.
                && lane.fract() == 0.
            {
                self.cells
                    .insert(tick as usize * 8 + lane as usize, page.offset + i);
            }
        }
        if let Some(offset) = page.next_offset {
            out.effects
                .push(context.note_rows(reply.request_id.clone(), offset));
        } else {
            self.ready = true;
            out.effects.push(self.panel());
        }
        Ok(())
    }
    fn paint(
        &mut self,
        ctx: &EditorContext,
        event: &UiEvent,
        out: &mut Response,
    ) -> Result<(), String> {
        let Some(frame) = event.canvas_frame() else {
            return Ok(());
        };
        if !self.ready || ctx.version != self.version || ctx.line != self.line {
            return Ok(());
        }
        for e in frame.events {
            match e {
                CanvasEvent::Cancel
                | CanvasEvent::Pointer {
                    phase: InputPhase::Cancel,
                    ..
                } => {
                    self.stroke.clear();
                    break;
                }
                CanvasEvent::Pointer {
                    position: [x, y], ..
                } => {
                    let u = x / frame.size[0];
                    let v = (y / frame.size[1] - 0.1) / 0.9;
                    if (0.0..1.).contains(&u) && (0.0..1.).contains(&v) {
                        self.stroke
                            .insert((v * 8.) as usize * 8 + (u * 8.) as usize);
                    }
                }
                _ => {}
            }
        }
        if !event.is_canvas_update() && !self.stroke.is_empty() {
            let mut remove = self
                .stroke
                .iter()
                .filter_map(|cell| self.cells.get(cell).copied())
                .collect::<Vec<_>>();
            remove.sort_unstable();
            let transaction = ctx.transaction("Paint steps", |edit| {
                for index in remove.into_iter().rev() {
                    edit.remove_note(ContextNote {
                        line: self.line,
                        index,
                    })?;
                }
                for &cell in &self.stroke {
                    if !self.cells.contains_key(&cell) {
                        edit.insert_tap(self.line, start(cell, self.first), x(cell))?;
                    }
                }
                Ok(())
            })?;
            self.stroke.clear();
            out.effects.push(Effect::Edit { transaction });
        }
        out.effects.push(self.panel());
        Ok(())
    }
}
impl Plugin for Steps {
    fn call(&mut self, request: &Request) -> Result<Response, String> {
        let mut out = Response::default();
        match request {
            Request::Activate { .. } => {
                out.contributions = Self::contributions();
                out.effects.push(Effect::UiPatch {
                    version: None,
                    patch: UiPatch {
                        priority: 0,
                        edits: vec![UiEdit::Insert {
                            id: "launch".into(),
                            at: UiPlacement::First("editor.windows".into()),
                            content: UiContent::Button {
                                title: "Step editor".into(),
                                target: ButtonTarget::Editor {
                                    id: "sequencer".into(),
                                },
                            },
                        }],
                    },
                });
                out.effects.push(self.panel());
            }
            Request::Event { topic, context, .. } if topic == ON_EDITOR_MOUNTED => {
                self.active = true;
                self.first = (context.beat / 4.).floor().clamp(0., 250_000_000.) as i32 * 4;
                self.reload(context, &mut out);
            }
            Request::Event { topic, .. } if topic == ON_EDITOR_UNMOUNTED => *self = Self::default(),
            Request::Event { context, .. }
                if self.active
                    && (context.version != self.version || context.line != self.line) =>
            {
                self.reload(context, &mut out)
            }
            Request::Event { topic, context, .. } if topic == ON_PREVIEW_FRAME && self.active => {
                let tick = (context.beat * 2.).floor() as i64;
                if tick != self.playhead {
                    self.playhead = tick;
                    out.effects.push(self.panel());
                }
            }
            Request::Command { id, context, .. } if self.active => {
                self.first = match id.as_str() {
                    "next" => (self.first + 4).min(1_000_000_000),
                    "previous" => (self.first - 4).max(0),
                    _ => (context.beat / 4.).floor().clamp(0., 250_000_000.) as i32 * 4,
                };
                self.reload(context, &mut out);
            }
            Request::ServiceResult { reply, context } => self.page(context, reply, &mut out)?,
            Request::Ui { event, context } if self.active => {
                self.paint(context, event, &mut out)?
            }
            Request::Input {
                context,
                input,
                tool,
            } if tool == "mirror" && input.phase() == Some(InputPhase::End) => {
                if let Some(end) = input.events.last().filter(|e| !e.moved)
                    && let (Some(x), Some(beat)) = (end.position.chart_x, end.position.beat)
                {
                    let transaction = context.transaction("Mirrored pair", |edit| {
                        edit.insert_tap(context.line, beat, x)?;
                        if x.abs() > 0.01 {
                            edit.insert_tap(context.line, beat, -x)?;
                        }
                        Ok(())
                    })?;
                    out.effects.push(Effect::Edit { transaction });
                }
            }
            _ => {}
        }
        Ok(out)
    }
}
phistudio_sdk::export_plugin!(Steps::default);
