use aero::input::KeyCode;
use shared::cpu::{Difficulty, Style};
use shared::ClientMessage;

use crate::rooms::team_options;
use crate::theme;
use crate::tick::Tick;
use crate::ui::paper::{self, Sheet};
use crate::ui::rows::{self, Value};
use crate::ui::Rect;

/// The kit's modal, in its units, its rows and the button that removes the CPU.
const MODAL: Rect = Rect::new(260.0, 96.0, 440.0, 330.0);
const ROWS_TOP: f32 = 166.0;
const ROW_H: f32 = 50.0;
const REMOVE: Rect = Rect::new(380.0, 350.0, 200.0, 48.0);
const LOOK: rows::Look = rows::Look { label_end: 420.0, value_x: 560.0, arrow_dx: 100.0, cell: 30.0, text: 24.0 };
const TILES: usize = 3;
/// The row of the character, which opens the grid.
const CHARACTER: usize = 1;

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
    /// Open the character grid.
    Pick,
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
    fn value(self, i: usize) -> &'static str {
        match i {
            0 => self.difficulty.label(),
            1 => self.style.character(),
            _ => self.team.and_then(theme::team).map_or("Solo", |(word, _)| word),
        }
    }

    /// The message that steps tile `i` by `dir`, going round.
    fn step(self, i: usize, dir: i32) -> ClientMessage {
        let (at, count) = self.place(i);
        let k = (at as i32 + dir).rem_euclid(count as i32) as usize;
        self.with(i, k).message()
    }

    /// The message that gives the seat `style`.
    pub const fn with_style(self, style: Style) -> ClientMessage {
        Self { style, ..self }.message()
    }

    const fn message(self) -> ClientMessage {
        ClientMessage::SetCpu { slot: self.slot, difficulty: self.difficulty, style: self.style, team: self.team }
    }
}

/// What the keys do to the editor: Escape closes it, Up and Down move the band over `row`, Left and Right step it.
pub fn update_keys(tick: &Tick, seat: CpuSeat, row: &mut usize) -> Option<Action> {
    if tick.back() {
        return Some(Action::Close);
    }
    if tick.pressed(KeyCode::ArrowUp) {
        *row = (*row + TILES - 1) % TILES;
    }
    if tick.pressed(KeyCode::ArrowDown) {
        *row = (*row + 1) % TILES;
    }
    let row = (*row).min(TILES - 1);
    if row == CHARACTER {
        let enter = tick.pressed(KeyCode::Enter) || tick.pressed(KeyCode::Space);
        return enter.then_some(Action::Pick);
    }
    let dir = [(KeyCode::ArrowLeft, -1), (KeyCode::ArrowRight, 1)].into_iter().find(|&(key, _)| tick.pressed(key))?.1;
    Some(Action::Send(seat.step(row, dir)))
}

/// The editor as the kit's modal over `sheet`, in its units, and what its buttons ask.
pub fn show(ui: &mut aero::ui::Ui<'_>, sheet: &Sheet, seat: CpuSeat, row: &mut usize) -> Option<Action> {
    ui.modal(|ui| {
        let mut action = paper::modal_frame(ui, sheet, MODAL, "CPU").then_some(Action::Close);
        for i in 0..TILES {
            let rect = Rect::new(MODAL.x() + 10.0, ROWS_TOP + i as f32 * ROW_H, MODAL.w() - 20.0, ROW_H);
            // The character is picked on the grid of portraits.
            let value = if i == CHARACTER { Value::Opens(seat.value(i)) } else { Value::Text(seat.value(i)) };
            let response = rows::row(ui, ("cpu", i), (rect, LOOK), (CpuSeat::label(i), value), (*row == i, true));
            if response.entered {
                *row = i;
            }
            match response.step {
                Some(_) if i == CHARACTER => action = Some(Action::Pick),
                Some(dir) => action = Some(Action::Send(seat.step(i, dir))),
                None => {}
            }
        }
        if paper::panel_button(ui, "remove cpu", REMOVE, "Retirer le CPU", (false, true)) {
            action = Some(Action::Send(ClientMessage::RemoveCpu { slot: seat.slot }));
        }
        action
    })
}
