//! The frame of the screens in the new look, from the Rouillo UI kit: a grid canvas, a slanted header band, a white
//! sheet turned a little, and a dark band of key hints at the bottom right. Such a screen is laid out on the kit's
//! 960 × 540 screen, zoomed to fit the view; the bands reach the view's edges.

use aero::draw::Draw;
use aero::edit::{EditResponse, TextField};
use aero::geom::{Color, Gradient};
use aero::math::{vec2, Affine2, Mat2, Vec2};
use aero::path::{Cap, PathBuilder, Stroke};
use aero::ui::{Role, Ui};
use aero::widgets::control;
use shared::PuyoType;

use super::screen::ScreenCanvas;
use super::widgets::sounds;
use super::{Face, Fonts, Rect, Stage, Typeset, View};
use crate::theme::paper::{self, Hue};

/// The kit's screen, in its own units.
pub const KIT: Vec2 = Vec2::new(960.0, 540.0);
/// The canvas grid's step, in view units.
const GRID: f32 = 40.0;
/// The halftone over colored surfaces: dots of this radius, this far apart.
const DOT: f32 = 1.9;
const DOT_STEP: f32 = 9.0;

impl Stage {
    /// The canvas a screen in the new look draws on: the grid, then the screen's content, which fades and slides in
    /// while a transition runs.
    pub fn paper_canvas<'a, 'u>(&self, ui: &'a mut Ui<'u>) -> ScreenCanvas<'a, 'u> {
        ui.cx.request_redraw();
        let (w, h) = self.view().size();
        backdrop(ui.draw, w, h);
        self.content(ui)
    }
}

/// Draws the canvas: a grid, shaded toward the bottom right.
pub fn backdrop(draw: &mut Draw, ww: f32, wh: f32) {
    let screen = Rect::new(0.0, 0.0, ww, wh);
    draw.rect(screen).color(paper::CANVAS);
    for i in 1..=(ww / GRID) as usize {
        draw.rect(Rect::new(i as f32 * GRID - 1.0, 0.0, 1.0, wh)).color(paper::CANVAS_LINE);
    }
    for i in 1..=(wh / GRID) as usize {
        draw.rect(Rect::new(0.0, i as f32 * GRID - 1.0, ww, 1.0)).color(paper::CANVAS_LINE);
    }
    // As CSS's linear-gradient(115deg, transparent 55%, ink at 7%): along a line at 115° from the top, as long as
    // the screen's extent along it.
    let angle = 115f32.to_radians();
    let along = Vec2::new(angle.sin(), -angle.cos());
    let length = ww * along.x.abs() + wh * along.y.abs();
    let center = Vec2::new(ww, wh) / 2.0;
    let shade = Gradient::linear(
        center + along * length * 0.05,
        paper::INK.with_alpha(0.0),
        center + along * length * 0.5,
        paper::INK.with_alpha(0.07),
    );
    draw.rect(screen).color(shade);
}

/// Returns `rect` moved by `by`.
pub fn moved(rect: Rect, by: Vec2) -> Rect {
    Rect { min: rect.min + by, max: rect.max + by }
}

/// Returns CSS's `skewX(angle)`.
pub fn skew_x(angle: f32) -> Affine2 {
    Affine2::from_mat2(Mat2::from_cols(vec2(1.0, 0.0), vec2(angle.tan(), 1.0)))
}

/// Returns `transform` applied about `origin` rather than about the origin of coordinates, as CSS's
/// `transform-origin`.
pub fn about(origin: Vec2, transform: Affine2) -> Affine2 {
    Affine2::from_translation(origin) * transform * Affine2::from_translation(-origin)
}

/// Returns `true` if `p` is inside the convex polygon `corners`, whichever way they turn.
fn inside(corners: &[Vec2], p: Vec2) -> bool {
    let sides = corners.iter().zip(corners.iter().cycle().skip(1)).map(|(&a, &b)| (b - a).perp_dot(p - a));
    let (mut left, mut right) = (false, false);
    for side in sides {
        left |= side > 0.0;
        right |= side < 0.0;
    }
    !(left && right)
}

