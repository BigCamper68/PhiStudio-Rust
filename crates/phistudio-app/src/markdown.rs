//! Parse Markdown on a worker. Resolve fonts and colors with the current UI theme.
use egui::{RichText, TextStyle, Ui};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct Document(Vec<Block>);

#[derive(Default)]
struct Block {
    depth: usize,
    marker: String,
    quote: bool,
    heading: Option<HeadingLevel>,
    rule: bool,
    spans: Vec<Span>,
}

struct Span {
    text: String,
    style: Style,
}

#[derive(Clone, Default, PartialEq)]
struct Style {
    strong: usize,
    emphasis: usize,
    strike: usize,
    code: bool,
    link: Option<Arc<str>>,
}

fn web_link(destination: &str) -> Option<Arc<str>> {
    let url = reqwest::Url::parse(destination).ok()?;
    (matches!(url.scheme(), "https" | "http")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| Arc::from(url.as_str()))
}

impl Span {
    fn show(&self, ui: &mut Ui, block: &Block, size: f32) {
        let style = &self.style;
        let mut text = RichText::new(&self.text).size(size);
        if style.strong > 0 {
            text = text.strong().color(crate::theme::accent());
        } else if block.heading.is_some() {
            text = text.strong();
        } else if block.quote {
            text = text.color(crate::theme::muted());
        }
        if style.emphasis > 0 {
            text = text.italics();
        }
        if style.strike > 0 {
            text = text.strikethrough();
        }
        if style.code {
            text = text.code().monospace();
        }
        if let Some(link) = &style.link {
            ui.hyperlink_to(text.underline(), link.as_ref());
        } else if (style.strong > 0 || block.heading.is_some()) && !style.code {
            // The editor's regular font has no bold face. Thicken the same glyphs
            // without changing line breaks or the baseline of adjacent text.
            let (pos, label, response) = egui::Label::new(text).layout_in_ui(ui);
            if ui.is_rect_visible(response.rect) {
                let offset = egui::vec2(1. / ui.ctx().pixels_per_point(), 0.);
                let color = if style.strong > 0 {
                    crate::theme::accent()
                } else {
                    ui.visuals().strong_text_color()
                };
                ui.painter().galley_with_override_text_color(
                    pos + offset,
                    label.clone(),
                    color.gamma_multiply(0.55),
                );
                ui.painter().galley(pos, label, egui::Color32::WHITE);
            }
        } else {
            ui.label(text);
        }
    }
}

impl Block {
    fn append(&mut self, text: &str, style: &Style) {
        if let Some(last) = self.spans.last_mut()
            && last.style == *style
        {
            last.text.push_str(text);
        } else {
            self.spans.push(Span {
                text: text.into(),
                style: style.clone(),
            });
        }
    }
}

impl Document {
    pub(super) fn parse(body: &str) -> Self {
        let mut document = Self::default();
        let mut block = Block::default();
        let mut style = Style::default();
        let mut lists = Vec::new();
        let mut quotes = 0;
        let options =
            Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES;
        for event in Parser::new_ext(body, options) {
            match event {
                Event::Start(Tag::Heading { level, .. }) => block.heading = Some(level),
                Event::Start(Tag::List(start)) => {
                    document.flush(&mut block, lists.len(), quotes);
                    lists.push(start);
                }
                Event::Start(Tag::Item) => {
                    block.marker = if let Some(Some(n)) = lists.last_mut() {
                        let marker = format!("{n}.");
                        *n += 1;
                        marker
                    } else {
                        "•".into()
                    };
                }
                Event::TaskListMarker(done) => block.marker = if done { "☑" } else { "☐" }.into(),
                Event::Start(Tag::BlockQuote(_)) => {
                    document.flush(&mut block, lists.len(), quotes);
                    quotes += 1;
                }
                Event::Start(Tag::Strong | Tag::TableHead) => style.strong += 1,
                Event::Start(Tag::Emphasis) => style.emphasis += 1,
                Event::Start(Tag::Strikethrough) => style.strike += 1,
                Event::Start(Tag::CodeBlock(_)) => {
                    if !block.spans.is_empty() {
                        document.flush(&mut block, lists.len(), quotes);
                    }
                    style.code = true;
                }
                Event::Start(Tag::Link { dest_url, .. }) => style.link = web_link(&dest_url),
                Event::Start(Tag::TableCell) if !block.spans.is_empty() => {
                    block.append("  │  ", &style)
                }
                Event::Text(text) => block.append(&text, &style),
                Event::Code(code) => block.append(
                    &code,
                    &Style {
                        code: true,
                        ..style.clone()
                    },
                ),
                Event::SoftBreak | Event::HardBreak => block.append("\n", &style),
                Event::Rule => {
                    document.flush(&mut block, lists.len(), quotes);
                    document.0.push(Block {
                        rule: true,
                        ..Default::default()
                    });
                }
                Event::End(TagEnd::Strong) => style.strong -= 1,
                Event::End(TagEnd::Emphasis) => style.emphasis -= 1,
                Event::End(TagEnd::Strikethrough) => style.strike -= 1,
                Event::End(TagEnd::Link) => style.link = None,
                Event::End(TagEnd::List(_)) => {
                    lists.pop();
                }
                Event::End(TagEnd::BlockQuote(_)) => quotes -= 1,
                Event::End(TagEnd::CodeBlock) => {
                    if let Some(span) = block.spans.last_mut()
                        && span.text.ends_with('\n')
                    {
                        span.text.pop();
                    }
                    style.code = false;
                    document.flush(&mut block, lists.len(), quotes);
                }
                Event::End(TagEnd::TableHead) => {
                    style.strong -= 1;
                    document.flush(&mut block, lists.len(), quotes);
                }
                Event::End(
                    TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::TableRow,
                ) => document.flush(&mut block, lists.len(), quotes),
                // Ignore raw HTML and image destinations. Image alt text arrives as text events.
                _ => {}
            }
        }
        document.flush(&mut block, 0, 0);
        document
    }

