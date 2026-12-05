//! The tile menus in the new look, after Puyo Puyo Tetris. The main menu has slanted tiles in two rows on the sheet,
//! each with a halftone, a framed scene, a mascot puyo and its label. The play menu, a sub-menu, has four upright
//! tiles in its own color, without mascots: the chosen one's mascot and name show bottom left instead. Both describe
//! the chosen tile in a dashed box below them.

use aero::draw::Draw;
use aero::geom::Color;
use aero::input::KeyCode;
use aero::math::{vec2, Affine2, Vec2};
use aero::ui::{Role, Ui};
use aero::widgets::control;
use shared::PuyoType;

use super::scenes::{self, Scene};
use super::MenuItem;
use crate::sprites::{self, Mood, Puyo};
use crate::theme::mix;
use crate::theme::paper::{self, Hue};
use crate::ui::paper::{about, ease, halftone};
use crate::ui::{Face, Fonts, Gui, Hint, Rect, Sheet, Typeset};

/// Which tile menu.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Main,
    Play,
}

/// What a tile menu keeps between frames.
#[derive(Default)]
pub struct Tiles {
    /// The tile shown as chosen.
    selected: usize,
    /// When the description last changed, on the stage's clock.
    changed: f64,
    /// How far each mascot leans toward its chosen pose, from 0 to 1.
    lean: [f32; 5],
    /// The clock at the last frame shown.
    seen: Option<f64>,
}

/// One tile: where it is, the corners cut off its box, its colors, and what it holds.
struct Tile {
    item: MenuItem,
    rect: Rect,
    /// How far each corner is pulled in along its top or bottom edge: top left, top right, bottom right, bottom left.
    insets: [f32; 4],
    hue: Hue,
    mascot: (PuyoType, Mood),
    label_size: f32,
    /// Two rows high: the label goes on top and the mascot below.
    tall: bool,
    scene: Scene,
}

/// The tiles of `menu`, from the kit's layout.
fn tiles(menu: Menu) -> Vec<Tile> {
    match menu {
        Menu::Main => main_tiles(),
        Menu::Play => play_tiles(),
    }
}

/// Jouer and Classement on top, Paramètres two rows high on the left, Amis and Aide beside it.
fn main_tiles() -> Vec<Tile> {
    let tile = |item, rect, insets, hue, mascot, label_size, scene| Tile {
        item,
        rect,
        insets,
        hue,
        mascot,
        label_size,
        tall: false,
        scene,
    };
    let mut tiles = vec![
        tile(
            MenuItem::Play,
            Rect::new(40.0, 108.0, 433.0, 124.0),
            [28.0, 0.0, 44.0, 0.0],
            paper::GREEN,
            (PuyoType::Green, Mood::Joy),
            52.0,
            Scene::Play,
        ),
        tile(
            MenuItem::Leaderboard,
            Rect::new(487.0, 108.0, 433.0, 124.0),
            [44.0, 8.0, 0.0, 0.0],
            paper::YELLOW,
            (PuyoType::Yellow, Mood::Popping),
            46.0,
            Scene::Ranking,
        ),
        Tile {
            tall: true,
            ..tile(
                MenuItem::Settings,
                Rect::new(40.0, 250.0, 209.5, 214.0),
                [0.0, 0.0, 38.0, 0.0],
                paper::RED,
                (PuyoType::Red, Mood::Blinking),
                32.0,
                Scene::Settings,
            )
        },
    ];
    tiles.push(tile(
        MenuItem::Friends,
        Rect::new(263.5, 250.0, 358.5, 124.0),
        [24.0, 0.0, 24.0, 0.0],
        paper::BLUE,
        (PuyoType::Blue, Mood::Surprised),
        40.0,
        Scene::Friends,
    ));
    tiles.push(tile(
        MenuItem::Help,
        Rect::new(636.0, 250.0, 284.0, 124.0),
        [24.0, 0.0, 0.0, 0.0],
        paper::PURPLE,
        (PuyoType::Purple, Mood::Wink),
        40.0,
        Scene::Help,
    ));
    tiles
}

/// Solo and Classé on top, Multijoueur and Puyo 99 below, all in the play tile's green.
fn play_tiles() -> Vec<Tile> {
    let tile = |item, x, y, mood, label_size, scene| Tile {
        item,
        rect: Rect::new(x, y, 425.0, 124.0),
        insets: [0.0; 4],
        hue: paper::GREEN,
        mascot: (PuyoType::Green, mood),
        label_size,
        tall: false,
        scene,
    };
    vec![
        tile(MenuItem::Solo, 40.0, 108.0, Mood::Awake, 44.0, Scene::Solo),
        tile(MenuItem::Ranked, 495.0, 108.0, Mood::Fierce, 44.0, Scene::Ranked),
        tile(MenuItem::Multiplayer, 40.0, 258.0, Mood::Wink, 36.0, Scene::Multi),
        tile(MenuItem::Puyo99, 495.0, 258.0, Mood::Joy, 40.0, Scene::Puyo99),
    ]
}

