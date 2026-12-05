//! The first step of a solo game: choosing the opponents, after Puyo Fever's character select. The two sides face
//! each other at the top; below, a grid of round portraits, rows of 5, 6 and 6, each shifted half a portrait.
//!
//! The kit picks one opponent. Here Space or a click adds the one under the cursor, up to three, and Enter goes on
//! with them, or with the one under the cursor when none was added, as in the kit.

use aero::draw::Draw;
use aero::geom::Color;
use aero::input::KeyCode;
use aero::math::{vec2, Affine2, Vec2};
use aero::path::PathBuilder;
use aero::ui::{Role, Ui};
use aero::widgets::control;
use shared::cpu::Style;
use shared::PuyoType;

use crate::nav::Transition;
use crate::sprites::{self, Mood, Puyo};
use crate::state::{Screen, State};
use crate::theme::game;
use crate::theme::paper::{self, GREEN};
use crate::tick::Tick;
use crate::ui::widgets::sounds;
use crate::ui::{Face, Fonts, Gui, Rect, Typeset};

/// The kit's page, in its units: the card's 900 and its padding.
const PAGE: Vec2 = Vec2::new(936.0, 658.0);
const TOP: Rect = Rect::new(18.0, 18.0, 900.0, 236.0);
const PANEL: Rect = Rect::new(18.0, 268.0, 900.0, 250.0);
const CAPTION: Rect = Rect::new(18.0, 532.0, 900.0, 54.0);
/// The middle of the portraits' rows.
const GRID_X: f32 = 468.0;
const GRID_TOP: f32 = 298.0;
const CELL: f32 = 76.0;
const STEP: f32 = 74.0;
const RISE: f32 = 64.0;
const FOOT_Y: f32 = 600.0;
/// Hints and tags are 13 pixels; the faces' sizes span more than their em.
const KEY_SIZE: f32 = 15.7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Random,
    Character(Style),
    /// A place for a character to come.
    Locked,
}

/// Puyo Fever's grid, from the kit: the last row is split in two.
const SLOTS: [&[Option<Slot>]; 3] = {
    use Slot::{Character as C, Locked as L, Random as R};
    use Style::{AllClear, Architect, Balanced, Builder, Counter, Harasser};
    [
        &[Some(R), Some(C(Balanced)), Some(C(Harasser)), Some(C(Builder)), Some(R)],
        &[Some(L), Some(C(Counter)), Some(L), Some(L), Some(C(AllClear)), Some(L)],
        &[Some(C(Architect)), Some(L), Some(L), None, Some(L), Some(L), Some(L)],
    ]
};

/// Returns each portrait with its center.
fn cells() -> Vec<(Slot, Vec2)> {
    let mut cells = Vec::new();
    for (j, row) in SLOTS.into_iter().enumerate() {
        let width = (row.len() - 1) as f32 * STEP;
        for (i, slot) in row.iter().enumerate() {
            if let Some(slot) = *slot {
                let center = vec2(GRID_X + i as f32 * STEP - width / 2.0, GRID_TOP + j as f32 * RISE + CELL / 2.0);
                cells.push((slot, center));
            }
        }
    }
    cells
}

/// The puyo drawn for a character.
const fn puyo_of(style: Style) -> PuyoType {
    match style {
        Style::Balanced => PuyoType::Red,
        Style::Harasser => PuyoType::Blue,
        Style::Builder => PuyoType::Green,
        Style::Counter => PuyoType::Yellow,
        Style::AllClear => PuyoType::Purple,
        Style::Architect => PuyoType::Garbage,
    }
}

/// The cursor's start: Personnage 2, as in the kit.
pub const START: usize = 2;

/// Returns the nearest open portrait from `at` in direction `dir`, as the kit's `move`.
fn step(cells: &[(Slot, Vec2)], at: usize, dir: Vec2) -> usize {
    let from = cells[at].1;
    let mut best = (at, f32::MAX);
    for (k, &(slot, center)) in cells.iter().enumerate() {
        let off = center - from;
        let along = off.dot(dir);
        if k == at || slot == Slot::Locked || along <= 4.0 {
            continue;
        }
        let score = along + off.perp_dot(dir).abs() * 2.0;
        if score < best.1 {
            best = (k, score);
        }
    }
    best.0
}

