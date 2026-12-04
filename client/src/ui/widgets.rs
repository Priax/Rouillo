//! The game's widgets on Aero's interface: drawn by the theme, with a sound when the pointer comes on one and
//! another when it is clicked.

use std::hash::Hash;

use aero::draw::Draw;
use aero::edit::{EditResponse, TextField};
use aero::geom::{Color, Rect as Area};
use aero::image::Image;
use aero::math::vec2;
use aero::text::TextStyle;
use aero::ui::{Response, Role, Sense, Ui};
use aero::widgets::{control, Button, Link, Stepper, Tab};

use super::button::paint_icon;
use super::controls::paint_row;
use super::stepper::{paint_label, paint_switch, tile_label};
use super::{bar, portrait, Face, Gui, Icon, Label, Modal, Persona, Rect, StepperPlace};
use crate::theme;

fn sounds(response: Response) -> Response {
    if response.entered {
        crate::audio::play_ui_hover();
    }
    if response.pressed.is_some() {
        crate::audio::play_ui_click();
    }
    response
}

/// `key` names it among the widgets of its scope. Returns whether it was clicked.
pub fn button<'a>(ui: &mut Ui<'_>, key: impl Hash, rect: Rect, label: impl Into<Label<'a>>, enabled: bool) -> bool {
    let label = label.into();
    let response = match label {
        Label::Text(text) => Button::new(text).enabled(enabled).show(ui, key, rect),
        Label::Icon(icon) => {
            if icon == Icon::Busy {
                ui.cx.request_redraw();
            }
            let time = crate::connection::now_secs() as f32;
            let paint = |draw: &mut Draw, area: Area, color: Color| {
                let center = area.center();
                paint_icon(draw, icon, (center.x, center.y), area.size().min_element(), color, time);
            };
            Button::painted(&paint, label.id()).enabled(enabled).show(ui, key, rect)
        }
    };
    sounds(response).clicked
}

/// Returns whether it was clicked.
pub fn tab(ui: &mut Ui<'_>, rect: Rect, text: &str, selected: bool) -> bool {
    sounds(Tab::new(text, selected).show(ui, text, rect)).clicked
}

/// Text that leads somewhere. Returns whether it was clicked.
pub fn link(ui: &mut Ui<'_>, key: impl Hash, rect: Rect, text: &str, enabled: bool) -> bool {
    sounds(Link::new(text).enabled(enabled).show(ui, key, rect)).clicked
}

/// A slanted bar across `row`, as the menus stack them. Returns whether it was clicked.
pub fn menu_bar(ui: &mut Ui<'_>, gui: &mut Gui, row: Rect, (label, color): (&str, Color), enabled: bool) -> bool {
    let hovered = ui.hovered(ui.id(label));
    let (response, visual) = control(ui, label, bar::reach(row, hovered), enabled, Role::Button, label);
    bar::paint(ui.draw, &mut ui.cx.fonts, (&gui.stage.palette(), gui.stage.time()), row, (label, color), visual);
    sounds(response).clicked
}

/// A list row that lights up under the pointer, `name` for screen readers; the caller draws what it holds. Returns
/// whether it was clicked.
pub fn row(ui: &mut Ui<'_>, gui: &Gui, key: impl Hash, rect: Rect, (index, name): (usize, &str)) -> bool {
    let (response, visual) = control(ui, key, rect, true, Role::Button, name);
    paint_row(ui.draw, &gui.stage.palette(), rect, index, visual);
    sounds(response).clicked
}

/// The player's round portrait, which grows a little under the pointer. Returns whether it was clicked.
pub fn avatar(ui: &mut Ui<'_>, gui: &mut Gui, rect: Rect, name: &str, picture: Option<&Image>) -> bool {
    let (response, visual) = control(ui, ("avatar", name), rect, true, Role::Button, name);
    let center = rect.center().into();
    let radius = rect.w().min(rect.h()) / 2.0 * (1.0 + 0.05 * visual.hover);
    let who = Persona { name, glow: visual.hover, picture };
    portrait(ui.draw, &gui.stage.palette(), &mut ui.cx.fonts, center, radius, &who);
    sounds(response).clicked
}

/// One of `count` values a stepper picks: the one at `at`, the text of each, and whether a step past the last comes
/// back to the first.
#[derive(Clone, Copy)]
pub struct Pick<'a> {
    pub at: usize,
    pub count: usize,
    pub text: &'a dyn Fn(usize) -> String,
    pub wrap: bool,
}

