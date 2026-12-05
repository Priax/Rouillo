use std::collections::HashSet;
use std::f32::consts::TAU;
use std::sync::LazyLock;

use aero::draw::Draw;
use aero::geom::Color;
use aero::math::{vec2, Affine2, Vec2};
use aero::path::Cap;
use shared::PuyoType;

use crate::theme::{game, mix};
use crate::ui::{self, Rect};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Awake,
    Blinking,
    Popping,
    // Not seen in play: for the menus' mascots.
    /// One eye open, the other closed.
    Wink,
    Surprised,
    /// Eyes cut by lids sloping down toward the middle.
    Fierce,
    /// Closed eyes and a ":3" mouth.
    Joy,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Shadow,
    Body,
}

#[derive(Clone, Copy)]
pub enum Joint {
    Right,
    Down,
}

#[derive(Clone, Copy)]
pub struct Puyo {
    pub kind: PuyoType,
    pub center: (f32, f32),
    pub radius: f32,
    pub alpha: f32,
    pub squash: f32,
    pub flash: f32,
    pub mood: Mood,
    pub tint: Option<Color>,
}

impl Puyo {
    pub const fn new(kind: PuyoType, center: (f32, f32), radius: f32) -> Self {
        Self { kind, center, radius, alpha: 1.0, squash: 0.0, flash: 0.0, mood: Mood::Awake, tint: None }
    }

    fn radii(&self) -> (f32, f32) {
        (self.radius * (1.0 + self.squash * 0.6), self.radius * (1.0 - self.squash))
    }

    fn body_center(&self) -> (f32, f32) {
        let (_, ry) = self.radii();
        (self.center.0, self.center.1 + self.radius - ry)
    }

    fn base(&self) -> Color {
        mix(self.tint.unwrap_or(game::puyo(self.kind)), Color::WHITE, self.flash)
    }
}

fn shade(color: Color) -> Color {
    mix(color, Color::BLACK, 0.42)
}

const OUTLINE_POINTS: usize = 14;

fn lumps(kind: PuyoType) -> (f32, f32) {
    match kind {
        PuyoType::Red => (0.3, 2.1),
        PuyoType::Blue => (1.7, 0.4),
        PuyoType::Yellow => (2.9, 4.0),
        PuyoType::Green => (4.2, 1.2),
        PuyoType::Purple => (5.4, 3.1),
        PuyoType::Garbage => (0.9, 5.2),
    }
}

/// Each kind's outline about the origin, for radii of 1: lumpy, and wider
/// and flatter at the bottom, as if it sat. Made once.
static OUTLINES: LazyLock<[[Vec2; OUTLINE_POINTS]; 6]> = LazyLock::new(|| {
    let kinds = [PuyoType::Red, PuyoType::Blue, PuyoType::Yellow, PuyoType::Green, PuyoType::Purple, PuyoType::Garbage];
    kinds.map(|kind| {
        let (a, b) = lumps(kind);
        std::array::from_fn(|i| {
            let t = i as f32 / OUTLINE_POINTS as f32 * TAU;
            let wobble = 1.0 + 0.045 * (2.0 * t + a).sin() + 0.03 * (3.0 * t + b).sin();
            let bottom = t.sin().max(0.0);
            vec2(t.cos() * wobble * (1.0 + 0.06 * bottom), t.sin() * wobble * (1.0 - 0.1 * bottom))
        })
    })
});

/// The body's outline, through curves between the middles of its points.
/// It is drawn about the origin and moved there by a transform: the same
/// outline each frame lets the renderer keep its coverage for a puyo that
/// stays put, where points moved by the puyo's position would differ.
fn potato(draw: &mut Draw, p: &Puyo, (sx, sy): (f32, f32), dy: f32, color: Color) {
    let (rx, ry) = p.radii();
    let (cx, cy) = p.body_center();
    let points = &OUTLINES[p.kind as usize];
    let mid = |i: usize| (points[i % OUTLINE_POINTS] + points[(i + 1) % OUTLINE_POINTS]) / 2.0;
    draw.push_transform(Affine2::from_scale_angle_translation(vec2(rx * sx, ry * sy), 0.0, vec2(cx, cy + dy)));
    draw.path(|path| {
        path.move_to(mid(0));
        for i in 1..=OUTLINE_POINTS {
            path.quad_to(points[i % OUTLINE_POINTS], mid(i));
        }
        path.close();
    })
    .color(color.with_alpha(p.alpha));
    draw.pop_transform();
}

