//! The kit's settings rows, after Hyper Light Drifter: the label on the left, the value in the middle, and on the
//! chosen row a slanted band with arrows around the value.

use aero::draw::Draw;
use aero::geom::Color;
use aero::math::{vec2, Affine2, Vec2};
use aero::path::{Cap, Join, Stroke};
use aero::ui::{Role, Ui};
use aero::widgets::control;
use shared::PuyoType;

use super::paper::{about, skew_x};
use super::widgets::sounds;
use super::{Face, Rect, Typeset};
use crate::sprites::{self, Mood, Puyo};
use crate::theme::{self, paper};

const KINDS: [PuyoType; 5] = [PuyoType::Red, PuyoType::Green, PuyoType::Blue, PuyoType::Yellow, PuyoType::Purple];

/// Where a list of rows puts its parts, in the kit's units.
#[derive(Clone, Copy)]
pub struct Look {
    /// Where the labels end.
    pub label_end: f32,
    /// The middle of the values.
    pub value_x: f32,
    /// How far the arrows' middles are from the value's.
    pub arrow_dx: f32,
    /// The size of a puyo's place in the colors.
    pub cell: f32,
    pub text: f32,
}

/// What a row shows as its value.
pub enum Value<'a> {
    /// A text, with arrows around it on the chosen row when it may change.
    Text(&'a str),
    /// The colors as a row of puyos, `count` of them awake, between a minus and a plus.
    Colors { count: usize, low: usize, high: usize },
    /// A text that opens a view of its own: no arrows.
    Opens(&'a str),
}

/// What happened on a row.
#[derive(Default)]
pub struct Response {
    /// The step a click asked: on the row itself the next value, on an arrow or a colors button one either way.
    pub step: Option<i32>,
    /// Whether the pointer just came over the row: a pointer at rest leaves the band to the keys.
    pub entered: bool,
}

/// Shows one row in `rect`, with the band if `selected`; `enabled` if its value may change.
pub fn row(
    ui: &mut Ui<'_>,
    key: impl std::hash::Hash + Copy,
    (rect, look): (Rect, Look),
    (label, value): (&str, Value<'_>),
    (selected, enabled): (bool, bool),
) -> Response {
    let (response, _) = control(ui, ("row", key), rect, true, Role::Button, label);
    let entered = response.entered;
    let on_row = sounds(response).clicked;
    let mut step = on_row.then_some(1);
    if selected {
        band(ui.draw, rect);
    }
    let ink = if selected { paper::INK } else { paper::INK_2 };
    let middle = rect.center().y;
    ui.cx.fonts.write(ui.draw, Face::Rounded, label).right(look.label_end, middle).size(look.text).color(ink);

    match value {
        Value::Colors { count, low, high } => {
            colors(ui.draw, vec2(look.value_x, middle), count, look.cell);
            let reach = 2.5 * look.cell + 8.0 + 14.0;
            for (dir, x, can) in [(-1, look.value_x - reach, count > low), (1, look.value_x + reach, count < high)] {
                let button = Rect::new(x - 14.0, middle - 14.0, 28.0, 28.0);
                let what = if dir < 0 { "Retirer une couleur" } else { "Ajouter une couleur" };
                let can = can && enabled;
                let (response, _) = control(ui, ("colors", key, dir), button, can, Role::Button, what);
                if sounds(response).clicked {
                    step = Some(dir);
                }
                mini(ui.draw, button.center(), dir, can);
            }
            // A click on the row itself changes nothing: which way would it go?
            step = step.filter(|_| !on_row);
        }
        Value::Text(text) | Value::Opens(text) => {
            let at = vec2(look.value_x, middle);
            ui.cx.fonts.write(ui.draw, Face::Rounded, text).center(at.x, at.y).size(look.text).color(paper::INK);
            if selected && enabled && matches!(value, Value::Text(_)) {
                for dir in [-1, 1] {
                    let center = at + vec2(dir as f32 * look.arrow_dx, 0.0);
                    let arrow = Rect::new(center.x - 17.0, center.y - 17.0, 34.0, 34.0);
                    let what = if dir < 0 { "Moins" } else { "Plus" };
                    let (response, _) = control(ui, ("arrow", key, dir), arrow, true, Role::Button, what);
                    if sounds(response).clicked {
                        step = Some(dir);
                    }
                    chevron(ui.draw, center, dir as f32, ink);
                }
            }
        }
    }
    Response { step: step.filter(|_| enabled || matches!(value, Value::Opens(_))), entered }
}

/// The kit's band on the chosen row: inset 3 above and below, slanted 18 degrees, with a solid ink shadow.
fn band(draw: &mut Draw, rect: Rect) {
    let band = Rect::new(rect.x(), rect.y() + 3.0, rect.w(), rect.h() - 6.0);
    draw.push_transform(about(band.center(), skew_x((-18f32).to_radians())));
    draw.rect(Rect { min: band.min + 4.0, max: band.max + 4.0 }).color(paper::INK);
    draw.rect(band).color(paper::ACCENT);
    draw.pop_transform();
}

/// The kit's previous and next icons: a chevron 26 wide, from its 100 unit drawing.
fn chevron(draw: &mut Draw, center: Vec2, dir: f32, color: Color) {
    let scale = 26.0 / 100.0;
    let at = |x: f32, y: f32| center + vec2(x * dir, y) * scale;
    draw.path(|b| {
        b.move_to(at(-9.0, -18.0)).line_to(at(9.0, 0.0)).line_to(at(-9.0, 18.0));
    })
    .stroke_with(color, Stroke::new(9.0 * scale).cap(Cap::Butt).join(Join::Miter(10.0)));
}

/// A round ink button 28 wide with a minus or a plus, faded when it can do nothing.
pub fn mini(draw: &mut Draw, center: Vec2, dir: i32, enabled: bool) {
    let alpha = if enabled { 1.0 } else { 0.3 };
    draw.circle(center, 14.0).color(paper::INK.with_alpha(alpha));
    // The kit's bars: 36 by 9 of 100, in 20.
    let (long, thick) = (7.2, 1.8);
    let white = Color::WHITE.with_alpha(alpha);
    draw.rect(Rect::new(center.x - long / 2.0, center.y - thick / 2.0, long, thick)).radius(thick / 2.0).color(white);
    if dir > 0 {
        draw.rect(Rect::new(center.x - thick / 2.0, center.y - long / 2.0, thick, long))
            .radius(thick / 2.0)
            .color(white);
    }
}

/// The colors as a row of puyos around `center`, `cell` apart, the unused ones asleep, faded and smaller.
fn colors(draw: &mut Draw, center: Vec2, count: usize, cell: f32) {
    for (i, kind) in KINDS.into_iter().enumerate() {
        let at = center + vec2((i as f32 - 2.0) * cell, 0.0);
        let on = i < count;
        let mut puyo = Puyo::new(kind, at.into(), cell * 15.0 / 40.0);
        if !on {
            (puyo.mood, puyo.alpha, puyo.tint) = (Mood::Blinking, 0.3, Some(gray(theme::game::puyo(kind))));
            draw.push_transform(about(at, Affine2::from_scale(Vec2::splat(0.82))));
        }
        sprites::single(draw, &puyo);
        if !on {
            draw.pop_transform();
        }
    }
}

/// Returns `color` without its hue, as CSS's `grayscale(1)`.
fn gray(color: Color) -> Color {
    let light = 0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b;
    Color::srgba(light, light, light, color.a)
}
