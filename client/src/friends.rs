//! The friends, the requests and the search, on the paper sheet: a search field on top, the kit's tabs for each list,
//! and the list as the room browser's, with each row's buttons on its right.

use std::collections::HashMap;

use aero::image::Image;
use aero::input::KeyCode;
use aero::math::vec2;
use aero::ui::{Role, Ui};
use aero::widgets::control;
use shared::api::{Friend, FriendRequest, Uuid};

use crate::http;
use crate::images::Images;
use crate::nav::Transition;
use crate::state::{FriendsData, Screen, State};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::{panel, panel_button, portrait, Sheet};
use crate::ui::widgets::{self, sounds};
use crate::ui::{Face, Gui, Hint, Rect, Status, Typeset};

/// The search field and its two buttons.
const SEARCH: Rect = Rect::new(40.0, 100.0, 520.0, 50.0);
const SEARCH_BUTTON: Rect = Rect::new(576.0, 100.0, 170.0, 50.0);
const REFRESH: Rect = Rect::new(762.0, 100.0, 158.0, 50.0);
const TABS_Y: f32 = 166.0;
/// The list's panel, and its rows inside its rim and padding.
const PANEL: Rect = Rect::new(40.0, 222.0, 880.0, 224.0);
const INSET: f32 = 11.0;
const ROW_H: f32 = 50.0;
const PER_PAGE: usize = 4;
const BUTTON_W: f32 = 130.0;
const BUTTON_H: f32 = 36.0;
const PORTRAIT: f32 = 34.0;

/// The tabs, in order; the results' shows once a search found someone.
const FRIENDS: usize = 0;
const RECEIVED: usize = 1;
const SENT: usize = 2;
const RESULTS: usize = 3;

fn entries(f: &FriendsData, tab: usize) -> &[Friend] {
    match tab {
        FRIENDS => &f.friends,
        RECEIVED => &f.received,
        SENT => &f.sent,
        _ => &f.search_results,
    }
}

fn tab_count(f: &FriendsData) -> usize {
    if f.search_results.is_empty() {
        3
    } else {
        4
    }
}

type Pictures = HashMap<String, Image>;

fn pictures<'a>(images: &mut Images, urls: impl Iterator<Item = &'a Option<String>>) -> Pictures {
    urls.flatten().filter_map(|url| Some((url.clone(), images.get(url)?))).collect()
}

pub fn enter_friends(state: &State) -> Transition {
    let token = state.auth.as_ref().map(|a| a.token.clone());
    let slot = http::get(http::api_url("friends"), token);

    Transition::To(Screen::Friends(Box::new(FriendsData {
        friends: Vec::new(),
        sent: Vec::new(),
        received: Vec::new(),
        list_slot: Some(slot.json()),
        search_input: String::new(),
        search_results: Vec::new(),
        search_slot: None,
        search_status: Status::Empty,
        add_pending: None,
        add_status: Status::Empty,
        confirm_remove: None,
        action_pending: None,
        action_status: Status::Empty,
        tab: 0,
        cursor: 0,
        typing: false,
    })))
}

fn refresh_list(state: &State, f: &mut FriendsData) {
    let token = state.auth.as_ref().map(|a| a.token.clone());
    let slot = http::get(http::api_url("friends"), token);
    f.list_slot = Some(slot.json());
}

fn search_query(f: &FriendsData) -> String {
    f.search_input.trim().to_owned()
}

fn try_search(state: &State, f: &mut FriendsData) {
    if f.search_slot.is_some() {
        return;
    }

    let q = search_query(f);
    if q.len() < 2 {
        f.search_status = Status::info("Saisir au moins 2 caractères.");
        f.search_results.clear();
        return;
    }

    let token = state.auth.as_ref().map(|a| a.token.clone());
    let slot = http::get(http::api_url(&format!("users/search?q={}", http::encode_query(&q))), token);
    f.search_slot = Some(slot.json());
    f.search_status.clear();
    f.search_results.clear();
}