/// Draws the halftone over the convex polygon `corners`: white dots on a grid starting at `origin`, kept where their
/// center is inside. One path, so its coverage is kept while the polygon stays put.
pub fn halftone(draw: &mut Draw, corners: &[Vec2], origin: Vec2) {
    halftone_alpha(draw, corners, origin, 0.22);
}

/// Like [`halftone`], with dots of white at `alpha`.
pub fn halftone_alpha(draw: &mut Draw, corners: &[Vec2], origin: Vec2, alpha: f32) {
    let Some(&first) = corners.first() else { return };
    let (min, max) = corners.iter().fold((first, first), |(lo, hi), &p| (lo.min(p), hi.max(p)));
    let start = origin + ((min - origin) / DOT_STEP).floor() * DOT_STEP + DOT_STEP / 2.0;
    draw.path(|path| {
        let mut y = start.y;
        while y < max.y {
            let mut x = start.x;
            while x < max.x {
                if inside(corners, vec2(x, y)) {
                    disc(path, vec2(x, y), DOT);
                }
                x += DOT_STEP;
            }
            y += DOT_STEP;
        }
    })
    .color(Color::WHITE.with_alpha(alpha));
}

/// Adds a circle to `path`, as four cubic curves.
fn disc(path: &mut PathBuilder, center: Vec2, r: f32) {
    let k = 0.5523 * r;
    let at = |x: f32, y: f32| center + vec2(x, y);
    path.move_to(at(r, 0.0))
        .cubic_to(at(r, k), at(k, r), at(0.0, r))
        .cubic_to(at(-k, r), at(-r, k), at(-r, 0.0))
        .cubic_to(at(-r, -k), at(-k, -r), at(0.0, -r))
        .cubic_to(at(k, -r), at(r, -k), at(r, 0.0))
        .close();
}

/// A key the screen answers to, shown in the bottom band: the key's name on a white cap, then what it does.
#[derive(Clone, Copy)]
pub struct Hint<'a> {
    pub key: &'a str,
    pub label: &'a str,
    /// A square cap, for keys named by a code such as F1.
    pub square: bool,
}

/// Returns how many of the view's units one of the kit's takes, the kit's screen fitting in `view`.
pub fn zoom(view: View) -> f32 {
    (Vec2::new(view.w, view.h) / KIT).min_element()
}

/// A screen in the new look, laid out in the kit's units.
pub struct Sheet {
    /// The view, in the kit's units: it reaches past the kit's screen on the sides that are longer.
    reach: Rect,
    zoom: f32,
    /// Seconds since the screen came in.
    since: f32,
    /// The paper's height, from under the header.
    body: f32,
}

impl Sheet {
    pub fn new(view: View, since: f32) -> Self {
        let size = Vec2::new(view.w, view.h);
        let zoom = zoom(view);
        let margin = (size / zoom - KIT) / 2.0;
        let reach = Rect::new(-margin.x, -margin.y, KIT.x + 2.0 * margin.x, KIT.y + 2.0 * margin.y);
        Self { reach, zoom, since, body: 412.0 }
    }

    /// Sets the paper's height, 412 by default: the key band starts 16 above its bottom.
    pub fn body(self, body: f32) -> Self {
        Self { body, ..self }
    }

    /// Returns the transform from the kit's units to the view's.
    pub fn transform(&self) -> Affine2 {
        Affine2::from_scale_angle_translation(Vec2::splat(self.zoom), 0.0, -self.reach.min * self.zoom)
    }

    pub const fn reach(&self) -> Rect {
        self.reach
    }

    /// Returns `at`, in the view's units, in the kit's.
    pub fn to_kit(&self, at: Vec2) -> Vec2 {
        self.transform().inverse().transform_point2(at)
    }

    pub fn since(&self) -> f32 {
        self.since
    }