/// Adds the character at the cursor to the opponents, or takes it away if it is one. A random portrait adds one not
/// chosen yet, if any is left.
fn toggle(state: &mut State) {
    let opponents = &mut state.solo.settings.opponents;
    let style = match cells()[state.solo.cursor].0 {
        Slot::Character(style) => style,
        Slot::Random => {
            let left: Vec<Style> = Style::ALL.into_iter().filter(|s| !opponents.iter().any(|o| o.1 == *s)).collect();
            let from = if left.is_empty() { Style::ALL.to_vec() } else { left };
            from[rand::random_range(0..from.len())]
        }
        Slot::Locked => return,
    };
    let picked = matches!(cells()[state.solo.cursor].0, Slot::Character(_));
    if let Some(i) = opponents.iter().position(|o| o.1 == style).filter(|_| picked) {
        opponents.remove(i);
    } else {
        state.solo.settings.add_opponent(style);
    }
}

/// Goes on to the settings, with the one under the cursor if none was added.
fn confirm(state: &mut State) -> Transition {
    if state.solo.settings.opponents.is_empty() {
        toggle(state);
    }
    Transition::To(Screen::SoloSetup)
}

/// Goes on to the settings without opponents: the only game a record counts in.
fn alone(state: &mut State) -> Transition {
    state.solo.settings.opponents.clear();
    Transition::To(Screen::SoloSetup)
}

/// What the screen does with the keys; its clicks are in [`show`].
pub fn update(tick: &Tick, state: &mut State) -> Transition {
    if tick.back() {
        return Transition::To(Screen::PlayMenu);
    }
    let arrows = [
        (KeyCode::ArrowLeft, -Vec2::X),
        (KeyCode::ArrowRight, Vec2::X),
        (KeyCode::ArrowUp, -Vec2::Y),
        (KeyCode::ArrowDown, Vec2::Y),
    ];
    for (key, dir) in arrows {
        if tick.pressed(key) {
            state.solo.cursor = step(&cells(), state.solo.cursor, dir);
        }
    }
    if tick.pressed(KeyCode::Space) {
        toggle(state);
    }
    if tick.pressed(KeyCode::KeyS) {
        return alone(state);
    }
    if tick.pressed(KeyCode::Enter) {
        return confirm(state);
    }
    Transition::Stay
}

/// Shows the screen; returns where a click leads.
pub fn show(ui: &mut Ui<'_>, gui: &mut Gui, state: &mut State) -> Transition {
    let opponents = state.solo.settings.opponents.clone();
    let cursor = state.solo.cursor;
    // Before any is added, the one under the cursor is the opponent, as in the kit.
    let tag = |slot: Slot, k: usize| {
        let added = match slot {
            Slot::Character(style) => {
                opponents.iter().position(|o| o.1 == style).map(|i| format!("Adversaire {}", i + 1))
            }
            _ => None,
        };
        added.or_else(|| (opponents.is_empty() && k == cursor).then(|| "Adversaire".to_owned()))
    };
    let caption = match opponents.len() {
        0 => "Choisissez votre adversaire.".to_owned(),
        1 => "1 adversaire sur 3. Espace en ajoute.".to_owned(),
        n => format!("{n} adversaires sur 3."),
    };
    let buttons = [("Annuler", "Échap", false), ("Jouer seul", "S", false), ("Valider", "Entrée", true)];
    let (clicked, pressed) = page(ui, gui, &mut state.solo.cursor, &tag, (&caption, &buttons, true));
    if let Some(k) = clicked {
        state.solo.cursor = k;
        toggle(state);
    }
    match pressed {
        Some(0) => Transition::To(Screen::PlayMenu),
        Some(1) => alone(state),
        Some(_) => confirm(state),
        None => Transition::Stay,
    }
}

/// What the grid gives when it picks one character.
#[derive(Clone, Copy)]
pub enum Picked {
    Style(Style),
    Cancel,
}

/// Returns the portrait of `style`, for the cursor to start on.
pub fn cell_of(style: Style) -> usize {
    cells().iter().position(|&(slot, _)| slot == Slot::Character(style)).unwrap_or(START)
}

/// The character of portrait `k`: a random one for a random portrait.
fn style_at(k: usize) -> Option<Style> {
    match cells()[k].0 {
        Slot::Character(style) => Some(style),
        Slot::Random => Some(Style::ALL[rand::random_range(0..Style::ALL.len())]),
        Slot::Locked => None,
    }
}

