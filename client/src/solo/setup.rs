//! The solo game's settings, where Solo opens, after the kit's Settings screen, itself after Hyper Light Drifter.
//! One list, labels on the left and values in the middle; the chosen row has a slanted band with arrows around its
//! value. Up and Down move the band, Left and Right change the value, Enter plays.

use aero::input::KeyCode;
use aero::ui::Ui;

use super::{foes, SoloSettings, COLORS_ROW, LEVEL_ROW, MAX_OPPONENTS, PILOT_ROW, PILOT_STYLE_ROW, SIZE_ROW};
use crate::board_size;
use crate::nav::Transition;
use crate::state::{Screen, State};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::rows::{self, Value};
use crate::ui::{Face, Gui, Hint, Rect, Sheet, Typeset};

/// The list's box in the kit, and its rows' height when six fit.
const LIST: Rect = Rect::new(233.2, 108.0, 493.6, 324.0);
const ROW_H: f32 = 54.0;
/// The most the rows take: more of them get lower.
const ROOM: f32 = 340.0;
/// The labels end 40 before the values' column, a third of the list wider than theirs.
const LOOK: rows::Look = rows::Look { label_end: 407.8, value_x: 587.3, arrow_dx: 104.0, cell: 40.0, text: 26.0 };

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    /// One of the game's settings, by its index in [`SoloSettings`].
    Game(usize),
    /// How many opponents, which opens their screen.
    Foes,
    /// An opponent's difficulty, named after its character.
    Foe(usize),
}

/// The rows shown: the pilot's character only when a CPU plays for the player.
fn rows(settings: &SoloSettings) -> Vec<Row> {
    let game = [PILOT_ROW, PILOT_STYLE_ROW, SIZE_ROW, LEVEL_ROW, COLORS_ROW];
    let game = game.into_iter().filter(|&i| i != PILOT_STYLE_ROW || settings.pilot.is_some()).map(Row::Game);
    game.chain(std::iter::once(Row::Foes)).chain((0..settings.opponents.len()).map(Row::Foe)).collect()
}

fn label(settings: &SoloSettings, row: Row) -> &'static str {
    match row {
        Row::Game(i) => SoloSettings::label(i),
        Row::Foes => "Adversaires",
        Row::Foe(i) => settings.opponents[i].1.character(),
    }
}

fn value(settings: &SoloSettings, row: Row) -> String {
    match row {
        Row::Game(i) => settings.value(i),
        Row::Foes if settings.opponents.is_empty() => "Aucun".to_owned(),
        Row::Foes => format!("{} sur {MAX_OPPONENTS}", settings.opponents.len()),
        Row::Foe(i) => settings.opponents[i].0.label().to_owned(),
    }
}

/// Changes `row` by `dir`; the size and the opponents open their own views.
fn change(state: &mut State, row: Row, dir: i32) -> Transition {
    let settings = &mut state.solo.settings;
    match row {
        Row::Foes => return foes::open(state),
        Row::Game(SIZE_ROW) => state.solo.sizing = true,
        Row::Game(PILOT_STYLE_ROW) => state.solo.picking = Some(foes::cell_of(settings.pilot_style)),
        Row::Game(i) => settings.adjust(i, dir),
        Row::Foe(i) => settings.adjust_opponent(i, 0, dir),
    }
    Transition::Stay
}

/// Returns the rows shown and the one with the band.
fn chosen(state: &State) -> (Vec<Row>, usize) {
    let rows = rows(&state.solo.settings);
    let at = state.solo.row.min(rows.len() - 1);
    (rows, at)
}

/// What the screen does with the keys; its clicks are in [`show`].
pub fn update(tick: &Tick, state: &mut State) -> Transition {
    if let Some(cursor) = state.solo.picking.as_mut() {
        if let Some(picked) = foes::update_pick(tick, cursor) {
            pick(state, picked);
        }
        return Transition::Stay;
    }
    if state.solo.sizing {
        let action = board_size::update_keys(tick, true);
        super::apply_size(state, action);
        return Transition::Stay;
    }
    if tick.back() {
        return Transition::To(Screen::PlayMenu);
    }
    if tick.pressed(KeyCode::Enter) {
        return super::start(state);
    }
    let (rows, at) = chosen(state);
    let count = rows.len();
    if tick.pressed(KeyCode::ArrowUp) {
        state.solo.row = (at + count - 1) % count;
    }
    if tick.pressed(KeyCode::ArrowDown) {
        state.solo.row = (at + 1) % count;
    }
    for (key, dir) in [(KeyCode::ArrowLeft, -1), (KeyCode::ArrowRight, 1), (KeyCode::Space, 1)] {
        let opens = matches!(rows[at], Row::Game(SIZE_ROW | PILOT_STYLE_ROW) | Row::Foes);
        if if opens || key == KeyCode::Space { tick.pressed(key) } else { tick.stepped(key) } {
            return change(state, rows[at], dir);
        }
    }
    Transition::Stay
}

