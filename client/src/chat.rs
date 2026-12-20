use std::collections::VecDeque;

use aero::ui::Sense;
use shared::MAX_CHAT_CHARS;

use crate::connection::now_secs;
use crate::theme;
use crate::theme::Palette;
use crate::ui::{paper, widgets, Face, Gui, Rect, Typeset};

const KEPT: usize = 50;
const LINE_H: f32 = 20.0;
const INPUT_H: f32 = 40.0;
const PAD: f32 = 12.0;
const FADE_AFTER: f64 = 8.0;
const FADE_FOR: f64 = 2.0;

struct Line {
    /// Its number since the chat opened, which keeps its selection while older lines go.
    number: u64,
    /// The sender's name, a colon and a space, then the message.
    text: String,
    /// The length of the sender's part of `text`.
    name_len: usize,
    spectator: bool,
    at: f64,
}

#[derive(Default)]
pub struct Chat {
    lines: VecDeque<Line>,
    pushed: u64,
    pub input: String,
    /// In a game, whether the field is open, with the keyboard.
    pub open: bool,
    /// The field takes the keyboard, or lets go of it, at its next frame.
    focus: Option<bool>,
}

const FIELD: &str = "chat";
const KEYS: &str = "Entrée pour envoyer, Échap pour fermer";

impl Chat {
    pub fn push(&mut self, from: &str, text: &str, spectator: bool) {
        if self.lines.len() == KEPT {
            self.lines.pop_front();
        }
        self.pushed += 1;
        let text = format!("{from}: {text}");
        let line = Line { number: self.pushed, text, name_len: from.len() + 2, spectator, at: now_secs() };
        self.lines.push_back(line);
    }

    /// The field takes the keyboard at its next frame.
    pub const fn take_keyboard(&mut self) {
        self.focus = Some(true);
    }

    /// The field lets go of the keyboard at its next frame.
    pub const fn release_keyboard(&mut self) {
        self.focus = Some(false);
    }

    /// The field; returns the message Enter sends.
    fn show_field(&mut self, ui: &mut aero::ui::Ui<'_>, area: Rect, placeholder: &str) -> Option<String> {
        match self.focus.take() {
            Some(true) => widgets::focus_field(ui, FIELD),
            Some(false) if focused_on_field(ui) => ui.focus().clear(),
            _ => {}
        }
        let field = widgets::field().label("Message").placeholder(placeholder).max_chars(MAX_CHAT_CHARS);
        if !crate::ui::paper::field(ui, FIELD, input_rect(area), field, &mut self.input).submitted {
            return None;
        }
        let text = self.input.trim().to_owned();
        self.input.clear();
        (!text.is_empty()).then_some(text)
    }

    fn draw_lines(&self, ui: &mut aero::ui::Ui<'_>, pal: &Palette, area: Rect, fade: bool) {
        let now = now_secs();

        let mut y = area.y() + area.h() - INPUT_H - PAD - LINE_H / 2.0;
        for line in self.lines.iter().rev() {
            let alpha = if fade {
                let left = FADE_AFTER + FADE_FOR - (now - line.at);
                if left > FADE_FOR {
                    crate::ui::redraw_after(ui.cx, left - FADE_FOR);
                } else if left > 0.0 {
                    ui.cx.request_redraw();
                }
                (left / FADE_FOR).clamp(0.0, 1.0) as f32
            } else {
                1.0
            };
            if alpha <= 0.0 {
                break;
            }
            let color = if line.spectator { pal.text_dim } else { pal.text };
            let rows = ui.cx.fonts.wrap(Face::Text, &line.text, theme::size::SMALL, area.w() - 2.0 * PAD);

            for row in rows.iter().rev() {
                if y < area.y() + PAD {
                    return;
                }
                ui.cx
                    .fonts
                    .write(ui.draw, Face::Text, row)
                    .left(area.x() + PAD, y)
                    .size(theme::size::SMALL)
                    .color(color.with_alpha(alpha));
                y -= LINE_H;
            }
        }
    }

