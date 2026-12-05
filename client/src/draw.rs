use aero::draw::Draw;
use aero::geom::Color;
use aero::math::{vec2, Affine2, Vec2};
use aero::path::Cap;
use aero::ui::Sense;
use shared::{Board, GameState, Phase, PuyoType, Rules, Targeting};

use crate::config;
use crate::sprites::{self, Joint, Layer, Mood, Nuisance, Puyo};
use crate::state::GameSession;
use crate::theme::{self, game, paper, Palette};
use crate::ui::paper::{about, halftone_alpha, moved, skew_x};
use crate::ui::{Face, Fonts, Gui, Icon, Rect, Typeset, View};

pub const FRAME_PAD: f32 = 10.0;
pub const BOARD_W: f32 = config::GRID_WIDTH as f32 * config::CELL_SIZE;
pub const BOARD_H: f32 = (config::GRID_HEIGHT - config::VISIBLE_ROW_OFFSET) as f32 * config::CELL_SIZE;

const COLUMN_W: f32 = 170.0;
const VERSUS_GAP: f32 = 250.0;
const SIDE_GAP: f32 = 40.0;
const TRAY_H: f32 = 34.0;
const PANEL_H: f32 = 50.0;
const LABEL_H: f32 = 42.0;
const STAT_GAP: f32 = 18.0;
const RADIUS: f32 = config::CELL_SIZE * 0.5;
const HEADER_H: f32 = config::CELL_SIZE + TRAY_H + 30.0;
/// Under a board: its score, then its name on a slanted bar.
const FOOTER_H: f32 = SCORE_H + NAME_BAR_H + 26.0;
const SCORE_H: f32 = 44.0;
const NAME_BAR_H: f32 = 46.0;
const HIDDEN_ALPHA: f32 = 0.55;
const HIDDEN: usize = config::VISIBLE_ROW_OFFSET;

const EDGE: f32 = 24.0;
const ARENA_TOP: f32 = 64.0;
const THUMB_GAP: f32 = 14.0;
const THUMB_LABEL: f32 = 26.0;
const THUMB_MAX_SCALE: f32 = 0.6;
/// Under this radius on screen, in logical pixels, a puyo is drawn as a disc:
/// its face and outline would take a pixel or two.
const DOTS_BELOW: f32 = 5.0;
/// The smallest a small board's name is written at.
const THUMB_NAME_MIN: f32 = 11.0;
const STRATEGY_H: f32 = 40.0;
const STRATEGY_GAP: f32 = 8.0;
const DUEL_GAP: f32 = 24.0;
const FALL_STEPS_PER_CELL: f32 = config::CELL_PX as f32;

/// The ways to pick a target, in the order the strategy key goes through them.
pub const STRATEGIES: [&str; 4] = ["Hasard", "Riposte", "Achever", "Manuel"];

pub const fn strategy_index(targeting: Targeting) -> usize {
    match targeting {
        Targeting::Random => 0,
        Targeting::Attackers => 1,
        Targeting::Danger => 2,
        Targeting::Manual(_) => 3,
    }
}

/// The strategy at `i` of [`STRATEGIES`]; the manual one needs a slot.
pub fn strategy_at(i: usize, manual: Option<u8>) -> Option<Targeting> {
    match i {
        0 => Some(Targeting::Random),
        1 => Some(Targeting::Attackers),
        2 => Some(Targeting::Danger),
        _ => manual.map(Targeting::Manual),
    }
}

struct GameLayout {
    win_w: f32,
    win_h: f32,
    mine: Rect,
    theirs: Rect,
    sidebar_x: f32,
    /// Boards are drawn at their natural size times this, to fit the window.
    scale: f32,
    /// With more than one rival, each one's small board, in `rivals` order.
    thumbs: Vec<Rect>,
    thumb_scale: f32,
    /// Whether one rival plays beside: `theirs` holds its board.
    duel: bool,
}

fn natural_size(board: &Board) -> (f32, f32) {
    (board.width() as f32 * config::CELL_SIZE, (board.height() - config::VISIBLE_ROW_OFFSET) as f32 * config::CELL_SIZE)
}

/// The height of the replay's bar at the bottom of the window, in the kit's units.
pub const REPLAY_BAR: f32 = 50.0;

/// Returns the replay bar's scale from the kit's units to the window's.
pub fn replay_scale(view: View) -> f32 {
    (view.w / 960.0).min(view.h / 540.0)
}

impl GameLayout {
    /// Lays the boards out in `view`, above the `bottom` pixels the replay's bar takes.
    fn new(view: View, session: &GameSession, bottom: f32) -> Self {
        let (win_w, full_h) = view.size();
        let win_h = full_h - bottom;
        let natural = natural_size(&session.predicted_board);
        let column = COLUMN_W + SIDE_GAP;
        let rivals = session.rivals.len();

        let fit_h = (win_h - HEADER_H - FOOTER_H) / natural.1;
        let (count, gaps) = match rivals {
            0 => (1.0, 0.0),
            1 => (2.0, VERSUS_GAP),
            _ => (1.0, win_w / 2.0),
        };
        let scale = ((win_w - 2.0 * column - gaps) / (count * natural.0)).min(fit_h).min(1.0);
        let (board_w, board_h) = (natural.0 * scale, natural.1 * scale);

        let boards = board_w * count + if rivals == 1 { gaps } else { 0.0 };
        let start_x = (win_w - boards - 2.0 * column) / 2.0 + column;
        let offset_y = (win_h - board_h - (HEADER_H + FOOTER_H) * scale) / 2.0 + HEADER_H * scale;
        let sidebar_x =
            if rivals == 1 { start_x + board_w + (VERSUS_GAP - COLUMN_W) / 2.0 } else { start_x + board_w + SIDE_GAP };
        let mine = Rect::new(start_x, offset_y, board_w, board_h);

        let (thumbs, thumb_scale) = if rivals > 1 {
            let left_x = mine.x() - column;
            let right_x = sidebar_x + COLUMN_W;
            let h = win_h - ARENA_TOP - EDGE;
            let left = Rect::new(EDGE, ARENA_TOP, left_x - 2.0 * EDGE, h);
            let right = Rect::new(right_x + EDGE, ARENA_TOP, win_w - right_x - 2.0 * EDGE, h);

            let on_left = rivals.div_ceil(2);
            let framed = (natural.0 + 2.0 * FRAME_PAD, natural.1 + 2.0 * FRAME_PAD);
            let (lc, ls) = grid_fit(left, on_left, framed);
            let (rc, rs) = grid_fit(right, rivals - on_left, framed);
            let s = ls.min(rs);

            let mut thumbs = grid_place(left, on_left, lc, s, natural);
            thumbs.extend(grid_place(right, rivals - on_left, rc, s, natural));
            (thumbs, s)
        } else {
            (Vec::new(), 0.0)
        };

        Self {
            win_w,
            win_h,
            mine,
            theirs: Rect::new(start_x + board_w + VERSUS_GAP, offset_y, board_w, board_h),
            sidebar_x,
            scale,
            thumbs,
            thumb_scale,
            duel: rivals == 1,
        }
    }

    const fn top(&self) -> f32 {
        self.mine.y() - FRAME_PAD
    }

    fn left_column_x(&self) -> f32 {
        self.mine.x() - SIDE_GAP - COLUMN_W
    }

    /// The strategy choices, under the score.
    fn strategy_rows(&self) -> [Rect; 4] {
        let y = self.top() + 2.0 * LABEL_H + PANEL_H + STAT_GAP;
        std::array::from_fn(|i| {
            let y = y + i as f32 * (STRATEGY_H + STRATEGY_GAP);
            Rect::new(self.left_column_x(), y, COLUMN_W, STRATEGY_H)
        })
    }

