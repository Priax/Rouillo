//! A profile's pictures, the avatar and the banner: the entries of the menu a click or a right-click opens on them,
//! the window that shows one in full, and the uploads that change one's own.

use aero::image::Image;
use aero::math::vec2;
use aero::menu::Entry;
use aero::ui::Ui;
use shared::api::{Account, Profile};

use crate::dialog::Dialog;
use crate::http::{self, Json};
use crate::picker::{self, Picked};
use crate::state::State;
use crate::theme::paper;
use crate::ui::paper::{modal_frame, portrait, Sheet};
use crate::ui::{Face, Rect, Status, Typeset};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Picture {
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

    pub const fn name(self) -> &'static str {
        match self {
            Self::Avatar => "Photo de profil",
            Self::Banner => "Bannière",
        }
    }

    pub fn url(self, info: &Profile) -> Option<&str> {
        match self {
            Self::Avatar => info.avatar_url.as_deref(),
            Self::Banner => info.banner_url.as_deref(),
        }
    }
}

/// What the menu on a picture can do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Change,
    Remove,
    Enlarge,
}

/// Where the pictures' menus stand between frames. The screen's update must not take the back button or Escape that
/// a menu takes: it sees them before the menu, or after when they arrive between the update and the frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MenuState {
    #[default]
    Closed,
    Open,
    /// The update saw the back button: the next frame closes the menu.
    Closing,
    /// The last frame closed the menu, maybe on a key the update has yet to see.
    Shut,
}

/// Returns the entries of the menu on a picture `set` or not. One's own, with its uploads `busy` or not, can be
/// changed and removed; any can be shown in full.
pub fn entries(set: bool, busy: Option<bool>) -> Vec<Entry<'static, Action>> {
    let mut entries = Vec::new();
    if let Some(busy) = busy {
        entries.push(Entry::item("Modifier", Action::Change).enabled(!busy));
        entries.push(Entry::item("Retirer", Action::Remove).enabled(set && !busy));
    }
    entries.push(Entry::item("Ouvrir en grand", Action::Enlarge).enabled(set));
    entries
}

/// One's own pictures being chosen, sent or removed.
#[derive(Default)]
pub struct Uploads {
    picking: Option<Picture>,
    sending: Option<Json<Account>>,
    /// What to say once the request went through.
    done: &'static str,
    /// The picture being sent or removed.
    picture: Option<Picture>,
    /// The request on its way.
    pub status: Status,
}

impl Uploads {
    fn title(&self) -> &'static str {
        self.picture.map_or("Image", Picture::name)
    }

    pub fn busy(&self) -> bool {
        self.picking.is_some() || self.sending.is_some()
    }

    pub fn change(&mut self, picture: Picture) {
        self.picking = Some(picture);
        picker::open();
    }

    pub fn remove(&mut self, picture: Picture, token: Option<String>) {
        self.sending = Some(http::delete(http::api_url(picture.path()), token).json());
        self.done = "Image retirée.";
        self.picture = Some(picture);
        self.status = Status::info("Suppression de l'image…");
    }

    /// Sends the file picked, and takes the new pictures into `info` and the session once the server has them.
    pub fn poll(&mut self, state: &mut State, info: &mut Profile) {
        if let Some(picture) = self.picking {
            match picker::take() {
                Some(Picked::File(bytes)) => {
                    let token = state.auth.as_ref().map(|a| a.token.clone());
                    self.sending = Some(http::put_bytes(http::api_url(picture.path()), bytes, token).json());
                    self.done = "Image mise à jour.";
                    self.picture = Some(picture);
                    self.status = Status::info("Envoi de l'image…");
                    self.picking = None;
                }
                Some(Picked::Failed(msg)) => {
                    state.dialog = Some(Dialog::failed(picture.name(), msg));
                    self.picking = None;
                }
                Some(Picked::Cancelled) => self.picking = None,
                None => {}
            }
        }
        match http::take(&mut self.sending) {
            Some(Ok(urls)) => {
                info.avatar_url.clone_from(&urls.avatar_url);
                info.banner_url = urls.banner_url;
                if let Some(auth) = state.auth.as_mut() {
                    auth.avatar_url = urls.avatar_url;
                }
                self.status.clear();
                state.dialog = Some(Dialog::done(self.title(), self.done));
            }
            Some(Err(msg)) => {
                self.status.clear();
                state.dialog = Some(Dialog::failed(self.title(), msg));
            }
            None => {}
        }
    }
}

/// Shows `picture`, `image` once loaded, in full in a modal over `sheet`. Returns whether it was closed.
pub fn show_enlarged(ui: &mut Ui<'_>, sheet: &Sheet, picture: Picture, image: Option<&Image>) -> bool {
    let (rect, shown) = match picture {
        Picture::Avatar => (Rect::new(290.0, 70.0, 380.0, 410.0), vec2(300.0, 300.0)),
        // Banners are 3000 × 600.
        Picture::Banner => (Rect::new(40.0, 150.0, 880.0, 260.0), vec2(830.0, 166.0)),
    };
    let closed = modal_frame(ui, sheet, rect, picture.name());
    let center = vec2(rect.center().x, rect.y() + 68.0 + (rect.h() - 68.0) / 2.0);
    match (picture, image) {
        (_, None) => {
            let fonts = &mut ui.cx.fonts;
            fonts.write(ui.draw, Face::Text, "Chargement…").center(center.x, center.y).size(20.0).color(paper::INK_2);
        }
        (Picture::Avatar, Some(image)) => portrait(ui.draw, center, shown.x, ("", Some(image))),
        (Picture::Banner, Some(image)) => {
            let at = center - shown / 2.0;
            ui.draw.rect(Rect::new(at.x - 3.0, at.y - 3.0, shown.x + 6.0, shown.y + 6.0)).color(paper::INK);
            ui.draw.image(image, Rect::new(at.x, at.y, shown.x, shown.y));
        }
    }
    closed
}
