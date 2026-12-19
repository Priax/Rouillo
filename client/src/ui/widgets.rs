//! The game's widgets on Aero's interface: drawn by the theme, with a sound when the pointer comes on one and
//! another when it is clicked.

use aero::edit::TextField;
use aero::text::TextStyle;
use aero::ui::{Response, Ui};

use super::{Face, Rect};

/// Plays the hover and click sounds `response` calls for, and returns it.
pub fn sounds(response: Response) -> Response {
    if response.entered {
        crate::audio::play_ui_hover();
    }
    if response.pressed.is_some() {
        crate::audio::play_ui_click();
    }
    response
}

const FIELD_PADDING: f32 = 12.0;

/// A field's options, to which [`text_field`] adds the game's look.
pub fn field<'a>() -> TextField<'a> {
    TextField::new(TextStyle::new())
}

/// The text size of a one-line field in `rect`.
fn line_size(rect: Rect) -> f32 {
    (rect.h() * 0.45).clamp(16.0, 24.0)
}

/// Whether `text` shows whole in a one-line field in `rect`, as its placeholder.
pub fn fits_field(fonts: &mut super::Fonts, rect: Rect, text: &str) -> bool {
    super::Typeset::width(fonts, Face::Text, text, line_size(rect)) <= rect.w() - 2.0 * FIELD_PADDING
}

/// Gives the field `key` the keyboard, without what was pressed this frame: the Enter that opened it types nothing.
pub fn focus_field(ui: &mut Ui<'_>, key: impl std::hash::Hash) {
    let id = ui.id(key);
    ui.focus().set(id);
    let _ = ui.take_keyboard(id);
}