    /// Where the bars out of a game reach across: the whole window, but for
    /// the columns of small boards, which they would cover.
    fn exit_span(&self) -> (f32, f32) {
        if self.thumbs.is_empty() {
            return (0.0, self.win_w);
        }
        let left = self.left_column_x();
        (left, self.sidebar_x + COLUMN_W - left)
    }

    /// The chat's place among small boards: the column under the strategy
    /// choices, which no board takes.
    fn chat_area(&self) -> Option<Rect> {
        if self.thumbs.is_empty() {
            return None;
        }
        let top = self.strategy_rows()[3].bottom() + 2.0 * STRATEGY_GAP;
        let bottom = self.win_h - EDGE;
        (bottom - top > 2.0 * STRATEGY_H).then(|| Rect::new(self.left_column_x(), top, COLUMN_W, bottom - top))
    }

    fn thumb_frame(&self, i: usize) -> Option<Rect> {
        let pad = FRAME_PAD * self.thumb_scale;
        self.thumbs.get(i).map(|a| Rect::new(a.x() - pad, a.y() - pad, a.w() + 2.0 * pad, a.h() + 2.0 * pad))
    }
}

/// Where the in-game chat goes when small boards take the screen's sides.
pub fn game_chat_area(view: View, session: &GameSession) -> Option<Rect> {
    GameLayout::new(view, session, 0.0).chat_area()
}

/// The number of columns and the scale that show `n` framed boards largest
/// in `area`, each with its name above.
fn grid_fit(area: Rect, n: usize, (fw, fh): (f32, f32)) -> (usize, f32) {
    (1..=n.max(1))
        .map(|cols| {
            let rows = n.div_ceil(cols).max(1) as f32;
            let cell_w = (area.w() - (cols as f32 - 1.0) * THUMB_GAP) / cols as f32;
            let cell_h = (area.h() - (rows - 1.0) * THUMB_GAP) / rows - THUMB_LABEL;
            (cols, (cell_w / fw).min(cell_h / fh).min(THUMB_MAX_SCALE))
        })
        .fold((1, 0.0), |best, c| if c.1 > best.1 { c } else { best })
}

fn grid_place(area: Rect, n: usize, cols: usize, scale: f32, (bw, bh): (f32, f32)) -> Vec<Rect> {
    let pad = FRAME_PAD * scale;
    let (cell_w, cell_h) = ((bw + 2.0 * FRAME_PAD) * scale, (bh + 2.0 * FRAME_PAD) * scale + THUMB_LABEL);
    let rows = n.div_ceil(cols.max(1));
    let total_w = cols.min(n) as f32 * (cell_w + THUMB_GAP) - THUMB_GAP;
    let total_h = rows as f32 * (cell_h + THUMB_GAP) - THUMB_GAP;
    let (x0, y0) = (area.x() + (area.w() - total_w) / 2.0, area.y() + (area.h() - total_h) / 2.0);

    // A last row left part empty is centred under the others.
    let last_row = n - (rows.max(1) - 1) * cols.max(1);
    let last_shift = (cols.min(n) - last_row.min(cols)) as f32 * (cell_w + THUMB_GAP) / 2.0;
    (0..n)
        .map(|i| {
            let (col, row) = ((i % cols) as f32, (i / cols) as f32);
            let shift = if i / cols + 1 == rows { last_shift } else { 0.0 };
            let x = x0 + col * (cell_w + THUMB_GAP) + shift + pad;
            let y = y0 + row * (cell_h + THUMB_GAP) + THUMB_LABEL + pad;
            Rect::new(x, y, bw * scale, bh * scale)
        })
        .collect()
}

/// What a click on the game screen asks for.
#[derive(Clone, Copy)]
pub enum GameClick {
    Strategy(usize),
    Board(u8),
}

/// What the game screen was clicked for, kept for the update that follows its drawing.
#[derive(Clone, Copy, Default)]
pub struct GameClicks {
    pub leave: bool,
    pub back: bool,
    pub click: Option<GameClick>,
}

/// What the pointer is over among the strategies and the rivals' boards, and what a click picked.
#[derive(Default)]
struct ArenaPointer {
    click: Option<GameClick>,
    strategy: Option<usize>,
    board: Option<u8>,
}

fn arena_pointer(ui: &mut aero::ui::Ui<'_>, layout: &GameLayout, session: &GameSession) -> ArenaPointer {
    let mut pointer = ArenaPointer::default();
    if session.rivals.len() < 2 {
        return pointer;
    }
    if !session.spectating() {
        for (i, row) in layout.strategy_rows().into_iter().enumerate() {
            let response = ui.interact(ui.id(("strategy", i)), row, Sense::CLICK);
            if response.hovered {
                pointer.strategy = Some(i);
            }
            if response.clicked {
                pointer.click = Some(GameClick::Strategy(i));
            }
        }
    }
    for (i, rival) in session.rivals.iter().enumerate() {
        let Some(frame) = layout.thumb_frame(i) else { continue };
        let slot = rival.player.slot;
        let response = ui.interact(ui.id(("board", slot)), frame, Sense::CLICK);
        if response.hovered {
            pointer.board = Some(slot);
        }
        if response.clicked {
            pointer.click = Some(GameClick::Board(slot));
        }
    }
    pointer
}

#[derive(Clone, Copy)]
pub struct Role {
    pub is_host: bool,
    pub can_pause: bool,
    /// Whether R plays the finished game again: not in a ranked series, nor
    /// in Puyo 99, whose players go their ways after it.
    pub can_restart: bool,
    pub series: Option<SeriesView>,
    pub watchers: u8,
}

#[derive(Clone, Copy)]
pub struct SeriesView {
    pub wins: [u8; 2],
    pub over: Option<(Option<bool>, i32)>,
}

#[derive(Clone, Copy)]
pub enum Hud {
    Online(Role),
    Solo {
        /// Whether the game may set a record, so the best one is shown.
        records: bool,
        best: u32,
        new_best: bool,
        /// A CPU plays the player's board, in a game between CPUs.
        watching: bool,
    },
    /// A finished game played again.
    Replay,
}

impl Hud {
    const fn series(self) -> Option<SeriesView> {
        match self {
            Self::Online(role) => role.series,
            Self::Solo { .. } | Self::Replay => None,
        }
    }

    /// The name of a rival without one.
    const fn rival_name(self) -> &'static str {
        match self {
            Self::Online(_) | Self::Replay => "Adversaire",
            Self::Solo { .. } => "CPU",
        }
    }
}

enum Overlay {
    GameOver {
        i_lost: bool,
        draw: bool,
    },
    /// A watched game ended: who won, none for a draw.
    Watched(Option<String>),
    OpponentGone,
    Paused,
    QuitMenu,
    /// Out of a game the others play on.
    Out,
}

impl Overlay {
    fn of(session: &GameSession, hud: Hud) -> Option<Self> {
        if let Some(SeriesView { over: Some((won, _)), .. }) = hud.series() {
            return Some(Self::GameOver { i_lost: won != Some(true), draw: false });
        }

        let me_out = session.own_board_out();
        if let Some(alive) = session.outcome(me_out) {
            if session.spectating() {
                return Some(Self::Watched(alive.first().map(|&team| winner(session, team))));
            }
            return Some(Self::GameOver {
                i_lost: !alive.contains(&session.large.team),
                draw: alive.is_empty() && !session.rivals.is_empty() && !session.out_early,
            });
        }

        if session.opponent_disconnected {
            Some(Self::OpponentGone)
        } else if session.own_board().state() == GameState::Paused {
            Some(Self::Paused)
        } else if session.quit_menu {
            Some(Self::QuitMenu)
        } else if me_out && !session.spectating() {
            Some(Self::Out)
        } else {
            None
        }
    }
}

