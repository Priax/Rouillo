//! The small puyo scenes in the main menu's tiles, where Puyo Puyo Tetris shows screenshots. Each is drawn 96 high
//! and `width` wide, spread across its width, as in the UI kit.

use aero::draw::Draw;
use aero::geom::{Color, Rect};
use aero::math::{vec2, Vec2};
use aero::path::Stroke;
use shared::PuyoType::{self, Blue, Green, Purple, Red, Yellow};

use crate::sprites::{self, Mood, Puyo};
use crate::theme::{game, paper};
use crate::ui::{Face, Fonts, Typeset};

pub const HEIGHT: f32 = 96.0;
/// The board behind the scenes' fields.
const WELL: Color = Color::srgb(0.2, 0.2, 0.31);
const KINDS: [PuyoType; 5] = [Red, Green, Blue, Yellow, Purple];
/// A small board's out slot.
const OUT: Color = Color::srgb(0.165, 0.161, 0.267);
/// A tidy stack, one column per array, bottom first; no four of a color touch.
const STACK: [&[PuyoType]; 6] = [
    &[Red, Green, Green],
    &[Red, Red],
    &[Blue, Green],
    &[Blue, Blue, Yellow],
    &[Yellow, Yellow, Purple],
    &[Purple, Purple],
];
/// The other player's stack.
const STACK2: [&[PuyoType]; 6] = [
    &[Yellow, Yellow, Blue],
    &[Green, Blue, Blue],
    &[Green, Green],
    &[Red, Red, Yellow],
    &[Purple, Red],
    &[Purple, Purple, Green],
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    Play,
    Ranking,
    Friends,
    Help,
    Settings,
    Solo,
    Ranked,
    Multi,
    Puyo99,
}

/// Draws `scene` with its top left corner at the origin.
pub fn draw(draw: &mut Draw, fonts: &mut Fonts, scene: Scene, width: f32) {
    let w = width.max(160.0);
    match scene {
        Scene::Play => play(draw, w),
        Scene::Ranking => ranking(draw, fonts, w),
        Scene::Friends => friends(draw, w),
        Scene::Help => help(draw, fonts, w),
        Scene::Settings => settings(draw, w),
        Scene::Solo => solo(draw, fonts, w),
        Scene::Ranked => ranked(draw, w),
        Scene::Multi => multi(draw, fonts, w),
        Scene::Puyo99 => puyo99(draw, w),
    }
}

fn puyo(draw: &mut Draw, kind: PuyoType, at: (f32, f32), radius: f32, mood: Mood) {
    let mut puyo = Puyo::new(kind, at, radius);
    puyo.mood = mood;
    sprites::single(draw, &puyo);
}

/// Returns the centers of `n` things spread evenly across `width`.
fn spread(n: usize, width: f32) -> impl Iterator<Item = f32> {
    (0..n).map(move |k| width * (k as f32 + 0.5) / n as f32)
}

/// Draws `text` centered on `x`, its baseline on `baseline`, `em` its size as in CSS.
fn text(draw: &mut Draw, fonts: &mut Fonts, (x, baseline): (f32, f32), em: f32, color: Color, text: &str) {
    let laid = fonts.laid(Face::Rounded, text, em / crate::ui::faces().em_per_size(Face::Rounded));
    let ascent = laid.lines().next().map_or(0.0, |line| line.baseline);
    draw.text_colored(fonts, &laid, vec2(x - laid.size().x / 2.0, baseline - ascent), color);
}

/// Draws a field of `cols` × `rows` cells at `top_left`, with `stack` in it.
fn board(draw: &mut Draw, top_left: Vec2, cell: f32, (cols, rows): (usize, usize), stack: &[&[PuyoType]]) {
    let size = vec2(cols as f32, rows as f32) * cell;
    draw.rect(Rect { min: top_left - 3.0, max: top_left + size + 3.0 }).radius(4.0).color(WELL);
    let cells: Vec<_> = stack
        .iter()
        .enumerate()
        .flat_map(|(x, col)| col.iter().enumerate().map(move |(y, &kind)| (x, y, kind)))
        .collect();
    let at = |x: usize, y: f32| (top_left.x + (x as f32 + 0.5) * cell, top_left.y + (rows as f32 - 0.5 - y) * cell);
    sprites::group(draw, &cells, at, cell);
}