fn description(item: MenuItem) -> &'static str {
    match item {
        MenuItem::Solo => "Contre un ou plusieurs adversaires de l'ordinateur, au rythme que vous choisissez.",
        MenuItem::Ranked => "Une partie notée contre un joueur de votre niveau.",
        MenuItem::Multiplayer => "Créez un salon ou rejoignez celui d'un ami.",
        MenuItem::Puyo99 => "Tous contre tous: le dernier plateau debout gagne.",
        MenuItem::Play => "Solo contre l'ordinateur, parties classées, multijoueur et Puyo 99.",
        MenuItem::Leaderboard => "Le classement mondial, et celui de vos amis.",
        MenuItem::Settings => "Le son, l'affichage, les touches et le compte.",
        MenuItem::Friends => "Vos amis en ligne, leurs demandes et vos invitations.",
        _ => "Les règles, les chaînes et les touches.",
    }
}

impl Tile {
    /// The tile's outline: its box with the corners pulled in.
    fn outer(&self) -> [Vec2; 4] {
        let ([tl, tr, br, bl], r) = (self.insets, self.rect);
        [
            vec2(r.x() + tl, r.y()),
            vec2(r.right() - tr, r.y()),
            vec2(r.right() - br, r.bottom()),
            vec2(r.x() + bl, r.bottom()),
        ]
    }

    /// The colored face inside the edge, `edge` thick. As in the kit, each corner moves in by `edge` both ways, so the
    /// slanted sides are a little thinner than the others.
    fn inner(&self, edge: f32) -> [Vec2; 4] {
        let [a, b, c, d] = self.outer();
        [a + vec2(edge, edge), b + vec2(-edge, edge), c + vec2(-edge, -edge), d + vec2(edge, -edge)]
    }

    /// The scene's frame: the tile's slopes, filling its top three quarters, right of its mascot if `mascot`, or under
    /// the label of a tall tile. Returns its corners.
    fn frame(&self, mascot: bool) -> [Vec2; 4] {
        let (r, [tl, tr, br, bl]) = (self.rect, self.insets);
        let (margin, reserve) = (11.0, if self.tall || !mascot { 0.0 } else { 0.3 * r.w() });
        let (top, bottom) = if self.tall { (50.0, r.h() * 0.78) } else { (margin, r.h() * 0.74) };
        let left = |y: f32| r.x() + tl + (bl - tl) * y / r.h() + margin + reserve;
        let right = |y: f32| r.right() - tr - (br - tr) * y / r.h() - margin;
        [
            vec2(left(top), r.y() + top),
            vec2(right(top), r.y() + top),
            vec2(right(bottom), r.y() + bottom),
            vec2(left(bottom), r.y() + bottom),
        ]
    }
}

/// Moves each corner of a four-sided `shape` in by `by` both ways, as [`Tile::inner`].
fn shrink([a, b, c, d]: [Vec2; 4], by: f32) -> [Vec2; 4] {
    [a + vec2(by, by), b + vec2(-by, by), c + vec2(-by, -by), d + vec2(by, -by)]
}

/// Draws the main menu's key band at the foot of `sheet`, already pushed. Returns the item of the key clicked.
///
/// Comes before the paper, which overlaps the band.
pub fn foot(ui: &mut Ui<'_>, gui: &Gui, sheet: &Sheet, logged_in: bool) -> Option<MenuItem> {
    // A guest leaves the same way, to the sign-in screen.
    let leave = if logged_in { "Déconnexion" } else { "Connexion" };
    let hints = [
        Hint { key: "F1", label: "Aide", square: true },
        Hint { key: "Échap", label: leave, square: false },
        Hint { key: "Entrée", label: "OK", square: false },
    ];
    match sheet.foot(ui, &hints)? {
        0 => Some(MenuItem::Help),
        1 => Some(MenuItem::Logout),
        _ => tiles(Menu::Main).get(gui.tiles.selected).map(|tile| tile.item),
    }
}

