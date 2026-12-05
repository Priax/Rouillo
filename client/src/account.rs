use aero::edit::TextField;
use aero::ui::Ui;
use shared::api::{NewPassword, Password, Rename};

use crate::http::{self, Done};
use crate::state::MAX_PASSWORD_CHARS;
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::{self as sheet_paper, modal_frame, panel_button, Sheet};
use crate::ui::{widgets, Face, Rect, Status, Typeset};

const MIN_PASSWORD: usize = 8;
/// The modal, in the kit's units: its width, where its body starts under the title, and its rows.
const WIDTH: f32 = 520.0;
const PAD: f32 = 24.0;
const TOP: f32 = 80.0;
const CHOICE_STEP: f32 = 60.0;
const WARNING_H: f32 = 34.0;
const FIELD_H: f32 = 46.0;
const FIELD_STEP: f32 = 82.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    Choose,
    Username,
    Password,
    LogoutAll,
    Delete,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Choice {
    Username,
    Password,
    LogoutAll,
    Delete,
}

impl Choice {
    const ALL: [Self; 4] = [Self::Username, Self::Password, Self::LogoutAll, Self::Delete];

    const fn label(self) -> &'static str {
        match self {
            Self::Username => "Changer de pseudo",
            Self::Password => "Changer le mot de passe",
            Self::LogoutAll => "Se déconnecter de partout",
            Self::Delete => "Supprimer le compte",
        }
    }
}

#[derive(Default)]
pub struct AccountForm {
    page: Page,
    current: String,
    new: String,
    confirm: String,
    /// The field last typed in, which keeps the keyboard.
    focused: usize,
    pending: Option<Done>,
    status: Status,
}

pub enum Outcome {
    Stay,
    Close,
    LoggedOut(&'static str),
    Renamed(String),
}

impl AccountForm {
    pub fn open() -> Self {
        let mut form = Self::default();
        form.show(Page::Choose);

        form
    }

    fn show(&mut self, page: Page) {
        *self = Self { page, ..Self::default() };
    }

    /// Field `i`'s options: the new username is the only one shown as typed.
    fn field(&self, i: usize) -> TextField<'static> {
        let label = self.labels()[i];
        if self.page == Page::Username && i == 1 {
            return widgets::field().label(label).max_chars(shared::MAX_USERNAME_CHARS);
        }
        widgets::field().label(label).max_chars(MAX_PASSWORD_CHARS).masked(true)
    }

    fn labels(&self) -> &'static [&'static str] {
        match self.page {
            Page::Username => &["Mot de passe actuel", "Nouveau pseudo"],
            Page::Password => &["Mot de passe actuel", "Nouveau mot de passe", "Confirmez le nouveau"],
            Page::Delete => &["Mot de passe"],
            Page::Choose | Page::LogoutAll => &[],
        }
    }

    fn input_mut(&mut self, i: usize) -> &mut String {
        match i {
            0 => &mut self.current,
            1 => &mut self.new,
            _ => &mut self.confirm,
        }
    }

    fn check(&self) -> Result<(), &'static str> {
        if !self.labels().is_empty() && self.current.is_empty() {
            return Err("Entrez votre mot de passe actuel.");
        }
        if self.page == Page::Username && !shared::valid_username(self.new.trim()) {
            return Err("Le pseudo doit faire 3 à 24 caractères (lettres, chiffres ou _).");
        }
        if self.page == Page::Password {
            if self.new.chars().count() < MIN_PASSWORD {
                return Err("Le nouveau mot de passe doit faire au moins 8 caractères.");
            }
            if *self.new != *self.confirm {
                return Err("Les deux nouveaux mots de passe ne correspondent pas.");
            }
        }

        Ok(())
    }

    fn submit(&mut self, token: Option<String>) {
        if self.pending.is_some() {
            return;
        }
        if let Err(msg) = self.check() {
            self.status = Status::error(msg);
            return;
        }

        let (current, new) = (self.current.to_string(), self.new.trim().to_owned());
        let request = match self.page {
            Page::Password => http::post_json(http::api_url("me/password"), &NewPassword { current, new }, token),
            Page::Username => {
                http::post_json(http::api_url("me/username"), &Rename { username: new, password: current }, token)
            }
            Page::LogoutAll => http::post_empty(http::api_url("logout-all"), token),
            Page::Delete => http::post_json(http::api_url("me/delete"), &Password { password: current }, token),
            Page::Choose => return,
        };
        self.pending = Some(request.done());
        self.status.clear();
    }

    fn poll(&mut self) -> Outcome {
        let Some(result) = http::take(&mut self.pending) else {
            return Outcome::Stay;
        };

        match result {
            Ok(()) => match self.page {
                Page::Username => {
                    let name = self.new.trim().to_owned();
                    self.show(Page::Choose);
                    self.status = Status::success("Pseudo changé.");
                    Outcome::Renamed(name)
                }
                Page::Password => {
                    self.show(Page::Choose);
                    self.status = Status::success("Mot de passe changé, vos autres sessions sont déconnectées.");
                    Outcome::Stay
                }
                Page::LogoutAll => Outcome::LoggedOut("Toutes vos sessions ont été déconnectées."),
                Page::Delete => Outcome::LoggedOut("Votre compte a été supprimé."),
                Page::Choose => Outcome::Stay,
            },
            Err(msg) => {
                self.status = Status::error(msg);
                Outcome::Stay
            }
        }
    }
}

