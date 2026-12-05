//! The open rooms, friends' first, as the kit's list on the paper sheet; and the box to join one by its number, as the
//! kit's modal.

use aero::draw::Draw;
use aero::edit::TextField;
use aero::input::KeyCode;
use aero::math::vec2;
use aero::ui::{Role, Ui};
use aero::widgets::control;
use shared::{ClientMessage, PuyoType, RoomInfo};

use crate::nav::Transition;
use crate::sprites::{self, Mood, Puyo};
use crate::state::{Screen, State};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::Sheet;
use crate::ui::widgets::{self, sounds};
use crate::ui::{Face, Fonts, Gui, Hint, Rect, Typeset};

/// The list's panel, and its rows inside its rim and padding.
const PANEL: Rect = Rect::new(150.0, 100.0, 660.0, 346.0);
const ROW_H: f32 = 54.0;
const PER_PAGE: usize = 6;
const INSET: f32 = 11.0;
const KINDS: [PuyoType; 5] = [PuyoType::Red, PuyoType::Green, PuyoType::Blue, PuyoType::Yellow, PuyoType::Purple];

/// The modal's panel, its field and its buttons.
const MODAL: Rect = Rect::new(260.0, 150.0, 440.0, 236.0);
const MODAL_FIELD: Rect = Rect::new(282.0, 222.0, 396.0, 50.0);
const MODAL_CANCEL: Rect = Rect::new(352.0, 312.0, 150.0, 52.0);
const MODAL_JOIN: Rect = Rect::new(524.0, 312.0, 154.0, 52.0);

/// A full room, or one already playing, is joined as a spectator.
fn watch_only(room: &RoomInfo) -> bool {
    room.ranked || (!room.friends_only && (room.players >= room.max || room.in_game))
}

/// Returns the rooms in the order shown: those only friends see first, as the kit asks for friends' rooms, then by
/// number, since the server's order changes from one list to the next.
fn sorted(rooms: &[RoomInfo]) -> Vec<RoomInfo> {
    let mut rooms = rooms.to_vec();
    rooms.sort_by_key(|room| (!room.friends_only, room.id));
    rooms
}

fn leave(state: &mut State) -> Transition {
    state.net.conn.disconnect();
    state.net.pending_puyo99 = false;
    state.rooms.clear();
    state.notice.clear();
    Transition::To(Screen::MultiChoice)
}

fn join(state: &mut State, room: &RoomInfo) {
    state.notice.clear();
    let id = room.id;
    let message = if watch_only(room) { ClientMessage::Spectate { id } } else { ClientMessage::JoinRoom { id } };
    state.net.conn.send(&message);
}

fn open_by_number(state: &mut State) -> Transition {
    state.text_input.clear();
    state.notice.clear();
    Transition::To(Screen::JoinById)
}

/// What the list does with the keys; its clicks are in [`show`].
pub fn update(tick: &Tick, state: &mut State) -> Transition {
    if tick.back() {
        return leave(state);
    }
    let count = state.rooms.len();
    let cursor = state.room_cursor.min(count.saturating_sub(1));
    let moved_by = |key, by: isize| if tick.pressed(key) { by } else { 0 };
    let by = moved_by(KeyCode::ArrowDown, 1)
        + moved_by(KeyCode::ArrowUp, -1)
        + moved_by(KeyCode::ArrowRight, PER_PAGE as isize)
        + moved_by(KeyCode::ArrowLeft, -(PER_PAGE as isize));
    state.room_cursor = cursor.saturating_add_signed(by).min(count.saturating_sub(1));
    if tick.pressed(KeyCode::KeyN) {
        return open_by_number(state);
    }
    if tick.pressed(KeyCode::Enter) {
        if let Some(room) = sorted(&state.rooms).get(state.room_cursor).cloned() {
            join(state, &room);
        }
    }
    Transition::Stay
}

/// Shows the list; returns where a click leads.
pub fn show(ui: &mut Ui<'_>, gui: &mut Gui, state: &mut State) -> Transition {
    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered());
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let transition = list(ui, &sheet, state);
    ui.draw.pop_transform();
    transition
}

/// The number box, over the list.
pub fn show_number(ui: &mut Ui<'_>, gui: &mut Gui, state: &mut State) -> Transition {
    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered());
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let _ = list(ui, &sheet, state);
    let transition = ui.modal(|ui| number_box(ui, &sheet, state));
    ui.draw.pop_transform();
    transition
}

