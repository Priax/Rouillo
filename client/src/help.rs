//! The help, on the paper sheet: the controls or the rules on the left, and on the right a demo that plays lessons.

use aero::draw::Draw;
use aero::geom::Color;
use aero::input::KeyCode;
use aero::math::vec2;
use aero::ui::{Role, Ui};
use aero::widgets::control;

use crate::controls::{Action, Bindings};
use crate::demo::Demo;
use crate::draw as game_draw;
use crate::nav::Transition;
use crate::pads::{Pad, Pads};
use crate::state::{Screen, State};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::{icon, panel, panel_button, tabs, Sheet};
use crate::ui::widgets::sounds;
use crate::ui::{Face, Fonts, Gui, Hint, Icon, Rect, Typeset};

const RULES: [(&str, &str); 7] = [
    ("Le but", "Empilez les paires qui tombent. Quatre Puyos de la même couleur qui se touchent disparaissent."),
    (
        "Les chaînes",
        "Quand des Puyos disparaissent, ceux du dessus tombent et peuvent en faire disparaître d'autres: \
         c'est une chaîne. Plus elle est longue, plus elle rapporte.",
    ),
    (
        "Les nuisances",
        "Vos chaînes envoient des Puyos gris chez l'adversaire, après un court délai. Une chaîne \
         annule d'abord les nuisances qui vous attendent. Un gris disparaît quand un groupe éclate à côté.",
    ),
    ("All Clear", "Videz tout le plateau: votre chaîne suivante enverra une grosse attaque en plus."),
    ("La défaite", "La partie est perdue quand la case marquée d'une croix, en haut du plateau, est occupée."),
    ("Les niveaux", "Avec le temps, les paires tombent plus vite et les attaques deviennent plus fortes."),
    ("Le classé", "Une série se joue en trois manches gagnantes. Seul le classé fait bouger l'ELO."),
];

/// The help screen: a demo that plays lessons, next to the controls or the rules.
pub struct HelpView {
    pub demo: Demo,
    rules: bool,
    /// The rule shown on the rules' tab.
    rule: usize,
}

/// The panel under the tabs, in the kit's units.
const TABS_Y: f32 = 100.0;
const INFO: Rect = Rect::new(40.0, 148.0, 560.0, 310.0);
const ROW_H: f32 = 28.0;
const CAP_H: f32 = 20.0;
/// The rules' titles on the left of the panel, the chosen one's text on the right.
const TITLES_W: f32 = 196.0;
const TITLE_H: f32 = 38.0;
/// The demo's column: the lesson's name between its arrows, the boards, the key just pressed.
const DEMO: Rect = Rect::new(626.0, 100.0, 294.0, 350.0);
const ARROW: f32 = 34.0;
const BOARDS: Rect = Rect::new(626.0, 146.0, 294.0, 270.0);

pub fn enter() -> Transition {
    Transition::To(Screen::Help(Box::new(HelpView { demo: Demo::new(), rules: false, rule: 0 })))
}

/// The demo's time and the keys: Left and Right step the lessons, Tab switches the tab, Up and Down pick a rule. On
/// a gamepad, the cross does the arrows' work and the bumpers switch the tab. The clicks are in [`show`].
pub fn update(tick: &Tick, pads: &Pads, help: &mut HelpView) -> Transition {
    help.demo.update(tick.dt);
    let pressed = |key, pad| tick.pressed(key) || pads.pressed(pad);
    if pressed(KeyCode::ArrowLeft, Pad::DPadLeft) {
        help.demo.previous();
    } else if pressed(KeyCode::ArrowRight, Pad::DPadRight) {
        help.demo.next();
    }
    if tick.pressed(KeyCode::Tab) || pads.pressed(Pad::LeftBumper) || pads.pressed(Pad::RightBumper) {
        help.rules = !help.rules;
    }
    if help.rules {
        if pressed(KeyCode::ArrowUp, Pad::DPadUp) {
            help.rule = help.rule.checked_sub(1).unwrap_or(RULES.len() - 1);
        } else if pressed(KeyCode::ArrowDown, Pad::DPadDown) {
            help.rule = (help.rule + 1) % RULES.len();
        }
    }
    if tick.back() {
        return Transition::To(Screen::Menu);
    }
    Transition::Stay
}

