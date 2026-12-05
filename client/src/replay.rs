use aero::geom::Color;
use aero::input::KeyCode;
use aero::math::{vec2, Affine2, Vec2};
use aero::ui::{Role, Ui};
use aero::widgets::control;
use shared::api::Uuid;
use shared::config::CLIENT_SIM_DT;
use shared::{Board, Playback, Replay};

use crate::draw::{self, Hud};
use crate::http::{self, Answer, Done, Request};
use crate::logic;
use crate::nav::{Nav, Transition};
use crate::state::{GameSession, Player, Rival, Room, Screen, State};
use crate::theme::paper;
use crate::tick::Tick;
use crate::ui::paper::{hint_caps, icon};
use crate::ui::widgets::sounds;
use crate::ui::{Face, Gui, Hint, Icon, Rect, Status, Typeset, View};

const MAX_REPLAY_SIZE: usize = 64 << 20;
const SPEEDS: [f32; 3] = [1.0, 2.0, 4.0];
const MAX_STEPS_PER_FRAME: u32 = 40;

/// A replay on its way from the server, and whose board to show large.
pub struct Loading {
    slot: Request,
    focus: u8,
}

/// Once a game is saved, the choice of keeping its replay.
pub struct KeepOffer {
    id: Uuid,
    game: u32,
    slot: Option<Done>,
    status: Status,
    kept: bool,
}

impl KeepOffer {
    pub const fn new(id: Uuid, game: u32) -> Self {
        Self { id, game, slot: None, status: Status::Empty, kept: false }
    }

    pub const fn is_for(&self, game: u32) -> bool {
        self.game == game
    }
}

fn favorite_url(match_id: impl std::fmt::Display) -> String {
    http::api_url(&format!("matches/{match_id}/favorite"))
}

/// Asks the server to keep the replay of a match, or to let it go.
pub fn set_favorite(match_id: impl std::fmt::Display, on: bool, token: String) -> Done {
    let request = if on {
        http::post_empty(favorite_url(match_id), Some(token))
    } else {
        http::delete(favorite_url(match_id), Some(token))
    };
    request.done()
}

fn keep_button(view: View) -> Rect {
    Rect::new(view.w - 236.0, 56.0, 220.0, 44.0)
}

/// The answer to keeping the replay; the click is in [`show_keep`].
pub fn update_keep(state: &mut State) {
    let Some(offer) = state.room.as_mut().and_then(|r| r.keep.as_mut()) else {
        return;
    };
    match http::take(&mut offer.slot) {
        Some(Ok(())) => offer.kept = true,
        Some(Err(e)) => offer.status = Status::error(e),
        None => {}
    }
}

/// The button that keeps a finished game's replay.
pub fn show_keep(ui: &mut aero::ui::Ui<'_>, gui: &mut Gui, state: &mut State) {
    let finished = state.room.as_ref().is_some_and(Room::finished);
    let State { room, auth, .. } = state;
    let Some(offer) = room.as_mut().and_then(|r| r.keep.as_mut()) else {
        return;
    };
    let Some(auth) = auth.as_ref().filter(|_| finished) else {
        return;
    };

    let rect = keep_button(gui.stage.view());
    let label = if offer.kept { "Replay gardé" } else { "Garder le replay" };
    let enabled = !offer.kept && offer.slot.is_none();

    // As Puyo Puyo Tetris's « Save Replay », beside the game's end.
    if crate::ui::paper::panel_button(ui, "keep replay", rect, label, (false, enabled)) {
        offer.status = Status::Empty;
        offer.slot = Some(set_favorite(offer.id, true, auth.token.clone()));
    }
    if let Some((msg, color)) = offer.status.shown_on_paper() {
        ui.cx.fonts.write(ui.draw, Face::Text, msg).right(rect.right(), rect.bottom() + 16.0).size(15.0).color(color);
    }
}

/// A finished game played again, as a spectator sees it.
pub struct ReplayViewer {
    pub session: GameSession,
    start: Playback,
    playback: Playback,
    paused: bool,
    speed: usize,
    /// Time not played yet, in seconds of the game.
    behind: f32,
}

impl ReplayViewer {
    pub fn new(replay: Replay, focus: u8) -> Self {
        let start = replay.play();
        let mut viewer = Self {
            session: GameSession::new(0, Vec::new()),
            playback: start.clone(),
            start,
            paused: false,
            speed: 0,
            behind: 0.0,
        };
        viewer.watch(focus);

        viewer
    }