/// The title of a watched game's end: the winning team, or the player.
fn winner(session: &GameSession, team: u8) -> String {
    if let Some((name, _)) = theme::team(team) {
        return format!("L'équipe {name} gagne !");
    }

    let slot = if session.large.team == team {
        session.large.slot
    } else {
        session.rivals.iter().find(|r| r.player.team == team).map_or(0, |r| r.player.slot)
    };
    format!("{} gagne !", session.name_of(slot))
}

/// Draws a game, and returns what was clicked for the update to come.
pub fn draw_game(ui: &mut aero::ui::Ui<'_>, session: &GameSession, gui: &mut Gui, hud: Hud) -> GameClicks {
    ui.cx.request_redraw();
    let view = gui.stage.view();
    let bottom = if matches!(hud, Hud::Replay) { REPLAY_BAR * replay_scale(view) } else { 0.0 };
    let layout = GameLayout::new(view, session, bottom);
    // The game is drawn on paper: its texts in ink.
    let mut pal = gui.stage.palette();
    (pal.text, pal.text_dim, pal.text_muted) = (paper::INK, paper::INK_2, paper::INK_3);
    let time = gui.stage.time() as f32;
    let pointer = arena_pointer(ui, &layout, session);
    let fonts = &mut ui.cx.fonts;
    let draw = &mut *ui.draw;

    crate::ui::paper::backdrop(draw, layout.win_w, view.h);

    if !layout.thumbs.is_empty() {
        draw_arena(draw, &pal, fonts, &pointer, session, &layout, time);
    }
    draw_boards(draw, &pal, fonts, session, &layout, hud, time);
    draw_sidebar(draw, &pal, fonts, session, &layout, hud, time);
    draw_chain_anim(draw, fonts, session.fx.chain_display, layout.mine);
    if let Hud::Online(Role { watchers: 1.., .. }) = hud {
        draw_watchers(draw, fonts, hud, layout.win_w);
    }

    if session.fx.all_clear_timer > 0.0 {
        let alpha = (session.fx.all_clear_timer / 3.0).min(1.0);
        let (cx, cy) = (layout.mine.x() + layout.mine.w() / 2.0, layout.mine.y() + layout.mine.h() / 2.0);
        shadowed(draw, fonts, "All Clear !", (cx, cy), 56.0, paper::ACCENT.with_alpha(alpha));
    }

    let mut clicks = GameClicks { click: pointer.click, ..GameClicks::default() };
    match Overlay::of(session, hud) {
        Some(Overlay::Out) => clicks.leave = draw_out(ui, layout.mine, hud),
        Some(overlay) => {
            let game_over = matches!(overlay, Overlay::GameOver { .. } | Overlay::Watched(_));
            let leaving_forfeits = !game_over && !session.opponent_disconnected;
            draw_overlay(ui.draw, &mut ui.cx.fonts, &overlay, &layout, hud, time);
            (clicks.leave, clicks.back) = draw_exit_buttons(ui, gui, hud, leaving_forfeits, layout.exit_span());
        }
        None => {}
    }

    #[cfg(debug_assertions)]
    if matches!(hud, Hud::Online(_)) {
        draw_debug(ui.draw, &mut ui.cx.fonts, session, layout.win_h);
    }
    clicks
}

/// The spectators' count at the top right, on a paper tag.
fn draw_watchers(draw: &mut Draw, fonts: &mut Fonts, hud: Hud, win_w: f32) {
    let Hud::Online(role) = hud else { return };
    let tag = Rect::new(win_w - 116.0, 16.0, 92.0, 36.0);
    draw.rect(moved(tag, Vec2::splat(4.0))).color(paper::INK);
    draw.rect(tag).color(paper::PAPER);
    draw.rect(Rect { min: tag.min + 1.0, max: tag.max - 1.0 }).stroke(paper::INK, 2.0);
    crate::ui::paper::watchers(draw, fonts, (tag.right() - 16.0, tag.center().y), u32::from(role.watchers), 22.0);
}

fn draw_boards(
    draw: &mut Draw,
    pal: &Palette,
    fonts: &mut Fonts,
    session: &GameSession,
    layout: &GameLayout,
    hud: Hud,
    time: f32,
) {
    let me = &session.predicted_board;
    let (row_off, col_off) = session.fx.piece_visual_offset;
    let piece = Piece { offset: (row_off + fall_step(me), col_off), satellite: session.fx.my_turn.satellite() };
    let mine = match hud {
        _ if session.spectating() => session.name_of(session.large.slot),
        Hud::Solo { watching: true, .. } => session.name_of(session.my_slot),
        _ => "Vous",
    };
    // The player in blue and the rival in red, as the first two players of Puyo Puyo Tetris.
    let header = Header { name: mine, hue: paper::BLUE, nuisance: session.my_nuisance() };
    let mut stats = Vec::new();
    if let Hud::Solo { records: true, best, .. } = hud {
        stats.push(("Record", best.max(me.score).to_string()));
    }

    draw_player(draw, fonts, me, (layout.mine, layout.scale), piece, header, time);
    draw_stats(draw, pal, fonts, (layout.left_column_x(), layout.top()), &stats);

    let [rival] = session.rivals.as_slice() else {
        return;
    };

    let (opp_board, opp_offset) = rival.shown();
    let piece = Piece { offset: opp_offset, satellite: rival.turn.satellite() };
    let name = session.name_of(rival.player.slot);
    let header = Header {
        name: if name.is_empty() { hud.rival_name() } else { name },
        hue: paper::RED,
        nuisance: rival.nuisance(),
    };
    draw_player(draw, fonts, opp_board, (layout.theirs, layout.scale), piece, header, time);
}