/// The modal for `page`, in the kit's units: as tall as what it holds, in the middle of the sheet.
fn modal_rect(page: Page, fields: usize) -> Rect {
    let body = match page {
        Page::Choose => Choice::ALL.len() as f32 * CHOICE_STEP + 30.0,
        _ => warning(page).map_or(0.0, |_| WARNING_H) + fields as f32 * FIELD_STEP + 64.0,
    };
    let h = TOP + body + 20.0;
    Rect::new(480.0 - WIDTH / 2.0, 270.0 - h / 2.0, WIDTH, h)
}

const fn confirm_label(page: Page) -> &'static str {
    match page {
        Page::Username | Page::Password => "Enregistrer",
        Page::LogoutAll => "Confirmer",
        Page::Delete => "Supprimer",
        Page::Choose => "",
    }
}

const fn warning(page: Page) -> Option<&'static str> {
    match page {
        Page::LogoutAll => Some("Toutes vos sessions seront fermées, celle-ci comprise."),
        Page::Delete => Some("Définitif: votre profil, votre ELO et vos amis seront supprimés !"),
        Page::Choose | Page::Username | Page::Password => None,
    }
}

/// The answer to come and Escape; the fields and the buttons are in [`show`].
pub fn update(tick: &Tick, form: &mut AccountForm) -> Outcome {
    let outcome = form.poll();
    if !matches!(outcome, Outcome::Stay) {
        return outcome;
    }
    if form.page == Page::Choose {
        return if tick.back() { Outcome::Close } else { Outcome::Stay };
    }
    if form.pending.is_none() && tick.back() {
        form.show(Page::Choose);
    }
    Outcome::Stay
}