fn send_add_request(state: &State, f: &mut FriendsData, user_id: Uuid) {
    if f.add_pending.is_some() {
        return;
    }

    let token = state.auth.as_ref().map(|a| a.token.clone());
    let slot = http::post_json(http::api_url("friends"), &FriendRequest { user_id }, token);
    f.add_pending = Some(slot.done());
    f.add_status.clear();
}

fn poll_list(f: &mut FriendsData) {
    let Some(Ok(data)) = http::take(&mut f.list_slot) else {
        return;
    };
    f.friends = data.friends;
    f.sent = data.sent;
    f.received = data.received;
}

fn poll_search(f: &mut FriendsData) {
    let Some(result) = http::take(&mut f.search_slot) else {
        return;
    };
    match result {
        Ok(entries) => {
            if entries.is_empty() {
                f.search_status = Status::info("Aucun résultat.");
            }
            // The results come in a tab of their own, shown at once.
            f.tab = if entries.is_empty() { f.tab.min(SENT) } else { RESULTS };
            f.cursor = 0;
            f.search_results = entries;
        }
        Err(msg) => f.search_status = Status::error(msg),
    }
}

fn poll_add(state: &State, f: &mut FriendsData) {
    let Some(result) = http::take(&mut f.add_pending) else {
        return;
    };
    match result {
        Ok(()) => {
            f.add_status = Status::success("Demande envoyée !");
            refresh_list(state, f);
        }
        Err(msg) => f.add_status = Status::error(msg),
    }
}

fn poll_action(state: &State, f: &mut FriendsData) {
    let Some(result) = http::take(&mut f.action_pending) else {
        return;
    };
    match result {
        Ok(()) => f.action_status.clear(),
        Err(msg) => f.action_status = Status::error(msg),
    }
    refresh_list(state, f);
}

#[derive(Clone, Copy)]
enum FriendAction {
    Watch(Uuid),
    StartRemove(Uuid),
    ConfirmRemove(Uuid),
    CancelRemove,
    Accept(Uuid),
    Reject(Uuid),
    Cancel(Uuid),
    Add(Uuid),
}

/// Opens the profile of the id typed, or searches for the name.
fn search(state: &State, f: &mut FriendsData) -> Transition {
    let q = search_query(f);
    if let Ok(id) = q.parse::<Uuid>() {
        return crate::profile::enter_other_profile(state, id, "...".to_owned(), Some(f));
    }
    try_search(state, f);
    Transition::Stay
}

fn can_refresh(f: &FriendsData) -> bool {
    f.list_slot.is_none() && f.action_pending.is_none()
}

/// Watches a friend's game: the server says where it is, or that there is none.
fn watch(state: &mut State, user_id: Uuid) -> Transition {
    state.notice.clear();

    if state.net.conn.is_live() {
        state.net.conn.send(&shared::ClientMessage::WatchFriend { user_id });
    } else {
        state.net.pending_watch = Some(user_id);
        state.net.conn.connect(crate::connection::now_secs());
        state.rooms.clear();
    }

    Transition::To(Screen::RoomBrowser)
}

fn apply_action(state: &State, f: &mut FriendsData, action: FriendAction) {
    let token = state.auth.as_ref().map(|a| a.token.clone());

    match action {
        FriendAction::Watch(_) | FriendAction::Add(_) => {}
        FriendAction::StartRemove(id) => f.confirm_remove = Some(id),
        FriendAction::CancelRemove => f.confirm_remove = None,
        FriendAction::ConfirmRemove(id) | FriendAction::Reject(id) | FriendAction::Cancel(id) => {
            let slot = http::delete(http::api_url(&format!("friends/{id}")), token);
            f.action_pending = Some(slot.done());
            f.action_status.clear();
            f.confirm_remove = None;
        }
        FriendAction::Accept(id) => {
            let slot = http::post_empty(http::api_url(&format!("friends/{id}/accept")), token);
            f.action_pending = Some(slot.done());
            f.action_status.clear();
        }
    }
}