/// Draws the puyo's outline filled with `color`, as large as its shadow.
pub fn silhouette(draw: &mut Draw, p: &Puyo, color: Color) {
    potato(draw, p, (1.0, 1.0), 0.0, color);
}

/// A puyo too small for its outline and face to be seen: a disc of its colour.
pub fn dot(draw: &mut Draw, p: &Puyo) {
    let (cx, cy) = p.body_center();
    draw.circle(vec2(cx, cy), p.radius * 0.95).color(p.base().with_alpha(p.alpha));
}

pub fn layer(draw: &mut Draw, p: &Puyo, layer: Layer) {
    match layer {
        Layer::Shadow => potato(draw, p, (1.0, 1.0), p.radius * 0.06, shade(p.base())),
        Layer::Body => {
            potato(draw, p, (0.94, 0.91), -p.radius * 0.03, p.base());
            let (rx, ry) = p.radii();
            let (cx, cy) = p.body_center();
            let sheen = Color::WHITE.with_alpha(0.5 * p.alpha);
            tilted_ellipse(draw, vec2(cx - rx * 0.32, cy - ry * 0.48), vec2(rx * 0.24, ry * 0.13), -0.5, sheen);
        }
    }
}

pub fn face(draw: &mut Draw, p: &Puyo) {
    let garbage = p.kind == PuyoType::Garbage;
    let ink =
        if garbage { game::GARBAGE_INK } else { mix(shade(game::puyo(p.kind)), Color::BLACK, 0.6) }.with_alpha(p.alpha);
    for side in [-1.0, 1.0] {
        let mood = match p.mood {
            Mood::Wink if side < 0.0 => Mood::Awake,
            Mood::Wink | Mood::Joy => Mood::Popping,
            mood => mood,
        };
        eye(draw, p, mood, side, ink);
    }
    if p.mood == Mood::Joy && !garbage {
        cat_mouth(draw, p, ink);
    }
}

/// Draws the eye on `side` (-1 for the left one, 1 for the right one).
fn eye(draw: &mut Draw, p: &Puyo, mood: Mood, side: f32, ink: Color) {
    let (rx, ry) = p.radii();
    let (cx, cy) = p.body_center();
    let garbage = p.kind == PuyoType::Garbage;
    let white = Color::WHITE.with_alpha(p.alpha);
    let ex = cx + side * rx * if garbage { 0.28 } else { 0.27 };
    let eye_y = cy - ry * 0.06;
    match mood {
        Mood::Popping => {
            let w = rx * 0.18;
            draw.path(|path| {
                path.move_to(vec2(ex - w, eye_y + ry * 0.08))
                    .quad_to(vec2(ex, eye_y - ry * 0.18), vec2(ex + w, eye_y + ry * 0.08));
            })
            .stroke_with(ink, ui::pointed(p.radius * 0.11).cap(Cap::Round));
        }
        Mood::Blinking => {
            draw.line_with(
                vec2(ex - rx * 0.15, eye_y + ry * 0.08),
                vec2(ex + rx * 0.15, eye_y + ry * 0.08),
                p.radius * 0.1,
                Cap::Butt,
            )
            .color(ink);
        }
        _ if garbage => {
            draw.ellipse(vec2(ex, eye_y + ry * 0.08), vec2(rx * 0.1, ry * 0.13)).color(ink);
        }
        Mood::Surprised => {
            draw.ellipse(vec2(ex, eye_y - ry * 0.02), vec2(rx * 0.22, ry * 0.27)).color(white);
            draw.circle(vec2(ex, eye_y), p.radius * 0.075).color(ink);
        }
        Mood::Fierce => fierce_eye(draw, p, ex, side, ink),
        _ => {
            tilted_ellipse(draw, vec2(ex, eye_y), vec2(rx * 0.21, ry * 0.31), side * 0.18, white);
            let (px, py) = (ex - side * rx * 0.05, eye_y + ry * 0.09);
            draw.ellipse(vec2(px, py), vec2(rx * 0.13, ry * 0.2)).color(ink);
            draw.circle(vec2(px - rx * 0.04, py - ry * 0.08), rx * 0.05).color(white);
        }
    }
}

