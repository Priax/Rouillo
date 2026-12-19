//! The window over every screen that tells how an action went, or asks before logging out.

use aero::input::KeyCode;
use aero::math::vec2;
use aero::ui::Ui;

use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::{modal_frame, panel_button, Sheet};
use crate::ui::{faces, Face, Gui, Rect};

const MODAL: Rect = Rect::new(480.0 - 280.0, 270.0 - 110.0, 560.0, 220.0);
const PAD: f32 = 26.0;
const BUTTON_H: f32 = 44.0;

pub enum Dialog {
    /// What an action came to, under `title`: done, or why it failed.
    Result { title: &'static str, text: String, ok: bool },
    /// Asks whether to log out, from the main menu.
    Logout,
}

impl Dialog {
    pub fn done(title: &'static str, text: impl Into<String>) -> Self {
        Self::Result { title, text: text.into(), ok: true }
    }

    pub fn failed(title: &'static str, text: impl Into<String>) -> Self {
        Self::Result { title, text: text.into(), ok: false }
    }

    const fn title(&self) -> &str {
        match self {
            Self::Result { title, .. } => title,
            Self::Logout => "Déconnexion",
        }
    }

    /// The buttons, left to right, the last the main one.
    const fn buttons(&self) -> &'static [(&'static str, f32, Answer)] {
        match self {
            Self::Result { .. } => &[("OK", 130.0, Answer::Close)],
            Self::Logout => &[("Rester sur le menu", 230.0, Answer::Close), ("Se déconnecter", 200.0, Answer::Logout)],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    Close,
    Logout,
}

/// Escape closes the window, Enter takes its main button.
pub fn update(tick: &Tick, dialog: &Dialog) -> Option<Answer> {
    if tick.back() {
        return Some(Answer::Close);
    }
    let enter = tick.pressed(KeyCode::Enter) || tick.pressed(KeyCode::NumpadEnter);
    enter.then(|| dialog.buttons().last().map_or(Answer::Close, |b| b.2))
}

/// Shows the window over the screen; returns the button clicked. Its main button takes the focus, which a text field
/// under it would otherwise keep, with Enter.
pub fn show(ui: &mut Ui<'_>, gui: &Gui, dialog: &Dialog) -> Option<Answer> {
    let sheet = Sheet::new(gui.stage.view(), 1e6);
    ui.modal(|ui| ui.scope("dialog", |ui| draw(ui, &sheet, dialog)))
}

fn draw(ui: &mut Ui<'_>, sheet: &Sheet, dialog: &Dialog) -> Option<Answer> {
    ui.draw.push_transform(sheet.transform());
    let mut answer = modal_frame(ui, sheet, MODAL, dialog.title()).then_some(Answer::Close);
    let (text, color) = match dialog {
        Dialog::Result { text, ok, .. } => (text.as_str(), if *ok { paper::INK } else { paper::DANGER }),
        Dialog::Logout => ("Êtes-vous sûr de vouloir vous déconnecter ?", paper::INK),
    };
    let style = faces().style(Face::Text, 21.0).line_height(28.0 / 21.0).max_width(MODAL.w() - 2.0 * PAD);
    let laid = ui.cx.fonts.layout(text, &style);
    ui.draw.text_colored(&mut ui.cx.fonts, &laid, vec2(MODAL.x() + PAD, MODAL.y() + 76.0), color);

    let buttons = dialog.buttons();
    let mut right = MODAL.right() - PAD;
    let top = MODAL.bottom() - PAD - BUTTON_H;
    for (k, &(label, w, button)) in buttons.iter().enumerate().rev() {
        let rect = Rect::new(right - w, top, w, BUTTON_H);
        if panel_button(ui, label, rect, label, (k + 1 == buttons.len(), true)) {
            answer = Some(button);
        }
        right = rect.x() - 12.0;
    }
    let focused = ui.focus().id();
    if !buttons.iter().any(|b| focused == Some(ui.id(b.0))) {
        if let Some(main) = buttons.last() {
            let main = ui.id(main.0);
            ui.focus().set(main);
        }
    }
    ui.draw.pop_transform();
    answer
}
