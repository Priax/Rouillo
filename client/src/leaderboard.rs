//! The ranking, on the paper sheet: the kit's tabs for the world and one's friends, and the kit's ranked list rows.

use aero::geom::Color;
use aero::image::Image;
use aero::input::KeyCode;
use aero::math::vec2;
use aero::ui::{Role, Ui};
use aero::widgets::control;
use shared::api::{FriendList, LeaderboardEntry, Uuid};

use crate::http::{self, Json};
use crate::nav::Transition;
use crate::state::{Screen, State};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::{panel, panel_button, portrait, tabs, Sheet};
use crate::ui::widgets::sounds;
use crate::ui::{Face, Gui, Hint, Rect, Status, Typeset};

const SIZE: i64 = 100;
const TABS_Y: f32 = 100.0;
const REFRESH: Rect = Rect::new(762.0, 98.0, 158.0, 46.0);
/// The list's panel, and its rows inside its rim and padding.
const PANEL: Rect = Rect::new(40.0, 156.0, 880.0, 292.0);
const INSET: f32 = 11.0;
const ROW_H: f32 = 54.0;
const PER_PAGE: usize = 5;
const PORTRAIT: f32 = 34.0;

const WORLD: usize = 0;
const FRIENDS: usize = 1;

#[derive(Default)]
pub struct Leaderboard {
    top: Vec<LeaderboardEntry>,
    me: Option<LeaderboardEntry>,
    slot: Option<Json<Vec<LeaderboardEntry>>>,
    /// One's friends and oneself, by ELO. A friend's series are unknown: their `series` is -1.
    friends: Vec<LeaderboardEntry>,
    friends_slot: Option<Json<FriendList>>,
    status: Status,
    /// The tab shown: the world, then one's friends.
    tab: usize,
    /// The row with the band, in the whole list.
    cursor: usize,
}

pub fn enter(state: &State) -> Transition {
    let mut board = Box::<Leaderboard>::default();
    refresh(&mut board, state);

    Transition::To(Screen::Leaderboard(board))
}

fn refresh(board: &mut Leaderboard, state: &State) {
    let me = state.auth.as_ref().map(|a| a.user_id);
    let url = match me {
        Some(id) => http::api_url(&format!("leaderboard?me={id}")),
        None => http::api_url("leaderboard"),
    };

    board.slot = Some(http::get(url, None).json());
    if let Some(auth) = &state.auth {
        board.friends_slot = Some(http::get(http::api_url("friends"), Some(auth.token.clone())).json());
    }
    board.status.clear();
}

fn poll(board: &mut Leaderboard, me: Option<Uuid>) {
    if let Some(result) = http::take(&mut board.slot) {
        match result {
            Ok(rows) => {
                board.me = rows.iter().find(|e| Some(e.user_id) == me).cloned();
                board.top = rows.into_iter().filter(|e| e.rank <= SIZE).collect();
                rank_friends(board);
            }
            Err(msg) => board.status = Status::error(msg),
        }
    }
    if let Some(result) = http::take(&mut board.friends_slot) {
        match result {
            Ok(list) => {
                board.friends = list
                    .friends
                    .into_iter()
                    .map(|f| LeaderboardEntry {
                        rank: 0,
                        user_id: f.user_id,
                        username: f.username,
                        elo: f.elo,
                        series: -1,
                        series_won: 0,
                        avatar_url: f.avatar_url,
                    })
                    .collect();
                rank_friends(board);
            }
            Err(msg) => board.status = Status::error(msg),
        }
    }
}

/// Ranks the friends and oneself by ELO, whichever answer came last.
fn rank_friends(board: &mut Leaderboard) {
    let mut rows: Vec<LeaderboardEntry> = board.friends.iter().filter(|e| e.series < 0).cloned().collect();
    rows.extend(board.me.clone());
    rows.sort_by_key(|e| std::cmp::Reverse(e.elo));
    for (k, row) in rows.iter_mut().enumerate() {
        row.rank = k as i64 + 1;
    }
    board.friends = rows;
}

fn rows(board: &Leaderboard) -> &[LeaderboardEntry] {
    if board.tab == FRIENDS {
        &board.friends
    } else {
        &board.top
    }
}