/// The other boards, small, around one's own, with the target choice.
fn draw_arena(
    draw: &mut Draw,
    pal: &Palette,
    fonts: &mut Fonts,
    pointer: &ArenaPointer,
    session: &GameSession,
    layout: &GameLayout,
    time: f32,
) {
    let target = session.large.target.and_then(|t| session.rivals.iter().position(|r| r.player.slot == t));
    let pulse = 0.5 + 0.5 * (time * 5.0).sin();
    let mut named = None;

    if let Some(frame) = target.and_then(|i| layout.thumb_frame(i)) {
        draw.line_with(layout.mine.center(), frame.center(), 4.0, Cap::Butt).color(paper::BLUE.base.with_alpha(0.55));
    }

    for (i, rival) in session.rivals.iter().enumerate() {
        let (Some(&area), Some(frame)) = (layout.thumbs.get(i), layout.thumb_frame(i)) else {
            continue;
        };

        let scale = layout.thumb_scale;
        let (board, offset) = rival.shown();
        let piece = Piece { offset, satellite: rival.turn.satellite() };
        let attacks_me = !session.spectating() && rival.player.target == Some(session.my_slot) && !rival.out();
        let ring = |draw: &mut Draw, grow: f32, color: Color| {
            draw.rect(Rect::new(frame.x() - grow, frame.y() - grow, frame.w() + 2.0 * grow, frame.h() + 2.0 * grow))
                .stroke(color, 4.0);
        };

        let detail = Detail::at(scale);
        scaled(draw, area, scale, |draw, local| draw_board_in(draw, board, local, (piece, false), time, detail));
        // One's target in one's own blue; who attacks one pulses in red.
        if Some(i) == target {
            ring(draw, 4.0, paper::BLUE.base);
        }
        if attacks_me {
            ring(draw, 10.0, paper::RED.base.with_alpha(0.4 + 0.6 * pulse));
        }
        if rival.out() {
            draw.rect(frame).color(paper::INK.with_alpha(0.55));
            shadowed(draw, fonts, "K.O.", frame.center().into(), 48.0 * scale.max(0.5), paper::RED.base);
        }

        let label_y = frame.y() - THUMB_LABEL / 2.0 - 2.0;
        let team = theme::team(rival.player.team);
        let name_x = frame.x() + if team.is_some() { 20.0 } else { 2.0 };
        let nuisance = rival.nuisance();
        let count = if nuisance > 0 { nuisance.to_string() } else { String::new() };
        let count_w = if count.is_empty() { 0.0 } else { 40.0 };
        let hovered = pointer.board == Some(rival.player.slot);
        let ink = if rival.out() {
            pal.text_muted
        } else if hovered {
            paper::BLUE.base
        } else {
            pal.text
        };
        let room = (frame.x() + frame.w() - name_x - count_w).max(10.0);
        let full = session.name_of(rival.player.slot);
        // Smaller to fit, down to a size still read; past it, the name shows
        // only under the pointer, as a few letters and "…" tell boards apart
        // no better than none.
        let size = theme::size::LABEL * (room / fonts.width(Face::Rounded, full, theme::size::LABEL)).min(1.0);
        if size >= THUMB_NAME_MIN {
            fonts.write(draw, Face::Rounded, full).left(name_x, label_y).size(size).color(ink);
        } else if hovered {
            named = Some((full, frame));
        }

        if let Some((_, color)) = team {
            draw.circle(vec2(frame.x() + 8.0, label_y), 6.0).color(color);
        }
        if !count.is_empty() {
            fonts
                .write(draw, Face::Rounded, &count)
                .right(frame.x() + frame.w() - 2.0, label_y)
                .size(theme::size::LABEL)
                .color(game::nuisance(nuisance))
                .outlined(paper::INK);
        }
    }

    if let Some((name, frame)) = named {
        name_tag(draw, fonts, name, vec2(frame.center().x, frame.y() - THUMB_LABEL / 2.0));
    }

    if session.spectating() {
        return;
    }

    let rows = layout.strategy_rows();
    let chosen = strategy_index(session.targeting);

    label(draw, pal, fonts, "Cible", (rows[0].x(), rows[0].y() - LABEL_H));
    // As the kit's buttons: paper edged in ink, the chosen one in the accent, raised under the pointer.
    for (i, (row, name)) in rows.into_iter().zip(STRATEGIES).enumerate() {
        let on = i == chosen;
        let lift = if pointer.strategy == Some(i) { 2.0 } else { 0.0 };
        let row = moved(row, Vec2::splat(-lift));
        draw.rect(moved(row, Vec2::splat(3.0 + lift))).color(paper::INK);
        draw.rect(row).color(if on { paper::ACCENT } else { paper::PAPER });
        draw.rect(Rect { min: row.min + 1.0, max: row.max - 1.0 }).stroke(paper::INK, 2.0);
        let at = row.center();
        fonts.write(draw, Face::Rounded, name).center(at.x, at.y).size(22.0).color(paper::INK);
    }
}

/// A name too long for its small board, whole on a tag over it, centred on `at`.
fn name_tag(draw: &mut Draw, fonts: &mut Fonts, name: &str, at: Vec2) {
    let size = theme::size::LABEL;
    let w = fonts.width(Face::Rounded, name, size) + 20.0;
    let tag = Rect::new(at.x - w / 2.0, at.y - size * 0.8, w, size * 1.6);
    panel(draw, tag);
    fonts.write(draw, Face::Rounded, name).center(at.x, at.y).size(size).color(paper::INK);
}

/// One's board once out: the others play on, one may leave.
/// Returns whether its way out was clicked.
fn draw_out(ui: &mut aero::ui::Ui<'_>, mine: Rect, hud: Hud) -> bool {
    let frame = framed(mine);
    let (cx, cy) = mine.center().into();
    let label = match hud {
        Hud::Solo { .. } => "Quitter",
        Hud::Online(_) | Hud::Replay => "Quitter le salon",
    };

    ui.draw.rect(frame).color(paper::INK.with_alpha(0.55));
    shadowed(ui.draw, &mut ui.cx.fonts, "K.O.", (cx, cy - 40.0), 84.0, paper::RED.base);
    // Over one's own board only: the others' boards around it play on.
    let button = Rect::new(frame.x() + 20.0, cy + 40.0, frame.w() - 40.0, 52.0);
    crate::ui::paper::button(ui, "game-out", button, label, (false, true))
}

fn framed(area: Rect) -> Rect {
    Rect::new(area.x() - FRAME_PAD, area.y() - FRAME_PAD, area.w() + 2.0 * FRAME_PAD, area.h() + 2.0 * FRAME_PAD)
}

/// The kit's panel: paper edged in ink, on a solid ink shadow.
fn panel(draw: &mut Draw, rect: Rect) {
    draw.rect(moved(rect, Vec2::splat(4.0))).color(paper::INK);
    draw.rect(rect).color(paper::PAPER);
    draw.rect(Rect { min: rect.min + 1.0, max: rect.max - 1.0 }).stroke(paper::INK, 2.0);
}

fn label(draw: &mut Draw, pal: &Palette, fonts: &mut Fonts, text: &str, (x, y): (f32, f32)) {
    fonts.write(draw, Face::Rounded, text).position(x + 4.0, y + 4.0).size(26.0).color(pal.text_dim);
}

fn draw_stats(draw: &mut Draw, pal: &Palette, fonts: &mut Fonts, (x, mut y): (f32, f32), stats: &[(&str, String)]) {
    for (name, value) in stats {
        let rect = Rect::new(x, y + LABEL_H, COLUMN_W, PANEL_H);

        label(draw, pal, fonts, name, (x, y));
        panel(draw, rect);
        fonts
            .write(draw, Face::Rounded, value)
            .right(rect.x() + rect.w() - 14.0, rect.y() + rect.h() / 2.0)
            .size(32.0)
            .color(pal.text);

        y = rect.y() + rect.h() + STAT_GAP;
    }
}

#[derive(Clone, Copy)]
struct Header<'a> {
    name: &'a str,
    hue: paper::Hue,
    nuisance: u32,
}

/// One player's board with its header, drawn at its natural size and scaled
/// into `screen`.
fn draw_player(
    draw: &mut Draw,
    fonts: &mut Fonts,
    board: &Board,
    (screen, scale): (Rect, f32),
    piece: Piece,
    header: Header,
    time: f32,
) {
    scaled(draw, screen, scale, |draw, area| {
        draw_board(draw, board, area, piece, true, time);
        draw_lock_meter(draw, board, area);
        draw_header(draw, fonts, header, board, area, time);
    });
}

/// Draws with the top left of `screen` as the origin and every length times
/// `scale`, handing `f` the area in those units.
fn scaled(draw: &mut Draw, screen: Rect, scale: f32, f: impl FnOnce(&mut Draw, Rect)) {
    draw.push_transform(
        Affine2::from_translation(vec2(screen.x(), screen.y())) * Affine2::from_scale(vec2(scale, scale)),
    );
    f(draw, Rect::new(0.0, 0.0, screen.w() / scale, screen.h() / scale));
    draw.pop_transform();
}