    /// Draws the header band at the top left, in `hue`, with `title` in its bottom right corner, and `mode` in a
    /// smaller box right of it on the screens of a mode, as in Puyo Puyo Tetris. It slides in as the screen comes in.
    pub fn head(&self, draw: &mut Draw, fonts: &mut Fonts, (title, mode): (&str, Option<&str>), hue: Hue) {
        const SIZE: f32 = 52.0;
        const MODE_SIZE: f32 = 30.0;
        let text_w = fonts.width(Face::Rounded, title, SIZE);
        let width = (KIT.x * 0.52).max(92.0 + text_w + 110.0);
        // The band's box before its transform, from the kit's CSS: left -40, top -30, 128 high, turned and slanted
        // about its bottom left corner. Its top and left reach past the view's edges.
        let (left, bottom): (f32, f32) = (-40.0, 98.0);
        let top = (-30f32).min(self.reach.y() - 40.0);
        let reach_left = left.min(self.reach.x() - 120.0);
        let slide = -1.1 * width * (1.0 - ease(self.since / 0.35, (0.2, 0.9), (0.3, 1.0)));
        let band = about(vec2(left, bottom), Affine2::from_angle(TILT.to_radians()) * skew_x(-20f32.to_radians()))
            * Affine2::from_translation(vec2(slide, 0.0));
        draw.push_transform(band);
        let rect = Rect::new(reach_left, top, left + width - reach_left, bottom - top);
        draw.rect(moved(rect, vec2(4.0, 4.0))).color(paper::INK);
        draw.rect(rect).color(hue.base);
        halftone(draw, &rect.corners(), rect.min);
        // The title sits in the band's bottom right corner, its letters slanted back upright about their middle.
        let text = Rect::new(rect.right() - 40.0 - text_w, bottom - 10.0 - SIZE, text_w, SIZE);
        draw.push_transform(about(text.center(), skew_x(20f32.to_radians())));
        fonts.write(draw, Face::Rounded, title).position(text.x(), text.y()).size(SIZE).outlined(hue.shade);
        draw.pop_transform();
        if let Some(mode) = mode {
            let mode_w = fonts.width(Face::Rounded, mode, MODE_SIZE);
            let tab = Rect::new(rect.right() + 18.0, bottom - 58.0, mode_w + 64.0, 54.0);
            draw.rect(moved(tab, vec2(4.0, 4.0))).color(paper::INK);
            draw.rect(tab).color(crate::theme::mix(hue.base, Color::WHITE, 0.3));
            let at = tab.center();
            draw.push_transform(about(at, skew_x(20f32.to_radians())));
            fonts.write(draw, Face::Rounded, mode).center(at.x, at.y).size(MODE_SIZE).outlined(hue.shade);
            draw.pop_transform();
        }
        draw.pop_transform();
    }

    /// Draws the white sheet the screen's content sits on, turned a little, from under the header to the key band.
    pub fn paper(&self, draw: &mut Draw) {
        let sheet = Rect::new(-20.0, 74.0, 1000.0, self.body);
        draw.push_transform(self.tilt());
        // Darker and thicker than the kit's shadow, as the sheet's edge in Puyo Puyo Tetris. Black, so it still shows
        // on the ink of the key band.
        draw.rect(moved(sheet, vec2(0.0, 8.0))).color(Color::BLACK.with_alpha(0.4));
        draw.rect(sheet).color(paper::PAPER);
        draw.pop_transform();
    }

    /// Returns the sheet's turn, for what lies on it: the tile menus turn with it.
    pub fn tilt(&self) -> Affine2 {
        let center = vec2(480.0, 74.0 + self.body / 2.0);
        about(center, Affine2::from_angle(TILT.to_radians()))
    }