/// What the keys do to the grid when it picks one character: the arrows move `cursor`, Enter picks.
pub fn update_pick(tick: &Tick, cursor: &mut usize) -> Option<Picked> {
    if tick.back() {
        return Some(Picked::Cancel);
    }
    let arrows = [
        (KeyCode::ArrowLeft, -Vec2::X),
        (KeyCode::ArrowRight, Vec2::X),
        (KeyCode::ArrowUp, -Vec2::Y),
        (KeyCode::ArrowDown, Vec2::Y),
    ];
    for (key, dir) in arrows {
        if tick.pressed(key) {
            *cursor = step(&cells(), *cursor, dir);
        }
    }
    let enter = tick.pressed(KeyCode::Enter) || tick.pressed(KeyCode::Space);
    enter.then(|| style_at(*cursor).map(Picked::Style)).flatten()
}

/// Shows the grid to pick one character, the cursor's portrait tagged `who` and `current` « Actuel », over
/// `caption`; returns what a click picked.
pub fn show_pick(
    ui: &mut Ui<'_>,
    gui: &mut Gui,
    cursor: &mut usize,
    (current, caption, who): (Style, &str, &str),
) -> Option<Picked> {
    let at = *cursor;
    let tag = |slot: Slot, k: usize| {
        if k == at {
            Some(who.to_owned())
        } else {
            (slot == Slot::Character(current)).then(|| "Actuel".to_owned())
        }
    };
    let buttons = [("Annuler", "Échap", false), ("Valider", "Entrée", true)];
    let (clicked, pressed) = page(ui, gui, cursor, &tag, (caption, &buttons, false));
    match (clicked, pressed) {
        (Some(k), _) => style_at(k).map(Picked::Style),
        (None, Some(0)) => Some(Picked::Cancel),
        (None, Some(_)) => style_at(*cursor).map(Picked::Style),
        (None, None) => None,
    }
}

/// Draws the page: the sides at the top, the player against the cursor's character in a `duel`, the grid with `tag`
/// over its portraits, the caption and `buttons`. Returns the portrait clicked and the button pressed.
fn page(
    ui: &mut Ui<'_>,
    gui: &mut Gui,
    cursor: &mut usize,
    tag: &dyn Fn(Slot, usize) -> Option<String>,
    (caption, buttons, duel): (&str, &[(&str, &str, bool)], bool),
) -> (Option<usize>, Option<usize>) {
    let view = gui.stage.view();
    let size = vec2(view.w, view.h);
    let zoom = (size / PAGE).min_element();
    let page = Affine2::from_scale_angle_translation(Vec2::splat(zoom), 0.0, (size - PAGE * zoom) / 2.0);
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(page);

    let cells = cells();
    let mut clicked = None;
    for (k, &(slot, center)) in cells.iter().enumerate() {
        if slot == Slot::Locked {
            continue;
        }
        let name = match slot {
            Slot::Character(style) => style.character(),
            _ => "Au hasard",
        };
        let rect = Rect::new(center.x - CELL / 2.0, center.y - CELL / 2.0, CELL, CELL);
        let (response, _) = control(ui, ("foe", k), rect, true, Role::Button, name);
        let response = sounds(response);
        if response.entered {
            *cursor = k;
        }
        if response.clicked {
            clicked = Some(k);
        }
    }

    let (draw, fonts) = (&mut *ui.draw, &mut ui.cx.fonts);
    let at = *cursor;
    top(draw, fonts, cells[at].0, duel);
    panel(draw);
    // The cursor's portrait grows over its neighbors: it comes last.
    let order = (0..cells.len()).filter(|&k| k != at).chain([at]);
    for k in order {
        let (slot, center) = cells[k];
        portrait(draw, fonts, (slot, center), k == at, tag(slot, k));
    }
    boxed(draw, CAPTION, 14.0);
    fonts
        .write(draw, Face::Rounded, caption)
        .center(CAPTION.center().x, CAPTION.center().y)
        .size(34.0)
        .outlined(GREEN.shade);

    let mut pressed = None;
    for (i, &(label, key, primary)) in buttons.iter().enumerate() {
        // The last button stands on the right, the first on the left.
        let place = if i + 1 == buttons.len() { 2 } else { i };
        if fever_button(ui, place, (label, key, primary)) {
            pressed = Some(i);
        }
    }
    ui.draw.pop_transform();
    (clicked, pressed)
}

/// A white box with rounded corners and a light green edge inside.
fn boxed(draw: &mut Draw, rect: Rect, radius: f32) {
    draw.rect(rect).radius(radius).color(paper::PAPER);
    let edge = Rect { min: rect.min + 1.5, max: rect.max - 1.5 };
    draw.rect(edge).radius(radius - 1.5).stroke(paper::GREEN_LIGHT, 3.0);
}