/// A key or pad button as a small paper cap edged in ink; returns where the next one goes.
fn cap(draw: &mut Draw, fonts: &mut Fonts, (x, cy): (f32, f32), label: &str) -> f32 {
    let size = 14.0;
    let w = fonts.width(Face::Rounded, label, size) + 16.0;
    let rect = Rect::new(x, cy - CAP_H / 2.0, w, CAP_H);
    draw.rect(rect).color(paper::PAPER_2);
    draw.rect(Rect { min: rect.min + 1.0, max: rect.max - 1.0 }).stroke(paper::INK, 2.0);
    fonts.write(draw, Face::Rounded, label).left(x + 8.0, cy).size(size).color(paper::INK);
    x + w + 8.0
}

/// Each action with its keys, or with its gamepad button when `pad`.
fn controls_rows(bindings: &Bindings, pad: bool) -> Vec<(&'static str, Vec<String>)> {
    let mut rows: Vec<_> = Action::ALL
        .into_iter()
        .map(|a| {
            let keys = if pad {
                bindings.pad(a).map(|p| p.label().to_owned()).into_iter().collect()
            } else {
                (0..2).filter_map(|slot| bindings.key(a, slot).map(|k| k.label.clone())).collect()
            };
            (a.label(), keys)
        })
        .collect();
    let (pause, replay) = if pad { (Pad::Start.label(), Pad::Select.label()) } else { ("Échap", "R") };
    rows.push(("Pause", vec![pause.to_owned()]));
    rows.push(("Rejouer (partie finie)", vec![replay.to_owned()]));

    rows
}

/// Draws each action with its keys, or its gamepad buttons when `pad`, the names right of the panel's middle and the
/// caps left of it.
fn draw_controls(draw: &mut Draw, fonts: &mut Fonts, bindings: &Bindings, pad: bool) {
    let rows = controls_rows(bindings, pad);
    let middle = INFO.center().x;
    let mut y = INFO.center().y - (rows.len() as f32 - 1.0) * ROW_H / 2.0;
    for (label, keys) in rows {
        fonts.write(draw, Face::Text, label).right(middle - 10.0, y).size(17.0).color(paper::INK);
        let mut x = middle + 10.0;
        if keys.is_empty() {
            let none = if pad { "aucun bouton" } else { "aucune touche" };
            fonts.write(draw, Face::Text, none).left(x, y).size(15.0).color(paper::INK_3);
        }
        for key in &keys {
            x = cap(draw, fonts, (x, y), key);
        }
        y += ROW_H;
    }
}

/// Draws the rules' titles, the chosen one marked, and its text beside them. Returns the title clicked.
fn draw_rules(ui: &mut Ui<'_>, chosen: usize) -> Option<usize> {
    let mut clicked = None;
    let top = INFO.y() + 18.0;
    for (i, (title, _)) in RULES.iter().enumerate() {
        let row = Rect::new(INFO.x() + 12.0, top + i as f32 * TITLE_H, TITLES_W, TITLE_H);
        let (response, visual) = control(ui, ("rule", i), row, true, Role::Tab, title);
        if sounds(response).clicked {
            clicked = Some(i);
        }
        let on = i == chosen;
        if on {
            ui.draw.rect(Rect::new(row.x(), row.y() + 4.0, 5.0, row.h() - 8.0)).color(paper::ACCENT);
        }
        let ink = if on || visual.hover > 0.5 { paper::INK } else { paper::INK_3 };
        let middle = row.center().y;
        ui.cx.fonts.write(ui.draw, Face::Rounded, title).left(row.x() + 16.0, middle).size(19.0).color(ink);
    }
    let x = INFO.x() + 12.0 + TITLES_W + 16.0;
    ui.draw.rect(Rect::new(x - 12.0, top, 2.0, RULES.len() as f32 * TITLE_H)).color(paper::CANVAS_LINE);
    let (title, text) = RULES[chosen];
    let fonts = &mut ui.cx.fonts;
    fonts.write(ui.draw, Face::Rounded, title).left(x, top + 18.0).size(24.0).color(paper::INK);
    let mut y = top + 54.0;
    for line in fonts.wrap(Face::Text, text, 17.0, INFO.right() - 20.0 - x) {
        fonts.write(ui.draw, Face::Text, line).left(x, y).size(17.0).color(paper::INK);
        y += 25.0;
    }
    clicked
}

