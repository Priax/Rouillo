use shared::api::{Account, Auth, Credentials};

use crate::connection::now_secs;
use crate::nav::{Nav, Transition};
use crate::state::{AuthField, AuthForm, AuthMode, Screen, Startup, State, MAX_PASSWORD_CHARS};
use crate::ui::{paper, widgets, Face, Gui, Hint, Rect, Sheet, Status, Typeset};
use crate::{http, theme};

const STARTUP_RETRY_SECS: f64 = 5.0;

/// Where the form goes on the kit's screen: the tabs, then the fields, the message, and the buttons, down the middle
/// of the sheet.
struct AuthLayout {
    tabs: [Rect; 2],
    username: Rect,
    password: Rect,
    status: f32,
    submit: Rect,
    guest: Rect,
}

const AUTH: AuthLayout = AuthLayout {
    tabs: [Rect::new(302.0, 104.0, 174.0, 44.0), Rect::new(484.0, 104.0, 174.0, 44.0)],
    username: Rect::new(310.0, 168.0, 340.0, 50.0),
    password: Rect::new(310.0, 234.0, 340.0, 50.0),
    status: 307.0,
    submit: Rect::new(350.0, 330.0, 260.0, 52.0),
    guest: Rect::new(365.0, 404.0, 230.0, 44.0),
};

fn submit(form: &mut AuthForm) {
    if form.pending.is_some() {
        return;
    }

    let username = form.username.trim().to_owned();
    let password = form.password.to_owned();
    if username.is_empty() || password.is_empty() {
        form.status = Status::error("Remplissez tous les champs.");
        return;
    }

    let body = Credentials { username, password };
    let path = match form.mode {
        AuthMode::Login => "login",
        AuthMode::Register => "register",
    };

    form.pending = Some(http::post_json(http::api_url(path), &body, None).json());
    form.status.clear();
}

/// Whether the answer to the form just signed the player in.
fn poll_auth(state: &mut State) -> bool {
    let Some(result) = http::take(&mut state.auth_form.pending) else {
        return false;
    };
    match result {
        Ok(r) => {
            crate::state::save_token(&r.token);
            state.auth = Some(r);
            state.auth_form = AuthForm::default();
            crate::solo::signed_in(state);
            return true;
        }
        Err(msg) => state.auth_form.status = Status::error(msg),
    }

    false
}

pub fn check_stored_session(startup: &mut Startup) {
    startup.retry_at = None;
    let Some(token) = crate::state::load_stored_token() else {
        return;
    };

    startup.check = Some(http::get(http::api_url("me"), Some(token)));
}

pub fn poll_startup_check(state: &mut State, nav: &mut Nav) {
    let waiting = state.auth.is_none() && matches!(nav.current(), Screen::Title | Screen::Auth);
    if waiting && state.startup.retry_at.is_some_and(|t| now_secs() >= t) {
        check_stored_session(&mut state.startup);
    }

    let Some(result) = http::take(&mut state.startup.check) else {
        return;
    };
    match result {
        Ok(resp) if resp.status == 200 => {
            let me = http::json::<Account>(&resp).filter(|_| waiting);
            if let (Some(me), Some(token)) = (me, crate::state::load_stored_token()) {
                state.auth =
                    Some(Auth { token, user_id: me.id, username: me.username, elo: me.elo, avatar_url: me.avatar_url });
                state.auth_form.status.clear();
                nav.apply(Transition::To(Screen::Menu));
                crate::solo::signed_in(state);
            }
        }
        Ok(resp) if resp.status == 401 => {
            crate::state::clear_stored_token();
            if matches!(nav.current(), Screen::Title) {
                nav.apply(Transition::To(Screen::Auth));
            }
        }
        _ => {
            state.startup.retry_at = Some(now_secs() + STARTUP_RETRY_SECS);
            state.auth_form.status = Status::info("Serveur injoignable, nouvel essai dans quelques secondes...");
        }
    }
}

pub fn update_auth(state: &mut State) -> Transition {
    if poll_auth(state) {
        return Transition::To(Screen::Menu);
    }
    Transition::Stay
}

pub fn show(ui: &mut aero::ui::Ui<'_>, gui: &mut Gui, state: &mut State) -> Transition {
    let layout = AUTH;
    let form = &state.auth_form;
    let modes = [("Connexion", AuthMode::Login), ("Inscription", AuthMode::Register)];
    let loading = form.pending.is_some();
    let submit_label = match (loading, form.mode) {
        (true, _) => "Chargement...",
        (false, AuthMode::Login) => "Se connecter",
        (false, AuthMode::Register) => "S'inscrire",
    };
    let title = if form.mode == AuthMode::Login { "Connexion" } else { "Inscription" };

    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered());
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let hints = [
        Hint { key: "Tab", label: "Champ suivant", square: false },
        Hint { key: "Entrée", label: "Valider", square: false },
    ];
    let hint = sheet.foot(ui, &hints);
    sheet.paper(ui.draw);
    let mut chosen = None;
    for (&tab, (label, mode)) in layout.tabs.iter().zip(modes) {
        if paper::tab(ui, tab, label, form.mode == mode) {
            chosen = Some(mode);
        }
    }
    if !ui.cx.wants_keyboard() {
        widgets::focus_field(ui, form.focused);
    }
    let form = &mut state.auth_form;
    let name = widgets::field().placeholder("Nom d'utilisateur").max_chars(shared::MAX_USERNAME_CHARS);
    let name = paper::field(ui, AuthField::Username, layout.username, name, &mut form.username);
    let password = widgets::field().placeholder("Mot de passe").max_chars(MAX_PASSWORD_CHARS).masked(true);
    let password = paper::field(ui, AuthField::Password, layout.password, password, &mut form.password);
    if name.response.focused {
        form.focused = AuthField::Username;
    } else if password.response.focused {
        form.focused = AuthField::Password;
    }
    let mut submitted = paper::button(ui, "submit", layout.submit, submit_label, (true, !loading))
        || name.submitted
        || password.submitted;
    let guest = paper::button(ui, "guest", layout.guest, "Jouer en invité", (false, true));
    if let Some((msg, color)) = form.status.shown_on_paper() {
        ui.cx.fonts.write(ui.draw, Face::Text, msg).center(480.0, layout.status).size(20.0).color(color);
    }
    sheet.head(ui.draw, &mut ui.cx.fonts, (title, None), theme::paper::BLUE);
    match hint {
        Some(0) => {
            let next = match form.focused {
                AuthField::Username => AuthField::Password,
                AuthField::Password => AuthField::Username,
            };
            widgets::focus_field(ui, next);
        }
        Some(_) => submitted = true,
        None => {}
    }
    ui.draw.pop_transform();

    if let Some(mode) = chosen {
        form.mode = mode;
        form.status.clear();
    }
    if submitted {
        submit(form);
    }
    if guest {
        state.auth = None;
        state.auth_form = AuthForm::default();
        return Transition::To(Screen::Menu);
    }
    Transition::Stay
}
