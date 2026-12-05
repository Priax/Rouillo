//! The room's lobby on the paper sheet, after the kit's RoomLobby: the players, the rules and the chat side by side,
//! where the room stands under them with the main button, and a modal to invite a friend.

use aero::draw::Draw;
use aero::input::KeyCode;
use aero::math::vec2;
use aero::ui::{Role, Sense, Ui};
use aero::widgets::control;
use shared::api::Uuid;
use shared::{ClientMessage, LobbyInfo, PuyoType, RoomSetting};

use super::{
    apply_size, cpu_seat_at, edit_cpu, edits_cpus, has_sides, leave_room, may_add_cpu, open_invite, setting_value,
    step_team, team_picker,
};
use crate::connection::Connection;
use crate::nav::Transition;
use crate::solo::foes::Picked;
use crate::sprites::{self, Mood, Puyo};
use crate::state::{Invite, Network, Room, State};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::{dashed_box, modal_frame, panel, panel_button, Sheet};
use crate::ui::rows::{self, Value};
use crate::ui::widgets::sounds;
use crate::ui::{Face, Fonts, Gui, Hint, Icon, Rect, Typeset};
use crate::{board_size, http};

const PLAYERS: Rect = Rect::new(40.0, 106.0, 250.0, 270.0);
const RULES: Rect = Rect::new(310.0, 106.0, 370.0, 270.0);
const CHAT: Rect = Rect::new(700.0, 106.0, 220.0, 270.0);
const STATUS: Rect = Rect::new(40.0, 394.0, 612.0, 52.0);
const LAUNCH: Rect = Rect::new(682.0, 394.0, 230.0, 52.0);
const ADD_CPU: Rect = Rect::new(59.0, 323.0, 212.0, 40.0);
/// The players' rows: where they start, their height, and the room for them inside the panel.
const ROWS_TOP: f32 = 150.0;
const ROW_H: f32 = 40.0;
const RULE_H: f32 = 45.0;
const LOOK: rows::Look = rows::Look { label_end: 424.0, value_x: 563.0, arrow_dx: 78.0, cell: 30.0, text: 22.0 };
const KINDS: [PuyoType; 5] = [PuyoType::Red, PuyoType::Blue, PuyoType::Green, PuyoType::Yellow, PuyoType::Purple];

/// The invitation modal, its rows and how many fit.
const MODAL: Rect = Rect::new(250.0, 100.0, 460.0, 340.0);
const INVITE_TOP: f32 = 166.0;
const INVITE_H: f32 = 44.0;
const INVITES: usize = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Rule {
    Setting(RoomSetting, &'static str),
    /// The board's columns and rows, changed in their own view.
    Size,
}

const RULE_ROWS: [Rule; 6] = [
    Rule::Setting(RoomSetting::StartingLevel, "Niveau"),
    Rule::Setting(RoomSetting::Colors, "Couleurs"),
    Rule::Size,
    Rule::Setting(RoomSetting::MaxPlayers, "Joueurs"),
    Rule::Setting(RoomSetting::Pause, "Pause"),
    Rule::Setting(RoomSetting::FriendsOnly, "Amis seuls"),
];

/// What the main button does, if there is one: its label, and whether it may be pressed now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Launch {
    Start(bool),
    Cancel,
    TakeSeat,
}

impl Launch {
    const fn label(self) -> &'static str {
        match self {
            Self::Start(_) => "Lancer la partie",
            Self::Cancel => "Annuler",
            Self::TakeSeat => "Prendre la place",
        }
    }

    /// The key band's word for it.
    const fn hint(self) -> &'static str {
        match self {
            Self::Start(_) => "Lancer",
            Self::Cancel => "Annuler",
            Self::TakeSeat => "S'asseoir",
        }
    }

    const fn enabled(self) -> bool {
        !matches!(self, Self::Start(false))
    }
}

