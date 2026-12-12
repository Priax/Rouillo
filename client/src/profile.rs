//! A player's profile, on the paper sheet: who they are on the left, their matches on the right. One's own profile
//! opens the forms to change it and the account; another's lets one ask them as a friend.

use aero::draw::Draw;
use aero::geom::Color;
use aero::image::Image;
use aero::input::KeyCode;
use aero::math::{vec2, Vec2};
use aero::menu::ContextMenu;
use aero::ui::{Role, Ui};
use aero::widgets::control;
use shared::api::{Friend, FriendRequest, MatchEntry, Profile, Uuid};

use crate::account::{self, AccountForm, Outcome};
use crate::dialog::Dialog;
use crate::history::History;
use crate::http;
use crate::nav::Transition;
use crate::profile_edit::{self, EditForm};
use crate::profile_pictures::{self as pictures_ui, Action, MenuState, Picture, Uploads};
use crate::state::{FriendsData, FriendshipStatus, OtherProfileData, ProfileCore, ProfileData, Screen, State};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::{
    about as about_point, icon_button, modal_frame, panel, panel_button, portrait, round_frame, skew_x, Sheet,
};
use crate::ui::widgets::sounds;
use crate::ui::{Face, Fonts, Gui, Hint, Icon, Rect, Typeset};

/// The banner's bottom edge: it runs from the top of the view, under the header, across the sheet.
const BANNER_BOTTOM: f32 = 204.0;
/// Who the player is, under the banner: the picture on its edge, the name, the statistics and the start of the bio.
const ID: Rect = Rect::new(40.0, 204.0, 300.0, 242.0);
const PICTURE: f32 = 104.0;
const STATS_TOP: f32 = 292.0;
const STAT_H: f32 = 27.0;
const BIO_TOP: f32 = 404.0;
const MORE: Rect = Rect::new(232.0, 420.0, 108.0, 28.0);
/// The matches, a page of rows under the title, over the banner.
const MATCHES: Rect = Rect::new(360.0, 136.0, 560.0, 310.0);
const ROWS_TOP: f32 = 186.0;
const ROW_H: f32 = 51.0;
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
        picture_menu: MenuState::Closed,
        enlarged: None,
        profile_slot: Some(profile_slot),
        favorite_slot: None,
    }
}

/// Returns whether something is open over the profile: the whole bio, a picture's menu or a picture in full.
const fn overlaid(core: &ProfileCore) -> bool {
    core.about_open || !matches!(core.picture_menu, MenuState::Closed) || core.enlarged.is_some()
}

