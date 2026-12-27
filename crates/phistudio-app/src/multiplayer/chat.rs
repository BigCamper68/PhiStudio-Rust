use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, VecDeque},
    time::Instant,
};

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Post {
    text: String,
    pin: Option<(usize, f64)>,
}

impl Post {
    fn valid(&self) -> bool {
        self.text.len() <= 1024
            && !self.text.contains(char::is_control)
            && (self.pin.is_some() || !self.text.trim().is_empty())
            && self
                .pin
                .is_none_or(|(line, beat)| line < 1_000_000 && (0.0..=1e9).contains(&beat))
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Message {
    seq: u64,
    sender: u64,
    name: String,
    color: [u8; 3],
    post: Post,
}

#[derive(Default)]
pub(super) struct Log {
    pub limit: u8,
    entries: VecDeque<(Instant, Message)>,
    pub outgoing: VecDeque<Post>,
}

impl Log {
    pub fn last(&self) -> u64 {
        self.entries.back().map_or(0, |(_, m)| m.seq)
    }
    pub fn since(&self, seq: u64) -> Vec<Message> {
        self.entries
            .iter()
            .filter(|(_, m)| m.seq > seq)
            .take(16)
            .map(|(_, m)| m.clone())
            .collect()
    }
    pub fn append(&mut self, m: Message) {
        if m.seq <= self.last()
            || !m.post.valid()
            || m.name.len() > 64
            || m.name.contains(char::is_control)
        {
            return;
        }
        if self.entries.len() >= 100 {
            self.entries.pop_front();
        }
        self.entries.push_back((Instant::now(), m));
    }
    pub fn submit(&mut self, p: &Peer, post: Post) {
        if self
            .entries
            .iter()
            .rev()
            .take_while(|(t, _)| t.elapsed().as_secs() < 2)
            .filter(|(_, m)| m.sender == p.id)
            .count()
            >= usize::from(self.limit.clamp(1, 20))
        {
            return;
        }
        let c = p.color();
        self.append(Message {
            seq: self.last() + 1,
            sender: p.id,
            name: p.name.clone(),
            color: [c.r(), c.g(), c.b()],
            post,
        });
    }
}

#[derive(Default)]
pub(crate) struct Chat {
    pub open: bool,
    draft: String,
    bottom: Option<(egui::Id, f32)>,
    read: u64,
    pub muted: BTreeSet<u64>,
}

fn paint_chat_icon(p: &egui::Painter, button: egui::Rect, unread: usize, active: bool) {
    use crate::theme;
    use egui::{Rect, Shape, Stroke, vec2};

    let center = button.center()
        - if unread > 0 {
            vec2(5., 4.)
        } else {
            vec2(0., 2.)
        };
    let at = |x, y| center + vec2(x, y);
    let fill = if active {
        theme::text()
    } else {
        theme::accent()
    };
    p.rect_filled(Rect::from_center_size(center, vec2(26., 20.)), 7., fill);
    p.add(Shape::convex_polygon(
        vec![at(-8., 7.), at(-9., 14.), at(0., 8.)],
        fill,
        Stroke::NONE,
    ));
    for (y, end) in [(-2.5, 6.), (2.5, 1.)] {
        p.line_segment([at(-6., y), at(end, y)], Stroke::new(2_f32, theme::base()));
    }
    if unread == 0 {
        return;
    }
    let count = p.layout_no_wrap(
        unread.to_string(),
        egui::FontId::proportional(11.),
        theme::base(),
    );
    let size = vec2((count.size().x + 6.).max(16.), 16.);
    let badge = Rect::from_min_size(button.right_bottom() - size - vec2(1., 1.), size);
    p.rect(
        badge,
        8.,
        theme::flick(),
        Stroke::new(2_f32, theme::base()),
        egui::StrokeKind::Middle,
    );
    p.galley(
        badge.center() - count.size() * 0.5,
        count,
        egui::Color32::WHITE,
    );
}

impl Workbench {
    pub(crate) fn chat_button(&self, grid: crate::grid_input::Grid) -> egui::Rect {
        if !self.options.presence.chat || self.multiplayer.revision.is_none() {
            return egui::Rect::NOTHING;
        }
        egui::Rect::from_min_size(
            grid.rect.left_top() + egui::vec2(4., 4.),
            egui::vec2(42., 34.),
        )
    }

    pub(crate) fn chat_overlay(&mut self, ui: &mut egui::Ui, grid: crate::grid_input::Grid) {
        let button = self.chat_button(grid);
        if !button.is_positive() {
            return;
        }
        let Some(room) = &self.multiplayer.session else {
            return;
        };
        let blocked = self.modal_open();
        let chat = &mut self.multiplayer.chat;
        let opt = &self.options.presence;
        let log = room.chat().lock().unwrap();
        let unread = log
            .entries
            .iter()
            .filter(|(_, m)| m.seq > chat.read && !chat.muted.contains(&m.sender))
            .count();
        let response = ui
            .interact(
                button,
                ui.scope_id().with("room-chat"),
                egui::Sense::click(),
            )
            .on_hover_text(tr("Chat"));
        if response.clicked() && !blocked {
            chat.open = true;
        }
        let p = ui.painter_at(grid.full_rect());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tr("Chat"))
        });
        paint_chat_icon(
            &p,
            button,
            unread,
            chat.open || (!blocked && response.hovered()),
        );
        if !opt.chat_overlay || (self.transport.playing && opt.chat_hide_playing) {
            return;
        }
        let mut y = button.top();
        let width = (grid.full_rect().right() - button.right() - 12.).clamp(30., 320.);
        for (t, m) in log
            .entries
            .iter()
            .rev()
            .filter(|(_, m)| !chat.muted.contains(&m.sender))
            .take(opt.chat_rows.clamp(1, 6) as usize)
        {
            let fade = (f32::from(opt.chat_seconds.clamp(1, 30)) - t.elapsed().as_secs_f32())
                .clamp(0., 1.);
            if fade == 0. {
                break;
            }
            let [r, g, b] = m.color;
            let label = m.label();
            let rect = egui::Rect::from_min_size(
                egui::pos2(button.right() + 2., y),
                egui::vec2(width, 21.),
            );
            p.rect_filled(
                rect,
                4.,
                egui::Color32::BLACK
                    .linear_multiply(fade * f32::from(opt.chat_opacity.min(100)) / 100.),
            );
            p.with_clip_rect(rect.intersect(p.clip_rect())).text(
                rect.left_center() + egui::vec2(4., 0.),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(13.),
                egui::Color32::from_rgb(r, g, b).linear_multiply(fade),
            );
            y += 23.;
        }
    }

    pub(super) fn chat_window(&mut self, ctx: &Context) {
        if !self.multiplayer.chat.open {
            return;
        }
        let Some(room) = &self.multiplayer.session else {
            return;
        };
        let mut open = true;
        let mut visit = None;
        let me = self.peer();
        let chat = &mut self.multiplayer.chat;
        crate::i18n::window("Chat")
            .open(&mut open)
            .default_width(320.)
            .show_with_state(ctx, |ui, maximized| {
                let previous = chat.read;
                let messages = {
                    let log = room.chat().lock().unwrap();
                    chat.read = log.last();
                    log.entries.clone()
                };
                // TouchScroll changes the stored offset directly. egui's sticky
                // flag would snap that offset back to the bottom on every frame.
                let follow = chat.bottom.is_none_or(|(id, max)| {
                    previous != chat.read
                        && crate::scroll::Position::load(ctx, id)
                            .is_none_or(|s| s.offset.y >= max - 1.)
                });
                let history_height = if maximized {
                    let row = ui.spacing().interact_size.y;
                    (ui.available_height() - row - row.max(36.) - 2. * ui.spacing().item_spacing.y)
                        .max(0.)
                } else {
                    (ctx.viewport_rect().height() * 0.45).min(360.)
                };
                let mut area = egui::ScrollArea::vertical()
                    .id_salt("room-history")
                    .max_height(history_height);
                if follow {
                    area = area.vertical_scroll_offset(1e6);
                }
                let history = area.touch_show_y(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    for (_, m) in messages {
                        if chat.muted.contains(&m.sender) {
                            continue;
                        }
                        let [r, g, b] = m.color;
                        ui.colored_label(egui::Color32::from_rgb(r, g, b), m.label());
                        if let Some((line, beat)) = m.post.pin
                            && rows::enabled_row(
                                ui,
                                "Go to ping",
                                line < self.editor.document().line_count(),
                            )
                            .clicked()
                        {
                            visit = Some((line, beat));
                        }
                    }
                });
                chat.bottom = Some((
                    history.id,
                    (history.content_size.y - history.inner_rect.height()).max(0.),
                ));
                let input = ui
                    .add(egui::TextEdit::singleline(&mut chat.draft).desired_width(f32::INFINITY));
                let [send, ping] =
                    rows::pair(ui, ("Send", !chat.draft.trim().is_empty()), ("Ping", true));
                if send.clicked()
                    || ping.clicked()
                    || (input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    let post = Post {
                        text: chat.draft.trim().chars().take(256).collect(),
                        pin: ping.clicked().then_some((me.line, me.beat.max(0.))),
                    };
                    if post.valid() {
                        let mut log = room.chat().lock().unwrap();
                        if room.host {
                            log.submit(&me, post);
                        } else if log.outgoing.len() < 16 {
                            log.outgoing.push_back(post);
                        }
                        chat.draft.clear();
                    }
                }
            });
        chat.open = open && visit.is_none();
        if let Some((line, beat)) = visit {
            self.timeline.cancel_gesture();
            self.visit(line, beat);
        }
    }
}

