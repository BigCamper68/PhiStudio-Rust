use phistudio_sdk::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Studio {
    fingers: BTreeMap<u64, [f32; 2]>,
    point: Option<[f32; 2]>,
    width: f32,
}

fn workspace(portrait: bool) -> LayoutNode {
    use LayoutNode as N;
    use NativeView as V;
    let button = |title: &str, target| LayoutButton {
        title: title.into(),
        target,
    };
    let controls = N::Row {
        children: vec![
            LayoutSlot::fixed(
                66.,
                N::Menu {
                    title: "Studio".into(),
                    buttons: vec![
                        button(
                            "Properties",
                            LayoutTarget::Navigate {
                                page: EditorPage::Inspector,
                            },
                        ),
                        button(
                            "Settings",
                            LayoutTarget::Navigate {
                                page: EditorPage::Settings,
                            },
                        ),
                        button("Standard layout", LayoutTarget::Reset),
                    ],
                },
            ),
            LayoutSlot::fill(N::Bar {
                buttons: vec![
                    button("Save", LayoutTarget::Save),
                    button(
                        "Lines",
                        LayoutTarget::Navigate {
                            page: EditorPage::MultiLine,
                        },
                    ),
                    button(
                        "History",
                        LayoutTarget::Navigate {
                            page: EditorPage::History,
                        },
                    ),
                    button(
                        "Full preview",
                        LayoutTarget::Navigate {
                            page: EditorPage::FullscreenPreview,
                        },
                    ),
                ],
            }),
            LayoutSlot::fixed(38., N::Space),
        ],
    };
    let tab = |title: &str, child| LayoutTab {
        title: title.into(),
        child,
    };
    let panes = N::Tabs {
        pages: vec![
            tab("Preview", V::Preview.into()),
            tab("Properties", V::Inspector.into()),
            tab("Pad", N::Panel { id: "pad".into() }),
        ],
    };
    N::Column {
        children: vec![
            LayoutSlot::fixed(40., controls),
            LayoutSlot::fill(N::Split {
                axis: if portrait {
                    Axis::Vertical
                } else {
                    Axis::Horizontal
                },
                fraction: if portrait { 0.35 } else { 0.32 },
                first: Box::new(panes),
                second: Box::new(V::Timeline.into()),
            }),
            LayoutSlot::fixed(42., V::Transport.into()),
            LayoutSlot::fixed(46., V::Tools.into()),
        ],
    }
}

impl Studio {
    fn pad(&self) -> Effect {
        let [x, y] = self.point.unwrap_or([90., 65.]);
        let color = DrawColor::Theme(ThemeColor::Accent);
        Effect::Panel {
            id: "pad".into(),
            widgets: vec![Widget::InteractiveCanvas {
                id: "curve".into(),
                height: 144.,
                fps: 0,
                transform: Default::default(),
                layers: vec![DrawLayer {
                    space: DrawSpace::Points,
                    primitives: vec![
                        DrawPrimitive::Bezier {
                            points: [[6., 132.], [x.into(), y.into()], [160., 12.], [210., 88.]],
                            width: self.width.max(2.),
                            color,
                        },
                        DrawPrimitive::Circle {
                            center: [x.into(), y.into()],
                            radius: 7.,
                            color,
                        },
                    ],
                }],
            }],
        }
    }
    fn update(&mut self, frame: CanvasFrame) {
        for event in frame.events {
            match event {
                CanvasEvent::Pointer {
                    id,
                    phase,
                    position,
                    ..
                } => {
                    if matches!(phase, InputPhase::Cancel | InputPhase::End) {
                        self.fingers.remove(&id);
                        continue;
                    }
                    self.fingers.insert(id, position);
                    let mut fingers = self.fingers.values();
                    if let Some(first) = fingers.next() {
                        self.point = Some(*first);
                        if let Some(second) = fingers.next() {
                            self.width = ((first[0] - second[0]).hypot(first[1] - second[1]) / 12.)
                                .clamp(2., 16.);
                        }
                    }
                }
                CanvasEvent::Cancel => self.fingers.clear(),
                CanvasEvent::Key {
                    key, pressed: true, ..
                } if key == "R" => *self = Self::default(),
                _ => {}
            }
        }
    }
}

impl Plugin for Studio {
    fn call(&mut self, request: &Request) -> Result<Response, String> {
        let mut response = Response::default();
        match request {
            Request::Activate { .. } => {
                response.contributions = vec![
                    Contribution::Command {
                        id: "open".into(),
                        title: "Use Studio Layout".into(),
                        shortcut: None,
                        snapshot: false,
                    },
                    Contribution::Command {
                        id: "reset".into(),
                        title: "Restore editor layout".into(),
                        shortcut: None,
                        snapshot: false,
                    },
                    Contribution::Panel {
                        id: "pad".into(),
                        title: "Curve pad".into(),
                        location: PanelLocation::Window,
                        snapshot: false,
                    },
                ];
                response.effects.push(self.pad());
            }
            Request::Command { id, context, .. } => {
                let layout = (id == "open").then(|| {
                    Box::new(EditorLayout {
                        root: workspace(false),
                        portrait: Some(workspace(true)),
                        shortcuts: [("Ctrl+Shift+L".into(), "reset".into())].into(),
                        palette: context.workspace().map(|mut w| {
                            w.palette[6] = [101, 225, 171, 255];
                            w.palette
                        }),
                    })
                });
                response.effects.push(Effect::Layout {
                    layout,
                    version: context.version,
                });
            }
            Request::Ui { event, .. } => {
                if let Some(frame) = event.canvas_frame() {
                    self.update(frame);
                    response.effects.push(self.pad());
                }
            }
            _ => {}
        }
        Ok(response)
    }
}
phistudio_sdk::export_plugin!(|| Studio::default());
