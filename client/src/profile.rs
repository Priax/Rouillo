//! A player's profile, on the paper sheet: who they are on the left, their matches on the right. One's own profile
//! opens the forms to change it and the account; another's lets one ask them as a friend.

use aero::draw::Draw;
use aero::geom::Color;
use aero::image::Image;
use aero::input::KeyCode;
use aero::math::{vec2, Vec2};
use aero::ui::{Role, Ui};
use aero::widgets::control;
use shared::api::{Friend, FriendRequest, MatchEntry, Profile, Uuid};

use crate::account::{self, AccountForm, Outcome};
use crate::history::History;
use crate::http;
use crate::nav::Transition;
use crate::profile_edit::{self, EditForm};
use crate::state::{FriendsData, FriendshipStatus, OtherProfileData, ProfileCore, ProfileData, Screen, State};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::{about as about_point, icon, modal_frame, panel, panel_button, portrait, skew_x, Sheet};
use crate::ui::widgets::sounds;
use crate::ui::{Face, Fonts, Gui, Hint, Icon, Rect, Status, Typeset};

/// Who the player is: the banner, the picture, the name, the statistics and the start of the bio.
const ID: Rect = Rect::new(40.0, 100.0, 300.0, 346.0);
const BANNER: Rect = Rect::new(43.0, 103.0, 294.0, 84.0);
const PICTURE: f32 = 88.0;
const STATS_TOP: f32 = 266.0;
const STAT_H: f32 = 27.0;
const BIO_TOP: f32 = 386.0;
const MORE: Rect = Rect::new(214.0, 404.0, 108.0, 30.0);
/// The matches, a page of rows under the title.
const MATCHES: Rect = Rect::new(360.0, 100.0, 560.0, 346.0);
const ROWS_TOP: f32 = 152.0;
const ROW_H: f32 = 57.0;
const ROWS: usize = 5;
const PAGE_BUTTON: f32 = 34.0;
/// The middles of a match's numbers, from the row's left: chain, nuisance, length.
const COLUMNS: [f32; 3] = [236.0, 302.0, 362.0];
/// The whole bio and music.
const ABOUT: Rect = Rect::new(200.0, 80.0, 560.0, 380.0);

enum ProfileLoad {
    Loaded,
    HttpError,
    NetworkError,
}

fn poll_core_profile(core: &mut ProfileCore) -> Option<ProfileLoad> {
    match http::take(&mut core.profile_slot)? {
        Ok(resp) if resp.status == 200 => {
            if let Some(info) = http::json::<Profile>(&resp) {
                core.info = info;
            }
            Some(ProfileLoad::Loaded)
        }
        Ok(_) => Some(ProfileLoad::HttpError),
        Err(_) => Some(ProfileLoad::NetworkError),
    }
}

fn load_core(user_id: Uuid, username: String, elo: i32, token: Option<String>) -> ProfileCore {
    let profile_slot = http::get_user(user_id, token.clone());
    ProfileCore {
        history: History::load(user_id, token),
        user_id,
        info: Profile { id: user_id, username, elo, ..Profile::default() },
        about_open: false,
        profile_slot: Some(profile_slot),
        replay_status: Status::Empty,
        favorite_slot: None,
    }
}

/// Closes the whole bio on Escape, then leaves; Left and Right turn the matches' pages. Returns where Escape leads.
fn update_core(tick: &Tick, core: &mut ProfileCore) -> Transition {
    core.history.fit(ROWS);
    match http::take(&mut core.favorite_slot) {
        Some(Ok(())) => core.history.fetch(),
        Some(Err(e)) => core.replay_status = Status::error(e),
        None => {}
    }
    if core.about_open {
        if tick.back() {
            core.about_open = false;
        }
        return Transition::Stay;
    }
    for (key, by) in [(KeyCode::ArrowLeft, -1), (KeyCode::ArrowRight, 1)] {
        if tick.pressed(key) {
            core.history.turn(by, core.info.total_matches);
        }
    }
    if tick.back() {
        return Transition::Pop;
    }
    Transition::Stay
}

/// What a click in the match list asks for.
enum HistoryClick {
    Replay(Uuid, u8),
    Favorite(Uuid, bool),
    Opponent(Uuid, String),
}