/// One field with a pair coming down, the next pairs beside it, as in a game.
fn play(draw: &mut Draw, w: f32) {
    let cell = 17.0;
    let left = w / 2.0 - 3.0 * cell;
    board(draw, vec2(left, 5.0), cell, (6, 5), &STACK);
    for row in [0.5, 1.5] {
        puyo(draw, Green, (left + 2.5 * cell, 5.0 + row * cell), cell / 2.0, Mood::Awake);
    }
    let next = left + 6.0 * cell + 14.0;
    draw.rect(Rect::new(next, 6.0, cell + 10.0, 4.0 * cell + 18.0)).radius(5.0).color(WELL);
    for (k, pair) in [[Red, Blue], [Yellow, Yellow]].into_iter().enumerate() {
        for (q, kind) in pair.into_iter().enumerate() {
            let y = 12.0 + k as f32 * (2.0 * cell + 6.0) + (q as f32 + 0.5) * cell;
            puyo(draw, kind, (next + 5.0 + cell / 2.0, y), cell / 2.0 - 1.0, Mood::Awake);
        }
    }
}

/// A podium, and the rest of the table fading out on both sides.
fn ranking(draw: &mut Draw, fonts: &mut Fonts, w: f32) {
    let step = 70f32.min((w - 20.0) / 3.0);
    let left = w / 2.0 - 1.5 * step;
    for (slot, top, kind, rank) in [(0.0, 56.0, Blue, "2"), (1.0, 30.0, Yellow, "1"), (2.0, 70.0, Red, "3")] {
        let x = left + slot * step;
        draw.rect(Rect::new(x + 2.0, top, step - 4.0, HEIGHT - top)).radius(4.0).color(paper::INK_2);
        text(draw, fonts, (x + step / 2.0, top + 24.0), 20.0, Color::WHITE, rank);
        let mood = if rank == "1" { Mood::Popping } else { Mood::Awake };
        puyo(draw, kind, (x + step / 2.0, top - 14.0), 14.0, mood);
    }
    let count = ((w - 3.0 * step) / 46.0).max(0.0) as usize;
    for (k, x) in spread(count, w).enumerate() {
        if (x - w / 2.0).abs() < 1.5 * step + 16.0 {
            continue;
        }
        puyo(draw, KINDS[k % 5], (x, 74.0), 12.0, Mood::Awake);
        draw.rect(Rect::new(x - 14.0, 88.0, 28.0, 4.0)).radius(2.0).color(paper::INK_2);
    }
}

/// A row of puyos, the middle one talking.
fn friends(draw: &mut Draw, w: f32) {
    let count = ((w / 64.0) as usize).clamp(2, 5);
    for (k, x) in spread(count, w).enumerate() {
        let mood = if k % 2 == 1 { Mood::Popping } else { Mood::Awake };
        puyo(draw, KINDS[(k + 2) % 5], (x, 62.0), 22.0, mood);
    }
    let middle = w / 2.0;
    draw.rect(Rect::new(middle - 30.0, 10.0, 60.0, 28.0)).radius(8.0).color(Color::WHITE);
    draw.polygon(&[vec2(middle + 4.0, 37.0), vec2(middle - 4.0, 46.0), vec2(middle - 4.0, 37.0)]).color(Color::WHITE);
    for dx in [-10.0, 0.0, 10.0] {
        draw.circle(vec2(middle + dx, 24.0), 3.0).color(paper::INK);
    }
}

/// Puyos wondering, between question and exclamation marks.
fn help(draw: &mut Draw, fonts: &mut Fonts, w: f32) {
    let marks = ["?", "!", "?"];
    let count = ((w / 60.0) as usize).clamp(2, 5);
    for (k, x) in spread(count, w).enumerate() {
        if k % 2 == 1 {
            text(draw, fonts, (x, 72.0), 60.0, Color::WHITE, marks[(k >> 1) % 3]);
        } else {
            let mood = if k == 0 { Mood::Awake } else { Mood::Surprised };
            puyo(draw, KINDS[(k / 2 + 4) % 5], (x, 56.0), 24.0, mood);
        }
    }
}

/// Three gauges of slanted segments, as the settings show their levels.
fn settings(draw: &mut Draw, w: f32) {
    let count = ((w - 40.0) / 12.0) as usize;
    for (row, tenths) in [7.0, 4.0, 9.0].into_iter().enumerate() {
        let on = (count as f32 * tenths / 10.0).round() as usize;
        let y = 18.0 + row as f32 * 24.0;
        for i in 0..count {
            let x = w / 2.0 - count as f32 * 6.0 + i as f32 * 12.0 + 4.0;
            let color = if i < on { paper::ACCENT } else { paper::INK_2 };
            draw.polygon(&[vec2(x, y), vec2(x + 8.0, y), vec2(x + 4.0, y + 14.0), vec2(x - 4.0, y + 14.0)])
                .color(color);
        }
    }
}