/// Where the room stands, said in the dashed box, and the main button under it. In a Puyo 99 lobby, `bots_in` is the
/// seconds before CPUs take the seats left.
fn status(info: &LobbyInfo, maintenance: bool, bots_in: Option<f64>) -> (String, Option<Launch>) {
    let counting = info.countdown.map(|n| format!("La partie commence dans {n}…"));
    if maintenance {
        return ("Le serveur redémarre…".into(), None);
    }
    if info.puyo99.is_some() {
        let text = counting.unwrap_or_else(|| match bots_in.filter(|&secs| secs > 0.0) {
            Some(secs) => {
                let secs = secs.ceil() as u32;
                format!("En attente des 99 joueurs. Des CPU prennent les places dans {}:{:02}.", secs / 60, secs % 60)
            }
            None => "En attente des 99 joueurs…".into(),
        });
        return (text, None);
    }
    if info.your_slot == 0 {
        if info.players < info.settings.max_players && info.countdown.is_none() {
            return ("Vous regardez ce salon. Une place est libre.".into(), Some(Launch::TakeSeat));
        }
        return (counting.unwrap_or_else(|| "Vous regardez ce salon.".into()), None);
    }
    if let Some(text) = counting {
        return (text, info.is_host.then_some(Launch::Cancel));
    }
    if !info.is_host {
        return ("En attente de l'hôte…".into(), None);
    }
    let (text, ready) = if info.players < 2 {
        ("En attente d'un 2e joueur…", false)
    } else if !has_sides(info) {
        ("Tout le monde est dans la même équipe.", false)
    } else if info.connected < info.players {
        ("Un joueur est déconnecté…", false)
    } else {
        ("Tout est prêt: lancez quand vous voulez.", true)
    };
    (text.into(), Some(Launch::Start(ready)))
}

fn press(launch: Launch, info: &LobbyInfo) -> Option<ClientMessage> {
    match launch {
        Launch::Start(false) => None,
        Launch::TakeSeat => Some(ClientMessage::JoinRoom { id: info.id }),
        Launch::Start(true) | Launch::Cancel => Some(ClientMessage::ToggleCountdown),
    }
}

/// Whether the rules may change now.
fn editable(info: &LobbyInfo) -> bool {
    info.is_host && info.countdown.is_none() && info.puyo99.is_none()
}

/// What `rule` asks the server for a step of `dir`, or `None` for the size, which opens its view.
fn step(rule: Rule, dir: i32) -> Option<ClientMessage> {
    match rule {
        Rule::Setting(setting, _) => Some(ClientMessage::SetRoomSetting { setting, dir }),
        Rule::Size => None,
    }
}

fn change(room: &mut Room, conn: &mut Connection, rule: Rule, dir: i32) {
    match step(rule, dir) {
        Some(message) if editable(&room.info) => conn.send(&message),
        Some(_) => {}
        None => room.sizing = true,
    }
}

/// How many players' rows fit in the panel.
fn rows_in_sight(info: &LobbyInfo) -> usize {
    let bottom = if may_add_cpu(info) { ADD_CPU.y() - 6.0 } else { PLAYERS.bottom() - 10.0 };
    ((bottom - ROWS_TOP) / ROW_H) as usize
}