/// Draws the nuisance tray over the board, then under it the score and the name on a slanted bar, as Puyo Puyo
/// Tetris. Nuisance that has landed falls on the next lock, so the tray blinks.
fn draw_header(draw: &mut Draw, fonts: &mut Fonts, header: Header, board: &Board, area: Rect, time: f32) {
    let Header { name, hue, nuisance } = header;
    let frame = framed(area);
    let tray = Rect::new(frame.x(), area.y() - config::CELL_SIZE - TRAY_H - 6.0, frame.w(), TRAY_H);
    let icons = Nuisance::tray(nuisance, board.width());
    let cy = tray.y() + tray.h() / 2.0;
    let tint = game::nuisance(nuisance);
    let flash = if board.pending_garbage > 0 { 0.55 * (0.5 + 0.5 * (time * 12.0).sin()) } else { 0.0 };

    panel(draw, tray);
    for (i, icon) in icons.into_iter().enumerate() {
        let cx = area.x() + (i as f32 + 0.5) * config::CELL_SIZE;
        sprites::nuisance_icon(draw, icon, (cx, cy), 12.0, paper::PAPER, tint, flash);
    }
    if nuisance > 0 {
        let at = vec2(tray.right() - 6.0, tray.y() - 18.0);
        fonts
            .write(draw, Face::Rounded, &nuisance.to_string())
            .right(at.x, at.y)
            .size(26.0)
            .color(tint)
            .outlined(paper::INK);
    }

    let score = Rect::new(frame.x(), frame.bottom() + 14.0, frame.w(), SCORE_H);
    let digits = format!("{:08}", board.score);
    let middle = score.center().y;
    fonts.write(draw, Face::Rounded, &digits).right(score.right() - 4.0, middle).size(40.0).color(paper::INK);

    let bar = Rect::new(frame.x() + 8.0, score.bottom() + 4.0, frame.w() - 16.0, NAME_BAR_H);
    draw.push_transform(about(bar.center(), skew_x((-18f32).to_radians())));
    draw.rect(moved(bar, Vec2::splat(5.0))).color(paper::INK);
    draw.rect(bar).color(hue.base);
    halftone_alpha(draw, &bar.corners(), bar.min, 0.3);
    draw.rect(Rect { min: bar.min + 1.5, max: bar.max - 1.5 }).stroke(paper::INK, 3.0);
    draw.pop_transform();
    let name = fonts.fit(Face::Rounded, name, 28.0, bar.w() - 24.0);
    let at = bar.center();
    fonts.write(draw, Face::Rounded, &name).center(at.x, at.y).size(28.0).color(Color::WHITE).outlined(hue.shade);
}

fn draw_sidebar(
    draw: &mut Draw,
    pal: &Palette,
    fonts: &mut Fonts,
    session: &GameSession,
    layout: &GameLayout,
    hud: Hud,
    time: f32,
) {
    let me = &session.predicted_board;
    let (x, top) = (layout.sidebar_x, layout.top());
    let next = Rect::new(x, top + LABEL_H, COLUMN_W, 2.0 * config::CELL_SIZE + 50.0);
    let first_y = next.y() + (next.h() - 2.0 * config::CELL_SIZE) / 2.0;
    let pair = |draw: &mut Draw, (cx, y): (f32, f32), (axis, sat): (PuyoType, PuyoType), scale: f32, id: usize| {
        let step = config::CELL_SIZE * scale;
        for (i, kind) in [sat, axis].into_iter().enumerate() {
            let mut p = Puyo::new(kind, (cx, y + step * (i as f32 + 0.5)), RADIUS * scale);
            p.mood = blink(time, i, id);
            sprites::single(draw, &p);
        }
    };
    let stats = [("Niveau", me.level().to_string())];

    label(draw, pal, fonts, "Suivant", (x, top));
    holder(draw, next, paper::BLUE);
    pair(draw, (next.x() + next.w() * 0.32, first_y), me.next_types, 1.0, 1);
    pair(draw, (next.x() + next.w() * 0.72, first_y + 30.0), me.next_next_types, 0.75, 2);
    draw_stats(draw, pal, fonts, (x, next.y() + next.h() + STAT_GAP), &stats);
    if let Some(series) = hud.series() {
        let y = next.bottom() + STAT_GAP + LABEL_H + PANEL_H + STAT_GAP + 8.0;
        draw_wins(draw, fonts, Rect::new(x, y, COLUMN_W, 96.0), series.wins);
    }
}

/// The rounds won in a series, as Puyo Puyo Tetris's plate: a star per round to win on each side, filled in the
/// player's color for each one won.
fn draw_wins(draw: &mut Draw, fonts: &mut Fonts, rect: Rect, wins: [u8; 2]) {
    // The icons' size draws a star about 17 wide; 22 apart, three fit on each side.
    const STAR: f32 = 40.0;
    const STEP: f32 = 22.0;
    let to_win = usize::from(config::RANKED_WINS);
    panel(draw, rect);
    let band = Rect::new(rect.x(), rect.y(), rect.w(), 34.0);
    draw.rect(Rect { min: band.min + 3.0, max: band.max - vec2(3.0, 0.0) }).color(paper::ACCENT);
    let at = band.center();
    fonts.write(draw, Face::Rounded, "Manches").center(at.x, at.y + 1.0).size(22.0).color(paper::INK);
    let middle = rect.y() + 34.0 + (rect.h() - 34.0) / 2.0;
    draw.rect(Rect::new(at.x - 1.0, middle - 16.0, 2.0, 32.0)).color(paper::CANVAS_LINE);
    // Each side fills from the middle out.
    for (side, (won, hue)) in [(-1.0, (wins[0], paper::BLUE)), (1.0, (wins[1], paper::RED))] {
        for k in 0..to_win {
            let center = vec2(at.x + side * (12.0 + (k as f32 + 0.5) * STEP), middle);
            let (icon, color) =
                if k < usize::from(won) { (Icon::Star, hue.base) } else { (Icon::StarOutline, paper::INK_3) };
            crate::ui::paper::icon(draw, icon, center, STAR, color);
        }
    }
}

/// The holder of the next pieces: slanted, in `hue` with a halftone, around an ink window.
fn holder(draw: &mut Draw, rect: Rect, hue: paper::Hue) {
    draw.push_transform(about(rect.center(), skew_x((-10f32).to_radians())));
    draw.rect(moved(rect, Vec2::splat(5.0))).color(paper::INK);
    draw.rect(rect).color(hue.base);
    halftone_alpha(draw, &rect.corners(), rect.min, 0.3);
    draw.rect(Rect { min: rect.min + 1.5, max: rect.max - 1.5 }).stroke(paper::INK, 3.0);
    draw.rect(Rect { min: rect.min + 10.0, max: rect.max - 10.0 }).color(paper::INK);
    draw.pop_transform();
}

fn draw_lock_meter(draw: &mut Draw, me: &Board, area: Rect) {
    let Some(pair) = me.pair() else {
        return;
    };
    if me.state() != GameState::Playing || me.can_fall() {
        return;
    }

    let used = pair.ground_frames() as f32 / config::GRACE_FRAMES as f32;
    let ratio = (1.0 - used).max(0.0);
    let color = if used > 0.75 { theme::DANGER } else { theme::WARNING };

    draw.rect(Rect::new(area.x(), area.y() + area.h() + 3.0, area.w() * ratio, 4.0)).radius(2.0).color(color);
}

