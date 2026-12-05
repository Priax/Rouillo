use aero::draw::Draw;
use aero::input::KeyCode;
use aero::math::{vec2, Vec2};
use aero::path::{Cap, Stroke};
use aero::ui::Role;
use aero::widgets::control;
use shared::{RoomSetting, Rules, BOARD_COLUMNS, BOARD_ROWS};

use crate::draw::{draw_empty_well, FRAME_PAD};
use crate::tick::Tick;
use crate::ui::paper::{self, Sheet};
use crate::ui::widgets::sounds;
use crate::ui::{rows, Face, Fonts, Rect, Typeset};
use crate::{config, theme};

/// The kit's modal, in its units, and the room its title and its button take.
const MODAL: Rect = Rect::new(250.0, 46.0, 460.0, 448.0);
const TITLE_H: f32 = 64.0;
const FOOTER_H: f32 = 72.0;
const BUTTON: f32 = 32.0;
const GAP: f32 = 6.0;
const AXIS_GAP: f32 = 10.0;
const Y_LABEL: f32 = 40.0;
const X_LABEL: f32 = 30.0;
const TOP: f32 = 14.0;
const ARROW_ROOM: f32 = 10.0;
/// How far, in cells, each axis runs past the largest board.
const OVERHANG: f32 = 0.6;
const TICK: f32 = 4.0;

pub enum Action {
    Close,
    Adjust(Vec<(RoomSetting, i32)>),
}

fn max_of(range: &std::ops::RangeInclusive<u8>) -> f32 {
    f32::from(*range.end())
}

/// The board grows up and right from the corner of two axes. Each axis has
/// its buttons beside its middle, where they stay while the board grows.
struct Layout {
    cell: f32,
    /// The bottom left corner of the well.
    origin: (f32, f32),
    /// Where the axes cross.
    corner: (f32, f32),
    x_end: f32,
    y_end: f32,
    /// Minus then plus, for each axis.
    columns: [Rect; 2],
    rows: [Rect; 2],
    standard: Rect,
}

impl Layout {
    fn new() -> Self {
        let plot = MODAL.inset([TITLE_H, 24.0, FOOTER_H, 24.0]);
        let frame = FRAME_PAD / config::CELL_SIZE;
        let (max_columns, max_rows) = (max_of(&BOARD_COLUMNS), max_of(&BOARD_ROWS));
        let (cells_w, cells_h) = (max_columns + 2.0 * frame + OVERHANG, max_rows + 2.0 * frame + OVERHANG);
        let (fixed_w, fixed_h) =
            (BUTTON + GAP + Y_LABEL + AXIS_GAP + ARROW_ROOM, TOP + AXIS_GAP + X_LABEL + GAP + BUTTON);
        let cell = ((plot.w() - fixed_w) / cells_w).min((plot.h() - fixed_h) / cells_h);
        let (total_w, total_h) = (fixed_w + cells_w * cell, fixed_h + cells_h * cell);
        let x0 = plot.x() + (plot.w() - total_w) / 2.0;
        let y0 = plot.y() + (plot.h() - total_h) / 2.0;
        let corner = (x0 + BUTTON + GAP + Y_LABEL, y0 + total_h - BUTTON - GAP - X_LABEL);
        let origin = (corner.0 + AXIS_GAP + frame * cell, corner.1 - AXIS_GAP - frame * cell);

        let mid_x = origin.0 + max_columns * cell / 2.0;
        let below = corner.1 + X_LABEL + GAP;
        let mid_y = origin.1 - max_rows * cell / 2.0;

        Self {
            cell,
            origin,
            corner,
            x_end: origin.0 + (max_columns + frame + OVERHANG) * cell,
            y_end: origin.1 - (max_rows + frame + OVERHANG) * cell,
            columns: [
                Rect::new(mid_x - GAP / 2.0 - BUTTON, below, BUTTON, BUTTON),
                Rect::new(mid_x + GAP / 2.0, below, BUTTON, BUTTON),
            ],
            rows: [
                Rect::new(x0, mid_y + GAP / 2.0, BUTTON, BUTTON),
                Rect::new(x0, mid_y - GAP / 2.0 - BUTTON, BUTTON, BUTTON),
            ],
            standard: Rect::new(MODAL.center().x - 120.0, MODAL.bottom() - 20.0 - 44.0, 240.0, 44.0),
        }
    }

    /// The axes' buttons, as [`STEPS`] orders them.
    const fn buttons(&self) -> [Rect; 4] {
        [self.columns[0], self.columns[1], self.rows[0], self.rows[1]]
    }

    /// The well's area on screen for `columns` by `rows` cells.
    fn well(&self, columns: u8, rows: u8) -> Rect {
        let (w, h) = (f32::from(columns) * self.cell, f32::from(rows) * self.cell);
        Rect::new(self.origin.0, self.origin.1 - h, w, h)
    }
}

/// A board's size as its tile shows it.
pub fn label(rules: &Rules) -> String {
    format!("{} × {}", rules.columns, rules.rows)
}

pub fn is_standard(rules: &Rules) -> bool {
    let standard = Rules::default();
    (rules.columns, rules.rows) == (standard.columns, standard.rows)
}

fn steps_to(setting: RoomSetting, from: u8, to: u8) -> impl Iterator<Item = (RoomSetting, i32)> {
    let dir = (i32::from(to) - i32::from(from)).signum();
    std::iter::repeat_n((setting, dir), usize::from(from.abs_diff(to)))
}