/// Closes what is open over the profile on Escape, or else leaves; Left and Right turn the matches' pages. Returns
/// where Escape leads.
fn update_core(tick: &Tick, core: &mut ProfileCore, dialog: &mut Option<Dialog>) -> Transition {
    core.history.fit(ROWS);
    match http::take(&mut core.favorite_slot) {
        Some(Ok(())) => core.history.fetch(),
        Some(Err(e)) => *dialog = Some(Dialog::failed("Favori", e)),
        None => {}
    }
    if overlaid(core) {
        if tick.back() {
            core.about_open = false;
            core.enlarged = None;
            if core.picture_menu == MenuState::Open {
                core.picture_menu = MenuState::Closing;
            }
        }
        if core.picture_menu == MenuState::Shut {
            core.picture_menu = MenuState::Closed;
        }
        return Transition::Stay;
    }
    for (key, by) in
        [(KeyCode::ArrowLeft, -1), (KeyCode::ArrowRight, 1), (KeyCode::Home, isize::MIN), (KeyCode::End, isize::MAX)]
    {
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
        Some(HistoryClick::Replay(id, slot)) => crate::replay::open(state, id, slot),
        Some(HistoryClick::Favorite(id, on)) => {
            if let (Some(auth), None) = (state.auth.as_ref(), &core.favorite_slot) {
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

impl Pictures {
    const fn get(&self, picture: Picture) -> Option<&Image> {
        match picture {
            Picture::Avatar => self.avatar.as_ref(),
            Picture::Banner => self.banner.as_ref(),
        }
    }
}

fn pictures(gui: &mut Gui, info: &Profile) -> Pictures {
    Pictures {
        banner: gui.images.get_opt(info.banner_url.as_deref()),
        avatar: gui.images.get_opt(info.avatar_url.as_deref()),
    }
}

/// What a click on the player's side asks for.
#[derive(Default)]
struct IdentityClick {
    more: bool,
    picture: Option<(Picture, Action)>,
    /// Whether a picture's menu is open.
    menu: bool,
}

/// Makes `picture` in `zone` clickable, with its menu. A right-click opens it at the pointer; on one's own profile, so
/// does a click, or at `anchor` from the keyboard or a gamepad. On another's, a click shows the picture in full, and
/// their picture not set does nothing. `busy` is `Some` on one's own profile, with whether an upload is under way.
/// Returns how lit it is, from hover or focus, what was asked, and whether its menu is open.
fn picture_zone(
    ui: &mut Ui<'_>,
    sheet: &Sheet,
    (picture, zone, anchor): (Picture, Rect, Vec2),
    (set, busy, closing): (bool, Option<bool>, bool),
) -> (f32, Option<Action>, bool) {
    if busy.is_none() && !set {
        return (0.0, None, false);
    }
    let (response, visual) = control(ui, picture.name(), zone, true, Role::Button, picture.name());
    let response = sounds(response);
    let lit = if visual.focused { 1.0 } else { visual.hover };
    let (mut asked, mut open_at) = (None, None);
    if response.clicked && busy.is_none() {
        asked = Some(Action::Enlarge);
    } else if response.clicked {
        let pointer = ui.cx.input.pointer().filter(|_| !response.focus_visible);
        open_at = Some(pointer.map_or(anchor, |p| sheet.tilt().inverse().transform_point2(sheet.to_kit(p))));
    }
    let entries = pictures_ui::entries(set, busy);
    let menu = ContextMenu::new(&entries).open_at(open_at).closing(closing);
    let key = (picture.name(), "menu");
    let picked = menu.show(ui, key, zone, &response);
    (lit, asked.or(picked), ContextMenu::<Action>::is_open(ui, key))
}

/// Draws the banner and, under it, who the player is; their pictures answer clicks as [`picture_zone`] says, with
/// `busy`.
fn identity(
    ui: &mut Ui<'_>,
    sheet: &Sheet,
    (core, busy): (&ProfileCore, Option<bool>),
    pics: &Pictures,
    failed: bool,
) -> IdentityClick {
    let mut click = IdentityClick::default();
    // Past the view's edges, which the sheet's turn would otherwise uncover.
    let reach = sheet.reach();
    let banner = Rect::new(reach.x() - 40.0, reach.y() - 60.0, reach.w() + 80.0, BANNER_BOTTOM - reach.y() + 60.0);
    let center = vec2(ID.x() + 20.0 + PICTURE / 2.0, BANNER_BOTTOM);
    let frame = Rect::new(center.x - PICTURE / 2.0, center.y - PICTURE / 2.0, PICTURE, PICTURE);
    let info = &core.info;
    // The banner answers above the matches, where nothing lies over it.
    let banner_zone = Rect::new(reach.x(), reach.y(), reach.w(), MATCHES.y() - reach.y());
    let banner_anchor = vec2(ID.x(), MATCHES.y() - 40.0);
    let closing = core.picture_menu == MenuState::Closing;
    let banner_at = (Picture::Banner, banner_zone, banner_anchor);
    let (banner_lit, banner_ask, banner_menu) =
        picture_zone(ui, sheet, banner_at, (Picture::Banner.url(info).is_some(), busy, closing));
    let avatar_at = (Picture::Avatar, frame, center + PICTURE * 0.35);
    let (avatar_lit, avatar_ask, avatar_menu) =
        picture_zone(ui, sheet, avatar_at, (Picture::Avatar.url(info).is_some(), busy, closing));
    click.picture = banner_ask.map(|a| (Picture::Banner, a)).or(avatar_ask.map(|a| (Picture::Avatar, a)));
    click.menu = banner_menu || avatar_menu;

    let draw = &mut *ui.draw;
    match &pics.banner {
        Some(picture) => cover(draw, picture, banner),
        None => {
            // Lighter than the header, which lies over it in the same hue.
            draw.rect(banner).color(crate::theme::mix(paper::BLUE.base, Color::WHITE, 0.55));
            crate::ui::paper::halftone_alpha(draw, &banner.corners(), banner.min, 0.3);
        }
    }
    let rule = crate::theme::mix(paper::INK, paper::ACCENT, banner_lit);
    draw.rect(Rect::new(banner.x(), BANNER_BOTTOM - 3.0, banner.w(), 3.0)).color(rule);
    round_frame(draw, center, PICTURE / 2.0 + 3.0);
    portrait(draw, center, PICTURE, (&info.username, pics.avatar.as_ref()));
    if avatar_lit > 0.0 {
        let ring = paper::ACCENT.with_alpha(avatar_lit);
        draw.circle(center, PICTURE / 2.0 + 3.0).stroke(ring, 4.0);
    }

    let fonts = &mut ui.cx.fonts;
    let text_x = frame.right() + 16.0;
    let name = fonts.fit(Face::Rounded, &info.username, 26.0, ID.right() - 16.0 - text_x);
    fonts.write(draw, Face::Rounded, &name).left(text_x, BANNER_BOTTOM + 22.0).size(26.0).color(paper::INK);
    let elo = format!("ELO {}", info.elo);
    fonts.write(draw, Face::Rounded, &elo).left(text_x, BANNER_BOTTOM + 50.0).size(20.0).color(paper::INK_2);

    let (left, right) = (ID.x() + 18.0, ID.right() - 18.0);
    let middle = (STATS_TOP + BIO_TOP) / 2.0;
    if failed {
        fonts
            .write(draw, Face::Text, "Profil introuvable.")
            .center(ID.center().x, middle)
            .size(20.0)
            .color(paper::DANGER);
        return click;
    }
    if core.profile_slot.is_some() {
        fonts.write(draw, Face::Text, "Chargement…").center(ID.center().x, middle).size(20.0).color(paper::INK_2);
        return click;
    }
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
    click.more = more && panel_button(ui, "more", MORE, "Voir plus", (false, true));
    click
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
        let at = |k: f32| {
            let x = MATCHES.right() - 18.0 - PAGE_BUTTON - k * (PAGE_BUTTON + 8.0);
            Rect::new(x, title_y - PAGE_BUTTON / 2.0, PAGE_BUTTON, PAGE_BUTTON)
        };
        let (first, prev, next, last) = (at(3.0), at(2.0), at(1.0), at(0.0));
        let text = format!("Page {} sur {pages}", page + 1);
        let fonts = &mut ui.cx.fonts;
        fonts.write(ui.draw, Face::Text, &text).right(first.x() - 12.0, title_y).size(18.0).color(paper::INK_2);
        let turns = [
            (first, isize::MIN, Icon::First),
            (prev, -1, Icon::Previous),
            (next, 1, Icon::Next),
            (last, isize::MAX, Icon::Last),
        ];
        for (rect, by, glyph) in turns {
            let can = if by < 0 { page > 0 } else { page + 1 < pages };
            if icon_button(ui, ("page", by), rect, (glyph, 30.0, paper::INK), can) {
                core.history.turn(by, total);
            }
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
        let (glyph, color) =
            if m.favorite { (Icon::Star, paper::YELLOW.base) } else { (Icon::StarOutline, paper::INK_2) };
        if icon_button(ui, ("favorite", &m.id), star, (glyph, 40.0, color), true) {
            click = Some(HistoryClick::Favorite(m.id, !m.favorite));
        }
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

/// Does what a picture's menu or a click on another's picture asked for, and keeps whether a menu is open. `uploads`
/// change one's own.
fn take_picture(core: &mut ProfileCore, click: &IdentityClick, uploads: Option<(&mut Uploads, Option<String>)>) {
    core.picture_menu = match core.picture_menu {
        _ if click.menu => MenuState::Open,
        MenuState::Open | MenuState::Closing => MenuState::Shut,
        state => state,
    };
    match (click.picture, uploads) {
        (Some((picture, Action::Enlarge)), _) => core.enlarged = Some(picture),
        (Some((picture, Action::Change)), Some((uploads, _))) => uploads.change(picture),
        (Some((picture, Action::Remove)), Some((uploads, token))) => uploads.remove(picture, token),
        _ => {}
    }
}

/// Shows the picture asked for in full, until its window is closed.
fn enlarged(ui: &mut Ui<'_>, sheet: &Sheet, core: &mut ProfileCore, pics: &Pictures) {
    if let Some(picture) = core.enlarged {
        if pictures_ui::show_enlarged(ui, sheet, picture, pics.get(picture)) {
            core.enlarged = None;
        }
    }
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

    Transition::Push(Screen::Profile(Box::new(ProfileData {
        core,
        edit: None,
        account: None,
        uploads: Uploads::default(),
    })))
}

/// What comes back and the keys: E edits, C opens the account, D logs out. The clicks are in [`show_profile`].
pub fn update_profile(tick: &Tick, state: &mut State, p: &mut ProfileData) -> Transition {
    poll_core_profile(&mut p.core);
    p.core.history.poll();
    profile_edit::poll(p, &mut state.dialog);
    p.uploads.poll(state, &mut p.core.info);

    if p.edit.is_some() {
        profile_edit::update(tick, p);
        return Transition::Stay;
    }
    if p.account.is_some() {
        return update_account(tick, state, p);
    }
    if !overlaid(&p.core) {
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
    update_core(tick, &mut p.core, &mut state.dialog)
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
            state.dialog = Some(Dialog::done("Compte", msg));
            return gone;
        }
        Outcome::Renamed(name) => {
            p.account = None;
            p.core.info.username.clone_from(&name);
            if let Some(auth) = state.auth.as_mut() {
                auth.username = name;
            }
            state.dialog = Some(Dialog::done("Pseudo", "Votre pseudo a été changé."));
        }
        Outcome::Done(title, msg) => {
            p.account = None;
            state.dialog = Some(Dialog::done(title, msg));
        }
        Outcome::Failed(title, msg) => state.dialog = Some(Dialog::failed(title, msg)),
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
    let open = p.edit.is_some() || p.account.is_some() || overlaid(&p.core);
    let window = p.edit.is_some() || p.account.is_some() || p.core.about_open || p.core.enlarged.is_some();
    let (mut id, mut click, mut outcome) = (IdentityClick::default(), None, Outcome::Stay);
    let frame = on_sheet(ui, gui, &hints, |ui, sheet, layer| match layer {
        Layer::Body => {
            id = identity(ui, sheet, (&p.core, Some(p.uploads.busy())), &pics, false);
            click = matches(ui, &mut p.core, true);
            status_line(ui, p.uploads.status.shown_on_paper());
        }
        Layer::Over if window => ui.modal(|ui| {
            if p.core.enlarged.is_some() {
                enlarged(ui, sheet, &mut p.core, &pics);
            } else if p.edit.is_some() {
                profile_edit::show(ui, sheet, token.clone(), p);
            } else if let Some(form) = p.account.as_mut() {
                outcome = account::show(ui, sheet, form, token.clone());
            } else if about(ui, sheet, &p.core.info) {
                p.core.about_open = false;
            }
        }),
        Layer::Over => {}
    });
    take_picture(&mut p.core, &id, Some((&mut p.uploads, token)));

    if open {
        return account_outcome(state, p, outcome);
    }
    match frame.hint {
        _ if frame.back => return Transition::Pop,
        Some(0) => return Transition::Pop,
        Some(1) => p.edit = Some(EditForm::open(&p.core.info)),
        Some(2) => p.account = Some(AccountForm::open()),
        Some(_) => return crate::menu::do_logout(state),
        None => p.core.about_open = id.more,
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
    })))
}

fn poll_friendship_check(p: &mut OtherProfileData) {
    if let Some(Ok(data)) = http::take(&mut p.friendship_check_slot) {
        p.friendship = friendship_with(&data.friends, &data.sent, &data.received, p.core.user_id);
    }
}

fn poll_friend(p: &mut OtherProfileData, dialog: &mut Option<Dialog>) {
    let Some(result) = http::take(&mut p.friend_slot) else {
        return;
    };
    match result {
        Ok(()) => {
            *dialog = Some(Dialog::done("Ami", format!("Demande d'ami envoyée à {}.", p.core.info.username)));
            p.friendship = FriendshipStatus::RequestSent;
        }
        Err(msg) => *dialog = Some(Dialog::failed("Ami", msg)),
    }
}

fn add_friend(state: &State, p: &mut OtherProfileData) {
    if p.friend_slot.is_some() {
        return;
    }

    let token = state.auth.as_ref().map(|a| a.token.clone());
    let slot = http::post_json(http::api_url("friends"), &FriendRequest { user_id: p.core.user_id }, token);
    p.friend_slot = Some(slot.done());
}

/// What comes back and the keys: A asks them as a friend. The clicks are in [`show_other_profile`].
pub fn update_other_profile(tick: &Tick, state: &mut State, p: &mut OtherProfileData) -> Transition {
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
    poll_friend(p, &mut state.dialog);
    if !overlaid(&p.core) && tick.pressed(KeyCode::KeyA) && can_add(p) {
        add_friend(state, p);
    }
    update_core(tick, &mut p.core, &mut state.dialog)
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
        FriendshipStatus::Friends => Some(("Vous êtes amis.", paper::INK_2)),
        FriendshipStatus::RequestSent => Some(("Demande d'ami envoyée.", paper::INK_2)),
        FriendshipStatus::RequestReceived => {
            Some(("Cette personne vous a demandé en ami: voyez l'écran Amis.", paper::INK_2))
        }
        _ => None,
    };
    let open = overlaid(&p.core);
    let (mut id, mut click) = (IdentityClick::default(), None);
    let frame = on_sheet(ui, gui, &hints, |ui, sheet, layer| match layer {
        Layer::Body => {
            id = identity(ui, sheet, (&p.core, None), &pics, p.load_failed);
            click = matches(ui, &mut p.core, false);
            status_line(ui, said);
        }
        Layer::Over if p.core.enlarged.is_some() => ui.modal(|ui| enlarged(ui, sheet, &mut p.core, &pics)),
        Layer::Over if p.core.about_open => {
            if ui.modal(|ui| about(ui, sheet, &p.core.info)) {
                p.core.about_open = false;
            }
        }
        Layer::Over => {}
    });
    take_picture(&mut p.core, &id, None);

    if open {
        return Transition::Stay;
    }
    match frame.hint {
        _ if frame.back => return Transition::Pop,
        Some(0) => return Transition::Pop,
        Some(_) => add_friend(state, p),
        None => p.core.about_open = id.more,
    }
    act_on_history(state, &mut p.core, click)
}
