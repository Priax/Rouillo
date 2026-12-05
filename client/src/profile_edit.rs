use aero::ui::Ui;
use shared::api::{Account, AccountPatch, Profile};

use crate::http::{self, Json};
use crate::picker::{self, Picked};
use crate::state::{ProfileData, State};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::{self as sheet_paper, modal_frame, panel_button, Sheet};
use crate::ui::{widgets, Face, Rect, Status, Typeset};

const BIO_LINES: usize = 4;
/// The modal, in the kit's units, and what it holds.
const MODAL: Rect = Rect::new(120.0, 40.0, 720.0, 450.0);
const PAD: f32 = 24.0;
const PICTURES_Y: f32 = 366.0;
const BUTTONS_Y: f32 = 422.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum EditField {
    #[default]
    Bio,
    Music,
}

impl EditField {
    const ALL: [Self; 2] = [Self::Bio, Self::Music];

    const fn label(self) -> &'static str {
        match self {
            Self::Bio => "Bio",
            Self::Music => "Musique préférée",
        }
    }

    const fn placeholder(self) -> &'static str {
        match self {
            Self::Bio => "Votre bio",
            Self::Music => "Votre musique préférée",
        }
    }

    const fn max(self) -> usize {
        match self {
            Self::Bio => 500,
            Self::Music => 200,
        }
    }

    fn rect(self) -> Rect {
        let bio = Rect::new(MODAL.x() + PAD, MODAL.y() + 96.0, MODAL.w() - 2.0 * PAD, 24.0 + BIO_LINES as f32 * 26.0);

        match self {
            Self::Bio => bio,
            Self::Music => Rect::new(bio.x(), bio.bottom() + 38.0, bio.w(), 46.0),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Picture {
    Avatar,
    Banner,
}

impl Picture {
    const fn path(self) -> &'static str {
        match self {
            Self::Avatar => "me/avatar",
            Self::Banner => "me/banner",
        }
    }
}

pub struct EditForm {
    pub bio: String,
    pub music: String,
    /// The field last typed in, which keeps the keyboard.
    pub focused: EditField,
    pending: Option<Json<Account>>,
    pub status: Status,
    picking: Option<Picture>,
    uploading: Option<Json<Account>>,
}

impl Default for EditForm {
    fn default() -> Self {
        Self::open(&Profile::default())
    }
}

impl EditForm {
    pub fn open(info: &Profile) -> Self {
        Self {
            bio: info.bio.clone().unwrap_or_default(),
            music: info.favorite_music.clone().unwrap_or_default(),
            focused: EditField::default(),
            pending: None,
            status: Status::default(),
            picking: None,
            uploading: None,
        }
    }

    const fn value_mut(&mut self, field: EditField) -> &mut String {
        match field {
            EditField::Bio => &mut self.bio,
            EditField::Music => &mut self.music,
        }
    }

    fn left(&self, field: EditField) -> usize {
        let text = match field {
            EditField::Bio => &self.bio,
            EditField::Music => &self.music,
        };
        field.max().saturating_sub(text.chars().count())
    }

    fn body(&self) -> AccountPatch {
        AccountPatch { bio: Some(self.bio.trim().to_owned()), favorite_music: Some(self.music.trim().to_owned()) }
    }
}

fn picture_url(info: &Profile, picture: Picture) -> Option<&str> {
    match picture {
        Picture::Avatar => info.avatar_url.as_deref(),
        Picture::Banner => info.banner_url.as_deref(),
    }
}

fn poll_pictures(state: &mut State, p: &mut ProfileData) {
    let token = state.auth.as_ref().map(|a| a.token.clone());
    let Some(form) = p.edit.as_mut() else { return };

    if let Some(picture) = form.picking {
        match picker::take() {
            Some(Picked::File(bytes)) => {
                let slot = http::put_bytes(http::api_url(picture.path()), bytes, token);
                form.uploading = Some(slot.json());
                form.status = Status::info("Envoi de l'image…");
                form.picking = None;
            }
            Some(Picked::Failed(msg)) => {
                form.status = Status::error(msg);
                form.picking = None;
            }
            Some(Picked::Cancelled) => form.picking = None,
            None => {}
        }
    }

    let Some(result) = http::take(&mut form.uploading) else {
        return;
    };
    match result {
        Ok(urls) => {
            p.core.info.avatar_url.clone_from(&urls.avatar_url);
            p.core.info.banner_url = urls.banner_url;
            if let Some(auth) = state.auth.as_mut() {
                auth.avatar_url = urls.avatar_url;
            }
            form.status = Status::success("Image mise à jour.");
        }
        Err(msg) => form.status = Status::error(msg),
    }
}

pub fn poll(state: &mut State, p: &mut ProfileData) {
    poll_pictures(state, p);

    let Some(form) = p.edit.as_mut() else { return };
    let Some(result) = http::take(&mut form.pending) else {
        return;
    };
    match result {
        Ok(data) => {
            p.core.info.bio = data.bio;
            p.core.info.favorite_music = data.favorite_music;
            p.edit = None;
        }
        Err(msg) => form.status = Status::error(msg),
    }
}

fn save(form: &mut EditForm, token: Option<String>) {
    if form.pending.is_some() {
        return;
    }

    let slot = http::patch_json(http::api_url("me"), &form.body(), token);
    form.pending = Some(slot.json());
    form.status.clear();
}

/// Escape closes the form; the fields and the buttons are in [`show`].
pub fn update(tick: &Tick, profile: &mut ProfileData) {
    if tick.back() {
        profile.edit = None;
    }
}

/// Shows the form in the kit's modal over `sheet`: the fields, the pictures, and the buttons to save or cancel.
pub fn show(ui: &mut Ui<'_>, sheet: &Sheet, token: Option<String>, profile: &mut ProfileData) {
    let info = &profile.core.info;
    let Some(form) = profile.edit.as_mut() else { return };
    let saving = form.pending.is_some();
    let busy = form.uploading.is_some();

    let mut closed = modal_frame(ui, sheet, MODAL, "Modifier le profil");
    if !ui.cx.wants_keyboard() {
        widgets::focus_field(ui, form.focused);
    }
    let mut submitted = false;
    for which in EditField::ALL {
        let rect = which.rect();
        let label_y = rect.y() - 14.0;
        let left = form.left(which);
        let left_color = match left {
            0 => paper::DANGER,
            1..=20 => paper::RED.base,
            _ => paper::INK_3,
        };
        let fonts = &mut ui.cx.fonts;
        fonts.write(ui.draw, Face::Rounded, which.label()).left(rect.x(), label_y).size(19.0).color(paper::INK_2);
        fonts.write(ui.draw, Face::Text, &left.to_string()).right(rect.right(), label_y).size(15.0).color(left_color);
        let field =
            widgets::field().placeholder(which.placeholder()).max_chars(which.max()).multiline(which == EditField::Bio);
        let typed = sheet_paper::field(ui, which, rect, field, form.value_mut(which));
        if typed.response.focused {
            form.focused = which;
        }
        // Enter in the bio starts a line; in the music it saves.
        submitted |= typed.submitted && which == EditField::Music;
    }

    let mut asked = None;
    let mut x = MODAL.x() + PAD;
    for picture in [Picture::Avatar, Picture::Banner] {
        let fonts = &mut ui.cx.fonts;
        let name = match picture {
            Picture::Avatar => "Avatar",
            Picture::Banner => "Bannière",
        };
        fonts.write(ui.draw, Face::Rounded, name).left(x, PICTURES_Y + 18.0).size(19.0).color(paper::INK_2);
        x += fonts.width(Face::Rounded, name, 19.0) + 12.0;
        for (change, label, w) in [(true, "Changer", 110.0), (false, "Retirer", 100.0)] {
            let enabled = !busy && (change || picture_url(info, picture).is_some());
            if panel_button(ui, (name, change), Rect::new(x, PICTURES_Y, w, 36.0), label, (false, enabled)) {
                asked = Some((picture, change));
            }
            x += w + 8.0;
        }
        x += 24.0;
    }

    let save_rect = Rect::new(MODAL.right() - PAD - 180.0, BUTTONS_Y, 180.0, 44.0);
    let cancel_rect = Rect::new(save_rect.x() - 12.0 - 140.0, BUTTONS_Y, 140.0, 44.0);
    closed |= panel_button(ui, "cancel", cancel_rect, "Annuler", (false, true));
    let label = if saving { "Sauvegarde…" } else { "Enregistrer" };
    let saved = panel_button(ui, "save", save_rect, label, (true, !saving));
    if let Some((msg, color)) = form.status.shown_on_paper() {
        let fonts = &mut ui.cx.fonts;
        let msg = fonts.fit(Face::Text, msg, 17.0, cancel_rect.x() - 16.0 - MODAL.x() - PAD);
        fonts.write(ui.draw, Face::Text, &msg).left(MODAL.x() + PAD, cancel_rect.center().y).size(17.0).color(color);
    }

    match asked {
        Some((picture, true)) => {
            form.picking = Some(picture);
            picker::open();
        }
        Some((picture, false)) => {
            let slot = http::delete(http::api_url(picture.path()), token.clone());
            form.uploading = Some(slot.json());
        }
        None => {}
    }
    if saved || submitted {
        save(form, token);
    } else if closed {
        profile.edit = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_emptied_field_is_sent_empty_not_left_out() {
        let mut form = EditForm { bio: "  \n".to_owned(), music: " Tsu ".to_owned(), ..EditForm::default() };
        let body = form.body();
        assert_eq!((body.bio.as_deref(), body.favorite_music.as_deref()), (Some(""), Some("Tsu")));
        form.music.clear();
        assert_eq!(form.body().favorite_music.as_deref(), Some(""));
    }

    #[test]
    fn opening_the_form_starts_from_the_saved_profile() {
        let info = Profile { bio: Some("salut".into()), ..Profile::default() };
        let form = EditForm::open(&info);
        assert_eq!((&*form.bio, &*form.music), ("salut", ""));
        assert_eq!(form.focused, EditField::Bio);
    }
}