fn act_on_history(state: &mut State, core: &mut ProfileCore, click: Option<HistoryClick>) -> Transition {
    match click {
        Some(HistoryClick::Replay(id, slot)) => {
            core.replay_status.clear();
            crate::replay::open(state, id, slot);
        }
        Some(HistoryClick::Favorite(id, on)) => {
            if let (Some(auth), None) = (state.auth.as_ref(), &core.favorite_slot) {
                core.replay_status = Status::Empty;
                core.favorite_slot = Some(crate::replay::set_favorite(id, on, auth.token.clone()));
            }
        }
        Some(HistoryClick::Opponent(user_id, username)) => return enter_other_profile(state, user_id, username, None),
        None => {}
    }
    Transition::Stay
}

fn friendship_with(friends: &[Friend], sent: &[Friend], received: &[Friend], id: Uuid) -> FriendshipStatus {
    if friends.iter().any(|e| e.user_id == id) {
        FriendshipStatus::Friends
    } else if sent.iter().any(|e| e.user_id == id) {
        FriendshipStatus::RequestSent
    } else if received.iter().any(|e| e.user_id == id) {
        FriendshipStatus::RequestReceived
    } else {
        FriendshipStatus::NotFriends
    }
}

/// Draws `picture` over the whole of `r`, cropped to keep its proportions.
fn cover(draw: &mut Draw, picture: &Image, r: Rect) {
    let (tw, th) = picture.size();
    let (tw, th) = (tw as f32, th as f32);
    let scale = (r.w() / tw).max(r.h() / th);
    let (sw, sh) = (r.w() / scale, r.h() / scale);
    draw.image(picture, r).crop(Rect::new((tw - sw) / 2.0, (th - sh) / 2.0, sw, sh));
}

/// What [`on_sheet`] asks to draw.
enum Layer {
    /// The panels, on the paper's slope.
    Body,
    /// The open modal, over everything.
    Over,
}

/// What the screen's frame gave: the hint clicked, and whether back was.
struct Frame {
    hint: Option<usize>,
    back: bool,
}