/// Escape closes the number box; its field and its Enter are in [`show_number`].
pub fn update_number(tick: &Tick, state: &mut State) -> Transition {
    if tick.back() {
        state.notice.clear();
        return Transition::To(Screen::RoomBrowser);
    }
    Transition::Stay
}

fn list(ui: &mut Ui<'_>, sheet: &Sheet, state: &mut State) -> Transition {
    let rooms = sorted(&state.rooms);
    let cursor = state.room_cursor.min(rooms.len().saturating_sub(1));
    let watch = rooms.get(cursor).is_some_and(watch_only);
    let hints = [
        Hint { key: "Échap", label: "Retour", square: false },
        Hint { key: "N", label: "Numéro", square: true },
        Hint { key: "Entrée", label: if watch { "Regarder" } else { "Rejoindre" }, square: false },
    ];
    let hint = sheet.foot(ui, &hints);
    sheet.paper(ui.draw);

    // The list follows the paper's slope, as the play menu's tiles do.
    ui.draw.push_transform(sheet.tilt());
    crate::ui::paper::panel(ui.draw, PANEL);
    let page = cursor / PER_PAGE;
    let mut clicked = None;
    for (k, room) in rooms.iter().enumerate().skip(page * PER_PAGE).take(PER_PAGE) {
        let y = PANEL.y() + INSET + (k - page * PER_PAGE) as f32 * ROW_H;
        let rect = Rect::new(PANEL.x() + INSET, y, PANEL.w() - 2.0 * INSET, ROW_H);
        let (response, _) = control(ui, ("room", room.id), rect, true, Role::Button, &room.name);
        if response.entered {
            state.room_cursor = k;
        }
        if sounds(response).clicked {
            clicked = Some(room.clone());
        }
        row(ui.draw, &mut ui.cx.fonts, rect, room, k == cursor);
    }
    let fonts = &mut ui.cx.fonts;
    if rooms.is_empty() {
        let middle = PANEL.center();
        let text = "Aucun salon ouvert pour l'instant.";
        fonts.write(ui.draw, Face::Text, text).center(middle.x, middle.y).size(22.0).color(paper::INK_2);
    }
    let pages = rooms.len().div_ceil(PER_PAGE);
    if pages > 1 {
        let text = format!("Page {} sur {pages}", page + 1);
        fonts.write(ui.draw, Face::Text, &text).right(PANEL.right(), PANEL.y() - 14.0).size(20.0).color(paper::INK_2);
    }
    if let Some((text, color)) = state.notice.shown_on_paper() {
        fonts.write(ui.draw, Face::Text, text).center(PANEL.center().x, PANEL.bottom() + 13.0).size(18.0).color(color);
    }
    ui.draw.pop_transform();
    sheet.head(ui.draw, &mut ui.cx.fonts, ("Salons", Some("Multijoueur")), paper::GREEN);
    let back = sheet.back(ui);

    if let Some(room) = clicked {
        join(state, &room);
    }
    match hint {
        _ if back => leave(state),
        Some(0) => leave(state),
        Some(1) => open_by_number(state),
        Some(_) => {
            if let Some(room) = rooms.get(cursor).cloned() {
                join(state, &room);
            }
            Transition::Stay
        }
        None => Transition::Stay,
    }
}