    /// Draws the back button in the bottom left corner of the view, beside the key band: a light blue square with a
    /// return arrow. Returns whether it was clicked.
    pub fn back(&self, ui: &mut Ui<'_>) -> bool {
        const SIDE: f32 = 56.0;
        let rect = Rect::new(self.reach.x() + 16.0, self.reach.bottom() - 8.0 - SIDE, SIDE, SIDE);
        let (response, visual) = control(ui, "back", rect, true, Role::Button, "Retour");
        let clicked = sounds(response).clicked;
        let raised = if visual.focused { 1.0 } else { visual.hover } * (1.0 - visual.press);
        let rect = moved(rect, Vec2::splat(-2.0 * raised + 2.0 * visual.press));
        let shadow = 4.0 + 2.0 * raised - 3.0 * visual.press;
        let draw = &mut *ui.draw;
        draw.rect(moved(rect, Vec2::splat(shadow))).radius(8.0).color(paper::INK);
        draw.rect(rect).radius(8.0).color(paper::BLUE_LIGHT);
        halftone_alpha(draw, &rect.corners(), rect.min, 0.35);
        let edge = crate::theme::mix(Color::WHITE, paper::ACCENT, raised);
        draw.rect(Rect { min: rect.min + 1.5, max: rect.max - 1.5 }).radius(6.5).stroke(edge, 3.0);
        // The kit's 100 unit icon, in the 50 inside the border, with a hard shadow.
        let icon = rect.min + 3.0;
        for (offset, color) in [(Vec2::splat(2.0), paper::BLUE.shade), (Vec2::ZERO, Color::WHITE)] {
            draw.push_transform(Affine2::from_scale_angle_translation(Vec2::splat(0.5), 0.0, icon + offset));
            draw.path(|b| {
                b.move_to(vec2(34.0, 64.0)).line_to(vec2(60.0, 64.0));
                b.cubic_to(vec2(68.28, 64.0), vec2(75.0, 57.28), vec2(75.0, 49.0));
                b.cubic_to(vec2(75.0, 40.72), vec2(68.28, 34.0), vec2(60.0, 34.0));
                b.line_to(vec2(40.0, 34.0));
            })
            .stroke_with(color, Stroke::new(10.8).cap(Cap::Butt));
            draw.polygon(&[vec2(22.0, 64.0), vec2(38.0, 52.0), vec2(38.0, 76.0)]).color(color);
            draw.pop_transform();
        }
        clicked
    }

    /// Draws the dark band at the bottom right with `hints`, right to left from the last. Returns the one clicked.
    ///
    /// Comes before [`Sheet::paper`], which overlaps the band's top as in the kit.
    pub fn foot(&self, ui: &mut Ui<'_>, hints: &[Hint<'_>]) -> Option<usize> {
        let slope = 20f32.to_radians().tan();
        let (left, top, bottom) = (394.8, 58.0 + self.body, KIT.y.max(self.reach.y() + self.reach.h() + 10.0));
        let right = 990f32.max(self.reach.x() + self.reach.w() + 10.0);
        ui.draw
            .polygon(&[
                vec2(left + slope * (KIT.y - top), top),
                vec2(right, top),
                vec2(right, bottom),
                vec2(left - slope * (bottom - KIT.y), bottom),
            ])
            .color(paper::INK);

        hint_caps(ui, (939.8, top + 43.0), hints)
    }
}

/// Draws `hints` in white on ink, right to left from the last, ending at `end` on the line through `middle`. Returns the
/// one clicked.
pub fn hint_caps(ui: &mut Ui<'_>, (mut end, middle): (f32, f32), hints: &[Hint<'_>]) -> Option<usize> {
    const KEY_SIZE: f32 = 15.7;
    const LABEL_SIZE: f32 = 20.0;
    let cap_h = 26.0;
    let mut clicked = None;
    for (i, hint) in hints.iter().enumerate().rev() {
        let fonts = &mut ui.cx.fonts;
        let label_w = fonts.width(Face::Rounded, hint.label, LABEL_SIZE);
        let cap_w = (fonts.width(Face::Rounded, hint.key, KEY_SIZE) + 12.0).max(26.0);
        let start = end - label_w - 8.0 - cap_w;
        let cap = Rect::new(start, middle - cap_h / 2.0, cap_w, cap_h);
        let (response, visual) = control(
            ui,
            ("hint", hint.key),
            Rect::new(start, cap.y(), end - start, cap_h),
            true,
            Role::Button,
            hint.label,
        );
        if sounds(response).clicked {
            clicked = Some(i);
        }
        let lift = visual.hover * 2.0;
        let draw = &mut *ui.draw;
        let fonts = &mut ui.cx.fonts;
        draw.rect(moved(cap, vec2(0.0, -lift))).radius(if hint.square { 5.0 } else { 13.0 }).color(Color::WHITE);
        let cap_middle = cap.center();
        fonts
            .write(draw, Face::Rounded, hint.key)
            .center(cap_middle.x, cap_middle.y - lift)
            .size(KEY_SIZE)
            .color(paper::INK);
        fonts
            .write(draw, Face::Rounded, hint.label)
            .left(cap.right() + 8.0, middle)
            .size(LABEL_SIZE)
            .color(Color::WHITE);
        end = start - 22.0;
    }
    clicked
}