    fn flush(&mut self, block: &mut Block, depth: usize, quotes: usize) {
        let mut block = std::mem::take(block);
        if !block.spans.is_empty() {
            block.depth = depth;
            block.quote = quotes > 0;
            self.0.push(block);
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn show(&self, ui: &mut Ui) {
        let body = TextStyle::Body.resolve(ui.style()).size;
        let heading = TextStyle::Heading.resolve(ui.style()).size;
        for block in &self.0 {
            if block.rule {
                ui.separator();
                continue;
            }
            let size = match block.heading {
                Some(HeadingLevel::H1) => heading + 3.,
                Some(HeadingLevel::H2) => heading + 1.,
                Some(_) => heading,
                None => body,
            };
            if block.heading.is_some() {
                ui.add_space(4.);
            }
            ui.horizontal_top(|ui| {
                ui.spacing_mut().interact_size.y = 0.;
                let indent = block.depth.saturating_sub(1).min(4) as f32 * body;
                ui.add_space(indent.min(ui.available_width() * 0.25));
                if block.quote {
                    ui.label(RichText::new("┃").color(crate::theme::accent()));
                }
                if !block.marker.is_empty() {
                    ui.label(RichText::new(&block.marker).color(crate::theme::accent()));
                }
                // Reserve one glyph for monospace text that breaks inside a long word.
                if block.spans.iter().any(|span| span.style.code) {
                    ui.set_max_width((ui.available_width() - size).max(1.));
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    for span in &block.spans {
                        span.show(ui, block, size);
                    }
                });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_lists_preserve_inline_styles_nesting_and_literal_code() {
        let doc = Document::parse(
            "## Editing\r\n\r\n3. Try **Tools → *Motion*** and ~~old~~ `**raw**`.\r\n   - Nested\r\n4. Done\r\n\r\n> Note\r\n\r\n```txt\r\n# literal\r\n```",
        );
        let blocks = &doc.0;
        assert_eq!(blocks[0].heading, Some(HeadingLevel::H2));
        assert_eq!(blocks[1].marker, "3.");
        let find = |name| blocks[1].spans.iter().find(|s| s.text == name).unwrap();
        assert_eq!(find("Tools → ").style.strong, 1);
        assert_eq!(find("Motion").style.emphasis, 1);
        assert_eq!(find("Motion").style.strong, 1);
        assert_eq!(find("old").style.strike, 1);
        assert!(find("**raw**").style.code);
        assert_eq!(blocks[2].depth, 2);
        assert_eq!(blocks[3].marker, "4.");
        assert!(blocks[4].quote);
        assert_eq!(blocks[5].spans[0].text, "# literal");
        assert!(blocks[5].spans[0].style.code);
    }

    #[test]
    fn only_web_links_are_interactive_and_images_keep_their_description() {
        let doc = Document::parse(
            "[help](https://example.org/help) [bad](javascript:alert) [local](file:///a) ![cover](https://example.org/a.png)\n\n<script>hidden</script>",
        );
        let spans = &doc.0[0].spans;
        assert_eq!(
            spans[0].style.link.as_deref(),
            Some("https://example.org/help")
        );
        assert!(spans[1..].iter().all(|span| span.style.link.is_none()));
        assert_eq!(
            spans.iter().map(|s| s.text.as_str()).collect::<String>(),
            "help bad local cover"
        );
        assert_eq!(doc.0.len(), 1);
    }

    #[test]
    fn formatted_text_wraps_inside_a_phone_panel() {
        let doc = Document::parse(&format!(
            "- **Audio Guide** and *Preview* with [more information](https://example.org)\n  - `{}`",
            "LongName".repeat(12)
        ));
        let ctx = egui::Context::default();
        ctx.set_global_style(crate::theme::style());
        let _ = crate::gui::run_headless(
            ctx.clone(),
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(260., 500.),
                )),
                ..Default::default()
            },
            |ctx| {
                ctx.root_ui(|root| {
                    egui::CentralPanel::default_margins().show(root, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        let width = ui.available_width();
                        doc.show(ui);
                        assert!(ui.min_rect().width() <= width + 1.);
                    })
                });
            },
        );
    }
}