    /// Shows `focus`'s board large and the others beside it.
    fn watch(&mut self, focus: u8) {
        let players = &self.playback.replay().players;
        let focus = focus.clamp(1, u8::try_from(players.len()).unwrap_or(u8::MAX).max(1));
        let mut session = GameSession::new(0, players.iter().map(|p| p.name.clone()).collect());
        session.large.slot = focus;
        session.large.team = players.get(usize::from(focus) - 1).map_or(0, |p| p.team);

        for (i, player) in players.iter().enumerate() {
            let slot = u8::try_from(i + 1).unwrap_or(u8::MAX);
            if slot != focus {
                session.add_rival(Rival::new(Player::new(slot, player.team, Board::new(0, &shared::Rules::default()))));
            }
        }

        self.session = session;
        self.show();
    }

    fn show(&mut self) {
        let boards = self.playback.boards();
        let focus = usize::from(self.session.large.slot) - 1;

        if let Some(board) = boards.get(focus) {
            self.session.predicted_board = board.clone();
            self.session.large.board = board.clone();
        }
        for rival in &mut self.session.rivals {
            if let Some(board) = boards.get(usize::from(rival.player.slot) - 1) {
                rival.player.board = board.clone();
            }
        }
    }

    fn advance(&mut self) {
        let events = self.playback.step();
        self.show();
        if events.get(usize::from(self.session.large.slot) - 1).is_some_and(|e| e.locked) {
            crate::audio::play_lock();
        }
        logic::announce_events(&mut self.session);
    }

    pub fn restart(&mut self) {
        self.playback = self.start.clone();
        let focus = self.session.large.slot;
        self.watch(focus);
        self.paused = false;
    }

    /// Shows the next player's board large.
    fn next_player(&mut self) {
        let players = u8::try_from(self.playback.replay().players.len()).unwrap_or(u8::MAX);
        let next = self.session.large.slot % players.max(1) + 1;
        let (paused, speed) = (self.paused, self.speed);
        self.watch(next);
        (self.paused, self.speed) = (paused, speed);
    }

    fn over(&self) -> bool {
        self.playback.done()
    }

    pub fn step(&mut self, dt: f32) {
        if !self.paused && !self.over() {
            self.behind += dt * SPEEDS[self.speed];
            let mut steps = 0;
            while self.behind >= CLIENT_SIM_DT && steps < MAX_STEPS_PER_FRAME && !self.over() {
                self.behind -= CLIENT_SIM_DT;
                self.advance();
                steps += 1;
            }
            if steps == MAX_STEPS_PER_FRAME {
                self.behind = 0.0;
            }
        }
        logic::animate(&mut self.session, dt);
    }

    /// The time played and the game's length, as `m:ss / m:ss`.
    fn clock(&self) -> String {
        let secs = |ticks: u32| ticks / shared::config::SERVER_TICK_HZ as u32;
        let (now, total) = (secs(self.playback.tick()), secs(self.playback.replay().ticks));
        format!("{}:{:02} / {}:{:02}", now / 60, now % 60, total / 60, total % 60)
    }
}

/// Asks the server for a match's replay, to show `focus`'s board large.
pub fn open(state: &mut State, match_id: impl std::fmt::Display, focus: u8) {
    let url = http::api_url(&format!("matches/{match_id}/replay"));
    state.replay_loading = Some(Loading { slot: http::get(url, None), focus });
}

/// Opens the replay once it has come, over the history it was asked from.
/// An error stays there. A player who left it no longer wants the replay.
pub fn poll(state: &mut State, nav: &mut Nav) {
    let Some(loading) = state.replay_loading.as_mut() else {
        return;
    };
    let Some(result) = loading.slot.poll() else {
        return;
    };
    let Some(Loading { focus, .. }) = state.replay_loading.take() else {
        return;
    };
    let replay = match result {
        Ok(resp) if resp.ok => shared::decode_bounded::<Replay>(&resp.bytes, MAX_REPLAY_SIZE),
        _ => None,
    };
    match (replay, nav.current_mut().history_mut()) {
        (Some(replay), Some(_)) => {
            let viewer = Box::new(ReplayViewer::new(replay, focus));
            nav.apply(Transition::Push(Screen::Replay(viewer)));
        }
        (None, Some(core)) => core.replay_status = Status::error("Impossible de charger ce replay."),
        (_, None) => {}
    }
}