/// The turn of the header band, the sheet and the menus on it, in degrees: the kit turns the sheet by -1.4 and
/// stands its content back up, but in Puyo Puyo Tetris they all share one slope.
const TILT: f32 = -2.0;

/// The slant of buttons and tabs.
const SLANT: f32 = -12.0;

/// Draws `rect` slanted as the kit's buttons, about its middle.
fn slanted(draw: &mut Draw, rect: Rect, color: Color) {
    draw.push_transform(about(rect.center(), skew_x(SLANT.to_radians())));
    draw.rect(rect).color(color);
    draw.pop_transform();
}

/// Draws the 3 pixel `color` border inside `rect`, slanted as [`slanted`] when `slant` is set.
fn border(draw: &mut Draw, rect: Rect, color: Color, slant: bool) {
    if slant {
        draw.push_transform(about(rect.center(), skew_x(SLANT.to_radians())));
    }
    let inside = Rect { min: rect.min + 1.5, max: rect.max - 1.5 };
    draw.rect(inside).stroke(color, 3.0);
    if slant {
        draw.pop_transform();
    }
}

/// A button in the new look: a slanted paper plate, edged in ink with a solid ink shadow, that rises under the pointer
/// and the focus. The `primary` one, a single one per screen, is the accent with a halftone. Returns whether it was
/// clicked.
pub fn button(
    ui: &mut Ui<'_>,
    key: impl std::hash::Hash,
    rect: Rect,
    label: &str,
    (primary, enabled): (bool, bool),
) -> bool {
    plate_button(ui, key, rect, label, (primary, enabled, true)).0
}

/// Like [`button`], upright, as the kit's buttons in a panel or a modal.
pub fn panel_button(
    ui: &mut Ui<'_>,
    key: impl std::hash::Hash,
    rect: Rect,
    label: &str,
    (primary, enabled): (bool, bool),
) -> bool {
    plate_button(ui, key, rect, label, (primary, enabled, false)).0
}

/// Like [`panel_button`], with `glyph` drawn `size` wide in `color` in place of a label, grayed when not `enabled`.
/// Returns whether it was clicked.
pub fn icon_button(
    ui: &mut Ui<'_>,
    key: impl std::hash::Hash,
    rect: Rect,
    (glyph, size, color): (super::Icon, f32, Color),
    enabled: bool,
) -> bool {
    let (clicked, face) = plate_button(ui, key, rect, "", (false, enabled, false));
    icon(ui.draw, glyph, face.center(), size, if enabled { color } else { paper::INK_3 });
    clicked
}

/// Draws a plate button. Returns whether it was clicked and where its face is, as it moves under the pointer.
fn plate_button(
    ui: &mut Ui<'_>,
    key: impl std::hash::Hash,
    rect: Rect,
    label: &str,
    (primary, enabled, slant): (bool, bool, bool),
) -> (bool, Rect) {
    let (response, visual) = control(ui, key, rect, enabled, Role::Button, label);
    let clicked = sounds(response).clicked;
    let draw = &mut *ui.draw;
    let raised = if visual.focused { 1.0 } else { visual.hover } * (1.0 - visual.press);
    let rect = moved(rect, Vec2::splat(-2.0 * raised + 2.0 * visual.press));
    let plate = |draw: &mut Draw, rect: Rect, color: Color| {
        if slant {
            slanted(draw, rect, color);
        } else {
            draw.rect(rect).color(color);
        }
    };
    if enabled {
        // The ring and shadow grow by 2 when raised; pressed, the shadow almost goes.
        let grow = 2.0 * raised.max(visual.press);
        let reach = 4.0 + 2.0 * raised - 3.0 * visual.press;
        let ring = Rect { min: rect.min - grow, max: rect.max + grow };
        plate(draw, moved(ring, Vec2::splat(reach)), paper::INK);
        plate(draw, ring, paper::INK);
        let face = if primary { paper::ACCENT } else { paper::PAPER };
        plate(draw, rect, mix_color(face, Color::WHITE, visual.flash * 0.6));
        if primary {
            let skew = if slant { SLANT } else { 0.0 };
            draw.push_transform(about(rect.center(), skew_x(skew.to_radians())));
            halftone_alpha(draw, &rect.corners(), rect.min, 0.35);
            draw.pop_transform();
        }
        let edge = mix_color(paper::INK, paper::ACCENT, raised);
        border(draw, rect, edge, slant);
    } else {
        plate(draw, rect, paper::PAPER_2);
        border(draw, rect, paper::CANVAS_LINE, slant);
    }
    let color = if enabled { paper::INK } else { paper::INK_3 };
    let center = rect.center();
    ui.cx.fonts.write(draw, Face::Rounded, label).center(center.x, center.y).size(rect.h() * 0.42).color(color);
    (clicked, rect)
}