/// Draws the play menu's key band and back button. Returns the item of the one clicked: the back button and Échap
/// go back.
pub fn play_foot(ui: &mut Ui<'_>, gui: &Gui, sheet: &Sheet) -> Option<MenuItem> {
    let hints =
        [Hint { key: "Échap", label: "Retour", square: false }, Hint { key: "Entrée", label: "OK", square: false }];
    match sheet.foot(ui, &hints)? {
        0 => Some(MenuItem::Back),
        _ => tiles(Menu::Play).get(gui.play_tiles.selected).map(|tile| tile.item),
    }
}

/// Shows the tiles of `menu` on `sheet`, already pushed. Returns the item chosen.
pub fn show(
    ui: &mut Ui<'_>,
    gui: &mut Gui,
    sheet: &Sheet,
    menu: Menu,
    notice: Option<(&str, Color)>,
) -> Option<MenuItem> {
    let tiles = tiles(menu);
    let (now, dt) = (gui.stage.time(), gui.stage.dt());
    let state = match menu {
        Menu::Main => &mut gui.tiles,
        Menu::Play => &mut gui.play_tiles,
    };
    // As in Puyo Puyo Tetris, the whole menu turns with the sheet, parallel to the header's bottom edge.
    ui.draw.push_transform(sheet.tilt());
    let ids: Vec<_> = tiles.iter().map(|t| ui.id(("tile", t.item.label()))).collect();
    // Coming back to the menu gives the chosen tile the keys.
    if state.seen.is_none_or(|seen| now - seen > 0.25) {
        state.selected = state.selected.min(tiles.len() - 1);
        ui.focus(ids[state.selected]);
    }
    state.seen = Some(now);
    let arrows = [
        (KeyCode::ArrowLeft, -Vec2::X),
        (KeyCode::ArrowRight, Vec2::X),
        (KeyCode::ArrowUp, -Vec2::Y),
        (KeyCode::ArrowDown, Vec2::Y),
    ];
    for (key, dir) in arrows {
        if ui.cx.input.was_pressed(key) {
            if !ids.iter().any(|&id| ui.is_focused(id)) {
                ui.focus(ids[state.selected]);
            }
            let window = ui.draw.window();
            ui.cx.move_focus(window, dir);
        }
    }

    let mut chosen = None;
    let mut selected = state.selected;
    let responses: Vec<_> = tiles
        .iter()
        .map(|tile| {
            let (response, _) =
                control(ui, ("tile", tile.item.label()), tile.rect, true, Role::Button, tile.item.label());
            crate::ui::widgets::sounds(response)
        })
        .collect();
    for (i, response) in responses.iter().enumerate() {
        if response.entered {
            ui.focus(response.id);
        }
        if response.focused || response.entered {
            selected = i;
        }
        if response.clicked {
            chosen = Some(tiles[i].item);
        }
    }
    if selected != state.selected {
        state.selected = selected;
        state.changed = now;
    }
    let step = (dt * 12.0).min(1.0);
    for (i, lean) in state.lean.iter_mut().enumerate() {
        *lean += (f32::from(u8::from(i == selected)) - *lean) * step;
    }

    let (draw, fonts) = (&mut *ui.draw, &mut ui.cx.fonts);
    let since = sheet.since();
    let blink = 0.5 - 0.5 * (std::f64::consts::TAU * now / 0.8).cos() as f32;
    for (i, tile) in tiles.iter().enumerate() {
        // The tiles pop in one after the other as the screen comes in.
        let pop = ease((since - 0.15 - i as f32 * 0.07) / 0.42, (0.3, 1.5), (0.5, 1.0));
        draw.push_alpha(pop.clamp(0.0, 1.0));
        draw.push_transform(about(tile.rect.center(), Affine2::from_scale(Vec2::splat(0.6 + 0.4 * pop))));
        let look = Look { selected: i == selected, blink, lean: state.lean[i], mascot: menu == Menu::Main };
        draw_tile(draw, fonts, tile, look);
        draw.pop_transform();
        draw.pop_alpha();
    }
    let text = notice.unwrap_or((description(tiles[selected].item), paper::INK));
    let age = now - state.changed;
    match menu {
        Menu::Main => crate::ui::paper::dashed_box(draw, fonts, Rect::new(273.5, 392.0, 646.5, 78.0), text, age),
        Menu::Play => {
            picked(draw, fonts, &tiles[selected], age);
            crate::ui::paper::dashed_box(draw, fonts, Rect::new(264.0, 400.0, 656.0, 76.0), text, age);
        }
    }
    draw.pop_transform();
    chosen
}

#[derive(Clone, Copy)]
struct Look {
    selected: bool,
    /// The chosen tile's edge goes from the accent to white and back, from 0 to 1.
    blink: f32,
    lean: f32,
    /// Whether the tile shows its mascot; otherwise its label moves to the left edge.
    mascot: bool,
}