/// Writes a word of the game, as Puyo Puyo Tetris's: rounded, filled with `color`, outlined in ink.
fn shadowed(draw: &mut Draw, fonts: &mut Fonts, text: &str, (x, y): (f32, f32), size: f32, color: Color) {
    let ink = paper::INK.with_alpha(color.a);
    fonts.write(draw, Face::Rounded, text).center(x, y).size(size).color(color).outlined(ink);
}

fn draw_overlay(draw: &mut Draw, fonts: &mut Fonts, overlay: &Overlay, layout: &GameLayout, hud: Hud, elapsed: f32) {
    let (cx, cy) = (layout.win_w / 2.0, layout.win_h / 2.0);
    let line = |draw: &mut Draw, fonts: &mut Fonts, text: &str, y: f32| {
        fonts.write(draw, Face::Rounded, text).center(cx, y).size(30.0).color(Color::WHITE).outlined(paper::INK);
    };
    let scrim = match overlay {
        Overlay::GameOver { .. } | Overlay::Watched(_) => paper::INK.with_alpha(0.55),
        Overlay::OpponentGone => paper::RED.shade.with_alpha(0.55),
        Overlay::Paused | Overlay::QuitMenu | Overlay::Out => paper::INK.with_alpha(0.4),
    };
    let (win, loss, even) = (paper::ACCENT, paper::RED.base, Color::WHITE);

    draw.rect(Rect::new(0.0, 0.0, layout.win_w, layout.win_h)).color(scrim);

    if let (Overlay::GameOver { i_lost, draw: tie }, Some(series)) = (overlay, hud.series()) {
        let (title, color) = match series.over {
            Some((Some(true), _)) => ("Victoire !", win),
            Some((Some(false), _)) => ("Défaite…", loss),
            Some((None, _)) => ("Série annulée", even),
            None if *tie => ("Égalité", even),
            None if *i_lost => ("Manche perdue", loss),
            None => ("Manche gagnée", win),
        };
        let score = format!("{} – {}", series.wins[0], series.wins[1]);
        let forfeited = series.wins.iter().all(|&w| w < config::RANKED_WINS);
        let info = match series.over {
            Some((Some(true), elo)) if forfeited => format!("L'adversaire abandonne. ELO {elo:+}"),
            Some((Some(_), elo)) => format!("ELO {elo:+}"),
            Some((None, _)) => "Le serveur redémarre: ELO inchangé.".to_string(),
            None => "Manche suivante…".to_string(),
        };

        shadowed(draw, fonts, title, (cx, cy - 60.0), 84.0, color);
        shadowed(draw, fonts, &score, (cx, cy + 10.0), 52.0, Color::WHITE);
        line(draw, fonts, &info, cy + 60.0);
        return;
    }

    match overlay {
        Overlay::Watched(winner) => {
            let title = winner.clone().unwrap_or_else(|| "Égalité".to_owned());
            let title = fonts.fit(Face::Rounded, &title, 72.0, layout.win_w - 80.0);
            shadowed(draw, fonts, &title, (cx, cy - 20.0), 72.0, win);
        }
        Overlay::GameOver { i_lost, draw: tie } => {
            // In a duel each board says how it went, as in Puyo Puyo Tetris; the middle keeps the way on.
            if layout.duel && !*tie && !matches!(hud, Hud::Solo { new_best: true, .. }) {
                let (mine, theirs) = if *i_lost {
                    (("Perdu…", loss), ("Gagné !", win))
                } else {
                    (("Gagné !", win), ("Perdu…", loss))
                };
                for (board, (word, color)) in [(layout.mine, mine), (layout.theirs, theirs)] {
                    let at = board.center() - vec2(0.0, board.h() * 0.15);
                    let size = 72.0 * (board.w() / 260.0).min(1.0);
                    shadowed(draw, fonts, word, at.into(), size, color);
                }
                if !matches!(hud, Hud::Online(Role { can_restart: false, .. })) {
                    line(draw, fonts, "R: rejouer", cy + 50.0);
                }
                return;
            }
            let (title, color) = if matches!(hud, Hud::Solo { new_best: true, .. }) {
                ("Nouveau record !", win)
            } else if *tie {
                ("Égalité", even)
            } else if *i_lost {
                ("Perdu…", loss)
            } else {
                ("Gagné !", win)
            };

            shadowed(draw, fonts, title, (cx, cy - 20.0), 96.0, color);
            if !matches!(hud, Hud::Online(Role { can_restart: false, .. })) {
                line(draw, fonts, "R: rejouer", cy + 50.0);
            }
        }
        Overlay::QuitMenu => {
            shadowed(draw, fonts, "Abandonner ?", (cx, cy - 40.0), 84.0, Color::WHITE);
            line(draw, fonts, "Échap: reprendre", cy + 30.0);
        }
        Overlay::Out => {}
        Overlay::OpponentGone => shadowed(draw, fonts, "Adversaire déconnecté", (cx, cy - 20.0), 56.0, loss),
        Overlay::Paused => {
            let blink = 0.4 + (elapsed * 2.0).sin().abs() * 0.6;
            let can_resume = match hud {
                Hud::Online(role) => role.can_pause,
                Hud::Solo { .. } | Hud::Replay => true,
            };
            let hint = if can_resume { "Échap: reprendre" } else { "Seul l'hôte peut reprendre." };

            shadowed(draw, fonts, "Pause", (cx, cy - 40.0), 96.0, Color::WHITE.with_alpha(blink));
            line(draw, fonts, hint, cy + 30.0);
        }
    }
}

#[cfg(debug_assertions)]
fn draw_debug(draw: &mut Draw, fonts: &mut Fonts, session: &GameSession, win_h: f32) {
    let ping = session.net.ping_rtt_ms.map_or_else(|| "--".to_string(), |ms| format!("{ms:.0} ms"));
    let board = |label: &str, b: &Board| {
        format!(
            "{label} state={:?} pid={} pend_garb={} nuis={}",
            b.state(),
            b.piece_id,
            b.pending_garbage,
            b.nuisance_points
        )
    };
    let lines = [
        (
            format!(
                "DEBUG NET: srv tick={} (+{}) {}",
                session.net.server_tick,
                i64::from(session.net.local_tick) - i64::from(session.net.server_tick),
                session.debug.last_server_msg
            ),
            game::DEBUG_NET,
        ),
        (
            format!("RTT ping: {ping} | input->ack: {:.0} ms | {}", session.debug.last_rtt_ms, session.debug.via),
            game::DEBUG_NET,
        ),
        (board("ME ", &session.predicted_board), game::DEBUG_BOARDS),
        (session.rivals.first().map_or_else(String::new, |r| board("OPP", &r.player.board)), game::DEBUG_BOARDS),
    ];

    for (i, (text, color)) in lines.iter().enumerate() {
        fonts
            .write(draw, Face::Text, text)
            .position(10.0, win_h - 30.0 - i as f32 * 25.0)
            .size(theme::size::LABEL)
            .color(*color);
    }
}

/// The buttons out of a game, under its middle: the main one first.
fn exit_rows(view: View, (left, width): (f32, f32)) -> (Rect, Rect) {
    let (w, h) = (320.0, 56.0);
    let x = left + (width - w) / 2.0;
    let top = view.h / 2.0 + 100.0;
    (Rect::new(x, top, w, h), Rect::new(x, top + h + 18.0, w, h))
}