    /// The lobby's chat in the new look, in `area`
    /// Returns the message to send.
    pub fn show_paper(&mut self, ui: &mut aero::ui::Ui<'_>, area: Rect) -> Option<String> {
        const SIZE: f32 = 18.0;
        let field_rect = area.bottom_strip(INPUT_H);
        let mut bottom = field_rect.y() - 8.0;
        for line in self.lines.iter().rev() {
            let color = if line.spectator { theme::paper::INK_3 } else { theme::paper::INK };
            // The name is drawn apart so that a selection copies only the message.
            let (name, message) = line.text.split_at(line.name_len);
            let indent = ui.cx.fonts.width(Face::Text, name, SIZE);
            let style = paper::reading(SIZE, LINE_H, area.w(), color).indent(indent);
            let height = ui.text().measure(message, &style).y;
            if bottom - height < area.y() {
                break;
            }
            bottom -= height;
            ui.cx.fonts.write(ui.draw, Face::Text, name).left(area.x(), bottom + LINE_H / 2.0).size(SIZE).color(color);
            let rect = Rect::new(area.x(), bottom, area.w(), height);
            paper::read_only(ui, ("chat line", line.number), rect, style, message);
        }
        match self.focus.take() {
            Some(true) => widgets::focus_field(ui, FIELD),
            Some(false) if focused_on_field(ui) => ui.focus().clear(),
            _ => {}
        }
        let field = widgets::field().label("Message").placeholder("Écrire un message…").max_chars(MAX_CHAT_CHARS);
        if !crate::ui::paper::field(ui, FIELD, field_rect, field, &mut self.input).submitted {
            return None;
        }
        let text = self.input.trim().to_owned();
        self.input.clear();
        (!text.is_empty()).then_some(text)
    }

    /// The in-game chat: recent messages that fade, and the field once open; a click on it opens it.
    /// Returns the message to send.
    pub fn show_overlay(
        &mut self,
        ui: &mut aero::ui::Ui<'_>,
        gui: &mut Gui,
        area: Rect,
        hint: Option<&str>,
    ) -> Option<String> {
        // The game is on paper: its chat is in ink.
        let mut pal = gui.stage.palette();
        (pal.text, pal.text_dim, pal.text_muted) = (theme::paper::INK, theme::paper::INK_2, theme::paper::INK_3);
        if !self.open {
            if focused_on_field(ui) {
                ui.focus().clear();
            }
            self.draw_lines(ui, &pal, area, true);
            if let Some(hint) = hint {
                ui.cx
                    .fonts
                    .write(ui.draw, Face::Text, hint)
                    .left(area.x() + PAD, area.y() + area.h() - INPUT_H / 2.0 - PAD / 2.0)
                    .size(theme::size::SMALL)
                    .color(pal.text_muted);
                if ui.interact(ui.id("chat area"), area, Sense::CLICK).clicked {
                    self.open = true;
                    self.take_keyboard();
                }
            }
            return None;
        }
        crate::ui::paper::panel(ui.draw, area);
        // In a narrow chat, as among the small boards of a big room, the keys go above the field, on lines of
        // their own: in it, they would be cut off.
        let fits = widgets::fits_field(&mut ui.cx.fonts, input_rect(area), KEYS);
        let keys = if fits {
            Vec::new()
        } else {
            ui.cx.fonts.wrap(Face::Text, KEYS, theme::size::SMALL, area.w() - 2.0 * PAD)
        };
        let above = keys.len() as f32 * LINE_H;
        let mut y = area.y() + area.h() - INPUT_H - PAD - LINE_H / 2.0 - above;
        self.draw_lines(ui, &pal, Rect::new(area.x(), area.y(), area.w(), area.h() - above), false);
        for row in keys {
            y += LINE_H;
            ui.cx
                .fonts
                .write(ui.draw, Face::Text, row)
                .left(area.x() + PAD, y)
                .size(theme::size::SMALL)
                .color(pal.text_dim);
        }
        let said = self.show_field(ui, area, if fits { KEYS } else { "Message…" });
        if said.is_some() {
            self.open = false;
            ui.focus().clear();
        }
        said
    }
}

fn input_rect(area: Rect) -> Rect {
    area.inset([0.0, PAD / 2.0, PAD / 2.0, PAD / 2.0]).bottom_strip(INPUT_H)
}

/// Returns `true` if the chat's field has the focus.
fn focused_on_field(ui: &mut aero::ui::Ui<'_>) -> bool {
    let field = ui.id(FIELD);
    ui.focus().is(field)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_history_keeps_the_latest_messages() {
        let mut chat = Chat::default();
        for i in 0..KEPT + 5 {
            chat.push("a", &i.to_string(), false);
        }
        assert_eq!(chat.lines.len(), KEPT);
        assert_eq!(chat.lines.front().map(|l| l.text.as_str()), Some("a: 5"));
    }
}