impl<'a> Pick<'a> {
    /// One of `options`, the one equal to `current`, going round.
    pub fn cycling<T: PartialEq>(options: &[T], current: &T, text: &'a dyn Fn(usize) -> String) -> Self {
        let at = options.iter().position(|o| o == current).unwrap_or(0);
        Self { at, count: options.len(), text, wrap: true }
    }

    /// The signed number of steps from the value at `at` to `to`; going round, the shorter way.
    pub fn steps_to(self, to: usize) -> i32 {
        let (n, delta) = (self.count as i32, to as i32 - self.at as i32);
        if self.wrap && n > 0 {
            (delta + n / 2).rem_euclid(n) - n / 2
        } else {
            delta
        }
    }
}

/// Shows `stepper` in `area` with the game's sounds: one when the pointer comes on it, another when it steps. Returns
/// whether `value` changed.
fn spin(ui: &mut Ui<'_>, key: impl Hash, area: Rect, stepper: Stepper<'_>, value: &mut f64) -> bool {
    let shown = stepper.show(ui, key, area, value);
    if shown.response.entered {
        crate::audio::play_ui_hover();
    }
    if shown.changed {
        crate::audio::play_ui_click();
    }
    shown.changed
}

/// A labelled number with a button on each side to step it, `stepper` giving its range, step and text. Returns whether
/// `value` changed.
pub fn stepper(
    ui: &mut Ui<'_>,
    gui: &mut Gui,
    key: impl Hash,
    (place, label): (StepperPlace, &str),
    stepper: Stepper<'_>,
    value: &mut f64,
) -> bool {
    paint_label(ui.draw, &mut ui.cx.fonts, &gui.stage.palette(), place, label);
    spin(ui, key, place.area(), stepper.name(label), value)
}

/// `pick`'s value between a minus and a plus button across `band`, `name` for screen readers. Unless `editable`, it is
/// greyed out and only its value shows. Returns the value picked this frame, if another.
pub fn stepper_band(
    ui: &mut Ui<'_>,
    key: impl Hash,
    band: Rect,
    name: &str,
    pick: Pick<'_>,
    editable: bool,
) -> Option<usize> {
    // The stepper's values are whole numbers from 0, the options' places.
    let text = |v: f64| (pick.text)(v as usize);
    let last = pick.count.saturating_sub(1) as f64;
    let stepper = Stepper::new(0.0, last).wrap(pick.wrap).name(name).format(&text).enabled(editable);
    let mut value = pick.at as f64;
    spin(ui, key, band, stepper, &mut value).then_some(value as usize)
}