/// What the keys do: Escape leaves, Left and Right change the tab and Up and Down the row, Enter opens its profile.
/// The arrows and Enter are the search field's while it has the keyboard. The clicks are in [`show_friends`].
pub fn update_friends(tick: &Tick, state: &mut State, f: &mut FriendsData) -> Transition {
    poll_list(f);
    poll_search(f);
    poll_add(state, f);
    poll_action(state, f);

    let tabs = tab_count(f);
    f.tab = f.tab.min(tabs - 1);
    f.cursor = f.cursor.min(entries(f, f.tab).len().saturating_sub(1));
    if tick.back() {
        return Transition::To(Screen::Menu);
    }
    if f.typing {
        return Transition::Stay;
    }
    for (key, by) in [(KeyCode::ArrowLeft, tabs - 1), (KeyCode::ArrowRight, 1)] {
        if tick.pressed(key) {
            f.tab = (f.tab + by) % tabs;
            f.cursor = 0;
        }
    }
    let count = entries(f, f.tab).len();
    if tick.pressed(KeyCode::ArrowDown) {
        f.cursor = (f.cursor + 1).min(count.saturating_sub(1));
    }
    if tick.pressed(KeyCode::ArrowUp) {
        f.cursor = f.cursor.saturating_sub(1);
    }
    if tick.pressed(KeyCode::Enter) {
        if let Some(e) = entries(f, f.tab).get(f.cursor).cloned() {
            return crate::profile::enter_other_profile(state, e.user_id, e.username, Some(f));
        }
    }
    Transition::Stay
}

/// What a click on the friends screen asks for, kept until it is all drawn.
#[derive(Default)]
struct Clicks {
    action: Option<FriendAction>,
    profile: Option<(Uuid, String)>,
}

/// Shows the screen; returns where a click leads.
pub fn show_friends(ui: &mut Ui<'_>, gui: &mut Gui, state: &mut State, f: &mut FriendsData) -> Transition {
    let urls = [&f.friends, &f.received, &f.sent, &f.search_results].into_iter().flatten().map(|e| &e.avatar_url);
    let pics = pictures(&mut gui.images, urls);
    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered());
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let hints =
        [Hint { key: "Échap", label: "Retour", square: false }, Hint { key: "Entrée", label: "Profil", square: false }];
    let hint = sheet.foot(ui, &hints);
    sheet.paper(ui.draw);

    ui.draw.push_transform(sheet.tilt());
    let mut clicks = Clicks::default();
    let searched = search_bar(ui, f);
    let refreshed = panel_button(ui, "refresh", REFRESH, "Rafraîchir", (false, can_refresh(f)));
    list(ui, f, &pics, &mut clicks);
    ui.draw.pop_transform();
    sheet.head(ui.draw, &mut ui.cx.fonts, ("Amis", None), paper::BLUE);
    let back = sheet.back(ui);
    ui.draw.pop_transform();

    if back || hint == Some(0) {
        return Transition::To(Screen::Menu);
    }
    if hint == Some(1) {
        if let Some(e) = entries(f, f.tab).get(f.cursor) {
            clicks.profile = Some((e.user_id, e.username.clone()));
        }
    }
    if searched {
        return search(state, f);
    }
    if refreshed && can_refresh(f) {
        refresh_list(state, f);
    }
    if let Some((user_id, username)) = clicks.profile {
        return crate::profile::enter_other_profile(state, user_id, username, Some(f));
    }
    match clicks.action {
        Some(FriendAction::Watch(user_id)) => watch(state, user_id),
        Some(FriendAction::Add(user_id)) => {
            send_add_request(state, f, user_id);
            Transition::Stay
        }
        Some(action) => {
            apply_action(state, f, action);
            Transition::Stay
        }
        None => Transition::Stay,
    }
}

/// The search field and its button; returns whether a search was asked.
fn search_bar(ui: &mut Ui<'_>, f: &mut FriendsData) -> bool {
    let searching = f.search_slot.is_some();
    let field = widgets::field()
        .label("Rechercher un ami")
        .placeholder("Pseudo ou UUID")
        .max_chars(36)
        .accepts(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ' '));
    let typed = crate::ui::paper::field(ui, "search", SEARCH, field, &mut f.search_input);
    f.typing = ui.is_focused(ui.id("search"));
    let label = if searching { "Recherche…" } else { "Rechercher" };
    panel_button(ui, "search button", SEARCH_BUTTON, label, (true, !searching)) || typed.submitted
}

