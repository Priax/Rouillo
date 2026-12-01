use aero::draw::Draw;
use aero::math::vec2;
use aero::theme::Visual;

use super::{Face, Fonts, Rect, Typeset};
use crate::theme::{self, Palette};

const BUTTON: f32 = 50.0;
const LABEL_GAP: f32 = 40.0;
const VALUE_WIDTH: f32 = 90.0;
const TILE_LABEL_H: f32 = 28.0;
const TILE_BUTTON: f32 = 40.0;
const SWITCH_W: f32 = 60.0;
const SWITCH_H: f32 = 32.0;

/// Where a labelled stepper goes, laid out from the point where its label ends and its controls begin: a button on
/// each side of its value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepperPlace {
    pub minus: Rect,
    pub plus: Rect,
}

impl StepperPlace {
    pub fn at(x: f32, y: f32) -> Self {
        let minus = Rect::new(x + LABEL_GAP, y, BUTTON, BUTTON);
        let plus = Rect::new(minus.x() + BUTTON + VALUE_WIDTH, y, BUTTON, BUTTON);
        Self { minus, plus }
    }

    /// The stepper, from its first button to its last: Aero's default theme puts a square button at each end.
    pub fn area(self) -> Rect {
        Rect::new(self.minus.x(), self.minus.y(), self.plus.x() + self.plus.w() - self.minus.x(), self.minus.h())
    }

    /// The whole band under a tile's name, which a stepper or a switch fills.
    pub fn tile_band(tile: Rect) -> Rect {
        Rect::new(tile.x(), tile.y() + TILE_LABEL_H, tile.w(), TILE_BUTTON)
    }

    fn label_x(self) -> f32 {
        self.minus.x() - LABEL_GAP
    }

    fn mid_y(self) -> f32 {
        self.minus.y() + self.minus.h() / 2.0
    }
}

/// A yes or no as a switch across the band under a tile's name, with what it says.
pub(super) fn paint_switch(draw: &mut Draw, fonts: &mut Fonts, pal: &Palette, band: Rect, on: bool, visual: Visual) {
    let track = Rect::new(band.x(), band.y() + (band.h() - SWITCH_H) / 2.0, SWITCH_W, SWITCH_H);
    let fill = match (visual.enabled, on) {
        (false, _) => pal.disabled,
        (true, true) => pal.accent,
        (true, false) => theme::mix(pal.raised, pal.raised_hover, visual.hover),
    };
    draw.rect(track).radius(SWITCH_H / 2.0).color(fill);
    draw.rect(track).radius(SWITCH_H / 2.0).stroke(theme::mix(pal.border, pal.accent, visual.hover), 2.0);
    let knob = SWITCH_H / 2.0 - 4.0;
    let knob_x = if on { track.x() + track.w() - SWITCH_H / 2.0 } else { track.x() + SWITCH_H / 2.0 };
    let ink = if visual.enabled { pal.text } else { pal.text_disabled };
    draw.circle(vec2(knob_x, track.y() + track.h() / 2.0), knob).color(ink);
    fonts
        .write(draw, Face::Display, if on { "Oui" } else { "Non" })
        .left(track.x() + track.w() + 14.0, track.y() + track.h() / 2.0)
        .size(theme::size::EMPHASIS)
        .color(theme::GOLD);
}

/// A stepper's label, before it.
pub(super) fn paint_label(draw: &mut Draw, fonts: &mut Fonts, pal: &Palette, s: StepperPlace, label: &str) {
    fonts.write(draw, Face::Text, label).right(s.label_x(), s.mid_y()).size(theme::size::EMPHASIS).color(pal.text_dim);
}

/// A settings tile's name, above its controls.
pub(super) fn tile_label(draw: &mut Draw, fonts: &mut Fonts, pal: &Palette, tile: Rect, label: &str) {
    fonts
        .write(draw, Face::Text, label)
        .left(tile.x(), tile.y() + TILE_LABEL_H / 2.0 - 2.0)
        .size(theme::size::BODY)
        .color(pal.text_dim);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_label_comes_before_the_stepper_whose_buttons_are_square_at_its_ends() {
        let s = StepperPlace::at(100.0, 0.0);
        let area = s.area();
        assert!(s.label_x() < area.x());
        assert_eq!((area.x(), area.x() + area.w()), (s.minus.x(), s.plus.x() + s.plus.w()));
        assert_eq!((s.minus.w(), s.minus.h()), (area.h(), area.h()));
    }
}
