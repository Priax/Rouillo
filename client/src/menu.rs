use aero::geom::Color;
use aero::input::KeyCode;
use aero::math::vec2;
use aero::ui::Role;
use aero::widgets::control;

use crate::http;
use crate::nav::Transition;
use crate::state::{AuthForm, Screen, State};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::{moved, portrait, round_frame};
use crate::ui::widgets::sounds;
use crate::ui::{Face, Gui, Rect, Sheet, Status, Typeset};

mod choice;
mod scenes;
mod tiles;

use tiles::Menu;
pub use tiles::Tiles;

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuItem {
    Play,
    Solo,
    Ranked,
    Leaderboard,
    Help,
    Multiplayer,
    Puyo99,
    Friends,
    Settings,
    Logout,
    Back,
}

impl MenuItem {
    fn label(self) -> &'static str {
        match self {
            Self::Play => "Jouer",
            Self::Solo => "Solo",
            Self::Ranked => "Classé",
            Self::Leaderboard => "Classement",
            Self::Help => "Aide",
            Self::Multiplayer => "Multijoueur",
            Self::Puyo99 => "Puyo 99",
            Self::Friends => "Amis",
            Self::Settings => "Paramètres",
            Self::Logout => "Déconnexion",
            Self::Back => "Retour",
        }
    }
}

/// What a menu does with the keys and the gamepad; its clicks are in [`show_menu`].
pub fn update_menu(tick: &Tick, state: &mut State, gui: &mut Gui, play: bool) -> Transition {
    if play { &mut gui.play_tiles } else { &mut gui.tiles }.read_arrows(tick);
    if play && tick.back() {
        return choose(MenuItem::Back, state);
    }
    if !play && tick.pressed(KeyCode::F1) {
        return crate::help::enter();
    }
    if !play && tick.pressed(KeyCode::Escape) {
        state.dialog = Some(crate::dialog::Dialog::Logout);
    }
    if state.auth.is_some() && state.input.pads.pressed(crate::pads::Pad::North) {
        return crate::profile::enter_profile(state);
    }
    Transition::Stay
}

fn choose(item: MenuItem, state: &mut State) -> Transition {
    match item {
        MenuItem::Play => {
            state.notice.clear();
            Transition::To(Screen::PlayMenu)
        }
        MenuItem::Ranked if state.auth.is_none() => {
            state.notice = Status::info("Connectez-vous pour jouer en classé.");
            Transition::Stay
        }
        MenuItem::Multiplayer | MenuItem::Ranked | MenuItem::Puyo99 if state.net.too_old => {
            state.notice = Status::error("Mettez d'abord le jeu à jour, avec le bouton en haut à droite.");
            Transition::Stay
        }
        MenuItem::Multiplayer => Transition::To(Screen::MultiChoice),
        MenuItem::Puyo99 => start_puyo99(state),
        MenuItem::Ranked => crate::ranked::enter(state),
        MenuItem::Leaderboard => crate::leaderboard::enter(state),
        MenuItem::Help => crate::help::enter(),
        MenuItem::Solo => {
            state.notice.clear();
            crate::solo::enter(state)
        }
        MenuItem::Friends if state.auth.is_none() => {
            state.notice = Status::info("Connectez-vous pour retrouver vos amis: Échap.");
            Transition::Stay
        }
        MenuItem::Friends => crate::friends::enter_friends(state),

        MenuItem::Settings => Transition::To(Screen::Settings),
        MenuItem::Logout => do_logout(state),
        MenuItem::Back => {
            state.net.pending_puyo99 = false;
            state.net.joining_puyo99 = false;
            state.notice.clear();
            Transition::To(Screen::Menu)
        }
    }
}

pub fn do_logout(state: &mut State) -> Transition {
    if let Some(auth) = &state.auth {
        http::post_empty(http::api_url("logout"), Some(auth.token.clone()));
    }

    forget_session(state)
}

pub fn forget_session(state: &mut State) -> Transition {
    state.net.conn.disconnect();
    state.room = None;
    state.pending_invitation = None;
    clear_auth(state);
    state.auth_form = AuthForm::default();

    Transition::To(Screen::Auth)
}

pub fn clear_auth(state: &mut State) {
    crate::state::clear_stored_token();
    state.auth = None;
    state.solo.best = crate::state::load_best_score();
    state.solo.best_slot = None;
}

pub fn show_menu(ui: &mut aero::ui::Ui<'_>, gui: &mut Gui, state: &mut State, play: bool) -> Transition {
    if play {
        show_play(ui, gui, state)
    } else {
        show_main(ui, gui, state)
    }
}

/// The play menu, a sub-menu of the main menu in the play tile's green.
fn show_play(ui: &mut aero::ui::Ui<'_>, gui: &mut Gui, state: &mut State) -> Transition {
    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered()).body(416.0);
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let (chosen, back) = play_menu(ui, gui, state, &sheet);
    ui.draw.pop_transform();

    match chosen {
        _ if back => choose(MenuItem::Back, state),
        Some(item) => choose(item, state),
        None => Transition::Stay,
    }
}