/// One room: its number, a puyo, its name, what it is doing and its players.
fn row(draw: &mut Draw, fonts: &mut Fonts, rect: Rect, room: &RoomInfo, selected: bool) {
    if selected {
        draw.rect(Rect::new(rect.x(), rect.y() + 2.0, rect.w(), rect.h() - 4.0)).color(paper::ACCENT);
    }
    let middle = rect.center().y;
    let number = format!("#{}", room.id);
    let x = rect.x() + 16.0;
    let rank = if selected { paper::INK } else { paper::INK_3 };
    fonts.write(draw, Face::Rounded, &number).right(x + 52.0, middle).size(26.0).color(rank);
    let kind = KINDS[room.id as usize % KINDS.len()];
    let mut puyo = Puyo::new(kind, (x + 52.0 + 14.0 + 20.0, middle), 16.0);
    puyo.mood = if room.in_game { Mood::Fierce } else { Mood::Awake };
    sprites::single(draw, &puyo);

    let players = format!("{}/{}", room.players, room.max);
    let players_w = fonts.width(Face::Rounded, &players, 24.0);
    let end = rect.right() - 16.0;
    fonts.write(draw, Face::Rounded, &players).right(end, middle).size(24.0).color(paper::INK);

    let (state, dot) = if room.in_game {
        ("En partie", paper::RED.base)
    } else if room.players >= room.max {
        ("Complet", paper::INK_3)
    } else {
        ("Ouvert", paper::SUCCESS)
    };
    let mut words = Vec::new();
    if room.ranked {
        words.push("Classé".to_owned());
    }
    if room.friends_only {
        words.push("Amis".to_owned());
    }
    words.push(state.to_owned());
    let presence = words.join(" · ");
    let mut presence_end = end - players_w - 22.0;
    if room.spectators > 0 {
        let at = (presence_end, middle);
        presence_end = crate::ui::paper::watchers(draw, fonts, at, u32::from(room.spectators), 17.0) - 16.0;
    }
    let presence_w = fonts.width(Face::Text, &presence, 17.0);
    fonts.write(draw, Face::Text, &presence).right(presence_end, middle).size(17.0).color(paper::INK_2);
    draw.circle(vec2(presence_end - presence_w - 12.5, middle), 4.5).color(dot);

    let name_x = x + 52.0 + 14.0 + 40.0 + 14.0;
    let room_for_name = presence_end - presence_w - 30.0 - name_x;
    let name = fonts.fit(Face::Text, &room.name, 22.0, room_for_name);
    fonts.write(draw, Face::Text, &name).left(name_x, middle).size(22.0).color(paper::INK);
}

/// The kit's modal with a field for a room's number.
fn number_box(ui: &mut Ui<'_>, sheet: &Sheet, state: &mut State) -> Transition {
    let close = crate::ui::paper::modal_frame(ui, sheet, MODAL, "Rejoindre par numéro");

    if !ui.cx.wants_keyboard() {
        widgets::focus_field(ui, "number");
    }
    let field: TextField<'_> =
        widgets::field().placeholder("Numéro du salon").max_chars(9).accepts(|c| c.is_ascii_digit());
    let typed = crate::ui::paper::field(ui, "number", MODAL_FIELD, field, &mut state.text_input);
    if let Some((text, color)) = state.notice.shown_on_paper() {
        let at = vec2(MODAL_FIELD.x(), MODAL_FIELD.bottom() + 18.0);
        ui.cx.fonts.write(ui.draw, Face::Text, text).left(at.x, at.y).size(20.0).color(color);
    }
    let cancel = crate::ui::paper::panel_button(ui, "cancel", MODAL_CANCEL, "Annuler", (false, true));
    let number = state.text_input.trim().parse::<u32>().ok();
    let joined = crate::ui::paper::panel_button(ui, "join", MODAL_JOIN, "Rejoindre", (true, number.is_some()));
    if close || cancel {
        state.notice.clear();
        return Transition::To(Screen::RoomBrowser);
    }
    if let Some(id) = number.filter(|_| joined || typed.submitted) {
        state.notice.clear();
        state.net.conn.send(&ClientMessage::JoinRoom { id });
    }
    Transition::Stay
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(id: u32, friends_only: bool) -> RoomInfo {
        let (players, max, in_game, spectators, ranked) = (1, 4, false, 0, false);
        RoomInfo { id, name: format!("Salon {id}"), players, max, in_game, friends_only, spectators, ranked }
    }

    #[test]
    fn friends_rooms_come_first_then_by_number() {
        let rooms = [room(3, false), room(4, true), room(1, false), room(2, true)];
        let ids: Vec<_> = sorted(&rooms).iter().map(|r| r.id).collect();
        assert_eq!(ids, [2, 4, 1, 3]);
    }

    #[test]
    fn the_rows_and_the_modal_stay_in_their_panels() {
        assert!(PANEL.y() + INSET + PER_PAGE as f32 * ROW_H <= PANEL.bottom() - INSET);
        let close = Rect::new(MODAL.right() - 62.0, MODAL.y() + 14.0, 40.0, 40.0);
        for inner in [MODAL_FIELD, MODAL_CANCEL, MODAL_JOIN, close] {
            assert!(inner.x() >= MODAL.x() && inner.right() <= MODAL.right() && inner.bottom() <= MODAL.bottom());
        }
    }
}