/// What the lobby does with the keys and the server's answers; its clicks are in [`show`].
pub fn update(tick: &Tick, state: &mut State) {
    let State { room, auth, net: Network { conn, maintenance, .. }, .. } = state;
    let Some(room) = room.as_mut() else { return };

    if let Some(Ok(data)) = http::take(&mut room.invite.slot) {
        room.invite.friends = data.friends;
    }
    if room.invite.open {
        let pages = room.invite.friends.len().div_ceil(INVITES).max(1);
        room.invite.pager.clamp(pages);
        if tick.back() {
            room.invite.open = false;
        }
        for (key, by) in [(KeyCode::ArrowLeft, -1), (KeyCode::ArrowRight, 1)] {
            if tick.pressed(key) {
                let page = room.invite.pager.page().saturating_add_signed(by);
                room.invite.pager.go(page, pages);
            }
        }
        return;
    }
    if room.info.countdown.is_some() {
        room.sizing = false;
        room.cpu_edit = None;
        room.cpu_picking = None;
    }
    if room.sizing {
        let action = board_size::update_keys(tick, editable(&room.info));
        apply_size(room, conn, action);
        return;
    }
    if room.cpu_edit.is_some() {
        let seat = room.cpu_edit.and_then(|(i, _)| cpu_seat_at(&room.info, i));
        if let Some(cursor) = room.cpu_picking.as_mut() {
            match crate::solo::foes::update_pick(tick, cursor) {
                Some(Picked::Style(style)) => {
                    if let Some(seat) = seat {
                        conn.send(&seat.with_style(style));
                    }
                    room.cpu_picking = None;
                }
                Some(Picked::Cancel) => room.cpu_picking = None,
                None => {}
            }
            return;
        }
        match seat.and_then(|seat| crate::cpu_seat::update_keys(tick, seat, &mut room.cpu_row)) {
            Some(crate::cpu_seat::Action::Close) => room.cpu_edit = None,
            Some(crate::cpu_seat::Action::Send(message)) => conn.send(&message),
            Some(crate::cpu_seat::Action::Pick) => {
                room.cpu_picking = seat.map(|seat| crate::solo::foes::cell_of(seat.style));
            }
            None => {}
        }
        return;
    }
    if tick.typing() {
        if tick.back() {
            room.chat.release_keyboard();
        }
        return;
    }
    if tick.back() {
        leave_room(room, conn);
        return;
    }
    let count = RULE_ROWS.len();
    let at = room.rule_row.min(count - 1);
    if tick.pressed(KeyCode::ArrowUp) {
        room.rule_row = (at + count - 1) % count;
    }
    if tick.pressed(KeyCode::ArrowDown) {
        room.rule_row = (at + 1) % count;
    }
    for (key, dir) in [(KeyCode::ArrowLeft, -1), (KeyCode::ArrowRight, 1)] {
        if tick.pressed(key) {
            change(room, conn, RULE_ROWS[at], dir);
        }
    }
    if tick.pressed(KeyCode::KeyC) {
        room.chat.take_keyboard();
    }
    if tick.pressed(KeyCode::KeyE) {
        if let Some(i) = team_picker(&room.info) {
            let team = step_team(room.info.teams.get(i).copied().flatten(), 1);
            conn.send(&ClientMessage::SetTeam { team });
        }
    }
    if tick.pressed(KeyCode::KeyI) && room.info.your_slot != 0 && auth.is_some() {
        open_invite(&mut room.invite, auth.as_ref().map(|a| a.token.clone()));
    }
    if tick.pressed(KeyCode::Enter) || tick.pressed(KeyCode::NumpadEnter) {
        let bots_in = room.puyo99_fill_at.map(|at| at - crate::connection::now_secs());
        if let Some(message) = status(&room.info, *maintenance, bots_in).1.and_then(|l| press(l, &room.info)) {
            conn.send(&message);
        }
    }
}

/// What a click on the sheet asked.
#[derive(Clone, Copy)]
enum Click {
    Team,
    Cpu(usize),
    AddCpu,
    Rule(Rule, i32),
    Launch,
    Invite,
    Leave,
}