/// A settings tile: its name, then its value between the buttons that step it. Returns the value picked, if another.
pub fn stepper_tile(
    ui: &mut Ui<'_>,
    gui: &mut Gui,
    key: impl Hash,
    tile: Rect,
    (label, pick): (&str, Pick<'_>),
    editable: bool,
) -> Option<usize> {
    tile_label(ui.draw, &mut ui.cx.fonts, &gui.stage.palette(), tile, label);
    stepper_band(ui, key, StepperPlace::tile_band(tile), label, pick, editable)
}

/// A settings tile whose value is a button, for a setting changed somewhere else; screen readers hear its name, then
/// its value. Returns whether it was clicked.
pub fn button_tile(ui: &mut Ui<'_>, gui: &mut Gui, key: impl Hash, tile: Rect, (label, value): (&str, &str)) -> bool {
    tile_label(ui.draw, &mut ui.cx.fonts, &gui.stage.palette(), tile, label);
    let response = Button::new(value).show(ui, key, StepperPlace::tile_band(tile));
    ui.describe(response.id, Role::Button, format!("{label}: {value}"), None);
    sounds(response).clicked
}

/// A settings tile for a yes or no: its name, then a switch that flips when clicked or by Space, if `editable`.
/// Returns whether it was clicked.
pub fn switch_tile(
    ui: &mut Ui<'_>,
    gui: &mut Gui,
    key: impl Hash,
    tile: Rect,
    (label, on): (&str, bool),
    editable: bool,
) -> bool {
    let pal = gui.stage.palette();
    tile_label(ui.draw, &mut ui.cx.fonts, &pal, tile, label);
    let band = StepperPlace::tile_band(tile);
    // A checkbox for screen readers, which tell whether it is on: Space flips it, as the APG's checkbox pattern asks.
    let (response, visual) = control(ui, key, band, editable, Role::CheckBox, label);
    ui.describe_selected(response.id, on);
    paint_switch(ui.draw, &mut ui.cx.fonts, &pal, band, on, visual);
    sounds(response).clicked
}

/// A dialog over the screen, `inside` drawing its body: nothing under it takes a click, and a click beside its card or
/// on its cross dismisses it. Returns what `inside` did, and whether it was dismissed.
pub fn modal<R>(
    ui: &mut Ui<'_>,
    gui: &mut Gui,
    (modal, title): (Modal, &str),
    inside: impl FnOnce(&mut Ui<'_>, &mut Gui) -> R,
) -> (R, bool) {
    ui.modal(|ui| {
        let view = gui.stage.view();
        let screen = view.rect();
        let beside = ui.interact(ui.id("modal scrim"), screen, Sense::CLICK).clicked;
        modal.paint(ui.draw, &mut ui.cx.fonts, &gui.stage.palette(), (view, title));
        ui.interact(ui.id("modal card"), modal.card, Sense::NONE);
        let closed = button(ui, "modal close", modal.close(), Icon::Close, true);
        (inside(ui, gui), beside || closed)
    })
}

const FIELD_PADDING: f32 = 12.0;
const AREA_TEXT: f32 = theme::size::LABEL;
const AREA_LINE_H: f32 = 26.0;

/// A field's options, to which [`text_field`] adds the game's look.
pub fn field<'a>() -> TextField<'a> {
    TextField::new(TextStyle::new())
}

/// The height of a field of `lines` lines.
pub const fn area_height(lines: usize) -> f32 {
    2.0 * FIELD_PADDING + lines as f32 * AREA_LINE_H
}

/// The text size of a one-line field in `rect`.
fn line_size(rect: Rect) -> f32 {
    (rect.h() * 0.45).clamp(16.0, 24.0)
}

/// Whether `text` shows whole in a one-line field in `rect`, as its placeholder.
pub fn fits_field(fonts: &mut super::Fonts, rect: Rect, text: &str) -> bool {
    super::Typeset::width(fonts, Face::Text, text, line_size(rect)) <= rect.w() - 2.0 * FIELD_PADDING
}

/// A field to type in, on the frame [`super::Look::field`] draws: `field` holds its options. `key` names it among the widgets.
pub fn text_field(
    ui: &mut Ui<'_>,
    gui: &mut Gui,
    key: impl Hash + Copy,
    rect: Rect,
    field: TextField<'_>,
    text: &mut String,
) -> EditResponse {
    let pal = gui.stage.palette();
    let faces = super::faces();
    let (style, padding) = if field.multiline {
        let style = faces.style(Face::Text, AREA_TEXT);
        let line = AREA_LINE_H / style.size;
        (style.line_height(line).max_width(rect.w() - 2.0 * FIELD_PADDING), vec2(FIELD_PADDING, FIELD_PADDING))
    } else {
        let size = line_size(rect);
        (faces.style(Face::Text, size), vec2(FIELD_PADDING, (rect.h() - size) / 2.0))
    };
    // A field given no name is named after its placeholder, which says what goes in it.
    let field = if field.label.is_empty() {
        let name = field.placeholder.trim_end_matches(['.', '…']);
        field.label(name)
    } else {
        field
    };
    field
        .style(style.color(pal.text))
        .padding(padding)
        .caret(pal.text)
        .selection(pal.accent.with_alpha(0.35))
        .placeholder_color(pal.text_muted)
        .show(ui, key, rect, text)
}

/// Gives the field `key` the keyboard, without what was pressed this frame: the Enter that opened it types nothing.
pub fn focus_field(ui: &mut Ui<'_>, key: impl Hash) {
    let id = ui.id(key);
    ui.focus(id);
    let _ = ui.take_keyboard(id);
}

#[cfg(test)]
mod tests {
    use super::Pick;

    #[test]
    fn a_pick_counts_the_steps_to_a_value_the_short_way_round_when_it_wraps() {
        let text = |k: usize| k.to_string();
        let clamped = Pick { at: 0, count: 15, text: &text, wrap: false };
        assert_eq!(clamped.steps_to(14), 14, "End: every step up");
        let round = Pick::cycling(&["Tous", "Hôte", "Personne"], &"Personne", &text);
        assert_eq!(round.steps_to(0), 1, "past the last, the first: one step up");
        assert_eq!(round.steps_to(1), -1);
        assert_eq!(Pick { at: 0, ..round }.steps_to(2), -1, "before the first, the last: one step down");
    }
}