const fn loading(board: &Leaderboard) -> bool {
    board.slot.is_some() || board.friends_slot.is_some()
}

/// The answers to come and what the keys do: Left and Right change the tab, Up and Down the row, Enter opens its
/// profile. The clicks are in [`show`].
pub fn update(tick: &Tick, state: &mut State, board: &mut Leaderboard) -> Transition {
    let me = state.auth.as_ref().map(|a| a.user_id);
    poll(board, me);
    let tab_count = if me.is_some() { 2 } else { 1 };
    board.tab = board.tab.min(tab_count - 1);
    if tick.back() {
        return Transition::To(Screen::Menu);
    }
    if tick.pressed(KeyCode::ArrowLeft) || tick.pressed(KeyCode::ArrowRight) {
        board.tab = (board.tab + 1) % tab_count;
        board.cursor = 0;
    }
    if tick.pressed(KeyCode::ArrowDown) {
        board.cursor += 1;
    }
    if tick.pressed(KeyCode::ArrowUp) {
        board.cursor = board.cursor.saturating_sub(1);
    }
    board.cursor = board.cursor.min(rows(board).len().saturating_sub(1));
    if tick.pressed(KeyCode::Enter) {
        if let Some(e) = rows(board).get(board.cursor).cloned() {
            return open(state, e);
        }
    }
    Transition::Stay
}

fn open(state: &State, e: LeaderboardEntry) -> Transition {
    if state.auth.as_ref().is_some_and(|a| a.user_id == e.user_id) {
        return crate::profile::enter_profile(state);
    }
    crate::profile::enter_other_profile(state, e.user_id, e.username, None)
}

/// Shows the screen; returns where a click leads.
pub fn show(ui: &mut Ui<'_>, gui: &mut Gui, state: &mut State, board: &mut Leaderboard) -> Transition {
    let me = state.auth.as_ref().map(|a| a.user_id);
    let count = rows(board).len();
    let page = board.cursor / PER_PAGE;
    let shown: Vec<_> = rows(board).iter().skip(page * PER_PAGE).take(PER_PAGE).cloned().collect();
    let pictures: Vec<Option<Image>> = shown.iter().map(|e| gui.images.get_opt(e.avatar_url.as_deref())).collect();

    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered());
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let hints =
        [Hint { key: "Échap", label: "Retour", square: false }, Hint { key: "Entrée", label: "Profil", square: false }];
    let hint = sheet.foot(ui, &hints);
    sheet.paper(ui.draw);

    ui.draw.push_transform(sheet.tilt());
    let labels: &[&str] = if me.is_some() { &["Mondial", "Amis"] } else { &["Mondial"] };
    if let Some(k) = tabs(ui, "tab", vec2(PANEL.x(), TABS_Y), labels, board.tab) {
        if k != board.tab {
            (board.tab, board.cursor) = (k, 0);
        }
    }
    let refreshed = panel_button(ui, "refresh", REFRESH, "Rafraîchir", (false, !loading(board)));
    panel(ui.draw, PANEL);
    let pages = count.div_ceil(PER_PAGE);
    if pages > 1 {
        let text = format!("Page {} sur {pages}", page + 1);
        let at = vec2(REFRESH.x() - 20.0, REFRESH.center().y);
        ui.cx.fonts.write(ui.draw, Face::Text, &text).right(at.x, at.y).size(20.0).color(paper::INK_2);
    }

    let mut chosen = None;
    let empty = match board.tab {
        _ if loading(board) => Some("Chargement…"),
        WORLD if count == 0 && board.status.shown_on_paper().is_none() => Some("Personne n'a encore joué en classé."),
        FRIENDS if count == 0 => Some("Ajoutez des amis pour vous mesurer à eux."),
        _ => None,
    };
    if let Some(text) = empty {
        let middle = PANEL.center();
        ui.cx.fonts.write(ui.draw, Face::Text, text).center(middle.x, middle.y).size(22.0).color(paper::INK_2);
    } else {
        for (i, (e, picture)) in shown.iter().zip(&pictures).enumerate() {
            let k = page * PER_PAGE + i;
            let y = PANEL.y() + INSET + i as f32 * ROW_H;
            let rect = Rect::new(PANEL.x() + INSET, y, PANEL.w() - 2.0 * INSET, ROW_H);
            let (response, _) = control(ui, ("rank", board.tab, &e.user_id), rect, true, Role::Button, &e.username);
            if response.entered {
                board.cursor = k;
            }
            if sounds(response).clicked {
                chosen = Some(e.clone());
            }
            let mine = Some(e.user_id) == me;
            row(ui, rect, e, (k == board.cursor, mine), picture.as_ref());
        }
    }

    let said =
        board.status.shown_on_paper().map(|(text, color)| (text.to_owned(), color)).or_else(|| footer(board, me));
    if let Some((text, color)) = said {
        let at = vec2(PANEL.center().x, PANEL.bottom() + 13.0);
        ui.cx.fonts.write(ui.draw, Face::Text, &text).center(at.x, at.y).size(18.0).color(color);
    }
    ui.draw.pop_transform();
    sheet.head(ui.draw, &mut ui.cx.fonts, ("Classement", None), paper::YELLOW);
    let back = sheet.back(ui);
    ui.draw.pop_transform();

    if back || hint == Some(0) {
        return Transition::To(Screen::Menu);
    }
    if hint == Some(1) {
        chosen = rows(board).get(board.cursor).cloned();
    }
    if let Some(e) = chosen {
        return open(state, e);
    }
    if refreshed && !loading(board) {
        refresh(board, state);
    }
    Transition::Stay
}