/// The player against a garbage puyo, the computer.
fn solo(draw: &mut Draw, fonts: &mut Fonts, w: f32) {
    puyo(draw, Green, (w / 2.0 - 80.0, 50.0), 34.0, Mood::Awake);
    text(draw, fonts, (w / 2.0, 62.0), 34.0, paper::ACCENT, "VS");
    puyo(draw, PuyoType::Garbage, (w / 2.0 + 80.0, 50.0), 34.0, Mood::Awake);
}

/// Two players with a star between them, the stake.
fn ranked(draw: &mut Draw, w: f32) {
    puyo(draw, Green, (w / 2.0 - 80.0, 52.0), 32.0, Mood::Popping);
    puyo(draw, Green, (w / 2.0 + 80.0, 52.0), 32.0, Mood::Awake);
    // The kit's star icon, 0.7 of its 100 units, centered on (w / 2, 47).
    let points: Vec<Vec2> = (0..10)
        .map(|i| {
            let angle = std::f32::consts::TAU * i as f32 / 10.0 - std::f32::consts::FRAC_PI_2;
            let radius = if i % 2 == 1 { 9.9 } else { 21.6 } * 0.7;
            vec2(w / 2.0, 47.0) + Vec2::from_angle(angle) * radius
        })
        .collect();
    draw.polygon(&points).color(paper::ACCENT);
}

/// Two boards side by side, each with its player under it.
fn multi(draw: &mut Draw, fonts: &mut Fonts, w: f32) {
    let (cell, gap) = (16.0, 44.0);
    let board_w = 6.0 * cell;
    let (left, right) = (w / 2.0 - board_w - gap / 2.0, w / 2.0 + gap / 2.0);
    board(draw, vec2(left, 8.0), cell, (6, 5), &STACK);
    board(draw, vec2(right, 8.0), cell, (6, 5), &STACK2);
    puyo(draw, Blue, (left - 26.0, 70.0), 16.0, Mood::Awake);
    puyo(draw, Red, (right + board_w + 26.0, 70.0), 16.0, Mood::Popping);
    text(draw, fonts, (w / 2.0, 56.0), 24.0, paper::ACCENT, "VS");
}

/// The player's board in the middle, many small ones around it; a few are already out.
fn puyo99(draw: &mut Draw, w: f32) {
    let cell = 12.0;
    let board_w = 6.0 * cell;
    let left = w / 2.0 - board_w / 2.0;
    board(draw, vec2(left, 6.0), cell, (6, 7), &STACK);
    let (mini, step) = (vec2(20.0, 40.0), 27.0);
    let per = ((w / 2.0 - board_w / 2.0 - 16.0) / step).floor().max(0.0) as usize;
    for side in [-1.0f32, 1.0] {
        for row in 0..2 {
            for k in 0..per {
                let x = if side < 0.0 {
                    left - 16.0 - (k + 1) as f32 * step + 7.0
                } else {
                    left + board_w + 16.0 + k as f32 * step
                };
                let top = vec2(x, 6.0 + row as f32 * (mini.y + 6.0));
                let out = (k * 7 + row * 3 + if side > 0.0 { 2 } else { 0 }) % 5 == 0;
                mini_board(draw, top, mini, out, (k, row));
            }
        }
    }
}

/// One small board of Puyo 99 at `top`: a crossed out slot, or a few rows of tiny puyos.
fn mini_board(draw: &mut Draw, top: Vec2, size: Vec2, out: bool, (k, row): (usize, usize)) {
    draw.rect(Rect { min: top, max: top + size }).radius(3.0).color(if out { OUT } else { WELL });
    if out {
        let at = top + vec2(5.0, 15.0);
        let stroke = Stroke::new(3.0);
        draw.path(|b| {
            b.move_to(at).line_to(at + 10.0);
            b.move_to(at + vec2(10.0, 0.0)).line_to(at + vec2(0.0, 10.0));
        })
        .stroke_with(paper::INK_2, stroke);
        return;
    }
    let height = 1 + (k * 5 + row * 2) % 4;
    for q in 0..height {
        for z in 0..3 {
            let at = top + vec2(2.0 + z as f32 * 5.6, size.y - 7.5 - q as f32 * 5.6);
            let kind = KINDS[(k + q + z + row) % 5];
            draw.rect(Rect::new(at.x, at.y, 4.8, 4.8)).radius(2.0).color(game::puyo(kind));
        }
    }
}
