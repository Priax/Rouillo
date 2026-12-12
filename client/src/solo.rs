use shared::api::{Auth, Score, SoloBest};
use shared::cpu::{Cpu, Difficulty, Style};
use shared::{config, Board, GameState, IncomingGarbage, RoomSetting, RoomSettings, Targeting};

use crate::draw::Hud;
use crate::nav::Transition;
use crate::state::{GameSession, Input, Player, Rival, Screen, State};
use crate::tick::Tick;
use crate::ui::{self, Gui};
use crate::{board_size, http, logic, rooms};

pub mod foes;
mod setup;

pub use setup::{show as show_setup, update as update_setup};

/// The most CPUs a solo game takes on: each one thinks on this device.
pub const MAX_OPPONENTS: usize = 3;

/// What lasts between solo games: the settings and the best score.
pub struct Solo {
    pub settings: SoloSettings,
    /// The board size view is open over the settings.
    pub sizing: bool,
    /// A guest's best lives on the device, an account's on the server.
    pub best: u32,
    pub best_slot: Option<crate::http::Json<SoloBest>>,
    /// The portrait under the cursor on the opponents' screen.
    pub cursor: usize,
    /// The opponents when their screen opened, which cancelling brings back.
    pub opponents_before: Vec<(Difficulty, Style)>,
    /// The settings' row with the band.
    pub row: usize,
    /// The portrait under the cursor while the pilot's character is picked on the grid.
    pub picking: Option<usize>,
}

impl Solo {
    pub fn new() -> Self {
        Self {
            settings: SoloSettings::default(),
            sizing: false,
            best: crate::state::load_best_score(),
            best_slot: None,
            cursor: foes::START,
            opponents_before: Vec::new(),
            row: 0,
            picking: None,
        }
    }
}

#[derive(Clone, Default)]
pub struct SoloSettings {
    /// A CPU playing the player's board, for a game between CPUs.
    pilot: Option<Difficulty>,
    pilot_style: Style,
    opponents: Vec<(Difficulty, Style)>,
    room: RoomSettings,
}

const PILOT_ROW: usize = 0;
const PILOT_STYLE_ROW: usize = 1;
const SIZE_ROW: usize = 2;
const LEVEL_ROW: usize = 3;
const COLORS_ROW: usize = 4;

/// Who plays the player's board: the player, or a CPU of each difficulty.
fn pilot_options() -> Vec<Option<Difficulty>> {
    std::iter::once(None).chain(Difficulty::ALL.map(Some)).collect()
}

fn pilot_name(pilot: Option<Difficulty>) -> String {
    pilot.map_or_else(|| "Joueur".to_owned(), |d| format!("IA {}", d.label()))
}