/// Draws an eye looking toward the middle, its top cut by a lid of the body's color.
fn fierce_eye(draw: &mut Draw, p: &Puyo, ex: f32, side: f32, ink: Color) {
    let (rx, ry) = p.radii();
    let (_, cy) = p.body_center();
    let white = Color::WHITE.with_alpha(p.alpha);
    let eye_y = cy - ry * 0.06;
    draw.ellipse(vec2(ex, eye_y + ry * 0.02), vec2(rx * 0.21, ry * 0.27)).color(white);
    let pupil = vec2(ex - side * rx * 0.07, eye_y + ry * 0.1);
    draw.ellipse(pupil, vec2(rx * 0.12, ry * 0.15)).color(ink);
    draw.circle(pupil - vec2(rx * 0.03, ry * 0.05), rx * 0.04).color(white);
    // The lid hides the eye above a line from high on the outside to low near the middle.
    let top = eye_y - ry * 0.26;
    let (outer, inner) = (ex + side * rx * 0.24, ex - side * rx * 0.22);
    draw.polygon(&[
        vec2(outer, top - ry * 0.04),
        vec2(inner, eye_y - ry * 0.02),
        vec2(inner, top - ry * 0.12),
        vec2(outer, top - ry * 0.12),
    ])
    .color(p.base().with_alpha(p.alpha));
    let lid = (vec2(outer + side * rx * 0.02, top - ry * 0.05), vec2(inner - side * rx * 0.02, eye_y - ry * 0.01));
    draw.line_with(lid.0, lid.1, p.radius * 0.09, Cap::Round).color(ink);
}

/// Draws a ":3" mouth: two round lobes meeting in a soft point, the outer ends curling up a little.
fn cat_mouth(draw: &mut Draw, p: &Puyo, ink: Color) {
    let (rx, ry) = p.radii();
    let (cx, cy) = p.body_center();
    let (y, w) = (cy + ry * 0.3, rx * 0.14);
    let (bottom, end, lift) = (y + ry * 0.112, 2.1 * w, y - ry * 0.021);
    draw.path(|path| {
        path.move_to(vec2(cx - end, lift))
            .cubic_to(vec2(cx - end, bottom), vec2(cx - w * 0.15, bottom), vec2(cx, y))
            .cubic_to(vec2(cx + w * 0.15, bottom), vec2(cx + end, bottom), vec2(cx + end, lift));
    })
    .stroke(ink, p.radius * 0.08);
}

/// An ellipse turned by `angle` about its center.
fn tilted_ellipse(draw: &mut Draw, center: Vec2, radii: Vec2, angle: f32, color: Color) {
    draw.push_transform(Affine2::from_angle_translation(angle, center));
    draw.ellipse(Vec2::ZERO, radii).color(color);
    draw.pop_transform();
}

pub fn single(draw: &mut Draw, p: &Puyo) {
    layer(draw, p, Layer::Shadow);
    layer(draw, p, Layer::Body);
    face(draw, p);
}

pub fn bridge(draw: &mut Draw, p: &Puyo, joint: Joint, cell: f32, layer: Layer) {
    let (cx, cy) = p.center;
    let thick = p.radius * 1.5;
    let (color, dy, w) = match layer {
        Layer::Shadow => (shade(p.base()), p.radius * 0.06, thick),
        Layer::Body => (p.base(), 0.0, thick * 0.9),
    };
    let (pos, size) = match joint {
        Joint::Right => ((cx, cy - thick / 2.0 + dy), (cell, w)),
        Joint::Down => ((cx - w / 2.0, cy + dy), (w, cell)),
    };
    draw.rect(Rect::new(pos.0, pos.1, size.0, size.1)).color(color.with_alpha(p.alpha));
}