impl Message {
    fn label(&self) -> String {
        let pos = self.post.pin.map_or_else(String::new, |(line, beat)| {
            format!(" [L{line} · {beat:.3}]")
        });
        format!("{}{}  {}", self.name, pos, self.post.text)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{join, room, until};
    use super::*;

    #[test]
    fn chat_badge_fits_the_touch_target_even_for_a_full_log() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::definitions());
        let target = egui::Rect::from_min_size(egui::pos2(10., 10.), egui::vec2(42., 34.));
        for count in [0, 1, 25, 100] {
            let frame = crate::gui::run_headless(ctx.clone(), Default::default(), |ctx| {
                paint_chat_icon(&ctx.debug_painter(), target, count, false);
            });
            let mut labels = vec![];
            for shape in &frame.shapes {
                assert!(target.contains_rect(shape.shape.visual_bounding_rect()));
                if let egui::Shape::Text(t) = &shape.shape {
                    labels.push(t.galley.job.text.as_str());
                }
            }
            if count == 0 {
                assert!(labels.is_empty());
            } else {
                assert_eq!(labels, [count.to_string()]);
            }
        }
    }

    #[test]
    fn open_chat_keeps_manual_scroll_and_allows_editor_input() {
        let (mut host, _) = room();
        host.multiplayer.open = false;
        host.multiplayer.chat.open = true;
        assert!(!host.modal_open());
        let message = |seq| Message {
            seq,
            sender: 1,
            name: "Player".into(),
            color: [255; 3],
            post: Post {
                text: "Hello".into(),
                pin: None,
            },
        };
        for seq in 1..=60 {
            host.multiplayer
                .session
                .as_ref()
                .unwrap()
                .chat()
                .lock()
                .unwrap()
                .append(message(seq));
        }
        let ctx = Context::default();
        let draw = |app: &mut Workbench| {
            let _ = crate::gui::run_headless(ctx.clone(), Default::default(), |ctx| {
                app.chat_window(ctx)
            });
        };
        draw(&mut host);
        draw(&mut host);
        let (id, max) = host.multiplayer.chat.bottom.unwrap();
        assert!(max > 100.);
        let mut state = crate::scroll::Position::load(&ctx, id).unwrap();
        state.offset.y = 25.;
        state.store(&ctx, id);
        draw(&mut host);
        host.multiplayer
            .session
            .as_ref()
            .unwrap()
            .chat()
            .lock()
            .unwrap()
            .append(message(61));
        draw(&mut host);
        assert_eq!(
            crate::scroll::Position::load(&ctx, id).unwrap().offset.y,
            25.
        );
    }

    #[test]
    fn guest_ping_is_echoed_once_with_host_assigned_identity() {
        let (mut host, invite) = room();
        let mut guest = join("Guest", &invite);
        until(&mut [&mut host, &mut guest], |apps| {
            apps[1].multiplayer.synced.is_some()
        });
        guest
            .multiplayer
            .session
            .as_ref()
            .unwrap()
            .chat()
            .lock()
            .unwrap()
            .outgoing
            .push_back(Post {
                text: "Test".into(),
                pin: Some((0, 42.5)),
            });
        until(&mut [&mut host, &mut guest], |apps| {
            apps[1]
                .multiplayer
                .session
                .as_ref()
                .unwrap()
                .chat()
                .lock()
                .unwrap()
                .last()
                == 1
        });
        for app in [guest, host] {
            let log = app
                .multiplayer
                .session
                .as_ref()
                .unwrap()
                .chat()
                .lock()
                .unwrap();
            let message = &log.entries[0].1;
            assert_eq!(message.name, "Guest");
            assert_ne!(message.sender, 0);
            assert_eq!(message.post.pin, Some((0, 42.5)));
        }
    }
}