/// The tabs, the list of the chosen one and the line under it.
fn list(ui: &mut Ui<'_>, f: &mut FriendsData, pics: &Pictures, clicks: &mut Clicks) {
    let names = ["Amis", "Reçues", "Envoyées", "Résultats"];
    let labels: Vec<String> = (0..tab_count(f))
        .map(|k| match entries(f, k).len() {
            0 => names[k].to_owned(),
            n => format!("{} {n}", names[k]),
        })
        .collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    if let Some(k) = crate::ui::paper::tabs(ui, "tab", vec2(PANEL.x(), TABS_Y), &labels, f.tab) {
        if k != f.tab {
            (f.tab, f.cursor) = (k, 0);
        }
    }

    panel(ui.draw, PANEL);
    let tab = f.tab;
    let count = entries(f, tab).len();
    let page = f.cursor / PER_PAGE;
    let pages = count.div_ceil(PER_PAGE);
    let fonts = &mut ui.cx.fonts;
    if pages > 1 {
        let text = format!("Page {} sur {pages}", page + 1);
        fonts.write(ui.draw, Face::Text, &text).right(PANEL.right(), TABS_Y + 22.0).size(20.0).color(paper::INK_2);
    }
    let empty = match tab {
        _ if f.list_slot.is_some() && tab != RESULTS => Some("Chargement…"),
        FRIENDS => Some("Aucun ami pour l'instant. Cherchez un pseudo ci-dessus."),
        RECEIVED => Some("Aucune demande reçue."),
        SENT => Some("Aucune demande envoyée."),
        _ => None,
    };
    if let Some(text) = empty.filter(|_| count == 0 || f.list_slot.is_some() && tab != RESULTS) {
        let middle = PANEL.center();
        fonts.write(ui.draw, Face::Text, text).center(middle.x, middle.y).size(22.0).color(paper::INK_2);
    } else {
        for k in page * PER_PAGE..count.min((page + 1) * PER_PAGE) {
            let y = PANEL.y() + INSET + (k - page * PER_PAGE) as f32 * ROW_H;
            let rect = Rect::new(PANEL.x() + INSET, y, PANEL.w() - 2.0 * INSET, ROW_H);
            let entry = entries(f, tab)[k].clone();
            if let Some(action) = row(ui, f, (rect, k), &entry, pics, clicks) {
                clicks.action = Some(action);
            }
        }
    }

    let said = [&f.action_status, &f.add_status, &f.search_status].into_iter().find_map(Status::shown_on_paper);
    if let Some((text, color)) = said {
        let at = vec2(PANEL.center().x, PANEL.bottom() + 13.0);
        ui.cx.fonts.write(ui.draw, Face::Text, text).center(at.x, at.y).size(18.0).color(color);
    }
}

