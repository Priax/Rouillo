//! The title screen, in the new look: a field of puyos across the bottom, the logo landing over it, and the prompt.

mod field;

use aero::draw::Draw;
use aero::input::{KeyCode, MouseButton};
use aero::math::{vec2, Vec2};
use aero::text::Outline;
pub use field::Field;
use shared::PuyoType;

use crate::nav::Transition;
use crate::sprites::{self, Puyo};
use crate::state::{Screen, State};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::{faces, Face, Fonts, Gui, Typeset};

const PROMPT: &str = "Appuyez sur une touche !";
pub const FADE: f32 = 1.2;
/// The grid step, and the field's cell. The screen's sizes are the UI kit's, in view units.
const KIT_CELL: f32 = 40.0;

const NOT_A_GESTURE: [KeyCode; 12] = [
    KeyCode::Escape,
    KeyCode::ShiftLeft,
    KeyCode::ShiftRight,
    KeyCode::ControlLeft,
    KeyCode::ControlRight,
    KeyCode::AltLeft,
    KeyCode::AltRight,
    KeyCode::SuperLeft,
    KeyCode::SuperRight,
    KeyCode::CapsLock,
    KeyCode::Fn,
    KeyCode::FnLock,
];

pub fn update_title(tick: &Tick, state: &mut State) -> Transition {
    let key = tick.input.pressed_keys().any(|k| !NOT_A_GESTURE.contains(&k));
    if !key && !tick.input.was_button_pressed(MouseButton::Left) {
        return Transition::Stay;
    }

    state.startup.title_seen = true;
    crate::audio::play_ui_click();
    let checking = state.startup.check.is_some() || state.startup.retry_at.is_some();
    Transition::To(if state.auth.is_none() && checking { Screen::Auth } else { Screen::Menu })
}

pub fn draw_title(ui: &mut aero::ui::Ui<'_>, gui: &mut Gui) {
    let (ww, wh) = gui.stage.view().size();
    let cell = KIT_CELL;
    let (cols, rows) = ((ww / cell) as usize, (wh / cell).ceil() as usize);
    gui.title.step(gui.stage.time(), gui.stage.dt(), cols, rows);
    let age = gui.title.age();

    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    let (draw, fonts) = (&mut *ui.draw, &mut ui.cx.fonts);
    let left = (ww - cols as f32 * cell) / 2.0;
    gui.title.draw(draw, left, wh, cell);
    logo(draw, fonts, vec2(ww, wh), age);
    // Pulses from a second in.
    let pulse = if age < 1.0 { 0.0 } else { 0.5 - 0.5 * (std::f32::consts::TAU * (age - 1.0) / 1.6).cos() };
    draw.push_alpha(0.45 + 0.55 * pulse);
    fonts
        .write(draw, Face::Rounded, PROMPT)
        .center(ww / 2.0, wh * 0.52 + 17.0)
        .size(34.0)
        .color(aero::geom::Color::WHITE)
        .outlined(paper::INK);
    draw.pop_alpha();
    gui.title.draw_labels(draw, fonts, left, wh, cell, 40.0);
    fonts
        .write(draw, Face::Text, concat!("v", env!("CARGO_PKG_VERSION")))
        .right(ww - 16.0, 12.0 + 7.5)
        .size(15.0)
        .color(paper::INK_3);
}

/// The logo's letters and the puyo standing for the O after the R, in the font's units: 1000 to the em.
const LOGO: [Option<&str>; 7] = [Some("R"), None, Some("U"), Some("I"), Some("L"), Some("L"), Some("O")];
const LOGO_WIDTH: f32 = 4305.0;
const LOGO_PAD: f32 = 110.0;
const LOGO_TRACK: f32 = 24.0;
const LOGO_CAP: f32 = 700.0;
const LOGO_STROKE: f32 = 72.0;
const LOGO_DROP: f32 = 52.0;
const LOGO_PUYO: f32 = 400.0;

/// Draws the logo, white letters outlined in ink over an ink copy of them, landing from above in its first second.
fn logo(draw: &mut Draw, fonts: &mut Fonts, screen: Vec2, age: f32) {
    let width = 520f32.min(screen.x * 0.62);
    let unit = width / (LOGO_WIDTH + 2.0 * LOGO_PAD);
    let fall = -300.0 * (1.0 - land(((age - 0.2) / 0.8).clamp(0.0, 1.0)));
    let baseline = screen.y * 0.2 + (LOGO_PAD + LOGO_CAP) * unit + fall;
    let size = 1000.0 * unit / faces().em_per_size(Face::Rounded);
    let outline = Outline::new(paper::INK, LOGO_STROKE * unit);
    let drop = Vec2::new(0.0, LOGO_DROP * unit);

    let mut x = (screen.x - width) / 2.0 + LOGO_PAD * unit;
    let mut letters = Vec::new();
    let mut ball = None;
    for part in LOGO {
        match part {
            Some(letter) => {
                let laid = fonts.laid(Face::Rounded, letter, size);
                let top = laid.lines().next().map_or(0.0, |line| line.baseline);
                let advance = laid.size().x;
                letters.push((laid, Vec2::new(x, baseline - top)));
                x += advance;
            }
            None => {
                let r = LOGO_PUYO * unit;
                ball = Some(Puyo::new(PuyoType::Red, (x + r * 0.98, baseline - r * 0.86), r));
                x += 2.0 * r * 0.98;
            }
        }
        x += LOGO_TRACK * unit;
    }
    // The ink copy of everything first, then the letters, then the puyo in its ink ring.
    let ring = |puyo: Puyo, by: f32| Puyo {
        radius: puyo.radius + 68.0 * unit,
        center: (puyo.center.0, puyo.center.1 + by),
        ..puyo
    };
    for (laid, at) in &letters {
        draw.text_outlined_colored(fonts, laid, *at + drop, paper::INK, outline);
    }
    if let Some(puyo) = ball {
        sprites::silhouette(draw, &ring(puyo, drop.y), paper::INK);
    }
    for (laid, at) in &letters {
        draw.text_outlined_colored(fonts, laid, *at, aero::geom::Color::WHITE, outline);
    }
    if let Some(puyo) = ball {
        sprites::silhouette(draw, &ring(puyo, 0.0), paper::INK);
        sprites::single(draw, &puyo);
    }
}

/// Returns how far the logo has landed at `t` of its fall, overshooting a little, as CSS's
/// `cubic-bezier(.3, 1.6, .5, 1)`.
fn land(t: f32) -> f32 {
    let bezier = |a: f32, b: f32, s: f32| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3);
    // The curve's x grows with s: find the s at which it reaches t.
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bezier(0.3, 0.5, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bezier(1.6, 1.0, (lo + hi) / 2.0)
}
