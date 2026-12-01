use shared::cpu::{Difficulty, Style};
use shared::ClientMessage;

use crate::rooms::{team_look, team_options};
use crate::theme;
use crate::tick::Tick;
use crate::ui::widgets::Pick;
use crate::ui::{self, widgets, Gui, Modal, Rect, View};

const CARD_W: f32 = 520.0;
const REMOVE_W: f32 = 240.0;
const REMOVE_H: f32 = 48.0;
const TILES: usize = 3;

/// A lobby seat a CPU plays, as its host may change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuSeat {
    /// From 1, as the server counts seats.
    pub slot: u8,
    pub difficulty: Difficulty,
    pub style: Style,
    pub team: Option<u8>,
}

pub enum Action {
    Close,
    Send(ClientMessage),
}

fn modal(view: View) -> Modal {
    let h = 70.0 + TILES as f32 * ui::TILE_H + REMOVE_H + 40.0;
    Modal { card: view.rect().centered(CARD_W, h) }
}

fn tile(modal: Modal, i: usize) -> Rect {
    modal.body().nth_row(i, ui::TILE_H, 0.0)
}

fn remove_button(modal: Modal) -> Rect {
    modal.body().bottom_strip(REMOVE_H).centered(REMOVE_W, REMOVE_H)
}

impl CpuSeat {
    fn label(i: usize) -> &'static str {
        ["Difficulté", "Personnage", "Équipe"][i]
    }

    /// Tile `i`'s value: its place among those it can take, and how many there are. Each goes round.
    fn place(self, i: usize) -> (usize, usize) {
        let teams = team_options();
        let at = |found: Option<usize>| found.unwrap_or(0);
        match i {
            0 => (at(Difficulty::ALL.iter().position(|&d| d == self.difficulty)), Difficulty::ALL.len()),
            1 => (at(Style::ALL.iter().position(|&s| s == self.style)), Style::ALL.len()),
            _ => (at(teams.iter().position(|&t| t == self.team)), teams.len()),
        }
    }

    /// The seat with tile `i` at place `k` of [`CpuSeat::place`].
    fn with(self, i: usize, k: usize) -> Self {
        match i {
            0 => Self { difficulty: Difficulty::ALL[k], ..self },
            1 => Self { style: Style::ALL[k], ..self },
            _ => Self { team: team_options()[k], ..self },
        }
    }

    /// Tile `i`'s text.
    fn value(self, i: usize, pal: &theme::Palette) -> &'static str {
        match i {
            0 => self.difficulty.label(),
            1 => self.style.character(),
            _ => team_look(self.team, pal).0,
        }
    }

    const fn message(self) -> ClientMessage {
        ClientMessage::SetCpu { slot: self.slot, difficulty: self.difficulty, style: self.style, team: self.team }
    }
}

/// Escape closes the editor; its clicks are in [`show`].
pub fn update_keys(tick: &Tick) -> Option<Action> {
    tick.back().then_some(Action::Close)
}

/// The editor of a CPU's seat, and what its buttons ask.
pub fn show(ui: &mut aero::ui::Ui<'_>, gui: &mut Gui, seat: CpuSeat) -> Option<Action> {
    let modal = modal(gui.stage.view());
    let (action, dismissed) = widgets::modal(ui, gui, (modal, "CPU"), |ui, gui| {
        let pal = gui.stage.palette();
        let mut action = None;
        for i in 0..TILES {
            let (at, count) = seat.place(i);
            let text = |k: usize| seat.with(i, k).value(i, &pal).to_owned();
            let pick = Pick { at, count, text: &text, wrap: true };
            let picked = widgets::stepper_tile(ui, gui, ("cpu", i), tile(modal, i), (CpuSeat::label(i), pick), true);
            if let Some(k) = picked {
                action = Some(Action::Send(seat.with(i, k).message()));
            }
        }
        if widgets::button(ui, "remove cpu", remove_button(modal), "Retirer", true) {
            action = Some(Action::Send(ClientMessage::RemoveCpu { slot: seat.slot }));
        }
        action
    });
    if dismissed {
        Some(Action::Close)
    } else {
        action
    }
}