/// One person: the portrait, the name and ELO, whether a friend plays, and the tab's buttons on the right. A click
/// left of the buttons opens the profile.
fn row(
    ui: &mut Ui<'_>,
    f: &mut FriendsData,
    (rect, k): (Rect, usize),
    e: &Friend,
    pics: &Pictures,
    clicks: &mut Clicks,
) -> Option<FriendAction> {
    let buttons = buttons_of(f, e);
    let first = button_rect(rect, buttons.len().saturating_sub(1)).x();
    let zone = Rect::new(rect.x(), rect.y(), first - 10.0 - rect.x(), rect.h());
    let (response, _) = control(ui, ("friend", f.tab, &e.user_id), zone, true, Role::Button, &e.username);
    if response.entered {
        f.cursor = k;
    }
    if sounds(response).clicked {
        clicks.profile = Some((e.user_id, e.username.clone()));
    }
    let selected = k == f.cursor;
    let draw = &mut *ui.draw;
    if selected {
        draw.rect(Rect::new(rect.x(), rect.y() + 2.0, rect.w(), rect.h() - 4.0)).color(paper::ACCENT);
    }
    let middle = rect.center().y;
    let picture = e.avatar_url.as_ref().and_then(|url| pics.get(url));
    portrait(draw, vec2(rect.x() + 16.0 + PORTRAIT / 2.0, middle), PORTRAIT, (&e.username, picture));
    let fonts = &mut ui.cx.fonts;
    let name_x = rect.x() + 16.0 + PORTRAIT + 14.0;
    let name = fonts.fit(Face::Text, &e.username, 22.0, 250.0);
    fonts.write(draw, Face::Text, &name).left(name_x, middle).size(22.0).color(paper::INK);
    let elo = format!("ELO {}", e.elo);
    fonts.write(draw, Face::Text, &elo).left(name_x + 264.0, middle).size(18.0).color(paper::INK_2);
    if f.tab == FRIENDS && e.playing {
        draw.circle(vec2(name_x + 384.0, middle), 4.5).color(paper::RED.base);
        fonts.write(draw, Face::Text, "En partie").left(name_x + 396.0, middle).size(18.0).color(paper::INK_2);
    }
    if f.confirm_remove == Some(e.user_id) {
        let at = button_rect(rect, buttons.len()).right();
        fonts.write(draw, Face::Text, "Retirer ?").right(at, middle).size(18.0).color(paper::DANGER);
    }

    let mut action = None;
    // The buttons go from the right: the last one is the rightmost.
    for (i, &(label, enabled, then)) in buttons.iter().rev().enumerate() {
        if panel_button(ui, (label, &e.user_id), button_rect(rect, i), label, (false, enabled)) {
            action = Some(then);
        }
    }
    action
}

/// The `i`-th button of a row, counted from its right.
fn button_rect(rect: Rect, i: usize) -> Rect {
    let x = rect.right() - 8.0 - (i + 1) as f32 * BUTTON_W - i as f32 * 10.0;
    Rect::new(x, rect.center().y - BUTTON_H / 2.0, BUTTON_W, BUTTON_H)
}

/// A row's buttons, left to right: their label, whether they may be clicked, and what they do.
fn buttons_of(f: &FriendsData, e: &Friend) -> Vec<(&'static str, bool, FriendAction)> {
    let busy = f.action_pending.is_some();
    let id = e.user_id;
    match f.tab {
        FRIENDS if f.confirm_remove == Some(id) => {
            vec![("Oui", !busy, FriendAction::ConfirmRemove(id)), ("Non", true, FriendAction::CancelRemove)]
        }
        FRIENDS => {
            let calm = f.confirm_remove.is_none();
            let mut buttons = Vec::new();
            if e.playing {
                buttons.push(("Regarder", calm, FriendAction::Watch(id)));
            }
            buttons.push(("Retirer", calm && !busy, FriendAction::StartRemove(id)));
            buttons
        }
        RECEIVED => vec![("Accepter", !busy, FriendAction::Accept(id)), ("Refuser", !busy, FriendAction::Reject(id))],
        SENT => vec![("Annuler", !busy, FriendAction::Cancel(id))],
        _ => {
            // Nothing to add for a friend, or someone already asked.
            let befriended = f.friends.iter().chain(&f.sent).chain(&f.received).any(|fr| fr.user_id == id);
            let adding = f.add_pending.is_some();
            if befriended {
                Vec::new()
            } else {
                vec![("Ajouter", !adding, FriendAction::Add(id))]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rows_and_their_buttons_stay_in_the_panel() {
        let last = PANEL.y() + INSET + PER_PAGE as f32 * ROW_H;
        assert!(last <= PANEL.bottom() - INSET + 1.0, "{last} past {}", PANEL.bottom());
        let rect = Rect::new(PANEL.x() + INSET, PANEL.y() + INSET, PANEL.w() - 2.0 * INSET, ROW_H);
        // The friends' row holds the most: a picture, the name, the ELO, the presence and two buttons.
        let presence_end = rect.x() + 16.0 + PORTRAIT + 14.0 + 396.0 + 90.0;
        assert!(presence_end < button_rect(rect, 1).x(), "the presence reaches the buttons");
    }
}