/// Draws the kit's panel: paper with an ink rim of 3 and a solid ink shadow of 5.
pub fn panel(draw: &mut Draw, rect: Rect) {
    draw.rect(moved(rect, Vec2::splat(5.0))).color(paper::INK);
    draw.rect(rect).color(paper::INK);
    draw.rect(Rect { min: rect.min + 3.0, max: rect.max - 3.0 }).color(paper::PAPER);
}

/// Draws one of the game's icons, `size` wide, centered on `center`.
pub fn icon(draw: &mut Draw, icon: super::Icon, center: Vec2, size: f32, color: Color) {
    super::button::paint_icon(draw, icon, (center.x, center.y), size, color);
}

/// Draws `text` in the dashed box `rect`, slanted, as the kit's descriptions. The text slides in when it changes,
/// `age` seconds ago.
pub fn dashed_box(draw: &mut Draw, fonts: &mut Fonts, rect: Rect, (text, color): (&str, Color), age: f64) {
    const LINE: f32 = 22.0;
    draw.push_transform(about(rect.center(), skew_x(-10f32.to_radians())));
    // The border is 2 wide, inside the box.
    let border = Rect { min: rect.min + 1.0, max: rect.max - 1.0 };
    draw.polygon(&border.corners()).stroke_with(paper::INK_3, Stroke::new(2.0).cap(Cap::Butt).dashes(6.0, 4.0));
    let k = ((age / 0.25) as f32).clamp(0.0, 1.0);
    let at = vec2(rect.x() + 26.0 - 8.0 * (1.0 - k), rect.y() + 14.0);
    // The text stands back up about its own line, so it sits a little right of the slanted box's left edge.
    draw.push_transform(about(vec2(at.x, at.y + LINE / 2.0), skew_x(10f32.to_radians())));
    draw.push_alpha(k);
    // The kit pads the text 26 on the left and 24 on the right; a longer text goes on to a second line.
    let style = super::faces().style(Face::Text, 22.0).line_height(LINE / 22.0).max_width(rect.w() - 50.0);
    let laid = fonts.layout(text, &style);
    draw.text_colored(fonts, &laid, at, color);
    draw.pop_alpha();
    draw.pop_transform();
    draw.pop_transform();
}

/// A tab in the new look: a slanted plate, filled with ink and underlined with the accent when chosen. Returns whether
/// it was clicked.
pub fn tab(ui: &mut Ui<'_>, rect: Rect, text: &str, selected: bool) -> bool {
    let (response, visual) = control(ui, ("tab", text), rect, true, Role::Tab, text);
    let clicked = sounds(response).clicked;
    let draw = &mut *ui.draw;
    let lit = if visual.focused { 1.0 } else { visual.hover };
    let (face, color) = if selected {
        slanted(draw, moved(rect, vec2(0.0, 4.0)), paper::ACCENT);
        (paper::INK, Color::WHITE)
    } else {
        (mix_color(paper::PAPER_2, paper::CANVAS_LINE, lit), mix_color(paper::INK_2, paper::INK, lit))
    };
    slanted(draw, rect, face);
    let center = rect.center();
    ui.cx.fonts.write(draw, Face::Rounded, text).center(center.x, center.y).size(24.0).color(color);
    clicked
}

