//! The settings, on the paper sheet: the game's timings in the kit's rows, and the bindings of the device in use.

use aero::input::KeyCode;
use aero::math::vec2;
use aero::ui::Ui;

use crate::bindings_panel::BindingsPanel;
use crate::nav::Transition;
use crate::pads::Pad;
use crate::state::{Screen, Settings, State};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::{panel, panel_button, tabs, Sheet};
use crate::ui::rows::{self, Value};
use crate::ui::{Gui, Hint, Rect};

/// The tabs, the reset button beside them and the panel under them, in the kit's units.
const TABS_Y: f32 = 100.0;
const RESET: Rect = Rect::new(722.0, 100.0, 198.0, 40.0);
const PANEL: Rect = Rect::new(40.0, 152.0, 880.0, 306.0);
const ROW_H: f32 = 56.0;
const LOOK: rows::Look = rows::Look { label_end: 440.0, value_x: 600.0, arrow_dx: 104.0, cell: 40.0, text: 24.0 };

/// What the settings screen keeps: its tab, the timing with the band, and the bindings being changed.
#[derive(Default)]
pub struct SettingsScreen {
    pub bindings: BindingsPanel,
    /// Whether the bindings' tab is shown.
    keys: bool,
    row: usize,
}

/// Steps timing `i` by `dir` steps, and saves it.
fn step(settings: &mut Settings, i: usize, dir: i32) {
    let (_, _, step) = Settings::bounds(i);
    settings.set(i, settings.value(i) + dir as f32 * step);
    settings.save();
}

/// What the keys and the gamepad do: Tab or a bumper switches the tab, Up and Down pick a timing, Left and Right
/// change it. A binding being changed takes the keys first. The clicks are in [`show`].
pub fn update(tick: &Tick, state: &mut State) -> Transition {
    let screen = &mut state.settings_screen;
    let pads = &state.input.pads;
    let capturing = screen.bindings.capturing();
    if screen.bindings.update(tick, pads, &mut state.input.controls.bindings) {
        state.input.controls.bindings.save();
    }
    if capturing {
        return Transition::Stay;
    }
    if tick.back() {
        return Transition::To(Screen::Menu);
    }
    if tick.pressed(KeyCode::Tab) || pads.pressed(Pad::LeftBumper) || pads.pressed(Pad::RightBumper) {
        screen.keys = !screen.keys;
    }
    if screen.keys {
        return Transition::Stay;
    }
    let pressed = |key, pad| tick.pressed(key) || pads.pressed(pad);
    if pressed(KeyCode::ArrowUp, Pad::DPadUp) || pressed(KeyCode::ArrowDown, Pad::DPadDown) {
        screen.row = (screen.row + 1) % Settings::COUNT;
    }
    for (key, pad, dir) in [(KeyCode::ArrowLeft, Pad::DPadLeft, -1), (KeyCode::ArrowRight, Pad::DPadRight, 1)] {
        if tick.stepped(key) || pads.pressed(pad) {
            step(&mut state.settings, screen.row, dir);
        }
    }
    Transition::Stay
}

/// Shows the settings; returns where a click leads.
pub fn show(ui: &mut Ui<'_>, gui: &mut Gui, state: &mut State) -> Transition {
    let pad = gui.stage.pad_active();
    let screen = &mut state.settings_screen;
    let other = if screen.keys { "Jeu" } else { "Touches" };
    let hints = if pad {
        [
            Hint { key: Pad::East.label(), label: "Retour", square: true },
            Hint { key: "LB RB", label: other, square: false },
        ]
    } else {
        [Hint { key: "Échap", label: "Retour", square: false }, Hint { key: "Tab", label: other, square: false }]
    };
    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered());
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let hint = sheet.foot(ui, &hints);
    sheet.paper(ui.draw);
    ui.draw.push_transform(sheet.tilt());

    let tab = tabs(ui, "settings", vec2(PANEL.x(), TABS_Y), &["Jeu", "Touches"], usize::from(screen.keys));
    panel(ui.draw, PANEL);
    let mut reset = false;
    let mut stepped = None;
    if screen.keys {
        reset = panel_button(ui, "reset", RESET, "Touches par défaut", (false, !screen.bindings.capturing()));
        let note_at = vec2((300.0 + RESET.x()) / 2.0, TABS_Y + 22.0);
        screen.bindings.show(ui, PANEL, &state.input.controls.bindings, (pad, note_at));
    } else {
        let top = PANEL.y() + (PANEL.h() - Settings::COUNT as f32 * ROW_H) / 2.0;
        for i in 0..Settings::COUNT {
            let rect = Rect::new(PANEL.x() + 160.0, top + i as f32 * ROW_H, PANEL.w() - 320.0, ROW_H);
            let ms = format!("{:.0} ms", state.settings.value(i) * 1000.0);
            let shown = (Settings::label(i), Value::Text(&ms));
            let response = rows::row(ui, ("timing", i), (rect, LOOK), shown, (screen.row == i, true));
            if let Some(dir) = response.step {
                stepped = Some((i, dir));
            }
            if response.entered {
                screen.row = i;
            }
        }
    }

    ui.draw.pop_transform();
    sheet.head(ui.draw, &mut ui.cx.fonts, ("Paramètres", None), paper::RED);
    let back = sheet.back(ui);
    ui.draw.pop_transform();

    if screen.bindings.capturing() {
        return Transition::Stay;
    }
    if let Some(tab) = tab {
        screen.keys = tab == 1;
    }
    if let Some((i, dir)) = stepped {
        step(&mut state.settings, i, dir);
    }
    if reset {
        state.input.controls.bindings = crate::controls::Bindings::default();
        state.input.controls.bindings.save();
    }
    match hint {
        _ if back => Transition::To(Screen::Menu),
        Some(0) => Transition::To(Screen::Menu),
        Some(_) => {
            screen.keys = !screen.keys;
            Transition::Stay
        }
        None => Transition::Stay,
    }
}