/// The keys, and the replay's time; the clicks are in [`show`].
pub fn update(tick: &Tick, viewer: &mut ReplayViewer) -> Transition {
    if tick.pressed(KeyCode::KeyR) {
        viewer.restart();
    } else if tick.pressed(KeyCode::Space) {
        viewer.paused = !viewer.paused;
    } else if tick.pressed(KeyCode::ArrowRight) {
        viewer.speed = (viewer.speed + 1) % SPEEDS.len();
    } else if tick.pressed(KeyCode::Tab) {
        viewer.next_player();
    }
    if tick.back() {
        return Transition::Pop;
    }
    viewer.step(tick.dt);
    Transition::Stay
}

/// What the bar asks for.
#[derive(Clone, Copy)]
enum Ask {
    Toggle,
    Faster,
    NextPlayer,
    Restart,
    Quit,
}

/// Shows the replay: the game, and under it the bar with the play button, the time and the keys.
pub fn show(ui: &mut Ui<'_>, gui: &mut Gui, viewer: &mut ReplayViewer) -> Transition {
    let clicks = draw::draw_game(ui, &viewer.session, gui, Hud::Replay);
    let ask = bar(ui, gui.stage.view(), viewer);
    if viewer.over() {
        if clicks.leave {
            return Transition::Pop;
        }
        if clicks.back {
            viewer.restart();
        }
    }
    match ask {
        Some(Ask::Toggle) => viewer.paused = !viewer.paused,
        Some(Ask::Faster) => viewer.speed = (viewer.speed + 1) % SPEEDS.len(),
        Some(Ask::NextPlayer) => viewer.next_player(),
        Some(Ask::Restart) => viewer.restart(),
        Some(Ask::Quit) => return Transition::Pop,
        None => {}
    }
    Transition::Stay
}

/// Draws the ink bar across the bottom of the window: how far the replay has come along its top, play or pause, the
/// time, and the keys.
/// Returns what was clicked.
fn bar(ui: &mut Ui<'_>, view: View, viewer: &ReplayViewer) -> Option<Ask> {
    let scale = draw::replay_scale(view);
    let size = vec2(view.w, view.h) / scale;
    let band = Rect::new(0.0, size.y - draw::REPLAY_BAR, size.x, draw::REPLAY_BAR);
    let middle = band.center().y;
    ui.draw.push_transform(Affine2::from_scale(Vec2::splat(scale)));
    ui.draw.rect(band).color(paper::INK);

    let mut ask = None;
    let play = Rect::new(18.0, middle - 16.0, 32.0, 32.0);
    let (glyph, what) = if viewer.paused { (Icon::Play, "Lecture") } else { (Icon::Pause, "Pause") };
    let (response, visual) = control(ui, "play", play, true, Role::Button, what);
    if sounds(response).clicked {
        ask = Some(Ask::Toggle);
    }
    let white = Color::WHITE.with_alpha(0.8 + 0.2 * visual.hover);
    icon(ui.draw, glyph, play.center(), 30.0, white);

    let clock = viewer.clock();
    let fonts = &mut ui.cx.fonts;
    fonts.write(ui.draw, Face::Rounded, &clock).left(play.right() + 14.0, middle).size(18.0).color(Color::WHITE);
    // How far the replay has come, along the band's top edge as in a video player.
    let total = viewer.playback.replay().ticks.max(1);
    let done = (viewer.playback.tick() as f32 / total as f32).clamp(0.0, 1.0);
    ui.draw.rect(Rect::new(0.0, band.y(), band.w() * done, 4.0)).color(paper::ACCENT);

    let speed = format!("Vitesse x{}", SPEEDS[viewer.speed]);
    let mut hints = vec![
        (Hint { key: "Espace", label: what, square: false }, Ask::Toggle),
        (Hint { key: "Droite", label: &speed, square: false }, Ask::Faster),
    ];
    if viewer.playback.replay().players.len() > 1 {
        hints.push((Hint { key: "Tab", label: "Joueur suivant", square: false }, Ask::NextPlayer));
    }
    hints.push((Hint { key: "R", label: "Recommencer", square: true }, Ask::Restart));
    hints.push((Hint { key: "Échap", label: "Quitter", square: false }, Ask::Quit));
    let caps: Vec<_> = hints.iter().map(|(hint, _)| *hint).collect();
    if let Some(i) = hint_caps(ui, (size.x - 20.0, middle), &caps) {
        ask = Some(hints[i].1);
    }
    ui.draw.pop_transform();
    ask
}