/// Shows the lobby; returns where a click leads.
pub fn show(ui: &mut Ui<'_>, gui: &mut Gui, state: &mut State) -> Transition {
    let State { room, auth, net: Network { conn, maintenance, .. }, .. } = state;
    let Some(room) = room.as_mut() else { return Transition::Stay };
    let bots_in = room.puyo99_fill_at.map(|at| (at - crate::connection::now_secs()).max(0.0));
    if bots_in.is_some_and(|secs| secs > 0.0) {
        ui.cx.request_redraw();
    }
    // The CPU's character is picked on the whole screen, as an opponent's in Solo.
    if let (Some(cursor), Some(seat)) =
        (room.cpu_picking.as_mut(), room.cpu_edit.and_then(|(i, _)| cpu_seat_at(&room.info, i)))
    {
        match crate::solo::foes::show_pick(ui, gui, cursor, (seat.style, "Choisissez le personnage du CPU.", "CPU")) {
            Some(Picked::Style(style)) => {
                conn.send(&seat.with_style(style));
                room.cpu_picking = None;
            }
            Some(Picked::Cancel) => room.cpu_picking = None,
            None => {}
        }
        return Transition::Stay;
    }
    let (said, launch) = status(&room.info, *maintenance, bots_in);
    let may_invite = room.info.your_slot != 0 && auth.is_some();

    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered());
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let mut hints = vec![(Hint { key: "Échap", label: "Quitter", square: false }, Click::Leave)];
    if team_picker(&room.info).is_some() {
        hints.push((Hint { key: "E", label: "Équipe", square: true }, Click::Team));
    }
    if may_invite {
        hints.push((Hint { key: "I", label: "Inviter", square: true }, Click::Invite));
    }
    if let Some(launch) = launch.filter(|l| l.enabled()) {
        hints.push((Hint { key: "Entrée", label: launch.hint(), square: false }, Click::Launch));
    }
    let shown: Vec<_> = hints.iter().map(|(hint, _)| *hint).collect();
    let hint = sheet.foot(ui, &shown);
    sheet.paper(ui.draw);

    // The content follows the paper's slope, as the menus' tiles do.
    ui.draw.push_transform(sheet.tilt());
    let mut click = hint.map(|k| hints.swap_remove(k).1);
    info_line(ui.draw, &mut ui.cx.fonts, &room.info);
    if let Some(c) = players(ui, &room.info, &mut room.players_first) {
        click = Some(c);
    }
    if let Some(c) = rules(ui, room) {
        click = Some(c);
    }
    panel(ui.draw, CHAT);
    ui.cx.fonts.write(ui.draw, Face::Rounded, "Discussion").left(CHAT.x() + 17.0, 126.0).size(26.0).color(paper::INK);
    let inside = Rect::new(CHAT.x() + 15.0, 146.0, CHAT.w() - 30.0, CHAT.bottom() - 15.0 - 146.0);
    if let Some(text) = room.chat.show_paper(ui, inside) {
        conn.send(&ClientMessage::Chat { text });
    }
    dashed_box(ui.draw, &mut ui.cx.fonts, STATUS, (&said, paper::INK), 1.0);
    if let Some(launch) = launch {
        if crate::ui::paper::button(ui, "launch", LAUNCH, launch.label(), (true, launch.enabled())) {
            click = Some(Click::Launch);
        }
    }
    ui.draw.pop_transform();
    // A Puyo 99 room is named after its mode: the players wait in it.
    let head =
        if room.info.puyo99.is_some() { ("Salle d'attente", "Puyo 99") } else { (&*room.info.name, "Multijoueur") };
    sheet.head(ui.draw, &mut ui.cx.fonts, (head.0, Some(head.1)), paper::GREEN);
    if sheet.back(ui) {
        click = Some(Click::Leave);
    }
    if let Some(n) = room.info.countdown {
        let text = n.to_string();
        ui.cx
            .fonts
            .write(ui.draw, Face::Rounded, &text)
            .center(480.0, 270.0)
            .size(180.0)
            .color(paper::ACCENT)
            .outlined(paper::GREEN.shade);
    }
    // One modal at most: the invitation, the board's size or a CPU's seat.
    let overlay = room.invite.open || room.sizing || room.cpu_edit.is_some();
    if room.invite.open {
        if let Some(user_id) = ui.modal(|ui| invite(ui, &sheet, &mut room.invite)) {
            conn.send(&ClientMessage::InviteFriend { user_id });
        }
    } else if room.sizing {
        let action = board_size::show(ui, &sheet, &room.info.settings.rules, editable(&room.info));
        apply_size(room, conn, action);
    } else if let Some(edit) = room.cpu_edit {
        if !edit_cpu(ui, &sheet, &room.info, (edit, (&mut room.cpu_row, &mut room.cpu_picking)), conn) {
            room.cpu_edit = None;
        }
    }
    ui.draw.pop_transform();
    if overlay {
        return Transition::Stay;
    }
    if let Some(click) = click {
        act(click, room, conn, auth.as_ref().map(|a| a.token.clone()), launch);
    }
    Transition::Stay
}

/// Does what a click asked.
fn act(click: Click, room: &mut Room, conn: &mut Connection, token: Option<String>, launch: Option<Launch>) {
    let info = &room.info;
    match click {
        Click::Team => {
            if let Some(i) = team_picker(info) {
                let team = step_team(info.teams.get(i).copied().flatten(), 1);
                conn.send(&ClientMessage::SetTeam { team });
            }
        }
        Click::Cpu(i) => {
            room.cpu_row = 0;
            room.cpu_edit = Some((i, info.names.len()));
        }
        Click::AddCpu => conn.send(&ClientMessage::AddCpu),
        Click::Rule(rule, dir) => change(room, conn, rule, dir),
        Click::Launch => {
            if let Some(message) = launch.and_then(|l| press(l, info)) {
                conn.send(&message);
            }
        }
        Click::Invite => open_invite(&mut room.invite, token),
        Click::Leave => leave_room(room, conn),
    }
}

