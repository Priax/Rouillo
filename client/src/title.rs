use aero::draw::Draw;
use aero::input::{KeyCode, MouseButton};

use crate::nav::Transition;
use crate::state::{Screen, State};
use crate::theme;
use crate::tick::Tick;
use crate::ui::{Face, Fonts, Gui, Stage, Typeset};

const PROMPT: &str = "Appuyez sur une touche !!";
const PULSE_SPEED: f64 = 3.0;
pub const FADE: f32 = 1.2;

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
    let pal = gui.stage.palette();
    let (ww, wh) = gui.stage.view().size();
    let pulse = 0.6 + 0.4 * (gui.stage.time() * PULSE_SPEED).sin() as f32;

    let mut canvas = gui.stage.screen_canvas(ui);
    let ui = &mut *canvas;
    let (draw, fonts) = (&mut *ui.draw, &mut ui.cx.fonts);
    fonts
        .write(draw, Face::Display, "Rouillo")
        .center(ww / 2.0, wh / 2.0 - 60.0)
        .size(theme::size::HUGE)
        .color(pal.title);
    fonts
        .write(draw, Face::Text, PROMPT)
        .center(ww / 2.0, wh / 2.0 + 90.0)
        .size(theme::size::EMPHASIS)
        .color(pal.text_dim.with_alpha(pulse));
    draw_version(draw, &gui.stage, fonts);
}

pub fn draw_version(draw: &mut Draw, stage: &Stage, fonts: &mut Fonts) {
    let (ww, wh) = stage.view().size();
    fonts
        .write(draw, Face::Text, concat!("v", env!("CARGO_PKG_VERSION")))
        .right(ww - 20.0, wh - 24.0)
        .size(theme::size::SMALL)
        .color(stage.palette().text_dim);
}