/// Returns the line under the list: in the world's, one's rank past the hundred shown; in both, how to get one.
fn footer(board: &Leaderboard, me: Option<Uuid>) -> Option<(String, Color)> {
    if loading(board) {
        return None;
    }
    match (&board.me, me) {
        (Some(e), _) if e.rank > SIZE && board.tab == WORLD => {
            Some((format!("Votre rang: #{} (ELO {})", e.rank, e.elo), paper::INK))
        }
        (None, Some(_)) => Some(("Jouez une série classée pour apparaître au classement.".to_owned(), paper::INK_2)),
        _ => None,
    }
}

/// Draws one player as the kit's ranked row: the rank, the portrait, the name, the series won and the ELO on the
/// right.
fn row(ui: &mut Ui<'_>, rect: Rect, e: &LeaderboardEntry, (selected, mine): (bool, bool), picture: Option<&Image>) {
    let draw = &mut *ui.draw;
    if selected {
        draw.rect(Rect::new(rect.x(), rect.y() + 2.0, rect.w(), rect.h() - 4.0)).color(paper::ACCENT);
    }
    let middle = rect.center().y;
    let fonts = &mut ui.cx.fonts;
    // The first is in full ink, as in the kit.
    let rank_ink = if e.rank == 1 || selected { paper::INK } else { paper::INK_3 };
    let x = rect.x() + 16.0;
    fonts.write(draw, Face::Rounded, &e.rank.to_string()).right(x + 52.0, middle).size(26.0).color(rank_ink);
    portrait(draw, vec2(x + 52.0 + 14.0 + PORTRAIT / 2.0, middle), PORTRAIT, (&e.username, picture));

    let name_x = x + 52.0 + 14.0 + PORTRAIT + 14.0;
    let name = fonts.fit(Face::Text, &e.username, 22.0, 300.0);
    fonts.write(draw, Face::Text, &name).left(name_x, middle).size(22.0).color(paper::INK);
    if mine {
        let after = name_x + fonts.width(Face::Text, &name, 22.0) + 12.0;
        fonts.write(draw, Face::Text, "Vous").left(after, middle).size(18.0).color(paper::BLUE.base);
    }
    if e.series >= 0 {
        let s = if e.series > 1 { "s" } else { "" };
        let record = format!("{} gagnée{s} sur {} série{s}", e.series_won, e.series);
        fonts.write(draw, Face::Text, &record).right(rect.right() - 140.0, middle).size(18.0).color(paper::INK_2);
    }
    let elo = e.elo.to_string();
    fonts.write(draw, Face::Rounded, &elo).right(rect.right() - 16.0, middle).size(26.0).color(paper::INK);
}