/// Draws, right above the chat, who is away, who watches, and the room's number, which friends type to join it.
fn info_line(draw: &mut Draw, fonts: &mut Fonts, info: &LobbyInfo) {
    const SIZE: f32 = 20.0;
    let (mut end, middle) = (CHAT.right(), 92.0);
    let away = info.players.saturating_sub(info.connected);
    if away > 0 {
        let s = if away > 1 { "s" } else { "" };
        let text = format!("{away} déconnecté{s}");
        fonts.write(draw, Face::Text, &text).right(end, middle).size(SIZE).color(paper::RED.base);
        end -= fonts.width(Face::Text, &text, SIZE) + 18.0;
    }
    if info.spectators > 0 {
        end = crate::ui::paper::watchers(draw, fonts, (end, middle), u32::from(info.spectators), SIZE) - 18.0;
    }
    let number = format!("N° {}", info.id);
    fonts.write(draw, Face::Text, &number).right(end, middle).size(SIZE).color(paper::INK_2);
}

/// The players' panel; returns what a click on it asked.
fn players(ui: &mut Ui<'_>, info: &LobbyInfo, first: &mut usize) -> Option<Click> {
    panel(ui.draw, PLAYERS);
    let fonts = &mut ui.cx.fonts;
    fonts.write(ui.draw, Face::Rounded, "Joueurs").left(PLAYERS.x() + 23.0, 126.0).size(26.0).color(paper::INK);
    let count = format!("{}/{}", info.players, info.settings.max_players);
    fonts.write(ui.draw, Face::Rounded, &count).right(PLAYERS.right() - 23.0, 126.0).size(24.0).color(paper::INK);

    let seats = usize::from(info.settings.max_players).max(info.names.len());
    let sight = rows_in_sight(info);
    *first = (*first).min(seats.saturating_sub(sight));
    let wheel = ui.interact(ui.id("players wheel"), PLAYERS, Sense::SCROLL).wheel;
    if let Some((delta, _)) = wheel.filter(|(delta, _)| delta.y != 0.0) {
        let by = if delta.y > 0.0 { -1 } else { 1 };
        *first = first.saturating_add_signed(by).min(seats.saturating_sub(sight));
    }

    let own = usize::from(info.your_slot).checked_sub(1);
    let picker = team_picker(info);
    let mut clicked = None;
    for (k, i) in (*first..seats.min(*first + sight)).enumerate() {
        let rect = Rect::new(PLAYERS.x() + 7.0, ROWS_TOP + k as f32 * ROW_H, PLAYERS.w() - 14.0, ROW_H);
        let Some(name) = info.names.get(i) else {
            free_seat(ui.draw, &mut ui.cx.fonts, rect);
            continue;
        };
        let cpu = edits_cpus(info) && cpu_seat_at(info, i).is_some();
        let mine = picker == Some(i);
        if mine || cpu {
            let (response, visual) = control(ui, ("player", i), rect, true, Role::Button, name);
            if sounds(response).clicked {
                clicked = Some(if mine { Click::Team } else { Click::Cpu(i) });
            }
            if visual.hover > 0.5 || visual.focused {
                ui.draw.rect(Rect::new(rect.x(), rect.y() + 2.0, rect.w(), rect.h() - 4.0)).color(paper::ACCENT);
            }
        }
        let team = info.teams.get(i).copied().flatten();
        let host = own == Some(i) && info.is_host;
        player(ui.draw, &mut ui.cx.fonts, rect, (i, name), (team, host, info.cpus.get(i).copied().flatten().is_some()));
    }
    if may_add_cpu(info) && panel_button(ui, "add cpu", ADD_CPU, "Ajouter un CPU", (false, true)) {
        clicked = Some(Click::AddCpu);
    }
    clicked
}

/// One player: a puyo, the name, a star for oneself as the host, and the team as a dot and a word.
fn player(
    draw: &mut Draw,
    fonts: &mut Fonts,
    rect: Rect,
    (i, name): (usize, &str),
    (team, host, cpu): (Option<u8>, bool, bool),
) {
    let middle = rect.center().y;
    let kind = team.map_or(KINDS[i % KINDS.len()], |t| KINDS[usize::from(t - 1) % KINDS.len()]);
    let mut puyo = Puyo::new(kind, (rect.x() + 12.0 + 16.0, middle), 13.0);
    puyo.mood = if cpu { Mood::Fierce } else { Mood::Awake };
    sprites::single(draw, &puyo);

    let (word, dot) = match team.and_then(crate::theme::team) {
        Some((word, _)) => (word, crate::theme::game::puyo(kind)),
        None => ("Solo", paper::INK_3),
    };
    let end = rect.right() - 12.0;
    let word_w = fonts.width(Face::Text, word, 16.0);
    fonts.write(draw, Face::Text, word).right(end, middle).size(16.0).color(paper::INK_2);
    let dot_x = end - word_w - 11.0;
    draw.circle(vec2(dot_x, middle), 4.5).color(dot);
    let mut name_end = dot_x - 14.0;
    if host {
        crate::ui::paper::icon(draw, Icon::Star, vec2(dot_x - 20.0, middle), 22.0, paper::YELLOW.shade);
        name_end -= 26.0;
    }
    let x = rect.x() + 12.0 + 32.0 + 10.0;
    let name = fonts.fit(Face::Text, name, 20.0, name_end - x);
    fonts.write(draw, Face::Text, &name).left(x, middle).size(20.0).color(paper::INK);
}