/// Shows the form in the kit's modal over `sheet`: the choices, or a page's fields and buttons.
pub fn show(ui: &mut Ui<'_>, sheet: &Sheet, form: &mut AccountForm, token: Option<String>) -> Outcome {
    let labels = form.labels();
    let modal = modal_rect(form.page, labels.len());
    let title = match form.page {
        Page::Choose => "Compte",
        Page::Username => Choice::Username.label(),
        Page::Password => Choice::Password.label(),
        Page::LogoutAll => Choice::LogoutAll.label(),
        Page::Delete => Choice::Delete.label(),
    };
    let closed = modal_frame(ui, sheet, modal, title);
    let (left, width) = (modal.x() + PAD, modal.w() - 2.0 * PAD);
    let busy = form.pending.is_some();

    let mut chosen = None;
    let mut status_at = (left, modal.bottom() - 20.0 - 22.0);
    let (mut confirmed, mut cancelled) = (false, false);
    if form.page == Page::Choose {
        for (i, choice) in Choice::ALL.into_iter().enumerate() {
            let rect = Rect::new(left, modal.y() + TOP + i as f32 * CHOICE_STEP, width, CHOICE_STEP - 12.0);
            if panel_button(ui, choice.label(), rect, choice.label(), (false, true)) {
                chosen = Some(choice);
            }
        }
    } else {
        let mut y = modal.y() + TOP;
        if let Some(text) = warning(form.page) {
            let color = if form.page == Page::Delete { paper::DANGER } else { paper::INK_2 };
            let fonts = &mut ui.cx.fonts;
            fonts.write(ui.draw, Face::Text, text).left(left, y + 8.0).size(17.0).color(color);
            y += WARNING_H;
        }
        if !ui.cx.wants_keyboard() && !labels.is_empty() {
            widgets::focus_field(ui, ("account field", form.focused));
        }
        for (i, label) in labels.iter().enumerate() {
            let rect = Rect::new(left, y + 22.0, width, FIELD_H);
            let fonts = &mut ui.cx.fonts;
            fonts.write(ui.draw, Face::Rounded, label).left(left, y + 8.0).size(19.0).color(paper::INK_2);
            let typed = sheet_paper::field(ui, ("account field", i), rect, form.field(i), form.input_mut(i));
            if typed.response.focused {
                form.focused = i;
            }
            confirmed |= typed.submitted;
            y += FIELD_STEP;
        }
        let confirm = Rect::new(modal.right() - PAD - 170.0, y + 10.0, 170.0, 44.0);
        let cancel = Rect::new(confirm.x() - 12.0 - 130.0, confirm.y(), 130.0, 44.0);
        cancelled = panel_button(ui, "cancel", cancel, "Annuler", (false, !busy));
        let label = if busy { "Envoi…" } else { confirm_label(form.page) };
        confirmed |= panel_button(ui, "confirm", confirm, label, (true, !busy));
        status_at = (left, confirm.center().y);
    }
    if let Some((msg, color)) = form.status.shown_on_paper() {
        let fonts = &mut ui.cx.fonts;
        let room =
            if form.page == Page::Choose { width } else { modal.right() - PAD - 170.0 - 12.0 - 130.0 - 16.0 - left };
        let msg = fonts.fit(Face::Text, msg, 17.0, room);
        fonts.write(ui.draw, Face::Text, &msg).left(status_at.0, status_at.1).size(17.0).color(color);
    }

    match chosen {
        Some(Choice::Username) => form.show(Page::Username),
        Some(Choice::Password) => form.show(Page::Password),
        Some(Choice::LogoutAll) => form.show(Page::LogoutAll),
        Some(Choice::Delete) => form.show(Page::Delete),
        None => {}
    }
    if closed && !busy {
        return Outcome::Close;
    }
    if confirmed {
        form.submit(token);
    } else if cancelled {
        form.show(Page::Choose);
    }
    Outcome::Stay
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(form: &mut AccountForm, field: usize, text: &str) {
        form.input_mut(field).push_str(text);
    }

    #[test]
    fn a_new_password_must_be_long_enough_and_confirmed() {
        let mut form = AccountForm::open();
        form.show(Page::Password);
        typed(&mut form, 0, "ancien123");
        typed(&mut form, 1, "court");
        typed(&mut form, 2, "court");
        assert!(form.check().is_err());
        form.show(Page::Password);
        typed(&mut form, 0, "ancien123");
        typed(&mut form, 1, "nouveau123");
        typed(&mut form, 2, "nouveau124");
        assert!(form.check().is_err());
        form.confirm.pop();
        typed(&mut form, 2, "3");
        assert!(form.check().is_ok());
    }

    #[test]
    fn the_current_password_is_required() {
        let mut form = AccountForm::open();
        form.show(Page::Delete);
        assert!(form.check().is_err());
        typed(&mut form, 0, "x");
        assert!(form.check().is_ok());
        form.show(Page::LogoutAll);
        assert!(form.check().is_ok());
    }

    #[test]
    fn a_new_username_is_checked() {
        let mut form = AccountForm::open();
        form.show(Page::Username);
        typed(&mut form, 0, "secret123");
        typed(&mut form, 1, "a b");
        assert!(form.check().is_err());
        form.new.clear();
        typed(&mut form, 1, "_Été");
        assert!(form.check().is_ok(), "{:?}", form.new);
    }
}