/// Draws resting puyos, given as column, row and color, joined to their neighbors of the same color as in a game's
/// field.
pub fn group(draw: &mut Draw, cells: &[(usize, usize, PuyoType)], at: impl Fn(usize, f32) -> (f32, f32), cell: f32) {
    let kinds: HashSet<_> = cells.iter().copied().collect();
    let puyos: Vec<Puyo> = cells.iter().map(|&(x, y, kind)| Puyo::new(kind, at(x, y as f32), cell / 2.0)).collect();
    // Down on screen is a row lower.
    let joints: Vec<(&Puyo, Joint)> = cells
        .iter()
        .zip(&puyos)
        .flat_map(|(&(x, y, _), puyo)| {
            let right = kinds.contains(&(x + 1, y, puyo.kind)).then_some((puyo, Joint::Right));
            let down = (y > 0 && kinds.contains(&(x, y - 1, puyo.kind))).then_some((puyo, Joint::Down));
            right.into_iter().chain(down)
        })
        .collect();
    for side in [Layer::Shadow, Layer::Body] {
        for &(puyo, joint) in &joints {
            bridge(draw, puyo, joint, cell, side);
        }
        for puyo in &puyos {
            layer(draw, puyo, side);
        }
    }
    for puyo in &puyos {
        face(draw, puyo);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nuisance {
    Small,
    Big,
    Rock,
    Star,
    Moon,
    Crown,
}

impl Nuisance {
    const ALL: [Self; 6] = [Self::Crown, Self::Moon, Self::Star, Self::Rock, Self::Big, Self::Small];

    const fn worth(self) -> u32 {
        match self {
            Self::Small => 1,
            Self::Big => 6,
            Self::Rock => 30,
            Self::Star => 180,
            Self::Moon => 360,
            Self::Crown => 720,
        }
    }

    pub fn tray(mut count: u32, slots: usize) -> Vec<Self> {
        let mut icons = Vec::new();
        for icon in Self::ALL {
            while count >= icon.worth() && icons.len() < slots {
                icons.push(icon);
                count -= icon.worth();
            }
        }
        icons
    }
}

/// The small, big and rock icons take `tint`; `flash` whitens them all.
pub fn nuisance_icon(
    draw: &mut Draw,
    icon: Nuisance,
    (cx, cy): (f32, f32),
    unit: f32,
    backdrop: Color,
    tint: Color,
    flash: f32,
) {
    let lit = |color: Color| mix(color, Color::WHITE, flash);
    let blob = |draw: &mut Draw, center: (f32, f32), radius: f32| {
        let mut puyo = Puyo::new(PuyoType::Garbage, center, radius);
        puyo.tint = Some(tint);
        puyo.flash = flash;
        single(draw, &puyo);
    };
    match icon {
        Nuisance::Small => blob(draw, (cx, cy + unit * 0.15), unit * 0.6),
        Nuisance::Big => blob(draw, (cx, cy), unit * 0.95),
        Nuisance::Rock => {
            let (w, h) = (unit * 1.6, unit * 1.3);
            draw.rect(Rect::new(cx - w / 2.0, cy - h / 2.0 + unit * 0.1, w, h))
                .radius(unit * 0.35)
                .color(lit(shade(tint)));
            draw.rect(Rect::new(cx - w / 2.0, cy - h / 2.0, w, h * 0.92)).radius(unit * 0.35).color(lit(tint));
            draw.rect(Rect::new(cx - w * 0.3, cy - h * 0.32, w * 0.3, h * 0.14))
                .radius(unit * 0.07)
                .color(Color::WHITE.with_alpha(0.35));
        }
        Nuisance::Star => {
            draw.star(vec2(cx, cy + unit * 0.06), 5, unit * 0.45, unit * 0.95).color(lit(shade(game::STAR)));
            draw.star(vec2(cx, cy), 5, unit * 0.42, unit * 0.9).color(lit(game::STAR));
        }
        Nuisance::Moon => {
            draw.circle(vec2(cx, cy), unit * 0.85).color(lit(game::MOON));
            draw.circle(vec2(cx + unit * 0.42, cy - unit * 0.22), unit * 0.72).color(backdrop);
        }
        Nuisance::Crown => {
            let (w, h) = (unit * 1.7, unit * 1.2);
            let (left, top) = (cx - w / 2.0, cy - h / 2.0);
            draw.polygon(&[
                vec2(left, top + h),
                vec2(left, top + h * 0.15),
                vec2(left + w * 0.27, top + h * 0.55),
                vec2(cx, top),
                vec2(left + w * 0.73, top + h * 0.55),
                vec2(left + w, top + h * 0.15),
                vec2(left + w, top + h),
            ])
            .color(lit(game::STAR));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tray_takes_the_biggest_icons_first() {
        use Nuisance::{Big, Crown, Rock, Small, Star};
        assert_eq!(Nuisance::tray(0, 6), vec![]);
        assert_eq!(Nuisance::tray(4, 6), vec![Small; 4]);
        assert_eq!(Nuisance::tray(37, 6), vec![Rock, Big, Small]);
        assert_eq!(Nuisance::tray(30 + 180 + 720, 6), vec![Crown, Star, Rock]);
        assert_eq!(Nuisance::tray(20, 2), vec![Big, Big]);
    }
}