/// Draws the demo: its lesson between two arrows, the boards, the key just pressed under them, and the explanation
/// over them while the game stands still. Returns the lesson its arrows step to: -1, 1, or 0.
fn show_demo(ui: &mut Ui<'_>, demo: &Demo, time: f32) -> i32 {
    let middle = DEMO.y() + ARROW / 2.0;
    let previous = Rect::new(DEMO.x(), DEMO.y(), ARROW, ARROW);
    let next = Rect::new(DEMO.right() - ARROW, DEMO.y(), ARROW, ARROW);
    let mut step = 0;
    for (rect, by, glyph) in [(previous, -1, Icon::Previous), (next, 1, Icon::Next)] {
        if panel_button(ui, ("lesson", by), rect, "", (false, true)) {
            step = by;
        }
        icon(ui.draw, glyph, rect.center(), 30.0, paper::INK);
    }
    let fonts = &mut ui.cx.fonts;
    let title = demo.title();
    let title = fonts.fit(Face::Rounded, &title, 19.0, DEMO.w() - 2.0 * ARROW - 16.0);
    fonts.write(ui.draw, Face::Rounded, &title).center(DEMO.center().x, middle).size(19.0).color(paper::INK);

    let boards = game_draw::draw_demo(ui.draw, fonts, demo, BOARDS, time);
    if let Some((key, left)) = demo.key {
        let y = BOARDS.bottom() + 18.0;
        let ink = paper::INK.with_alpha(left.min(1.0));
        fonts.write(ui.draw, Face::Rounded, key).center(DEMO.center().x, y).size(22.0).color(ink);
    }
    if let Some(text) = demo.text() {
        let width = DEMO.w() - 24.0;
        let lines = fonts.wrap(Face::Text, text, 15.0, width - 24.0);
        let bubble = Rect::new(DEMO.x() + 12.0, boards.y() + 40.0, width, lines.len() as f32 * 20.0 + 18.0);
        ui.draw.rect(bubble).color(paper::INK.with_alpha(0.88));
        for (i, line) in lines.iter().enumerate() {
            let y = bubble.y() + 9.0 + 20.0 * (i as f32 + 0.5);
            fonts.write(ui.draw, Face::Text, line).center(bubble.center().x, y).size(15.0).color(Color::WHITE);
        }
    }
    step
}

/// Shows the help; returns where a click leads.
pub fn show(ui: &mut Ui<'_>, gui: &mut Gui, state: &State, help: &mut HelpView) -> Transition {
    let pad = gui.stage.pad_active();
    let other = if help.rules { "Contrôles" } else { "Règles" };
    let hints = if pad {
        [
            Hint { key: Pad::East.label(), label: "Retour", square: true },
            Hint { key: "LB RB", label: other, square: false },
            Hint { key: "Croix", label: "Leçon", square: false },
        ]
    } else {
        [
            Hint { key: "Échap", label: "Retour", square: false },
            Hint { key: "Tab", label: other, square: false },
            Hint { key: "Flèches", label: "Leçon", square: false },
        ]
    };
    let time = gui.stage.time() as f32;
    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered());
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let hint = sheet.foot(ui, &hints);
    sheet.paper(ui.draw);
    ui.draw.push_transform(sheet.tilt());

    let tab = tabs(ui, "help", vec2(INFO.x(), TABS_Y), &["Contrôles", "Règles"], usize::from(help.rules));
    panel(ui.draw, INFO);
    let rule = if help.rules {
        draw_rules(ui, help.rule)
    } else {
        draw_controls(ui.draw, &mut ui.cx.fonts, &state.input.controls.bindings, pad);
        None
    };
    let step = show_demo(ui, &help.demo, time);

    ui.draw.pop_transform();
    sheet.head(ui.draw, &mut ui.cx.fonts, ("Comment jouer", None), paper::PURPLE);
    let back = sheet.back(ui);
    ui.draw.pop_transform();

    if let Some(tab) = tab {
        help.rules = tab == 1;
    }
    if let Some(rule) = rule {
        help.rule = rule;
    }
    match step {
        -1 => help.demo.previous(),
        1 => help.demo.next(),
        _ => {}
    }
    match hint {
        _ if back => return Transition::To(Screen::Menu),
        Some(0) => return Transition::To(Screen::Menu),
        Some(1) => help.rules = !help.rules,
        Some(_) => help.demo.next(),
        None => {}
    }
    Transition::Stay
}
