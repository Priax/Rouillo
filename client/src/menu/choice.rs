//! Multiplayer's first question, after the kit's choice box: create a room, or join one. It opens over the play menu,
//! and stays while the room is being created.

use aero::geom::{Color, Gradient};
use aero::input::KeyCode;
use aero::math::{vec2, Vec2};
use aero::ui::{Role, Ui};
use aero::widgets::control;

use crate::nav::Transition;
use crate::state::{Screen, State};
use crate::theme::{mix, paper};
use crate::tick::Tick;
use crate::ui::paper::{about, halftone_alpha, moved, skew_x, Sheet};
use crate::ui::widgets::sounds;
use crate::ui::{Face, Rect, Typeset};

/// The kit's box, its two answers and the description under them.
const BOX: Rect = Rect::new(160.0, 118.0, 640.0, 304.0);
const CHOICES: [Rect; 2] = [Rect::new(217.0, 208.0, 250.0, 74.0), Rect::new(493.0, 208.0, 250.0, 74.0)];
const DESC: Rect = Rect::new(194.0, 302.0, 572.0, 88.0);
const ANSWERS: [(&str, &str); 2] = [
    ("Créer", "Un salon à vous: choisissez les règles, puis invitez vos amis."),
    ("Rejoindre", "La liste des salons ouverts, ceux de vos amis en premier."),
];

/// What the box does with the keys; `creating` once the room was asked for. Its clicks are in [`show`].
pub fn update(tick: &Tick, state: &mut State, creating: bool) -> Transition {
    if tick.back() {
        return back(state, creating);
    }
    if creating {
        return Transition::Stay;
    }
    if tick.pressed(KeyCode::ArrowLeft) || tick.pressed(KeyCode::ArrowRight) {
        state.multi_choice = 1 - state.multi_choice;
    }
    if tick.pressed(KeyCode::Enter) {
        return answer(state);
    }
    Transition::Stay
}

fn back(state: &mut State, creating: bool) -> Transition {
    state.notice.clear();
    if creating {
        state.net.conn.disconnect();
        state.net.pending_create = false;
        return Transition::To(Screen::MultiChoice);
    }
    Transition::To(Screen::PlayMenu)
}

fn answer(state: &mut State) -> Transition {
    if state.multi_choice == 1 {
        return super::start_play(state);
    }
    state.notice.clear();
    state.net.pending_create = true;
    state.net.conn.connect(crate::connection::now_secs());
    Transition::To(Screen::CreateRoom)
}

/// Shows the box over what is drawn, in the kit's units of `sheet`; returns where a click leads.
pub fn show(ui: &mut Ui<'_>, sheet: &Sheet, state: &mut State, creating: bool) -> Transition {
    let hue = paper::GREEN;
    ui.modal(|ui| {
        // The kit's scrim: ink at 55 %.
        ui.draw.rect(sheet.reach()).color(paper::INK.with_alpha(0.55));
        let draw = &mut *ui.draw;
        draw.rect(moved(BOX, vec2(8.0, 10.0))).color(paper::INK.with_alpha(0.3));
        draw.rect(Rect { min: BOX.min - 3.0, max: BOX.max + 3.0 }).color(hue.shade);
        draw.rect(BOX).color(Color::WHITE);
        // As CSS's linear-gradient(120deg, light, base): along a line at 120° from the top, as long as the box's
        // extent along it.
        let inner = Rect { min: BOX.min + 6.0, max: BOX.max - 6.0 };
        let angle = 120f32.to_radians();
        let along = Vec2::new(angle.sin(), -angle.cos());
        let length = inner.w() * along.x.abs() + inner.h() * along.y.abs();
        let (center, half) = (inner.center(), along * length / 2.0);
        draw.rect(inner).color(Gradient::linear(center - half, paper::GREEN_LIGHT, center + half, hue.base));
        let fonts = &mut ui.cx.fonts;
        fonts.write(draw, Face::Rounded, "Quel salon ?").center(480.0, 168.0).size(44.0).outlined(hue.shade);

        let mut clicked = None;
        for (k, (&rect, (label, _))) in CHOICES.iter().zip(ANSWERS).enumerate() {
            let (response, _) = control(ui, ("choice", k), rect, !creating, Role::Button, label);
            if response.entered {
                state.multi_choice = k;
            }
            if sounds(response).clicked {
                clicked = Some(k);
            }
            let selected = state.multi_choice == k;
            let draw = &mut *ui.draw;
            draw.push_transform(about(rect.center(), skew_x((-10f32).to_radians())));
            if selected {
                draw.rect(Rect { min: rect.min + 3.0, max: rect.max + 7.0 }).color(hue.shade);
            }
            draw.rect(Rect { min: rect.min - 2.0, max: rect.max + 2.0 }).color(hue.shade);
            draw.rect(rect).color(Color::WHITE);
            let face = Rect { min: rect.min + 4.0, max: rect.max - 4.0 };
            if selected {
                draw.rect(face).color(hue.base);
                halftone_alpha(draw, &face.corners(), face.min, 0.25);
            } else {
                draw.rect(face).color(mix(Color::WHITE, paper::GREEN_LIGHT, 0.45));
            }
            draw.pop_transform();
            let color = if selected { paper::ACCENT } else { Color::WHITE.with_alpha(0.75) };
            let middle = rect.center();
            let fonts = &mut ui.cx.fonts;
            fonts
                .write(draw, Face::Rounded, label)
                .center(middle.x, middle.y)
                .size(36.0)
                .color(color)
                .outlined(hue.shade);
        }

        let draw = &mut *ui.draw;
        draw.rect(DESC).color(Color::WHITE);
        let (text, color) = match state.notice.shown_on_paper() {
            Some(notice) => notice,
            None if creating => ("Création du salon…", paper::INK_2),
            None => (ANSWERS[state.multi_choice].1, paper::INK),
        };
        let fonts = &mut ui.cx.fonts;
        fonts.write(draw, Face::Text, text).center(480.0, DESC.y() + 30.0).size(22.0).color(color);

        match clicked {
            Some(k) => {
                state.multi_choice = k;
                answer(state)
            }
            None => Transition::Stay,
        }
    })
}