/// Shows the screen; returns where a click leads.
pub fn show(ui: &mut Ui<'_>, gui: &mut Gui, state: &mut State) -> Transition {
    // The pilot's character is picked on the whole screen, as the opponents.
    if let Some(cursor) = state.solo.picking.as_mut() {
        let current = state.solo.settings.pilot_style;
        let caption = "Choisissez le personnage de votre IA.";
        if let Some(picked) = foes::show_pick(ui, gui, cursor, (current, caption, "IA")) {
            pick(state, picked);
        }
        return Transition::Stay;
    }
    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered());
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let hints =
        [Hint { key: "Échap", label: "Retour", square: false }, Hint { key: "Entrée", label: "Jouer", square: false }];
    let hint = sheet.foot(ui, &hints);
    sheet.paper(ui.draw);

    let (rows, at) = chosen(state);
    let row_h = ROW_H.min(ROOM / rows.len() as f32);
    let mut changed = None;
    // The rows follow the paper's slope, as the play menu's tiles do.
    ui.draw.push_transform(sheet.tilt());
    for (k, &row) in rows.iter().enumerate() {
        let rect = Rect::new(LIST.x(), LIST.y() + k as f32 * row_h, LIST.w(), row_h);
        let response = show_row(ui, (rect, k == at), &state.solo.settings, row);
        if let Some(dir) = response.step {
            changed = Some((row, dir));
        }
        if response.entered {
            state.solo.row = k;
        }
    }
    ui.draw.pop_transform();
    let opened = changed.map_or(Transition::Stay, |(row, dir)| change(state, row, dir));
    if state.solo.best > 0 {
        let best = format!("Meilleur score: {}", state.solo.best);
        ui.cx.fonts.write(ui.draw, Face::Rounded, &best).right(940.0, 30.0).size(22.0).color(paper::INK_2);
    }
    sheet.head(ui.draw, &mut ui.cx.fonts, ("Réglages", Some("Solo")), paper::GREEN);
    let back = sheet.back(ui);
    let sized = state.solo.sizing.then(|| board_size::show(ui, &sheet, &state.solo.settings.room.rules, true));
    ui.draw.pop_transform();

    if let Some(action) = sized {
        super::apply_size(state, action);
        return Transition::Stay;
    }
    if !matches!(opened, Transition::Stay) {
        return opened;
    }
    match hint {
        _ if back => Transition::To(Screen::PlayMenu),
        Some(0) => Transition::To(Screen::PlayMenu),
        Some(_) => super::start(state),
        None => Transition::Stay,
    }
}

/// Closes the grid, with the pilot's character if one was picked.
fn pick(state: &mut State, picked: foes::Picked) {
    if let foes::Picked::Style(style) = picked {
        state.solo.settings.pilot_style = style;
    }
    state.solo.picking = None;
}

/// Shows one row in `rect`, with the band if `selected`: [`rows::row`] at the kit's settings sizes.
fn show_row(ui: &mut Ui<'_>, (rect, selected): (Rect, bool), settings: &SoloSettings, row: Row) -> rows::Response {
    let text = value(settings, row);
    let value = match row {
        Row::Game(COLORS_ROW) => {
            let (low, high) = (*shared::COLORS.start() as usize, *shared::COLORS.end() as usize);
            Value::Colors { count: settings.room.rules.colors as usize, low, high }
        }
        Row::Game(SIZE_ROW | PILOT_STYLE_ROW) | Row::Foes => Value::Opens(&text),
        _ => Value::Text(&text),
    };
    rows::row(ui, rect.y() as i32, (rect, LOOK), (label(settings, row), value), (selected, true))
}

#[cfg(test)]
mod tests {
    use shared::cpu::{Difficulty, Style};

    use super::*;

    #[test]
    fn a_row_per_setting_then_one_per_opponent() {
        let mut settings = SoloSettings::default();
        assert_eq!(rows(&settings).len(), 5, "the pilot's character shows only with a pilot");
        assert_eq!(value(&settings, Row::Foes), "Aucun");
        settings.opponents = vec![(Difficulty::Hard, Style::Builder); 3];
        let rows = rows(&settings);
        assert_eq!(rows.last(), Some(&Row::Foe(2)));
        assert_eq!(label(&settings, rows[5]), "Personnage 3");
        assert!(ROW_H.min(ROOM / rows.len() as f32) * rows.len() as f32 <= ROOM);
    }
}