impl SoloSettings {
    fn label(i: usize) -> &'static str {
        match i {
            PILOT_ROW => "Vous",
            PILOT_STYLE_ROW => "Personnage",
            SIZE_ROW => "Taille",
            LEVEL_ROW => rooms::setting_label(RoomSetting::StartingLevel),
            _ => rooms::setting_label(RoomSetting::Colors),
        }
    }

    fn value(&self, i: usize) -> String {
        match i {
            PILOT_ROW => pilot_name(self.pilot),
            PILOT_STYLE_ROW if self.pilot.is_none() => "-".to_owned(),
            PILOT_STYLE_ROW => self.pilot_style.character().to_owned(),
            SIZE_ROW => board_size::label(&self.room.rules),
            LEVEL_ROW => rooms::setting_value(&self.room, RoomSetting::StartingLevel),
            _ => rooms::setting_value(&self.room, RoomSetting::Colors),
        }
    }

    fn adjust(&mut self, i: usize, dir: i32) {
        match i {
            PILOT_ROW => {
                self.pilot = ui::cycle(&pilot_options(), self.pilot, dir);
            }
            PILOT_STYLE_ROW if self.pilot.is_some() => self.pilot_style = ui::cycle(&Style::ALL, self.pilot_style, dir),
            PILOT_STYLE_ROW | SIZE_ROW => {}
            LEVEL_ROW => self.room.adjust(RoomSetting::StartingLevel, dir),
            _ => self.room.adjust(RoomSetting::Colors, dir),
        }
    }

    /// Steps the difficulty of opponent `i` (`part` 0) or its character.
    fn adjust_opponent(&mut self, i: usize, part: usize, dir: i32) {
        let Some((difficulty, style)) = self.opponents.get_mut(i) else {
            return;
        };
        if part == 0 {
            *difficulty = ui::cycle(&Difficulty::ALL, *difficulty, dir);
        } else {
            *style = ui::cycle(&Style::ALL, *style, dir);
        }
    }

    /// Adds an opponent of `style`, at the normal difficulty, unless there are already the most.
    fn add_opponent(&mut self, style: Style) {
        if self.opponents.len() < MAX_OPPONENTS {
            self.opponents.push((Difficulty::Normal, style));
        }
    }

    /// Whether a score here may be a record: the player alone on the
    /// standard board.
    fn counts_for_best(&self) -> bool {
        self.pilot.is_none() && self.opponents.is_empty() && board_size::is_standard(&self.room.rules)
    }
}

pub struct SoloGame {
    pub session: GameSession,
    settings: SoloSettings,
    pilot: Option<Cpu>,
    /// One per rival, in the same order.
    cpus: Vec<Cpu>,
    /// Where each board's nuisance goes: 0 is the player's, `i + 1` rival `i`'s.
    targets: Vec<Option<usize>>,
    random_until: Vec<u32>,
    new_best: bool,
}

impl SoloGame {
    pub fn new(settings: SoloSettings) -> Self {
        Self::with_seed(settings, rand::random())
    }

    fn with_seed(settings: SoloSettings, seed: u64) -> Self {
        let board = Board::for_match(seed, &settings.room.rules);
        let mine = settings.pilot.map_or_else(String::new, |d| shared::cpu::name(d, settings.pilot_style));
        let names = std::iter::once(mine).chain(settings.opponents.iter().map(|&(d, s)| shared::cpu::name(d, s)));
        let mut session = GameSession::new(1, names.collect());
        session.predicted_board = board.clone();
        session.local = true;

        let mut cpus = Vec::new();
        for (i, &(difficulty, style)) in settings.opponents.iter().enumerate() {
            cpus.push(Cpu::new(difficulty, style, seed.wrapping_add(i as u64)));
            let seat = i as u8 + 1;
            let (slot, team) = (seat + 1, shared::own_team(seat));
            session.add_rival(Rival::new(Player::new(slot, team, board.clone())));
        }

        let pilot = settings
            .pilot
            .map(|difficulty| Cpu::new(difficulty, settings.pilot_style, seed.wrapping_add(MAX_OPPONENTS as u64)));
        let boards = cpus.len() + 1;

        Self {
            session,
            settings,
            pilot,
            cpus,
            targets: vec![None; boards],
            random_until: vec![0; boards],
            new_best: false,
        }
    }

    pub fn hud(&self, best: u32) -> Hud {
        Hud::Solo {
            records: self.settings.counts_for_best(),
            best,
            new_best: self.new_best,
            watching: self.pilot.is_some(),
        }
    }

    /// Whether the game is over: one side is left, or the player alone is out.
    fn over(&self) -> bool {
        self.session.decided()
    }

    /// Out of a game the CPUs play on.
    fn knocked_out(&self) -> bool {
        self.session.eliminated()
    }

    /// Whether nothing is being played: the game is over or paused.
    pub fn idle(&self) -> bool {
        self.over() || self.paused()
    }

    fn paused(&self) -> bool {
        self.session.predicted_board.state() == GameState::Paused
    }

    fn set_paused(&mut self, paused: bool) {
        self.session.predicted_board.set_paused(paused);
        for rival in &mut self.session.rivals {
            rival.player.board.set_paused(paused);
        }
    }