/// Draws the screen: the sheet, the foot with `hints`, `layer`'s body on the paper's slope, the head, the back button,
/// then `layer`'s modal over them all. Returns the frame's clicks.
fn on_sheet(
    ui: &mut Ui<'_>,
    gui: &mut Gui,
    hints: &[Hint<'_>],
    mut layer: impl FnMut(&mut Ui<'_>, &Sheet, Layer),
) -> Frame {
    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered());
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let hint = sheet.foot(ui, hints);
    sheet.paper(ui.draw);
    ui.draw.push_transform(sheet.tilt());
    layer(ui, &sheet, Layer::Body);
    ui.draw.pop_transform();
    sheet.head(ui.draw, &mut ui.cx.fonts, ("Profil", None), paper::BLUE);
    let back = sheet.back(ui);
    layer(ui, &sheet, Layer::Over);
    ui.draw.pop_transform();
    Frame { hint, back }
}

/// The pictures a profile shows, loaded or not yet.
struct Pictures {
    banner: Option<Image>,
    avatar: Option<Image>,
}

fn pictures(gui: &mut Gui, info: &Profile) -> Pictures {
    Pictures {
        banner: gui.images.get_opt(info.banner_url.as_deref()),
        avatar: gui.images.get_opt(info.avatar_url.as_deref()),
    }
}

/// Draws who the player is in the left panel; returns whether « Voir plus » was clicked.
fn identity(ui: &mut Ui<'_>, core: &ProfileCore, pics: &Pictures, failed: bool) -> bool {
    panel(ui.draw, ID);
    let draw = &mut *ui.draw;
    match &pics.banner {
        Some(banner) => cover(draw, banner, BANNER),
        None => {
            draw.rect(BANNER).color(paper::BLUE.base);
            crate::ui::paper::halftone_alpha(draw, &BANNER.corners(), BANNER.min, 0.3);
        }
    }
    let center = vec2(ID.x() + 20.0 + PICTURE / 2.0, BANNER.bottom());
    let frame = Rect::new(center.x - PICTURE / 2.0, center.y - PICTURE / 2.0, PICTURE, PICTURE);
    draw.rect(Rect { min: frame.min - 3.0, max: frame.max + 3.0 }).color(paper::INK);
    draw.rect(frame).color(paper::PAPER);
    portrait(draw, center, PICTURE, (&core.info.username, pics.avatar.as_ref()));

    let fonts = &mut ui.cx.fonts;
    let text_x = frame.right() + 16.0;
    let name = fonts.fit(Face::Rounded, &core.info.username, 26.0, ID.right() - 16.0 - text_x);
    fonts.write(draw, Face::Rounded, &name).left(text_x, BANNER.bottom() + 22.0).size(26.0).color(paper::INK);
    let elo = format!("ELO {}", core.info.elo);
    fonts.write(draw, Face::Rounded, &elo).left(text_x, BANNER.bottom() + 50.0).size(20.0).color(paper::INK_2);

    let (left, right) = (ID.x() + 18.0, ID.right() - 18.0);
    let middle = (STATS_TOP + BIO_TOP) / 2.0;
    if failed {
        fonts
            .write(draw, Face::Text, "Profil introuvable.")
            .center(ID.center().x, middle)
            .size(20.0)
            .color(paper::DANGER);
        return false;
    }
    if core.profile_slot.is_some() {
        fonts.write(draw, Face::Text, "Chargement…").center(ID.center().x, middle).size(20.0).color(paper::INK_2);
        return false;
    }
    let info = &core.info;
    let stats = [
        ("Amical (parties)", win_rate(info.casual_wins, info.casual_matches)),
        ("Classé (séries)", win_rate(info.ranked_series_won, info.ranked_series)),
        ("Meilleure chaîne", info.all_time_max_chain.to_string()),
        ("Nuisances envoyées", info.total_nuisance_sent.to_string()),
    ];
    for (i, (label, value)) in stats.iter().enumerate() {
        let y = STATS_TOP + i as f32 * STAT_H;
        fonts.write(draw, Face::Text, label).left(left, y).size(17.0).color(paper::INK_2);
        fonts.write(draw, Face::Rounded, value).right(right, y).size(20.0).color(paper::INK);
    }

    let bio = info.bio.as_deref().unwrap_or_default();
    let lines = fonts.wrap(Face::Text, bio, 17.0, right - left);
    let first = if bio.is_empty() { "Pas encore de bio." } else { lines.first().map_or("", |line| &**line) };
    let color = if bio.is_empty() { paper::INK_3 } else { paper::INK };
    let first = fonts.fit(Face::Text, first, 17.0, right - left);
    fonts.write(draw, Face::Text, &first).left(left, BIO_TOP).size(17.0).color(color);
    let more = lines.len() > 1 || info.favorite_music.as_deref().is_some_and(|m| !m.is_empty());
    more && panel_button(ui, "more", MORE, "Voir plus", (false, true))
}

/// Draws the matches in the right panel; returns what a click asked for.
fn matches(ui: &mut Ui<'_>, core: &mut ProfileCore, own: bool) -> Option<HistoryClick> {
    panel(ui.draw, MATCHES);
    let title_y = MATCHES.y() + 26.0;
    let fonts = &mut ui.cx.fonts;
    fonts.write(ui.draw, Face::Rounded, "Matchs").left(MATCHES.x() + 23.0, title_y).size(26.0).color(paper::INK);

    let total = core.info.total_matches;
    let pages = core.history.pages(total);
    let mut click = None;
    if pages > 1 {
        let page = core.history.page();
        let next =
            Rect::new(MATCHES.right() - 18.0 - PAGE_BUTTON, title_y - PAGE_BUTTON / 2.0, PAGE_BUTTON, PAGE_BUTTON);
        let prev = Rect::new(next.x() - 8.0 - PAGE_BUTTON, next.y(), PAGE_BUTTON, PAGE_BUTTON);
        let text = format!("Page {} sur {pages}", page + 1);
        let fonts = &mut ui.cx.fonts;
        fonts.write(ui.draw, Face::Text, &text).right(prev.x() - 12.0, title_y).size(18.0).color(paper::INK_2);
        for (rect, by, glyph) in [(prev, -1, Icon::Previous), (next, 1, Icon::Next)] {
            let can = if by < 0 { page > 0 } else { page + 1 < pages };
            if panel_button(ui, ("page", by), rect, "", (false, can)) {
                core.history.turn(by, total);
            }
            let ink = if can { paper::INK } else { paper::INK_3 };
            icon(ui.draw, glyph, rect.center(), 30.0, ink);
        }
    }

    let fonts = &mut ui.cx.fonts;
    let middle = MATCHES.center() + vec2(0.0, 20.0);
    if core.history.slot.is_some() && core.history.entries.is_empty() {
        fonts.write(ui.draw, Face::Text, "Chargement…").center(middle.x, middle.y).size(22.0).color(paper::INK_2);
    } else if core.history.entries.is_empty() {
        let text = "Aucun match pour l'instant.";
        fonts.write(ui.draw, Face::Text, text).center(middle.x, middle.y).size(22.0).color(paper::INK_2);
    } else {
        for (i, m) in core.history.entries.iter().enumerate().take(ROWS) {
            let rect = Rect::new(MATCHES.x() + 11.0, ROWS_TOP + i as f32 * ROW_H, MATCHES.w() - 22.0, ROW_H);
            if i > 0 {
                ui.draw.rect(Rect::new(rect.x() + 12.0, rect.y(), rect.w() - 24.0, 1.5)).color(paper::CANVAS_LINE);
            }
            if let Some(c) = match_row(ui, rect, m, (core.user_id, own)) {
                click = Some(c);
            }
        }
    }
    click
}

/// One match: how it went, in the game's outlined words, and against whom; its numbers in columns, each named under
/// it; « Revoir » and the favorite's star on the right.
fn match_row(ui: &mut Ui<'_>, rect: Rect, m: &MatchEntry, (viewed_id, own): (Uuid, bool)) -> Option<HistoryClick> {
    let me = m.me(viewed_id)?;
    let opp = m.opponent(viewed_id);
    let middle = rect.center().y;
    let (top, bottom) = (middle - 10.0, middle + 13.0);
    let x = rect.x() + 12.0;
    let place = format!("{}e", me.place);
    let (result, fill) = if me.won {
        ("Gagné !", paper::ACCENT)
    } else if m.drawn() {
        ("Égalité", Color::WHITE)
    } else if opp.is_some() {
        ("Perdu…", paper::RED.base)
    } else {
        (place.as_str(), paper::RED.base)
    };
    let fonts = &mut ui.cx.fonts;
    fonts.write(ui.draw, Face::Rounded, result).left(x, top).size(23.0).color(fill).outlined(paper::INK);
    if m.ranked {
        let tag_x = x + fonts.width(Face::Rounded, result, 23.0) + 12.0;
        tag(ui.draw, fonts, "Classé", vec2(tag_x, top));
    }

    let label = match opp {
        Some(opp) => format!("contre {}", opp.username.as_deref().unwrap_or("Invité")),
        None => format!("{} joueurs", m.players.len()),
    };
    let label = fonts.fit(Face::Text, &label, 16.0, COLUMNS[0] - 40.0);
    let label_w = fonts.width(Face::Text, &label, 16.0);
    let opponent = opp.and_then(|o| Some((o.user_id?, o.username.clone()?))).filter(|_| own);
    let mut click = None;
    let mut ink = paper::INK_2;
    if let Some((user_id, username)) = opponent {
        // The opponent's name opens their profile, underlined under the pointer.
        let zone = Rect::new(x - 4.0, bottom - 12.0, label_w + 8.0, 24.0);
        let (response, visual) = control(ui, ("opponent", &m.id), zone, true, Role::Link, &label);
        if sounds(response).clicked {
            click = Some(HistoryClick::Opponent(user_id, username));
        }
        if visual.hover > 0.5 || visual.focused {
            ink = paper::BLUE.base;
            ui.draw.rect(Rect::new(x, bottom + 9.0, label_w, 2.0)).color(ink);
        }
    }
    let fonts = &mut ui.cx.fonts;
    fonts.write(ui.draw, Face::Text, &label).left(x, bottom).size(16.0).color(ink);

    let secs = m.duration_secs as u32;
    let numbers = [
        (me.max_chain.to_string(), "chaîne"),
        (me.nuisance_sent.to_string(), "nuisances"),
        (format!("{}:{:02}", secs / 60, secs % 60), "durée"),
    ];
    for (column, (value, name)) in COLUMNS.iter().zip(&numbers) {
        let cx = rect.x() + column;
        fonts.write(ui.draw, Face::Rounded, value).center(cx, top + 1.0).size(20.0).color(paper::INK);
        fonts.write(ui.draw, Face::Text, name).center(cx, bottom + 1.0).size(13.0).color(paper::INK_3);
    }

    let star = Rect::new(rect.right() - 8.0 - 34.0, middle - 17.0, 34.0, 34.0);
    let replay = Rect::new(star.x() - 8.0 - 96.0, star.y(), 96.0, 34.0);
    if m.has_replay && panel_button(ui, ("replay", &m.id), replay, "Revoir", (false, true)) {
        click = Some(HistoryClick::Replay(m.id, u8::try_from(me.slot).unwrap_or(1)));
    }
    if own && (m.has_replay || m.favorite) {
        if panel_button(ui, ("favorite", &m.id), star, "", (false, true)) {
            click = Some(HistoryClick::Favorite(m.id, !m.favorite));
        }
        let (glyph, color) =
            if m.favorite { (Icon::Star, paper::YELLOW.base) } else { (Icon::StarOutline, paper::INK_2) };
        icon(ui.draw, glyph, star.center(), 40.0, color);
    }
    click
}

/// Draws a small ink tag with `text`, slanted as the kit's tabs, from `at` on the left, centered on its line.
fn tag(draw: &mut Draw, fonts: &mut Fonts, text: &str, at: Vec2) {
    let w = fonts.width(Face::Rounded, text, 14.0) + 16.0;
    let rect = Rect::new(at.x, at.y - 11.0, w, 22.0);
    draw.push_transform(about_point(rect.center(), skew_x((-12f32).to_radians())));
    draw.rect(rect).color(paper::INK);
    draw.pop_transform();
    let center = rect.center();
    fonts.write(draw, Face::Rounded, text).center(center.x, center.y).size(14.0).color(Color::WHITE);
}

/// Draws the whole bio and music in the kit's modal; returns whether it was closed.
fn about(ui: &mut Ui<'_>, sheet: &Sheet, info: &Profile) -> bool {
    let closed = modal_frame(ui, sheet, ABOUT, &info.username);
    let (left, width) = (ABOUT.x() + 24.0, ABOUT.w() - 48.0);
    let mut y = ABOUT.y() + 92.0;
    let blocks = [("Bio", info.bio.as_deref()), ("Musique préférée", info.favorite_music.as_deref())];
    for (label, text) in blocks {
        let Some(text) = text.filter(|t| !t.is_empty()) else { continue };
        let fonts = &mut ui.cx.fonts;
        fonts.write(ui.draw, Face::Rounded, label).left(left, y).size(20.0).color(paper::INK_2);
        y += 28.0;
        for line in fonts.wrap(Face::Text, text, 18.0, width) {
            if y > ABOUT.bottom() - 24.0 {
                break;
            }
            fonts.write(ui.draw, Face::Text, line).left(left, y).size(18.0).color(paper::INK);
            y += 24.0;
        }
        y += 14.0;
    }
    closed
}

/// Writes `status` under the matches.
fn status_line(ui: &mut Ui<'_>, status: Option<(&str, Color)>) {
    if let Some((text, color)) = status {
        let at = vec2(MATCHES.center().x, MATCHES.bottom() + 15.0);
        ui.cx.fonts.write(ui.draw, Face::Text, text).center(at.x, at.y).size(18.0).color(color);
    }
}

fn win_rate(wins: i64, played: i64) -> String {
    if played == 0 {
        return "-".to_string();
    }
    format!("{wins} / {played} ({}%)", wins * 100 / played)
}

pub fn enter_profile(state: &State) -> Transition {
    let Some(auth) = &state.auth else {
        return Transition::Stay;
    };
    let core = load_core(auth.user_id, auth.username.clone(), auth.elo, Some(auth.token.clone()));

    Transition::Push(Screen::Profile(Box::new(ProfileData { core, edit: None, account: None })))
}

/// What comes back and the keys: E edits, C opens the account, D logs out. The clicks are in [`show_profile`].
pub fn update_profile(tick: &Tick, state: &mut State, p: &mut ProfileData) -> Transition {
    poll_core_profile(&mut p.core);
    p.core.history.poll();
    profile_edit::poll(state, p);

    if p.edit.is_some() {
        profile_edit::update(tick, p);
        return Transition::Stay;
    }
    if p.account.is_some() {
        return update_account(tick, state, p);
    }
    if !p.core.about_open {
        if tick.pressed(KeyCode::KeyE) {
            p.edit = Some(EditForm::open(&p.core.info));
            return Transition::Stay;
        }
        if tick.pressed(KeyCode::KeyC) {
            p.account = Some(AccountForm::open());
            return Transition::Stay;
        }
        if tick.pressed(KeyCode::KeyD) {
            return crate::menu::do_logout(state);
        }
    }
    update_core(tick, &mut p.core)
}

fn update_account(tick: &Tick, state: &mut State, p: &mut ProfileData) -> Transition {
    let Some(form) = p.account.as_mut() else {
        return Transition::Stay;
    };
    let outcome = account::update(tick, form);
    account_outcome(state, p, outcome)
}

fn account_outcome(state: &mut State, p: &mut ProfileData, outcome: Outcome) -> Transition {
    match outcome {
        Outcome::Stay => {}
        Outcome::Close => p.account = None,
        Outcome::LoggedOut(msg) => {
            let gone = crate::menu::forget_session(state);
            state.auth_form.status = Status::success(msg);
            return gone;
        }
        Outcome::Renamed(name) => {
            p.core.info.username.clone_from(&name);
            if let Some(auth) = state.auth.as_mut() {
                auth.username = name;
            }
        }
    }
    Transition::Stay
}

/// Shows one's own profile, and the modal open over it; returns where a click leads.
pub fn show_profile(ui: &mut Ui<'_>, gui: &mut Gui, state: &mut State, p: &mut ProfileData) -> Transition {
    let token = state.auth.as_ref().map(|a| a.token.clone());
    let pics = pictures(gui, &p.core.info);
    let hints = [
        Hint { key: "Échap", label: "Retour", square: false },
        Hint { key: "E", label: "Modifier", square: true },
        Hint { key: "C", label: "Compte", square: true },
        Hint { key: "D", label: "Déconnexion", square: true },
    ];
    let open = p.edit.is_some() || p.account.is_some() || p.core.about_open;
    let (mut more, mut click, mut outcome) = (false, None, Outcome::Stay);
    let frame = on_sheet(ui, gui, &hints, |ui, sheet, layer| match layer {
        Layer::Body => {
            more = identity(ui, &p.core, &pics, false);
            click = matches(ui, &mut p.core, true);
            status_line(ui, p.core.replay_status.shown_on_paper());
        }
        Layer::Over if open => ui.modal(|ui| {
            if p.edit.is_some() {
                profile_edit::show(ui, sheet, token.clone(), p);
            } else if let Some(form) = p.account.as_mut() {
                outcome = account::show(ui, sheet, form, token.clone());
            } else if about(ui, sheet, &p.core.info) {
                p.core.about_open = false;
            }
        }),
        Layer::Over => {}
    });

    if open {
        return account_outcome(state, p, outcome);
    }
    match frame.hint {
        _ if frame.back => return Transition::Pop,
        Some(0) => return Transition::Pop,
        Some(1) => p.edit = Some(EditForm::open(&p.core.info)),
        Some(2) => p.account = Some(AccountForm::open()),
        Some(_) => return crate::menu::do_logout(state),
        None => p.core.about_open = more,
    }
    act_on_history(state, &mut p.core, click)
}

/// Opens a player's profile. `friends`, when at hand, spares asking whether
/// they are one.
pub fn enter_other_profile(
    state: &State,
    user_id: Uuid,
    username: String,
    friends: Option<&FriendsData>,
) -> Transition {
    let token = state.auth.as_ref().map(|a| a.token.clone());
    let core = load_core(user_id, username, 0, token.clone());

    let (friendship, friendship_check_slot) = if let Some(f) = friends {
        (friendship_with(&f.friends, &f.sent, &f.received, core.user_id), None)
    } else if token.is_some() {
        let slot = http::get(http::api_url("friends"), token);
        (FriendshipStatus::Unknown, Some(slot.json()))
    } else {
        (FriendshipStatus::Unknown, None)
    };

    Transition::Push(Screen::OtherProfile(Box::new(OtherProfileData {
        core,
        friendship_check_slot,
        load_failed: false,
        friendship,
        friend_slot: None,
        friend_status: Status::Empty,
    })))
}

fn poll_friendship_check(p: &mut OtherProfileData) {
    if let Some(Ok(data)) = http::take(&mut p.friendship_check_slot) {
        p.friendship = friendship_with(&data.friends, &data.sent, &data.received, p.core.user_id);
    }
}

fn poll_friend(p: &mut OtherProfileData) {
    let Some(result) = http::take(&mut p.friend_slot) else {
        return;
    };
    match result {
        Ok(()) => {
            p.friend_status = Status::success("Demande envoyée !");
            p.friendship = FriendshipStatus::RequestSent;
        }
        Err(msg) => p.friend_status = Status::error(msg),
    }
}

fn add_friend(state: &State, p: &mut OtherProfileData) {
    if p.friend_slot.is_some() {
        return;
    }

    let token = state.auth.as_ref().map(|a| a.token.clone());
    let slot = http::post_json(http::api_url("friends"), &FriendRequest { user_id: p.core.user_id }, token);
    p.friend_slot = Some(slot.done());
    p.friend_status.clear();
}

/// What comes back and the keys: A asks them as a friend. The clicks are in [`show_other_profile`].
pub fn update_other_profile(tick: &Tick, state: &State, p: &mut OtherProfileData) -> Transition {
    poll_friendship_check(p);
    match poll_core_profile(&mut p.core) {
        Some(ProfileLoad::HttpError) => {
            p.load_failed = true;
            p.core.info.username = "Inconnu".to_owned();
        }
        Some(ProfileLoad::NetworkError) => {
            p.load_failed = true;
            p.core.info.username = "Erreur réseau".to_owned();
        }
        _ => {}
    }
    p.core.history.poll();
    poll_friend(p);
    if !p.core.about_open && tick.pressed(KeyCode::KeyA) && can_add(p) {
        add_friend(state, p);
    }
    update_core(tick, &mut p.core)
}

fn can_add(p: &OtherProfileData) -> bool {
    !p.load_failed && p.friendship == FriendshipStatus::NotFriends && p.friend_slot.is_none()
}

/// Shows another player's profile; returns where a click leads.
pub fn show_other_profile(ui: &mut Ui<'_>, gui: &mut Gui, state: &mut State, p: &mut OtherProfileData) -> Transition {
    let pics = pictures(gui, &p.core.info);
    let mut hints = vec![Hint { key: "Échap", label: "Retour", square: false }];
    if can_add(p) {
        hints.push(Hint { key: "A", label: "Ajouter en ami", square: true });
    }
    let said = match p.friendship {
        _ if p.friend_status.shown_on_paper().is_some() => None,
        FriendshipStatus::Friends => Some(("Vous êtes amis.", paper::INK_2)),
        FriendshipStatus::RequestSent => Some(("Demande d'ami envoyée.", paper::INK_2)),
        FriendshipStatus::RequestReceived => {
            Some(("Cette personne vous a demandé en ami: voyez l'écran Amis.", paper::INK_2))
        }
        _ => None,
    };
    let open = p.core.about_open;
    let (mut more, mut click) = (false, None);
    let frame = on_sheet(ui, gui, &hints, |ui, sheet, layer| match layer {
        Layer::Body => {
            more = identity(ui, &p.core, &pics, p.load_failed);
            click = matches(ui, &mut p.core, false);
            let status = p.friend_status.shown_on_paper().or(p.core.replay_status.shown_on_paper()).or(said);
            status_line(ui, status);
        }
        Layer::Over if open => {
            if ui.modal(|ui| about(ui, sheet, &p.core.info)) {
                p.core.about_open = false;
            }
        }
        Layer::Over => {}
    });

    if open {
        return Transition::Stay;
    }
    match frame.hint {
        _ if frame.back => return Transition::Pop,
        Some(0) => return Transition::Pop,
        Some(_) => add_friend(state, p),
        None => p.core.about_open = more,
    }
    act_on_history(state, &mut p.core, click)
}