/// Draws a player's picture `size` wide in an ink ring, or without one a puyo of a color that `name` picks.
pub fn portrait(draw: &mut Draw, center: Vec2, size: f32, (name, picture): (&str, Option<&aero::image::Image>)) {
    const KINDS: [PuyoType; 5] = [PuyoType::Red, PuyoType::Green, PuyoType::Blue, PuyoType::Yellow, PuyoType::Purple];
    let rect = Rect::new(center.x - size / 2.0, center.y - size / 2.0, size, size);
    if let Some(picture) = picture {
        // The server cuts avatars round, so the ink shows only as a ring around them.
        let ring = if size < 60.0 { 2.0 } else { 3.0 };
        draw.circle(center, size / 2.0 + ring).color(paper::INK);
        draw.image(picture, rect);
        return;
    }
    let kind = KINDS[name.bytes().map(usize::from).sum::<usize>() % KINDS.len()];
    crate::sprites::single(draw, &crate::sprites::Puyo::new(kind, center.into(), size * 0.44));
}

/// Draws a paper disc of `radius` in an ink ring 3 wide, to hold a [`portrait`].
pub fn round_frame(draw: &mut Draw, center: Vec2, radius: f32) {
    draw.circle(center, radius).color(paper::INK);
    draw.circle(center, radius - 3.0).color(paper::PAPER);
}

/// Shows the kit's tabs from `origin`, each slanted 12 degrees, the `selected` one in ink over an accent rule.
/// Returns the tab clicked.
pub fn tabs(ui: &mut Ui<'_>, key: &str, origin: Vec2, labels: &[&str], selected: usize) -> Option<usize> {
    const SIZE: f32 = 20.0;
    const H: f32 = 44.0;
    let mut x = origin.x;
    let mut clicked = None;
    for (k, label) in labels.iter().enumerate() {
        let w = ui.cx.fonts.width(Face::Rounded, label, SIZE) + 44.0;
        let rect = Rect::new(x, origin.y, w, H);
        x += w + 4.0;
        let (response, visual) = control(ui, (key, k), rect, true, Role::Tab, label);
        if sounds(response).clicked {
            clicked = Some(k);
        }
        let on = k == selected;
        let lit = if visual.focused { 1.0 } else { visual.hover };
        let draw = &mut *ui.draw;
        draw.push_transform(about(rect.center(), skew_x((-12f32).to_radians())));
        let (face, ink) = if on {
            draw.rect(moved(rect, vec2(0.0, 4.0))).color(paper::ACCENT);
            (paper::INK, Color::WHITE)
        } else {
            (mix_color(paper::PAPER_2, paper::CANVAS_LINE, lit), mix_color(paper::INK_2, paper::INK, lit))
        };
        draw.rect(rect).color(face);
        draw.pop_transform();
        let center = rect.center();
        ui.cx.fonts.write(draw, Face::Rounded, label).center(center.x, center.y).size(SIZE).color(ink);
    }
    clicked
}

/// A text field in the new look: paper edged in ink, upright since it is read and written in, ringed with the accent
/// while it has the keyboard. A field taller than a line starts its text at the top.
pub fn field(
    ui: &mut Ui<'_>,
    key: impl std::hash::Hash + Copy,
    rect: Rect,
    field: TextField<'_>,
    text: &mut String,
) -> EditResponse {
    const SIZE: f32 = 22.0;
    let focused = ui.is_focused(ui.id(key));
    let draw = &mut *ui.draw;
    if focused {
        draw.rect(Rect { min: rect.min - 3.0, max: rect.max + 3.0 }).color(paper::ACCENT);
    }
    draw.rect(rect).color(paper::PAPER);
    draw.rect(Rect::new(rect.x() + 3.0, rect.y() + 3.0, rect.w() - 6.0, 3.0)).color(paper::PAPER_2);
    border(draw, rect, paper::INK, false);
    let name = field.placeholder.trim_end_matches(['.', '…']);
    let field = if field.label.is_empty() { field.label(name) } else { field };
    let style = super::faces().style(Face::Text, if field.multiline { 19.0 } else { SIZE });
    let (style, padding) = if field.multiline {
        (style.line_height(26.0 / 19.0).max_width(rect.w() - 2.0 * 16.0), vec2(16.0, 12.0))
    } else {
        (style, vec2(19.0, (rect.h() - SIZE) / 2.0))
    };
    field
        .framed(false)
        .style(style.color(paper::INK))
        .padding(padding)
        .caret(paper::INK)
        .selection(paper::ACCENT.with_alpha(0.5))
        .placeholder_color(paper::INK_3)
        .show(ui, key, rect, text)
}

fn mix_color(a: Color, b: Color, t: f32) -> Color {
    crate::theme::mix(a, b, t)
}