fn draw_tile(draw: &mut Draw, fonts: &mut Fonts, tile: &Tile, look: Look) {
    let outer = tile.outer();
    let shifted = |by: f32| outer.map(|p| p + by);
    if look.selected {
        // A white plate of the tile's shape behind it, down and right.
        draw.polygon(&shifted(9.0)).color(tile.hue.shade);
        draw.polygon(&shifted(7.0)).color(Color::WHITE);
        draw.polygon(&outer).color(mix(paper::ACCENT, Color::WHITE, look.blink));
    } else {
        draw.polygon(&shifted(5.0)).color(tile.hue.shade);
        draw.polygon(&outer).color(tile.hue.shade);
    }
    let inner = tile.inner(5.0);
    draw.polygon(&inner).color(tile.hue.base);
    halftone(draw, &inner, tile.rect.min);

    let frame = tile.frame(look.mascot);
    draw.polygon(&frame).color(tile.hue.shade);
    let picture = shrink(frame, 3.0);
    draw.polygon(&picture).color(paper::INK);
    // The scene stays in the frame's upright middle, so the slanted sides never cut it.
    let (left, right) = (picture[0].x.max(picture[3].x), picture[1].x.min(picture[2].x));
    let (top, bottom) = (picture[0].y, picture[3].y);
    // As an SVG's viewBox: at least 160 wide, fitted whole and centered.
    let room = vec2(right - left, bottom - top);
    let width = (scenes::HEIGHT * room.x / room.y).round().max(160.0);
    let scale = (room.x / width).min(room.y / scenes::HEIGHT);
    let at = vec2(left, top) + (room - vec2(width, scenes::HEIGHT) * scale) / 2.0;
    draw.push_clip(Rect::new(left, top, room.x, room.y));
    draw.push_transform(Affine2::from_scale_angle_translation(Vec2::splat(scale), 0.0, at));
    scenes::draw(draw, fonts, tile.scene, width);
    draw.pop_transform();
    draw.pop_clip();

    if look.mascot {
        draw_mascot(draw, tile, look.lean);
    }
    let size = tile.label_size;
    let at = if tile.tall {
        vec2(tile.rect.x() + 20.0, tile.rect.y() + 16.0)
    } else {
        let left = if look.mascot { 66.0 } else { 16.0 };
        vec2(tile.rect.x() + left, tile.rect.bottom() - 10.0 - size)
    };
    let color = if look.selected { paper::ACCENT } else { Color::WHITE };
    fonts
        .write(draw, Face::Rounded, tile.item.label())
        .position(at.x, at.y)
        .size(size)
        .color(color)
        .outlined(tile.hue.shade);
}

/// Draws the mascot on the tile's bottom left corner, leaning in by `lean` when its tile is chosen.
fn draw_mascot(draw: &mut Draw, tile: &Tile, lean: f32) {
    let center = vec2(tile.rect.x() + 17.0, tile.rect.bottom() - 21.0);
    let lean =
        Affine2::from_scale_angle_translation(Vec2::splat(1.0 + 0.15 * lean), (-8f32).to_radians() * lean, Vec2::ZERO);
    draw.push_transform(about(center, lean));
    let mut mascot = Puyo::new(tile.mascot.0, center.into(), 30.8);
    mascot.mood = tile.mascot.1;
    sprites::single(draw, &mascot);
    draw.pop_transform();
}

/// Draws the chosen tile's mascot and name bottom left of the sheet, turned a little. They slide in when the choice
/// changed, `age` seconds ago.
fn picked(draw: &mut Draw, fonts: &mut Fonts, tile: &Tile, age: f64) {
    const SIZE: f32 = 46.0;
    let k = ((age / 0.22) as f32).clamp(0.0, 1.0);
    let k = 1.0 - (1.0 - k) * (1.0 - k);
    let width = (66.0 + fonts.width(Face::Rounded, tile.item.label(), SIZE)).max(210.0);
    let rect = Rect::new(40.0 - 14.0 * (1.0 - k), 408.0, width, 60.0);
    draw.push_transform(about(rect.center(), Affine2::from_angle((-4f32).to_radians())));
    draw.push_alpha(k);
    let mut mascot = Puyo::new(tile.mascot.0, (rect.x() + 30.0, rect.y() + 32.0), 26.0);
    mascot.mood = tile.mascot.1;
    sprites::single(draw, &mascot);
    fonts
        .write(draw, Face::Rounded, tile.item.label())
        .position(rect.x() + 66.0, rect.center().y - SIZE / 2.0)
        .size(SIZE)
        .outlined(tile.hue.shade);
    draw.pop_alpha();
    draw.pop_transform();
}