/// The two sides facing each other: the player top left, the opponent under the cursor bottom right.
/// Draws the top panel: the player against the character `aimed`, or when not a `duel` that character alone.
fn top(draw: &mut Draw, fonts: &mut Fonts, aimed: Slot, duel: bool) {
    draw.rect(moved(TOP, vec2(0.0, 4.0))).radius(18.0).color(GREEN.shade);
    draw.rect(TOP).radius(18.0).color(paper::PAPER);
    draw.push_clip(TOP);
    // A 24 pixel grid, its lines on the last pixel of each square.
    let mut x = TOP.x() + 23.0;
    while x < TOP.right() {
        draw.rect(Rect::new(x, TOP.y(), 1.0, TOP.h())).color(paper::GREEN_WASH);
        x += 24.0;
    }
    let mut y = TOP.y() + 23.0;
    while y < TOP.bottom() {
        draw.rect(Rect::new(TOP.x(), y, TOP.w(), 1.0)).color(paper::GREEN_WASH);
        y += 24.0;
    }
    let them = match aimed {
        Slot::Character(style) => (puyo_of(style), Mood::Fierce, style.character()),
        _ => (PuyoType::Garbage, Mood::Surprised, "Au hasard"),
    };
    let heroes = if duel {
        vec![(PuyoType::Red, Mood::Popping, vec2(99.0, 104.0)), (them.0, them.1, vec2(837.0, 184.0))]
    } else {
        vec![(them.0, them.1, vec2(330.0, 136.0))]
    };
    for (kind, mood, at) in heroes {
        let mut hero = Puyo::new(kind, at.into(), 58.0);
        hero.mood = mood;
        sprites::single(draw, &hero);
    }
    draw.pop_clip();
    let edge = Rect { min: TOP.min + 1.5, max: TOP.max - 1.5 };
    draw.rect(edge).radius(16.5).stroke(paper::GREEN_LIGHT, 3.0);

    let cards = if duel {
        vec![(Rect::new(188.0, 58.0, 270.0, 56.0), "Vous"), (Rect::new(478.0, 158.0, 270.0, 56.0), them.2)]
    } else {
        vec![(Rect::new(420.0, 108.0, 270.0, 56.0), them.2)]
    };
    for (card, name) in cards {
        draw.rect(card).radius(14.0).color(paper::PAPER);
        draw.rect(Rect { min: card.min + 1.5, max: card.max - 1.5 }).radius(12.5).stroke(paper::GREEN_LIGHT, 3.0);
        let middle = card.center();
        fonts.write(draw, Face::Rounded, name).center(middle.x, middle.y).size(30.0).outlined(paper::RED.shade);
    }
    if !duel {
        return;
    }
    let vs = vec2(468.0, 136.0);
    draw.push_transform(crate::ui::paper::about(vs, Affine2::from_angle((-6f32).to_radians())));
    fonts
        .write(draw, Face::Rounded, "VS")
        .center(vs.x, vs.y)
        .size(56.0)
        .color(paper::YELLOW.base)
        .outlined(GREEN.shade);
    draw.pop_transform();
}

/// The green panel under the portraits: its top is one wide arch, as the kit's elliptic corners meet in the middle.
fn panel(draw: &mut Draw) {
    // The kit's radii, 60% of the width by 46 on top and 18 below, scaled down by CSS so the top ones fit.
    let fit = PANEL.w() / (2.0 * 0.6 * PANEL.w());
    let (arch, corner) = (46.0 * fit, 18.0 * fit);
    draw.path(|b| arched(b, moved(PANEL, vec2(0.0, 4.0)), arch, corner)).color(GREEN.shade);
    draw.path(|b| arched(b, PANEL, arch, corner)).color(paper::GREEN_LIGHT);
    let inner = Rect { min: PANEL.min + 4.0, max: PANEL.max - 4.0 };
    draw.path(|b| arched(b, inner, arch - 4.0, corner - 4.0)).color(GREEN.base);
}