/// Returns whether the way out, then the other button, were clicked.
fn draw_exit_buttons(
    ui: &mut aero::ui::Ui<'_>,
    gui: &mut Gui,
    hud: Hud,
    forfeits: bool,
    span: (f32, f32),
) -> (bool, bool) {
    let (leave, back, has_back) = match hud {
        Hud::Online(Role { series: Some(series), .. }) => {
            let leave = if series.over.is_some() { "Retour au menu" } else { "Abandonner (défaite)" };
            (leave, "", false)
        }
        Hud::Solo { .. } => ("Quitter", "Recommencer", true),
        Hud::Replay => ("Quitter", "Revoir", true),
        Hud::Online(role) if forfeits => ("Abandonner (défaite)", "Salon (défaite)", role.is_host),
        Hud::Online(role) => ("Quitter le salon", "Retour au salon", role.is_host),
    };
    let (first, second) = exit_rows(gui.stage.view(), span);
    // The way on is the main button, as Puyo Puyo Tetris's « Continue »; without one, the way out is.
    let went_back = has_back && crate::ui::paper::button(ui, "game-back", first, back, (true, true));
    let leave_row = if has_back { second } else { first };
    let left = crate::ui::paper::button(ui, "game-leave", leave_row, leave, (!has_back, true));
    (left, went_back)
}

pub fn fall_step(board: &Board) -> f32 {
    (board.fall_progress() * FALL_STEPS_PER_CELL).floor() / FALL_STEPS_PER_CELL
}

#[derive(Clone, Copy)]
struct Piece {
    offset: (f32, f32),
    satellite: (f32, f32),
}

fn blink(time: f32, r: usize, c: usize) -> Mood {
    let phase = ((r * 7 + c * 13) % 17) as f32 / 17.0 * 5.0;
    if (time + phase) % 5.0 < 0.14 {
        Mood::Blinking
    } else {
        Mood::Awake
    }
}

fn draw_well(draw: &mut Draw, area: Rect, board: &Board, danger: bool, time: f32, detail: Detail) {
    let frame = framed(area);
    // A paper rim edged in ink, on a solid ink shadow; it flashes red when the top fills.
    let rim =
        if danger { theme::mix(paper::PAPER, paper::RED.base, 0.5 + 0.5 * (time * 6.0).sin()) } else { paper::PAPER };
    draw.rect(moved(frame, vec2(6.0, 8.0))).color(paper::INK);
    draw.rect(frame).color(paper::INK);
    draw.rect(Rect { min: frame.min + 3.0, max: frame.max - 3.0 }).color(rim);
    draw.rect(Rect { min: area.min - 2.0, max: area.max + 2.0 }).color(paper::INK);

    let cell = config::CELL_SIZE;
    let cols = board.width();
    let rows = board.height() - config::VISIBLE_ROW_OFFSET;

    for c in (1..cols).step_by(2) {
        draw.rect(Rect::new(area.x() + c as f32 * cell, area.y(), cell, area.h())).color(game::WELL_LANE);
    }
    if detail == Detail::Dots {
        return;
    }
    for r in 0..rows {
        for c in 0..cols {
            draw.circle(vec2(area.x() + (c as f32 + 0.5) * cell, area.y() + (r as f32 + 0.5) * cell), 1.6)
                .color(game::WELL_DOT);
        }
    }

    let (cx, cy) = (area.x() + (board.spawn_col() as f32 + 0.5) * cell, area.y() + cell / 2.0);
    let arm = cell * 0.22;
    let alpha = if danger { 0.75 + 0.25 * (time * 6.0).sin() } else { 0.55 };

    for (dx, dy) in [(arm, arm), (arm, -arm)] {
        draw.line(vec2(cx - dx, cy - dy), vec2(cx + dx, cy + dy), 5.0).color(game::DEATH_CROSS.with_alpha(alpha));
    }
}

/// An empty well of the size `rules` give, filling `screen`.
pub fn draw_empty_well(draw: &mut Draw, rules: &Rules, screen: Rect, time: f32) {
    let board = Board::for_match(0, rules);
    let scale = screen.w() / natural_size(&board).0;

    scaled(draw, screen, scale, |draw, area| draw_well(draw, area, &board, false, time, Detail::Full));
}

struct Cell {
    row: usize,
    col: usize,
    puyo: Puyo,
    settled: bool,
}

/// How much of a board is drawn: all of it, or what still shows a few
/// pixels wide.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Detail {
    Full,
    /// Puyos as discs, without shadow or face, and the well without its dots.
    Dots,
}

impl Detail {
    /// The detail of boards drawn `scale` times their size.
    fn at(scale: f32) -> Self {
        if RADIUS * scale < DOTS_BELOW {
            Self::Dots
        } else {
            Self::Full
        }
    }
}

/// `peek` shows the hidden row above the well, faded.
fn draw_board(draw: &mut Draw, board: &Board, area: Rect, piece: Piece, peek: bool, time: f32) {
    draw_board_in(draw, board, area, (piece, peek), time, Detail::Full);
}

fn draw_board_in(draw: &mut Draw, board: &Board, area: Rect, (piece, peek): (Piece, bool), time: f32, detail: Detail) {
    let danger = (HIDDEN..HIDDEN + 3).any(|r| board.cells()[(r, board.spawn_col())].is_some());
    let top = if peek { -(HIDDEN as f32) - 0.5 } else { -0.5 };
    let cells = board_cells(board, area, top, time);
    let bridges = bridges(board, &cells);

    draw_well(draw, area, board, danger, time, detail);
    if detail == Detail::Dots {
        for (puyo, joint) in &bridges {
            sprites::bridge(draw, puyo, *joint, config::CELL_SIZE, Layer::Body);
        }
        for c in &cells {
            sprites::dot(draw, &c.puyo);
        }
        if matches!(board.state(), GameState::Playing | GameState::Paused) {
            draw_piece_dots(draw, board, area, piece);
        }
        return;
    }
    for layer in [Layer::Shadow, Layer::Body] {
        for (puyo, joint) in &bridges {
            sprites::bridge(draw, puyo, *joint, config::CELL_SIZE, layer);
        }
        for c in &cells {
            sprites::layer(draw, &c.puyo, layer);
        }
    }
    for c in &cells {
        sprites::face(draw, &c.puyo);
    }

    if matches!(board.state(), GameState::Playing | GameState::Paused) {
        draw_piece(draw, board, area, piece, peek, top, time);
    }
}

/// The centre of the cell at `(row, col)` of `area`, counted from the top visible row.
fn cell_center(area: Rect, row: f32, col: f32) -> (f32, f32) {
    (area.x() + (col + 0.5) * config::CELL_SIZE, area.y() + (row + 0.5) * config::CELL_SIZE)
}

/// The puyos of the stack in sight above `top`, falling, bouncing or popping.
fn board_cells(board: &Board, area: Rect, top: f32, time: f32) -> Vec<Cell> {
    let falling = match board.phase() {
        Phase::Falling(fall) => Some(fall),
        _ => None,
    };
    let popping = match board.phase() {
        Phase::Popping { frame, cells } => Some((*frame, cells.as_slice())),
        _ => None,
    };

    let mut cells = Vec::new();
    for r in 0..board.height() {
        for c in 0..board.width() {
            let Some(kind) = board.cells()[(r, c)] else {
                continue;
            };

            let mut row = r as f32 - HIDDEN as f32;
            let mut squash = 0.0;
            let mut settled = true;
            let moving = falling.and_then(|fall| {
                fall.cells.iter().find(|f| (usize::from(f.row), usize::from(f.col)) == (r, c)).map(|f| (fall, f))
            });
            if let Some((fall, f)) = moving {
                let height = fall.height(f);
                let bounce = fall.bounce(f);
                row -= height;
                settled = height <= 0.0 && bounce.is_none();
                squash = (bounce.unwrap_or(0.0) * std::f32::consts::PI).sin() * 0.22;
            }
            if row < top {
                continue;
            }

            let mut puyo = Puyo::new(kind, cell_center(area, row, c as f32), RADIUS);
            if row < -0.5 {
                puyo.alpha = HIDDEN_ALPHA;
            }
            puyo.squash = squash;
            puyo.mood = blink(time, r, c);
            if let Some((frame, _)) = popping.filter(|(_, popping)| popping.contains(&(r as u8, c as u8))) {
                pop_look(&mut puyo, frame);
            }
            cells.push(Cell { row: r, col: c, puyo, settled: settled && r >= HIDDEN });
        }
    }
    cells
}