/// Draws the play menu on `sheet`; returns the item chosen, and whether its back button was clicked.
fn play_menu(ui: &mut aero::ui::Ui<'_>, gui: &mut Gui, state: &mut State, sheet: &Sheet) -> (Option<MenuItem>, bool) {
    let key = tiles::play_foot(ui, gui, sheet);
    sheet.paper(ui.draw);
    let chosen = tiles::show(ui, gui, sheet, Menu::Play, state.notice.shown_on_paper()).or(key);
    sheet.head(ui.draw, &mut ui.cx.fonts, ("Jouer", None), paper::GREEN);
    update_button(ui, state);
    let back = sheet.back(ui);
    (chosen, back)
}

/// Multiplayer's box over the play menu; `creating` once the room was asked for.
pub fn show_multi(ui: &mut aero::ui::Ui<'_>, gui: &mut Gui, state: &mut State, creating: bool) -> Transition {
    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered()).body(416.0);
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let _ = play_menu(ui, gui, state, &sheet);
    let transition = choice::show(ui, &sheet, state, creating);
    ui.draw.pop_transform();
    transition
}

/// What Multiplayer's box does with the keys.
pub fn update_multi(tick: &Tick, state: &mut State, creating: bool) -> Transition {
    choice::update(tick, state, creating)
}

/// The main menu, in the new look.
fn show_main(ui: &mut aero::ui::Ui<'_>, gui: &mut Gui, state: &mut State) -> Transition {
    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered());
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let key = tiles::foot(ui, gui, &sheet, state.auth.is_some());
    sheet.paper(ui.draw);
    let chosen = tiles::show(ui, gui, &sheet, Menu::Main, state.notice.shown_on_paper()).or(key);
    sheet.head(ui.draw, &mut ui.cx.fonts, ("Menu principal", None), paper::RED);
    let profile = account_corner(ui, gui, state);
    ui.draw.pop_transform();

    if let Some(item) = chosen {
        return choose(item, state);
    }
    if profile {
        return crate::profile::enter_profile(state);
    }
    Transition::Stay
}

/// The update button, at the top right when the game is out of date, with its progress under it.
fn update_button(ui: &mut aero::ui::Ui<'_>, state: &State) {
    if !state.outdated {
        return;
    }
    let button = Rect::new(560.0, 10.0, 170.0, 38.0);
    if crate::ui::paper::panel_button(ui, "update", button, "Mettre à jour", (true, true)) {
        crate::update::apply();
    }
    if let Some((text, _)) = crate::update::progress() {
        ui.cx
            .fonts
            .write(ui.draw, Face::Text, &text)
            .center(button.center().x, button.bottom() + 9.0)
            .size(13.0)
            .color(paper::INK_2);
    }
}

/// The top right corner of the main menu: the player's portrait and name, and the update button when the game is out
/// of date. Returns whether the portrait was clicked.
fn account_corner(ui: &mut aero::ui::Ui<'_>, gui: &mut Gui, state: &State) -> bool {
    update_button(ui, state);
    let Some(auth) = &state.auth else { return false };
    let frame = Rect::new(896.0, 8.0, 48.0, 48.0);
    let picture = gui.images.get_opt(auth.avatar_url.as_deref());
    let (response, visual) = control(ui, "account", frame, true, Role::Button, &auth.username);
    let clicked = sounds(response).clicked;
    // A round paper frame edged in ink on its shadow, lifted under the pointer, as the kit's buttons.
    let radius = frame.w() / 2.0;
    let draw = &mut *ui.draw;
    draw.circle(frame.center() + 4.0, radius).color(paper::INK);
    let frame = moved(frame, vec2(0.0, -2.0 * visual.hover));
    round_frame(draw, frame.center(), radius);
    portrait(draw, frame.center(), frame.w() - 6.0, (&auth.username, picture.as_ref()));
    if gui.stage.pad_active() {
        // The pad button that opens the profile, on the frame's lower left.
        let at = frame.center() + vec2(-1.0, 1.0) * radius * std::f32::consts::FRAC_1_SQRT_2;
        ui.draw.circle(at, 11.0).color(paper::INK);
        let key = crate::pads::Pad::North.label();
        ui.cx.fonts.write(ui.draw, Face::Rounded, key).center(at.x, at.y).size(14.0).color(Color::WHITE);
    }
    let name = ui.cx.fonts.fit(Face::Rounded, &auth.username, 20.0, 150.0);
    let middle = frame.center().y;
    ui.cx.fonts.write(ui.draw, Face::Rounded, &name).right(frame.x() - 14.0, middle).size(20.0).color(paper::INK);
    clicked
}

/// Asks a seat in the Puyo 99 lobby once the link opens anew; the play menu stays until the lobby comes.
fn start_puyo99(state: &mut State) -> Transition {
    state.net.pending_puyo99 = true;
    state.net.joining_puyo99 = true;
    state.net.conn.connect(crate::connection::now_secs());
    state.notice = Status::info("Connexion à Puyo 99…");
    Transition::Stay
}

fn start_play(state: &mut State) -> Transition {
    state.net.conn.connect(crate::connection::now_secs());
    state.rooms.clear();
    state.notice.clear();

    Transition::To(Screen::RoomBrowser)
}