/// A seat nobody took: a dashed frame, slanted as the descriptions.
fn free_seat(draw: &mut Draw, fonts: &mut Fonts, rect: Rect) {
    let seat = Rect::new(rect.x() + 12.0, rect.y() + 2.0, rect.w() - 24.0, rect.h() - 4.0);
    draw.push_transform(crate::ui::paper::about(seat.center(), crate::ui::paper::skew_x((-10f32).to_radians())));
    let border = Rect { min: seat.min + 1.0, max: seat.max - 1.0 };
    let stroke = aero::path::Stroke::new(2.0).cap(aero::path::Cap::Butt).dashes(6.0, 4.0);
    draw.polygon(&border.corners()).stroke_with(paper::INK_3, stroke);
    draw.pop_transform();
    let middle = seat.center();
    fonts.write(draw, Face::Text, "Place libre").center(middle.x, middle.y).size(18.0).color(paper::INK_3);
}

/// The rules, as the settings' rows; returns what a click on them asked.
fn rules(ui: &mut Ui<'_>, room: &mut Room) -> Option<Click> {
    let info = &room.info;
    let editable = editable(info);
    let at = room.rule_row.min(RULE_ROWS.len() - 1);
    let mut clicked = None;
    for (k, &rule) in RULE_ROWS.iter().enumerate() {
        let rect = Rect::new(RULES.x(), RULES.y() + k as f32 * RULE_H, RULES.w(), RULE_H);
        let (label, text, value) = match rule {
            Rule::Setting(RoomSetting::Colors, label) => {
                let (low, high) = (*shared::COLORS.start() as usize, *shared::COLORS.end() as usize);
                let count = info.settings.rules.colors as usize;
                (label, String::new(), Some(Value::Colors { count, low, high }))
            }
            Rule::Setting(setting, label) => (label, setting_value(&info.settings, setting), None),
            Rule::Size => ("Taille", board_size::label(&info.settings.rules), None),
        };
        let value = value.unwrap_or(if rule == Rule::Size { Value::Opens(&text) } else { Value::Text(&text) });
        // A long value, as a level with its nuisance rows, keeps its arrows clear of it.
        let text_w = ui.cx.fonts.width(Face::Rounded, &text, LOOK.text);
        let look = rows::Look { arrow_dx: LOOK.arrow_dx.max(text_w / 2.0 + 22.0), ..LOOK };
        let response = rows::row(ui, k, (rect, look), (label, value), (k == at && editable, editable));
        if response.entered {
            room.rule_row = k;
        }
        if let Some(dir) = response.step {
            clicked = Some(Click::Rule(rule, dir));
        }
    }
    clicked
}

