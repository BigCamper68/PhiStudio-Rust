use egui::{Event, Key};

pub(crate) enum KeyboardEdit {
    Text(String),
    Compose(String),
    Finish,
    Delete { before: i32, after: i32 },
    Submit,
}

#[derive(Default)]
pub(super) struct Composition {
    word: Option<String>,
}

impl Composition {
    // egui already displays the preedit. A late finish after a tap must not
    // reinsert it at the new caret or in another field.
    pub(super) fn reset(&mut self) {
        self.word = None;
    }

    pub(super) fn apply(&mut self, edit: KeyboardEdit, mut emit: impl FnMut(Event)) {
        match edit {
            KeyboardEdit::Compose(mut text) => {
                text.retain(|ch| !ch.is_control());
                if text.is_empty() {
                    if self.word.take().is_some() {
                        emit(Event::Ime(egui::ImeEvent::Commit(text)));
                    }
                } else {
                    self.word = Some(text.clone());
                    emit(Event::Ime(egui::ImeEvent::Preedit {
                        text,
                        active_range_chars: None,
                    }));
                }
            }
            KeyboardEdit::Text(mut text) => {
                text.retain(|ch| !ch.is_control());
                if self.word.take().is_some() {
                    emit(Event::Ime(egui::ImeEvent::Commit(text)));
                } else if !text.is_empty() {
                    emit(Event::Text(text));
                }
            }
            KeyboardEdit::Finish => {
                if let Some(word) = self.word.take() {
                    emit(Event::Ime(egui::ImeEvent::Commit(word)));
                }
            }
            KeyboardEdit::Delete { before, after } => {
                for (key, count) in [(Key::Backspace, before), (Key::Delete, after)] {
                    for _ in 0..count {
                        emit_key(key, &mut emit);
                    }
                }
            }
            KeyboardEdit::Submit => emit_key(Key::Enter, &mut emit),
        }
    }
}

fn emit_key(key: Key, emit: &mut impl FnMut(Event)) {
    for pressed in [true, false] {
        emit(Event::Key {
            physical_key: None,
            key,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Composition, KeyboardEdit::*};

    #[test]
    fn chart_text_field_replaces_preedit_and_accepts_direct_text() {
        let ctx = egui::Context::default();
        let mut composition = Composition::default();
        let mut value = String::new();
        let mut frame = |edits: Vec<_>, expected: &str| {
            let mut input = egui::RawInput::default();
            for edit in edits {
                composition.apply(edit, |event| input.events.push(event));
            }
            let _ = crate::gui::run_headless(ctx.clone(), input, |ctx| {
                ctx.root_ui(|root| {
                    egui::CentralPanel::default_margins().show(root, |ui| {
                        let field = crate::form::text_field(ui, &mut value);
                        ui.add(field).request_focus();
                    })
                });
            });
            assert_eq!(value, expected);
        };
        frame(vec![], "");
        frame(vec![Compose("F".into())], "F");
        frame(vec![Compose("Fi".into()), Compose("Fis".into())], "Fis");
        frame(vec![Text("Fish".into()), Finish, Text("!".into())], "Fish!");
        frame(
            vec![Compose("音".into()), Compose("音楽".into())],
            "Fish!音楽",
        );
        frame(vec![Finish, Finish, Text("🎵".into())], "Fish!音楽🎵");
        frame(
            vec![Compose("x".into()), Compose(String::new())],
            "Fish!音楽🎵",
        );
        frame(
            vec![
                Delete {
                    before: 1,
                    after: 0,
                },
                Text(" A\n".into()),
                Submit,
            ],
            "Fish!音楽 A",
        );
    }

    #[test]
    fn late_finish_cannot_copy_a_word_to_another_field() {
        let mut composition = Composition::default();
        composition.apply(Compose("Fish".into()), |_| {});
        composition.reset();
        let mut events = Vec::new();
        for edit in [Finish, Text("Artist".into())] {
            composition.apply(edit, |event| events.push(event));
        }
        assert_eq!(events, vec![egui::Event::Text("Artist".into())]);
    }
}