/// Returns how far an animation `t` of the way through has come, along CSS's `cubic-bezier(a.0, a.1, b.0, b.1)`.
pub fn ease(t: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let bezier = |p: f32, q: f32, s: f32| 3.0 * p * s * (1.0 - s).powi(2) + 3.0 * q * s * s * (1.0 - s) + s.powi(3);
    // The curve's x grows with s: find the s at which it reaches t.
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bezier(a.0, b.0, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bezier(a.1, b.1, (lo + hi) / 2.0)
}

/// Draws an eye `w` wide centered on `center`: an almond outline and its pupil.
pub fn eye(draw: &mut Draw, center: Vec2, w: f32, color: Color) {
    let (left, right) = (center - vec2(w / 2.0, 0.0), center + vec2(w / 2.0, 0.0));
    let lid = vec2(0.0, w * 0.42);
    draw.path(|b| {
        b.move_to(left).quad_to(center - lid, right).quad_to(center + lid, left).close();
    })
    .stroke_with(color, Stroke::new(w * 0.11));
    draw.circle(center, w * 0.17).color(color);
}

/// Draws an eye and `count` after it, ending at `end` on the line through `middle`, as the number of spectators.
/// Returns where it starts.
pub fn watchers(draw: &mut Draw, fonts: &mut Fonts, (end, middle): (f32, f32), count: u32, size: f32) -> f32 {
    let text = count.to_string();
    let text_w = fonts.width(Face::Text, &text, size);
    fonts.write(draw, Face::Text, &text).right(end, middle).size(size).color(paper::INK_2);
    let eye_w = size * 1.15;
    let eye_x = end - text_w - 6.0 - eye_w / 2.0;
    eye(draw, vec2(eye_x, middle), eye_w, paper::INK_2);
    eye_x - eye_w / 2.0
}

/// Draws the kit's modal in `rect` over the scrim that dims `sheet`: a panel with `title` and a close button in its
/// top right corner. Returns whether the close button was clicked.
pub fn modal_frame(ui: &mut Ui<'_>, sheet: &Sheet, rect: Rect, title: &str) -> bool {
    let close = Rect::new(rect.right() - 62.0, rect.y() + 14.0, 40.0, 40.0);
    ui.draw.rect(sheet.reach()).color(paper::INK.with_alpha(0.55));
    panel(ui.draw, rect);
    let fonts = &mut ui.cx.fonts;
    fonts.write(ui.draw, Face::Rounded, title).left(rect.x() + 22.0, close.center().y).size(32.0).color(paper::INK);
    let (clicked, face) = plate_button(ui, "close", close, "", (false, true, false));
    close_icon(ui.draw, face.center());
    clicked
}

/// The kit's close icon, from its 100 unit drawing shown at 62 % of the 40 button: two ink strokes.
pub fn close_icon(draw: &mut Draw, center: Vec2) {
    let scale = 0.62 * 40.0 / 100.0;
    let arm = 14.4 * scale;
    for dy in [arm, -arm] {
        draw.path(|b| {
            b.move_to(center + vec2(-arm, -dy)).line_to(center + vec2(arm, dy));
        })
        .stroke_with(paper::INK, Stroke::new(9.0 * scale).cap(Cap::Butt));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_starts_at_zero_ends_at_one_and_can_overshoot() {
        assert!(ease(0.0, (0.3, 1.6), (0.5, 1.0)).abs() < 1e-3);
        assert!((ease(1.0, (0.3, 1.6), (0.5, 1.0)) - 1.0).abs() < 1e-3);
        assert!(ease(0.6, (0.3, 1.6), (0.5, 1.0)) > 1.0);
    }

    #[test]
    fn the_kit_screen_fills_the_view_on_its_tighter_side() {
        let sheet = Sheet::new(View { w: 1280.0, h: 800.0 }, 0.0);
        let corner = sheet.transform().transform_point2(KIT);
        assert!((corner.x - 1280.0).abs() < 1e-3, "{corner}");
        assert!(corner.y < 800.0);
        assert!(sheet.reach.y() < 0.0 && (sheet.reach.y() + sheet.reach.h() - KIT.y + sheet.reach.y()).abs() < 1e-3);
    }
}