/// The kit's modal to invite a friend, a page at a time. Returns the friend invited, which closes it.
fn invite(ui: &mut Ui<'_>, sheet: &Sheet, invite: &mut Invite) -> Option<Uuid> {
    if modal_frame(ui, sheet, MODAL, "Inviter un ami") {
        invite.open = false;
    }

    let message = if invite.slot.is_some() {
        Some("Chargement…")
    } else if invite.friends.is_empty() {
        Some("Aucun ami pour l'instant.")
    } else {
        None
    };
    if let Some(message) = message {
        let middle = MODAL.center();
        ui.cx.fonts.write(ui.draw, Face::Text, message).center(middle.x, middle.y).size(22.0).color(paper::INK_2);
        return None;
    }
    let pages = invite.friends.len().div_ceil(INVITES);
    let mut invited = None;
    for (k, friend) in invite.pager.shown(&invite.friends, INVITES) {
        let rect = Rect::new(MODAL.x() + 11.0, INVITE_TOP + k as f32 * INVITE_H, MODAL.w() - 22.0, INVITE_H);
        let middle = rect.center().y;
        let kind = KINDS[friend.user_id.as_bytes()[0] as usize % KINDS.len()];
        sprites::single(ui.draw, &Puyo::new(kind, (rect.x() + 12.0 + 16.0, middle), 13.0));
        let button = Rect::new(rect.right() - 12.0 - 110.0, rect.y() + 5.0, 110.0, 34.0);
        let fonts = &mut ui.cx.fonts;
        let mut name_end = button.x() - 14.0;
        if friend.playing {
            let word_w = fonts.width(Face::Text, "En partie", 17.0);
            fonts.write(ui.draw, Face::Text, "En partie").right(name_end, middle).size(17.0).color(paper::INK_2);
            ui.draw.circle(vec2(name_end - word_w - 12.5, middle), 4.5).color(paper::RED.base);
            name_end -= word_w + 30.0;
        }
        let x = rect.x() + 12.0 + 32.0 + 10.0;
        let name = fonts.fit(Face::Text, &friend.username, 22.0, name_end - x);
        fonts.write(ui.draw, Face::Text, &name).left(x, middle).size(22.0).color(paper::INK);
        if panel_button(ui, ("invite", friend.user_id), button, "Inviter", (false, true)) {
            invited = Some(friend.user_id);
        }
    }
    if pages > 1 {
        let text = format!("Page {} sur {pages}: Gauche et Droite", invite.pager.page() + 1);
        let at = vec2(MODAL.center().x, MODAL.bottom() - 26.0);
        ui.cx.fonts.write(ui.draw, Face::Text, &text).center(at.x, at.y).size(18.0).color(paper::INK_2);
    }
    if invited.is_some() {
        invite.open = false;
    }
    invited
}

#[cfg(test)]
mod tests {
    use shared::RoomSettings;

    use super::*;

    fn lobby(teams: Vec<Option<u8>>) -> LobbyInfo {
        LobbyInfo {
            id: 1,
            name: "r".into(),
            settings: RoomSettings { max_players: 4, ..RoomSettings::default() },
            players: teams.len() as u8,
            connected: teams.len() as u8,
            your_slot: 1,
            is_host: true,
            countdown: None,
            ranked: None,
            names: teams.iter().map(|_| "p".into()).collect(),
            cpu_seats: true,
            cpus: vec![None; teams.len()],
            teams,
            spectators: 0,
            puyo99: None,
        }
    }

    #[test]
    fn the_main_button_follows_the_room() {
        let alone = lobby(vec![None]);
        assert_eq!(status(&alone, false, None).1, Some(Launch::Start(false)));
        let two = lobby(vec![None, None]);
        assert_eq!(status(&two, false, None).1, Some(Launch::Start(true)));
        let counting = LobbyInfo { countdown: Some(3), ..two.clone() };
        assert_eq!(status(&counting, false, None).1, Some(Launch::Cancel));
        let guest = LobbyInfo { is_host: false, ..counting };
        assert_eq!(status(&guest, false, None).1, None);
        let watching = LobbyInfo { your_slot: 0, is_host: false, ..two };
        assert_eq!(status(&watching, false, None).1, Some(Launch::TakeSeat));
    }

    #[test]
    fn a_puyo99_lobby_has_no_button_and_tells_when_cpus_come() {
        let mut info = lobby(vec![None]);
        info.puyo99 = Some(200);
        info.settings.max_players = shared::config::PUYO99_PLAYERS;
        assert_eq!(team_picker(&info), None, "a team was offered");
        let (text, launch) = status(&info, false, Some(75.0));
        assert_eq!(launch, None);
        assert!(text.contains("1:15"), "{text}");
        assert!(!editable(&info));
    }

    #[test]
    fn the_players_and_the_button_stay_in_the_panel() {
        let three = lobby(vec![None; 3]);
        assert!(may_add_cpu(&three));
        assert!(ROWS_TOP + rows_in_sight(&three) as f32 * ROW_H <= ADD_CPU.y());
        assert!(rows_in_sight(&three) >= 4, "a room of four shows its seats");
        let full = lobby(vec![None; 4]);
        assert!(ROWS_TOP + rows_in_sight(&full) as f32 * ROW_H <= PLAYERS.bottom() - 10.0);
        assert!(ADD_CPU.bottom() <= PLAYERS.bottom() - 10.0);
        assert!(RULES.y() + RULE_ROWS.len() as f32 * RULE_H <= RULES.bottom());
    }
}