    fn step(&mut self, dt: f32) {
        for _ in 0..logic::take_steps(&mut self.session, dt) {
            self.advance();
            if self.over() {
                break;
            }
        }
    }

    fn board(&self, i: usize) -> &Board {
        i.checked_sub(1).map_or(&self.session.predicted_board, |r| &self.session.rivals[r].player.board)
    }

    /// Picks where each board's nuisance goes: the player by the way they
    /// chose, every CPU by chance.
    fn aim(&mut self) {
        let alive: Vec<usize> =
            (0..self.targets.len()).filter(|&i| self.board(i).state() != GameState::GameOver).collect();
        let now = self.session.net.local_tick;

        for i in 0..self.targets.len() {
            let opponents: Vec<usize> = alive.iter().copied().filter(|&o| o != i).collect();
            if !alive.contains(&i) || opponents.is_empty() {
                self.targets[i] = None;
                continue;
            }

            let targeting = match self.session.targeting {
                Targeting::Manual(slot) => Targeting::Manual(slot.saturating_sub(1)),
                t => t,
            };
            let targeting = if i == 0 && self.pilot.is_none() { targeting } else { Targeting::Random };
            let aimed = targeting.aim(i, &opponents, &self.targets, |o| self.board(o).danger());
            let kept = self.targets[i].filter(|t| opponents.contains(t) && now < self.random_until[i]);
            self.targets[i] = Some(aimed.or(kept).unwrap_or_else(|| {
                self.random_until[i] = now + config::RANDOM_TARGET_TICKS;
                opponents[rand::random_range(0..opponents.len())]
            }));
        }

        let slot = |t: Option<usize>| t.map(|t| t as u8 + 1);
        self.session.large.target = slot(self.targets[0]);
        for (i, rival) in self.session.rivals.iter_mut().enumerate() {
            rival.player.target = slot(self.targets[i + 1]);
        }
    }

    fn advance(&mut self) {
        if let Some(pilot) = &mut self.pilot {
            let threat = self.session.my_nuisance();
            if let Some(kind) = pilot.input(&self.session.predicted_board, threat) {
                self.session.predicted_board.apply_input(kind);
            }
        }

        let mut sent = vec![logic::advance_one(&mut self.session)];
        let now = self.session.net.local_tick;
        self.session.large.incoming.retain(|g| g.at > now);
        for (cpu, rival) in self.cpus.iter_mut().zip(&mut self.session.rivals) {
            let landed: u32 = rival.player.incoming.iter().filter(|g| g.at <= now).map(|g| g.amount).sum();
            rival.player.incoming.retain(|g| g.at > now);
            let input = cpu.input(&rival.player.board, rival.nuisance() + landed);
            sent.push(rival.player.board.step(input, landed).sent);
        }
        self.aim();

        let at = now + config::GARBAGE_TRAVEL_TICKS;
        for (from, amount) in sent.into_iter().enumerate().filter(|&(_, amount)| amount > 0) {
            let garbage = IncomingGarbage { at, amount };
            match self.targets[from] {
                Some(0) => {
                    self.session.large.incoming.push(garbage);
                    crate::audio::play_garbage();
                }
                Some(to) => self.session.rivals[to - 1].player.incoming.push(garbage),
                None => {}
            }
        }
    }
}

/// Opens the solo settings, alone on the board.
pub fn enter(state: &mut State) -> Transition {
    state.solo.settings.opponents.clear();
    Transition::To(Screen::SoloSetup)
}

/// Sends a score to the account, which keeps its best. At sign-in this is the
/// device's best, so a guest's record follows them into their account.
fn send_best(solo: &mut Solo, auth: Option<&Auth>, score: u32) {
    let Some(auth) = auth else { return };

    let body = Score { score: i32::try_from(score).unwrap_or(i32::MAX) };
    solo.best_slot = Some(http::post_json(http::api_url("me/solo-best"), &body, Some(auth.token.clone())).json());
}