/// Traces `rect` with a half ellipse `arch` high for its top and round bottom corners.
fn arched(b: &mut PathBuilder, rect: Rect, arch: f32, corner: f32) {
    // A quarter ellipse as one cubic: its controls sit this far along the tangents.
    const K: f32 = 0.552_284_8;
    let (half, mid) = (rect.w() / 2.0, rect.center().x);
    let (top, bottom) = (rect.y(), rect.bottom());
    b.move_to(vec2(rect.x(), top + arch));
    b.cubic_to(vec2(rect.x(), top + arch * (1.0 - K)), vec2(mid - half * K, top), vec2(mid, top));
    b.cubic_to(vec2(mid + half * K, top), vec2(rect.right(), top + arch * (1.0 - K)), vec2(rect.right(), top + arch));
    b.line_to(vec2(rect.right(), bottom - corner));
    b.quad_to(vec2(rect.right(), bottom), vec2(rect.right() - corner, bottom));
    b.line_to(vec2(rect.x() + corner, bottom));
    b.quad_to(vec2(rect.x(), bottom), vec2(rect.x(), bottom - corner));
    b.close();
}

/// One round portrait. Under the cursor it grows, goes white and ringed with the accent, and keeps its colors; the
/// others are tinted green, as Puyo Fever greys out who is not chosen. An opponent already added carries its number.
fn portrait(draw: &mut Draw, fonts: &mut Fonts, (slot, center): (Slot, Vec2), aimed: bool, tag_text: Option<String>) {
    let scale = if aimed { 1.12 } else { 1.0 };
    draw.push_transform(crate::ui::paper::about(center, Affine2::from_scale(Vec2::splat(scale))));
    let radius = CELL / 2.0;
    let lit = aimed || tag_text.is_some();
    if aimed {
        draw.circle(center, radius + 4.0).color(paper::ACCENT);
    }
    let (edge, face) = match (slot, lit) {
        (Slot::Locked, _) => (paper::GREEN_LIGHT, paper::GREEN_WASH),
        (_, true) => (Color::WHITE, paper::PAPER),
        _ => (paper::GREEN_LIGHT, paper::GREEN_LIGHT),
    };
    draw.circle(center, radius).color(edge);
    draw.circle(center, radius - 4.0).color(face);
    // The kit's 64 unit drawing in 62 pixels: a puyo of 24 at (32, 34).
    let at = center + vec2(0.0, 2.0 * 62.0 / 64.0);
    let r = 24.0 * 62.0 / 64.0;
    match slot {
        Slot::Random => {
            fonts.write(draw, Face::Rounded, "?").center(center.x, center.y).size(46.0 / 0.826).outlined(GREEN.shade);
        }
        Slot::Locked => {
            let mut puyo = Puyo::new(PuyoType::Garbage, at.into(), r);
            (puyo.mood, puyo.alpha, puyo.tint) = (Mood::Blinking, 0.4, Some(fevered(game::puyo(PuyoType::Garbage))));
            sprites::single(draw, &puyo);
        }
        Slot::Character(style) => {
            let mut puyo = Puyo::new(puyo_of(style), at.into(), r);
            if !lit {
                (puyo.tint, puyo.alpha) = (Some(fevered(game::puyo(puyo.kind))), 0.85);
            }
            sprites::single(draw, &puyo);
        }
    }
    if let Some(text) = tag_text {
        tag(draw, fonts, center - vec2(0.0, radius), &text);
    }
    draw.pop_transform();
}

/// Returns `color` through the kit's filter for the portraits not chosen, `grayscale(1) sepia(1) hue-rotate(45deg)
/// saturate(2.4) brightness(1.08)`, with the matrices of the Filter Effects spec, each step clamped.
/// <https://drafts.fxtf.org/filter-effects/#grayscaleEquivalent>
fn fevered(color: Color) -> Color {
    type M = [[f32; 3]; 3];
    fn apply(m: M, c: [f32; 3]) -> [f32; 3] {
        m.map(|row| (row[0] * c[0] + row[1] * c[1] + row[2] * c[2]).clamp(0.0, 1.0))
    }
    let (cos, sin) = (45f32.to_radians().cos(), 45f32.to_radians().sin());
    let s = 2.4;
    let gray = [[0.2126, 0.7152, 0.0722]; 3];
    let sepia = [[0.393, 0.769, 0.189], [0.349, 0.686, 0.168], [0.272, 0.534, 0.131]];
    let hue = [
        [0.213 + cos * 0.787 - sin * 0.213, 0.715 - cos * 0.715 - sin * 0.715, 0.072 - cos * 0.072 + sin * 0.928],
        [0.213 - cos * 0.213 + sin * 0.143, 0.715 + cos * 0.285 + sin * 0.140, 0.072 - cos * 0.072 - sin * 0.283],
        [0.213 - cos * 0.213 - sin * 0.787, 0.715 - cos * 0.715 + sin * 0.715, 0.072 + cos * 0.928 + sin * 0.072],
    ];
    let saturate = [
        [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s],
        [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s],
        [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s],
    ];
    let bright = [[1.08, 0.0, 0.0], [0.0, 1.08, 0.0], [0.0, 0.0, 1.08]];
    let c = [gray, sepia, hue, saturate, bright].into_iter().fold([color.r, color.g, color.b], |c, m| apply(m, c));
    Color::srgba(c[0], c[1], c[2], color.a)
}