/// Each axis's buttons, minus then plus, with their key: the same order as [`Layout::buttons`].
const STEPS: [(RoomSetting, i32, KeyCode); 4] = [
    (RoomSetting::Columns, -1, KeyCode::ArrowLeft),
    (RoomSetting::Columns, 1, KeyCode::ArrowRight),
    (RoomSetting::Rows, -1, KeyCode::ArrowDown),
    (RoomSetting::Rows, 1, KeyCode::ArrowUp),
];

fn to_standard(rules: &Rules) -> Action {
    let standard = Rules::default();
    let steps = steps_to(RoomSetting::Columns, rules.columns, standard.columns)
        .chain(steps_to(RoomSetting::Rows, rules.rows, standard.rows))
        .collect();
    Action::Adjust(steps)
}

/// What the keys do to the dialog: Escape closes it, the arrows step its size.
pub fn update_keys(tick: &Tick, editable: bool) -> Option<Action> {
    if tick.back() {
        return Some(Action::Close);
    }
    let (setting, dir, _) = STEPS.into_iter().filter(|_| editable).find(|&(_, _, key)| tick.pressed(key))?;
    Some(Action::Adjust(vec![(setting, dir)]))
}

/// The dialog as the kit's modal over `sheet`, in its units, and what its buttons ask.
pub fn show(ui: &mut aero::ui::Ui<'_>, sheet: &Sheet, rules: &Rules, editable: bool) -> Option<Action> {
    let layout = Layout::new();
    ui.modal(|ui| {
        let closed = paper::modal_frame(ui, sheet, MODAL, "Taille du plateau");
        paint(ui.draw, &mut ui.cx.fonts, &layout, rules);
        let mut action = closed.then_some(Action::Close);
        if !editable {
            let at = layout.standard.center();
            let note = "Seul l'hôte peut changer la taille.";
            ui.cx.fonts.write(ui.draw, Face::Text, note).center(at.x, at.y).size(20.0).color(theme::paper::INK_2);
            return action;
        }
        for (i, ((setting, dir, _), rect)) in STEPS.into_iter().zip(layout.buttons()).enumerate() {
            let what = match (setting, dir < 0) {
                (RoomSetting::Columns, true) => "Retirer une colonne",
                (RoomSetting::Columns, false) => "Ajouter une colonne",
                (_, true) => "Retirer une ligne",
                (_, false) => "Ajouter une ligne",
            };
            let (response, _) = control(ui, ("size", i), rect, true, Role::Button, what);
            if sounds(response).clicked {
                action = Some(Action::Adjust(vec![(setting, dir)]));
            }
            rows::mini(ui.draw, rect.center(), dir, true);
        }
        if paper::panel_button(ui, "standard", layout.standard, "Taille standard", (false, !is_standard(rules))) {
            action = Some(to_standard(rules));
        }
        action
    })
}

/// The well at its size, the standard one dashed behind it, and the axes.
fn paint(draw: &mut Draw, fonts: &mut Fonts, layout: &Layout, rules: &Rules) {
    let well = layout.well(rules.columns, rules.rows);
    let standard = Rules::default();
    let outline = layout.well(standard.columns, standard.rows);
    draw_empty_well(draw, rules, well, 0.0);
    if !is_standard(rules) {
        let border = Rect { min: outline.min + 1.0, max: outline.max - 1.0 };
        let stroke = Stroke::new(2.0).cap(Cap::Butt).dashes(6.0, 4.0);
        draw.polygon(&border.corners()).stroke_with(theme::paper::INK_3, stroke);
        let at = vec2(outline.x() + 4.0, outline.y() - 10.0);
        fonts.write(draw, Face::Text, "standard").left(at.x, at.y).size(16.0).color(theme::paper::INK_2);
    }
    draw_axes(draw, fonts, layout, rules);
}

fn draw_axes(draw: &mut Draw, fonts: &mut Fonts, layout: &Layout, rules: &Rules) {
    let (axis, extent) = (theme::paper::INK_3, theme::paper::INK);
    let (cx, cy) = layout.corner;
    let (x_end, y_end) = (layout.x_end, layout.y_end);
    let well = layout.well(rules.columns, rules.rows);
    let (right, top) = (well.x() + well.w(), well.y());
    let head = 6.0;

    for (from, to, color) in [
        ((cx, cy), (x_end, cy), axis),
        ((cx, cy), (cx, y_end), axis),
        ((well.x(), cy), (right, cy), extent),
        ((cx, well.y() + well.h()), (cx, top), extent),
    ] {
        draw.line_with(Vec2::from(from), Vec2::from(to), 3.0, Cap::Butt).color(color);
    }
    draw.triangle(vec2(x_end + head, cy), vec2(x_end - head, cy - head), vec2(x_end - head, cy + head)).color(axis);
    draw.triangle(vec2(cx, y_end - head), vec2(cx - head, y_end + head), vec2(cx + head, y_end + head)).color(axis);

    for c in 0..=*BOARD_COLUMNS.end() {
        let x = well.x() + f32::from(c) * layout.cell;
        draw.line_with(vec2(x, cy - TICK), vec2(x, cy + TICK), 2.0, Cap::Butt).color(axis);
    }
    for r in 0..=*BOARD_ROWS.end() {
        let y = well.y() + well.h() - f32::from(r) * layout.cell;
        draw.line_with(vec2(cx - TICK, y), vec2(cx + TICK, y), 2.0, Cap::Butt).color(axis);
    }
    let columns = rules.columns.to_string();
    fonts.write(draw, Face::Rounded, &columns).center(right, cy + TICK + 16.0).size(26.0).color(extent);
    let rows = rules.rows.to_string();
    fonts.write(draw, Face::Rounded, &rows).right(cx - TICK - 8.0, top).size(26.0).color(extent);
}