pub fn signed_in(state: &mut State) {
    send_best(&mut state.solo, state.auth.as_ref(), crate::state::load_best_score());
}

pub fn poll_best(solo: &mut Solo, signed_in: bool) {
    let Some(result) = http::take(&mut solo.best_slot) else {
        return;
    };
    if !signed_in {
        return;
    }

    match result {
        Ok(best) => {
            solo.best = solo.best.max(u32::try_from(best.solo_best).unwrap_or(0));
            crate::state::clear_best_score();
        }
        // Kept on the device until the next sign-in sends it again.
        Err(_) => crate::state::save_best_score(solo.best),
    }
}

pub fn update_game(tick: &Tick, state: &mut State, game: &mut SoloGame) -> Transition {
    let signed_in = state.auth.is_some();
    let mut record = None;
    let State { solo, settings, input: Input { controls, .. }, .. } = state;
    let input = controls.frame;
    let best = &mut solo.best;

    if game.knocked_out() && input.pause {
        return Transition::To(Screen::SoloSetup);
    }
    if !game.over() && input.pause {
        game.set_paused(!game.paused());
    }
    let (over, paused) = (game.over(), game.paused());
    let dt = tick.dt;

    if over && input.restart {
        *game = SoloGame::new(game.settings.clone());
        return Transition::Stay;
    }

    if over || paused {
        logic::hold(&mut game.session);
    } else {
        if game.pilot.is_none() && !game.knocked_out() {
            logic::choose_target(&input, None, &mut game.session);
            logic::read_controls(&input, &mut game.session, *settings, None, dt);
        }
        game.step(dt);
        let score = game.session.predicted_board.score;
        if game.over() && game.settings.counts_for_best() && score > *best {
            *best = score;
            game.new_best = true;
            if signed_in {
                record = Some(score);
            } else {
                crate::state::save_best_score(score);
            }
        }
    }
    logic::animate(&mut game.session, dt);
    if let Some(score) = record {
        send_best(&mut state.solo, state.auth.as_ref(), score);
    }

    Transition::Stay
}

/// Draws the game and answers its clicks: leaving, playing again, aiming.
pub fn show_game(ui: &mut aero::ui::Ui<'_>, gui: &mut Gui, state: &State, game: &mut SoloGame) -> Transition {
    let clicks = crate::draw::draw_game(ui, &game.session, gui, game.hud(state.solo.best));
    if (game.knocked_out() || game.idle()) && clicks.leave {
        return Transition::To(Screen::SoloSetup);
    }
    if game.idle() && clicks.back {
        *game = SoloGame::new(game.settings.clone());
    } else if !game.idle() && game.pilot.is_none() && !game.knocked_out() {
        logic::choose_target(&crate::controls::Frame::default(), clicks.click, &mut game.session);
    }
    Transition::Stay
}

fn start(state: &State) -> Transition {
    Transition::To(Screen::Solo(Box::new(SoloGame::new(state.solo.settings.clone()))))
}