/// The joints between settled neighbours of one colour, nuisance aside.
fn bridges(board: &Board, cells: &[Cell]) -> Vec<(Puyo, Joint)> {
    let width = board.width();
    let mut at = vec![None; board.height() * width];
    for (i, c) in cells.iter().enumerate() {
        at[c.row * width + c.col] = Some(i);
    }

    let mut bridges = Vec::new();
    for a in cells {
        let neighbours = [
            (Joint::Right, (a.col + 1 < width).then(|| a.row * width + a.col + 1)),
            (Joint::Down, (a.row + 1 < board.height()).then(|| (a.row + 1) * width + a.col)),
        ];
        for (joint, index) in neighbours {
            let Some(b) = index.and_then(|i| at[i]).map(|i| &cells[i]) else {
                continue;
            };
            if a.settled && b.settled && a.puyo.kind == b.puyo.kind && a.puyo.kind != PuyoType::Garbage {
                let mut puyo = a.puyo;
                puyo.alpha = a.puyo.alpha.min(b.puyo.alpha);
                puyo.flash = a.puyo.flash.max(b.puyo.flash);
                bridges.push((puyo, joint));
            }
        }
    }
    bridges
}

/// The falling pair, as discs.
fn draw_piece_dots(draw: &mut Draw, board: &Board, area: Rect, piece: Piece) {
    let Some(active) = board.piece() else { return };
    let axis_r = active.row as f32 - HIDDEN as f32 + piece.offset.0;
    let axis_c = active.col as f32 + piece.offset.1;
    let (sr, sc) = piece.satellite;
    for (row, col, kind) in [(axis_r + sr, axis_c + sc, active.sat_type), (axis_r, axis_c, active.axis_type)] {
        if row >= -0.5 {
            sprites::dot(draw, &Puyo::new(kind, cell_center(area, row, col), RADIUS));
        }
    }
}

/// The falling pair and where it would land.
fn draw_piece(draw: &mut Draw, board: &Board, area: Rect, piece: Piece, peek: bool, top: f32, time: f32) {
    if let Some(ghost) = board.ghost_piece() {
        for ((r, c), kind) in ghost.puyos() {
            if (!peek && r < HIDDEN as i32) || board.cells()[(r as usize, c as usize)].is_some() {
                continue;
            }
            let at = cell_center(area, r as f32 - HIDDEN as f32, c as f32 + piece.offset.1);
            draw.circle(vec2(at.0, at.1), RADIUS * 0.32).color(game::puyo(kind).with_alpha(0.6));
        }
    }

    let Some(active) = board.piece() else {
        return;
    };
    let axis_r = active.row as f32 - HIDDEN as f32 + piece.offset.0;
    let axis_c = active.col as f32 + piece.offset.1;
    let (sr, sc) = piece.satellite;
    let parts = [(axis_r + sr, axis_c + sc, active.sat_type, false), (axis_r, axis_c, active.axis_type, true)];
    let pulse = 0.35 + 0.25 * (time * 5.0).sin();

    for (row, col, kind, axis) in parts {
        if row < top {
            continue;
        }

        let at = cell_center(area, row, col);
        let mut puyo = Puyo::new(kind, at, RADIUS);
        if row < -0.5 {
            puyo.alpha = HIDDEN_ALPHA;
        }
        puyo.mood = blink(time, 0, usize::from(axis));

        sprites::single(draw, &puyo);
        if axis {
            draw.circle(vec2(at.0, at.1), RADIUS + 1.0).stroke(Color::WHITE.with_alpha(pulse), 2.5);
        }
    }
}

fn pop_look(puyo: &mut Puyo, frame: u32) {
    const FADE: u32 = 8;
    let fade_from = config::POP_FRAMES.saturating_sub(FADE);

    puyo.mood = Mood::Popping;
    if frame >= fade_from {
        let t = (frame - fade_from) as f32 / FADE as f32;
        puyo.alpha = 1.0 - t;
        puyo.radius *= 1.0 + t * 0.3;
        puyo.flash = 0.6;
    } else if (frame / 4).is_multiple_of(2) {
        puyo.flash = 0.55;
    }
}

/// Draws the help's demonstration fitted in `area`: one board, or the two of a match under their names, each piece
/// turning smoothly under its chain counter. Returns where it is drawn.
pub fn draw_demo(draw: &mut Draw, fonts: &mut Fonts, demo: &crate::demo::Demo, area: Rect, time: f32) -> Rect {
    // Room around a well for its rim and the rim's shadow.
    let pad = FRAME_PAD + 8.0;
    let names = demo.players();
    let rival = demo.rival.as_ref().map(|r| (&r.board, &r.turn, r.chain));
    let players: Vec<_> = std::iter::once((&demo.board, &demo.turn, demo.chain)).chain(rival).collect();
    let count = players.len() as f32;
    let name_h = if names.is_some() { 40.0 } else { 0.0 };
    let step = BOARD_W + 2.0 * pad + DUEL_GAP;
    let natural = vec2(count * step - DUEL_GAP, BOARD_H + 2.0 * pad + name_h);
    let scale = (area.w() / natural.x).min(area.h() / natural.y);
    let size = natural * scale;
    let screen = Rect::new(area.center().x - size.x / 2.0, area.center().y - size.y / 2.0, size.x, size.y);

    scaled(draw, screen, scale, |draw, local| {
        for (i, (board, turn, chain)) in players.into_iter().enumerate() {
            let well = Rect::new(local.x() + pad + i as f32 * step, local.y() + name_h + pad, BOARD_W, BOARD_H);
            if let Some(names) = names {
                let x = well.center().x;
                fonts.write(draw, Face::Rounded, names[i]).center(x, local.y() + 14.0).size(28.0).color(paper::INK);
            }
            let piece = Piece { offset: (fall_step(board), 0.0), satellite: turn.satellite() };
            draw_board(draw, board, well, piece, false, time);
            draw_chain_anim(draw, fonts, chain, well);
        }
    });
    screen
}

fn draw_chain_anim(draw: &mut Draw, fonts: &mut Fonts, chain_display: Option<(u32, f32)>, board: Rect) {
    let Some((count, t)) = chain_display else {
        return;
    };

    let alpha = (t / 0.5).min(1.0_f32);
    let pop = ((t - 1.75).max(0.0) / 0.25).min(1.0);
    let size = theme::size::TITLE * (1.0 + pop * 0.5);
    let cx = board.x() + board.w() / 2.0;
    let cy = board.y() + board.h() * 0.32 - (2.0 - t).max(0.0) * 14.0;

    let text = if count > 1 { format!("{count} chaînes !") } else { format!("{count} chaîne !") };
    shadowed(draw, fonts, &text, (cx, cy), size, game::chain(count).with_alpha(alpha));
}
