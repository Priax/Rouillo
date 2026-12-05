use aero::input::KeyCode;
use aero::math::Vec2;
use aero::ui::Ui;

use crate::controls::{Action, Bindings, KeyBinding, RESERVED};
use crate::pads::{Pad, Pads};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::panel_button;
use crate::ui::{Face, Rect, Typeset};

/// A row and a cell of the grid, in the kit's units.
const ROW_H: f32 = 31.0;
const CELL_W: f32 = 160.0;
const CELL_H: f32 = 28.0;
const LABEL: f32 = 17.0;
const RELABEL_FRAMES: u8 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Key(usize),
    Pad,
}

#[derive(Default)]
pub struct BindingsPanel {
    capture: Option<(Action, Slot)>,
    relabel: Option<(Action, usize, KeyCode, u8)>,
    typed: Option<char>,
}

impl BindingsPanel {
    pub fn capturing(&self) -> bool {
        self.capture.is_some()
    }

    /// Called with each character typed on the settings screen.
    pub fn type_char(&mut self, c: char) {
        if !c.is_whitespace() && !c.is_control() {
            self.typed = Some(c);
        }
    }

    /// What the keys and the gamepad do while a binding waits for one; its clicks are in [`BindingsPanel::show`].
    /// Returns whether the bindings changed and must be saved.
    pub fn update(&mut self, tick: &Tick, pads: &Pads, bindings: &mut Bindings) -> bool {
        let typed = self.typed.take();
        let mut changed = self.apply_label(typed, bindings);
        let erase = tick.pressed(KeyCode::Backspace) || tick.pressed(KeyCode::Delete);

        match self.capture {
            Some(_) if tick.back() => self.capture = None,
            Some((action, slot)) => {
                match slot {
                    Slot::Key(i) if erase => bindings.set_key(action, i, None),
                    Slot::Pad if erase => bindings.set_pad(action, None),
                    Slot::Key(i) => match tick.input.pressed_keys().find(|k| !RESERVED.contains(k)) {
                        Some(code) => {
                            bindings.set_key(action, i, Some(KeyBinding::new(code)));
                            self.relabel = Some((action, i, code, RELABEL_FRAMES));
                            self.apply_label(typed, bindings);
                        }
                        None => return changed,
                    },
                    Slot::Pad => match pads.any_pressed() {
                        Some(pad) => bindings.set_pad(action, Some(pad)),
                        None => return changed,
                    },
                }
                self.capture = None;
                changed = true;
            }
            None => {}
        }

        changed
    }

    fn apply_label(&mut self, typed: Option<char>, bindings: &mut Bindings) -> bool {
        let Some((action, slot, code, left)) = self.relabel else {
            return false;
        };

        if let Some(c) = typed {
            bindings.relabel(action, slot, code, &c.to_uppercase().to_string());
            self.relabel = None;
            return true;
        }

        self.relabel = left.checked_sub(1).map(|left| (action, slot, code, left));
        false
    }

    /// Draws the bindings in `panel`, one row per action, the columns the device in use needs: the two keys, or the
    /// gamepad's button when `pad`. A cell clicked waits for a key or a button, which [`BindingsPanel::update`] takes.
    /// What to press then is written on the line through `note_at`.
    pub fn show(&mut self, ui: &mut Ui<'_>, panel: Rect, bindings: &Bindings, (pad, note_at): (bool, Vec2)) {
        let slots: &[(Slot, &str)] =
            if pad { &[(Slot::Pad, "Manette")] } else { &[(Slot::Key(0), "Touche 1"), (Slot::Key(1), "Touche 2")] };
        // The names and the cells together, in the middle of the panel.
        let fonts = &mut ui.cx.fonts;
        let names = Action::ALL.into_iter().map(|a| fonts.width(Face::Text, a.label(), LABEL)).fold(0.0, f32::max);
        let cells = slots.len() as f32 * (CELL_W + 10.0) - 10.0;
        let middle = panel.center().x - (names + 20.0 + cells) / 2.0 + names + 10.0;
        let head_y = panel.y() + 24.0;
        let cell_x = |col: usize| middle + 10.0 + col as f32 * (CELL_W + 10.0);
        for (col, (_, heading)) in slots.iter().enumerate() {
            let x = cell_x(col) + CELL_W / 2.0;
            ui.cx.fonts.write(ui.draw, Face::Rounded, heading).center(x, head_y).size(16.0).color(paper::INK_2);
        }

        let mut clicked = None;
        for (row, action) in Action::ALL.into_iter().enumerate() {
            let y = head_y + 34.0 + row as f32 * ROW_H;
            let fonts = &mut ui.cx.fonts;
            fonts.write(ui.draw, Face::Text, action.label()).right(middle - 10.0, y).size(LABEL).color(paper::INK);
            for (col, &(slot, _)) in slots.iter().enumerate() {
                let rect = Rect::new(cell_x(col), y - CELL_H / 2.0, CELL_W, CELL_H);
                let waiting = self.capture == Some((action, slot));
                let name = match slot {
                    _ if waiting => "…".to_owned(),
                    Slot::Key(i) => bindings.key(action, i).map_or_else(|| "-".to_owned(), |k| k.label.clone()),
                    Slot::Pad => bindings.pad(action).map_or("-", Pad::label).to_owned(),
                };
                if panel_button(ui, ("binding", row, col), rect, &name, (waiting, true)) {
                    clicked = Some((action, slot));
                }
            }
        }

        let note = match self.capture {
            Some((_, Slot::Key(_))) => Some("Appuyez sur une touche. Échap annule, Retour arrière efface."),
            Some((_, Slot::Pad)) => Some("Appuyez sur un bouton. Échap annule, Retour arrière efface."),
            None => None,
        };
        if let Some(note) = note {
            ui.cx.fonts.write(ui.draw, Face::Text, note).center(note_at.x, note_at.y).size(15.0).color(paper::INK);
        }

        if let Some(cell) = clicked.filter(|_| !self.capturing()) {
            self.capture = Some(cell);
            // The key that answers must reach the capture, not the button it was asked from.
            ui.blur();
        }
    }
}