fn apply_size(state: &mut State, action: Option<board_size::Action>) {
    match action {
        Some(board_size::Action::Close) => state.solo.sizing = false,
        Some(board_size::Action::Adjust(steps)) => {
            for (setting, dir) in steps {
                state.solo.settings.room.adjust(setting, dir);
            }
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(opponent: Option<Difficulty>, seed: u64) -> SoloGame {
        let settings = SoloSettings {
            opponents: opponent.map(|d| (d, Style::Balanced)).into_iter().collect(),
            ..SoloSettings::default()
        };
        SoloGame::with_seed(settings, seed)
    }

    fn against(opponents: &[(Difficulty, Style)], pilot: Option<Difficulty>, seed: u64) -> SoloGame {
        let settings = SoloSettings { pilot, opponents: opponents.to_vec(), ..SoloSettings::default() };
        SoloGame::with_seed(settings, seed)
    }

    #[test]
    fn both_players_are_dealt_the_same_pairs() {
        let game = game(Some(Difficulty::Easy), 9);
        let (me, cpu) = (&game.session.predicted_board, &game.session.rivals[0].player.board);
        assert_eq!(me.piece(), cpu.piece());
        assert_eq!(me.next_types, cpu.next_types);
        assert_eq!(me.next_next_types, cpu.next_next_types);
    }

    #[test]
    fn the_cpu_attacks_and_its_nuisance_lands_after_the_trip() {
        let mut game = against(&[(Difficulty::Hard, Style::Balanced)], Some(Difficulty::Easy), 2);
        let mut expected = None;
        for _ in 0..3 * 60 * 60 {
            game.advance();
            let now = game.session.net.local_tick;
            if let Some(g) = game.session.large.incoming.first().copied() {
                if expected.is_none() {
                    assert_eq!(g.at, now + config::GARBAGE_TRAVEL_TICKS);
                    let before = game.session.my_nuisance();
                    expected = Some((g.at, before));
                }
            }
            if let Some((at, shown)) = expected {
                if now == at {
                    assert!(game.session.large.incoming.iter().all(|g| g.at > now), "landed twice");
                    assert!(game.session.predicted_board.pending_garbage > 0, "never landed");
                    assert!(shown > 0, "the attack in flight was not shown");
                    return;
                }
            }
        }
        panic!("the CPU never sent anything");
    }

    #[test]
    fn nuisance_sent_by_the_player_reaches_the_cpu() {
        let mut game = game(Some(Difficulty::Easy), 4);
        let now = game.session.net.local_tick;
        game.session.rivals[0].player.incoming.push(IncomingGarbage { at: now + 3, amount: 7 });
        assert_eq!(game.session.rivals[0].nuisance(), 7);
        for _ in 0..3 {
            game.advance();
        }
        let cpu = &game.session.rivals[0];
        assert!(cpu.player.incoming.is_empty());
        assert_eq!(cpu.player.board.pending_garbage, 7);
        assert_eq!(cpu.nuisance(), 7, "counted twice or lost on landing");
    }

    #[test]
    fn a_game_without_opponent_only_moves_the_player() {
        let mut game = game(None, 4);
        assert!(game.session.rivals.is_empty());
        for _ in 0..600 {
            game.advance();
        }
        assert_eq!(game.session.net.local_tick, 600);
        assert!(game.session.large.incoming.is_empty());
    }

    #[test]
    fn a_topped_out_cpu_ends_the_game() {
        let mut versus = game(Some(Difficulty::Easy), 1);
        assert!(!versus.over());
        versus.session.rivals[0].player.board.lose();
        assert!(versus.over());
    }

    #[test]
    fn pausing_stops_both_boards() {
        let mut game = game(Some(Difficulty::Normal), 6);
        game.set_paused(true);
        let (me, cpu) = (game.session.predicted_board.state_hash(), game.session.rivals[0].player.board.state_hash());
        for _ in 0..120 {
            game.advance();
        }
        assert_eq!(game.session.predicted_board.state_hash(), me);
        assert_eq!(game.session.rivals[0].player.board.state_hash(), cpu);
        game.set_paused(false);
        game.advance();
        assert_ne!(game.session.predicted_board.state_hash(), me);
    }

    #[test]
    fn opponents_are_added_up_to_the_most_and_set_one_by_one() {
        let mut settings = SoloSettings::default();
        for style in Style::ALL {
            settings.add_opponent(style);
        }
        assert_eq!(settings.opponents.len(), MAX_OPPONENTS);
        assert_eq!(settings.opponents[1], (Difficulty::Normal, Style::Harasser));
        settings.adjust_opponent(1, 0, 1);
        settings.adjust_opponent(1, 1, -1);
        assert_eq!(settings.opponents[1], (Difficulty::Hard, Style::Balanced));
        assert_eq!(settings.value(PILOT_ROW), "Joueur");
        settings.adjust(PILOT_STYLE_ROW, 1);
        assert_eq!(settings.value(PILOT_STYLE_ROW), "-", "a character for no CPU");
        settings.adjust(PILOT_ROW, -1);
        assert_eq!(settings.value(PILOT_ROW), "IA Pro");
        settings.adjust(PILOT_STYLE_ROW, -1);
        assert_eq!(settings.pilot_style, Style::Architect);
        let game = SoloGame::with_seed(settings.clone(), 2);
        assert_eq!(game.session.name_of(1), "Personnage 6 (Pro)", "the pilot plays as picked");
        settings.adjust(LEVEL_ROW, 1);
        assert_eq!(settings.room.rules.starting_level, 2);
    }

    #[test]
    fn a_record_counts_alone_on_the_standard_board_only() {
        let shows_best = |settings: &SoloSettings| {
            matches!(SoloGame::with_seed(settings.clone(), 1).hud(0), Hud::Solo { records: true, .. })
        };
        let mut settings = SoloSettings::default();
        assert!(settings.counts_for_best() && shows_best(&settings));
        settings.room.adjust(RoomSetting::Columns, 1);
        assert!(!settings.counts_for_best(), "on a wider board");
        assert!(!shows_best(&settings), "the best shown where no record counts");
        settings.room.adjust(RoomSetting::Columns, -1);
        settings.pilot = Some(Difficulty::Easy);
        assert!(!settings.counts_for_best(), "played by a CPU");
        settings.pilot = None;
        settings.add_opponent(Style::Builder);
        assert!(!settings.counts_for_best(), "against a CPU");
    }

    #[test]
    fn cpus_attack_each_other_and_the_last_one_standing_wins() {
        let foes = [
            (Difficulty::Hard, Style::Harasser),
            (Difficulty::Easy, Style::Balanced),
            (Difficulty::Easy, Style::Balanced),
        ];
        let mut game = against(&foes, Some(Difficulty::Easy), 3);
        let mut hit = [false; 3];
        for _ in 0..10 * 60 * 60 {
            game.advance();
            for (i, rival) in game.session.rivals.iter().enumerate() {
                hit[i] |= rival.player.board.pending_garbage > 0;
            }
            if game.over() {
                break;
            }
        }
        assert!(game.over(), "nobody won in ten minutes");
        assert!(hit.iter().filter(|&&h| h).count() >= 2, "nuisance only went one way: {hit:?}");
        let alive = game.session.teams_alive(game.session.own_board_out());
        assert_eq!(alive.len(), 1, "one side left: {alive:?}");
    }

    #[test]
    fn the_cpus_play_on_once_the_player_is_out() {
        let foes = [(Difficulty::Normal, Style::Balanced), (Difficulty::Normal, Style::Builder)];
        let mut game = against(&foes, None, 5);
        game.session.predicted_board.lose();
        assert!(game.knocked_out() && !game.over());
        let before: Vec<u64> = game.session.rivals.iter().map(|r| r.player.board.state_hash()).collect();
        for _ in 0..120 {
            game.advance();
        }
        let after: Vec<u64> = game.session.rivals.iter().map(|r| r.player.board.state_hash()).collect();
        assert!(before.iter().zip(&after).all(|(b, a)| b != a), "a CPU stopped with the player");
        assert!(game.targets[1..].iter().all(|&t| t != Some(0)), "a CPU still aims at the player");
    }

    #[test]
    fn a_cpu_plays_the_board_of_a_player_who_watches() {
        let mut game = against(&[], Some(Difficulty::Hard), 8);
        let first = game.session.predicted_board.piece_id;
        for _ in 0..30 * 60 {
            game.advance();
        }
        assert!(game.session.predicted_board.piece_id > first + 5, "the CPU placed no pairs");
        assert!(matches!(game.hud(0), Hud::Solo { watching: true, .. }));
    }
}