/// The red label over an added opponent, its top 16 above the portrait's.
fn tag(draw: &mut Draw, fonts: &mut Fonts, top: Vec2, text: &str) {
    let width = fonts.width(Face::Rounded, text, KEY_SIZE) + 12.0;
    let rect = Rect::new(top.x - width / 2.0, top.y - 16.0, width, 19.0);
    draw.rect(rect).radius(4.0).color(paper::RED.base);
    fonts.write(draw, Face::Rounded, text).center(top.x, rect.center().y).size(KEY_SIZE).color(Color::WHITE);
}

/// One of Puyo Fever's round buttons at the foot: Annuler on the left, Valider on the right, Jouer seul between them.
/// Returns whether it was clicked.
fn fever_button(ui: &mut Ui<'_>, index: usize, (label, key, primary): (&str, &str, bool)) -> bool {
    const TEXT: f32 = 24.0;
    let fonts = &mut ui.cx.fonts;
    let text_w = fonts.width(Face::Rounded, label, TEXT);
    let key_w = (fonts.width(Face::Rounded, key, KEY_SIZE) + 12.0).max(26.0);
    let width = 16.0 + text_w + 8.0 + key_w + 8.0;
    let x = match index {
        0 => TOP.x(),
        1 => GRID_X - width / 2.0,
        _ => TOP.right() - width,
    };
    let rect = Rect::new(x, FOOT_Y, width, 40.0);
    let (response, visual) = control(ui, ("fever", label), rect, true, Role::Button, label);
    let clicked = sounds(response).clicked;
    let rect = moved(rect, vec2(0.0, -2.0 * visual.hover + 2.0 * visual.press));
    let (face, ink, shadow) = if primary {
        (paper::ACCENT, paper::INK, paper::YELLOW.shade)
    } else {
        (paper::INK_2, Color::WHITE, paper::INK)
    };
    let draw = &mut *ui.draw;
    let fonts = &mut ui.cx.fonts;
    draw.rect(moved(rect, vec2(0.0, 3.0))).radius(20.0).color(shadow);
    draw.rect(rect).radius(20.0).color(Color::WHITE);
    draw.rect(Rect { min: rect.min + 3.0, max: rect.max - 3.0 }).radius(17.0).color(face);
    // The primary button puts its key first.
    let (text_x, key_x) = if primary {
        (rect.x() + 8.0 + key_w + 8.0, rect.x() + 8.0)
    } else {
        (rect.x() + 16.0, rect.x() + 16.0 + text_w + 8.0)
    };
    let middle = rect.center().y;
    fonts.write(draw, Face::Rounded, label).left(text_x, middle).size(TEXT).color(ink);
    let cap = Rect::new(key_x, middle - 13.0, key_w, 26.0);
    draw.rect(cap).radius(13.0).color(Color::WHITE);
    fonts.write(draw, Face::Rounded, key).center(cap.center().x, middle).size(KEY_SIZE).color(paper::INK);
    clicked
}

fn moved(rect: Rect, by: Vec2) -> Rect {
    Rect { min: rect.min + by, max: rect.max + by }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_has_the_kit_rows_and_places() {
        let cells = cells();
        assert_eq!(cells.len(), 17);
        // The kit's first circle is 76 wide at (282, 298).
        assert_eq!(cells[0].1, vec2(320.0, 336.0));
        assert_eq!(cells.iter().filter(|c| matches!(c.0, Slot::Character(_))).count(), Style::ALL.len());
    }

    #[test]
    fn the_arrows_skip_locked_places() {
        let cells = cells();
        // Down from Personnage 1 lands on Personnage 4, not on the locked place beside it.
        let down = step(&cells, 1, Vec2::Y);
        assert_eq!(cells[down].0, Slot::Character(Style::Counter));
        assert_eq!(step(&cells, 4, Vec2::X), 4);
    }
}
