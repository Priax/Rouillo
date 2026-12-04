use std::collections::HashMap;
use std::ops::Range;

use bytes::Bytes;
use shared::cpu::{Cpu, Difficulty, Style};
use shared::{config, LobbyInfo, PausePolicy, RankedInfo, RoomId, RoomInfo, RoomSettings, ServerMessage};
use tokio::time::{Duration, Instant};
use tracing::info;
use uuid::Uuid;

use crate::sim::{slot_byte, Sim};
use crate::{db, encode, ConnId, Token};

pub enum Phase {
    Lobby,
    CountingDown(f32),
    Playing,
}

pub struct Member {
    pub token: Token,
    pub conn: Option<ConnId>,
    pub disconnect_at: Option<Instant>,
    pub user_id: Option<Uuid>,
    pub name: String,
    /// Picked in the lobby; with none, the player plays for themselves.
    pub team: Option<u8>,
    /// The board this member plays in the running game: none for one who
    /// came in after it started.
    pub game_slot: Option<usize>,
    /// What plays this seat when no one does.
    pub cpu: Option<CpuSeat>,
}

pub struct CpuSeat {
    pub difficulty: Difficulty,
    pub style: Style,
    /// What plays the running game.
    game: Option<CpuPlayer>,
}

struct CpuPlayer {
    cpu: Box<Cpu>,
    /// The number of its last input.
    seq: u32,
}

impl Member {
    pub const fn present(token: Token, conn: ConnId, user_id: Option<Uuid>, name: String) -> Self {
        Self { token, conn: Some(conn), disconnect_at: None, user_id, name, team: None, game_slot: None, cpu: None }
    }

    /// A CPU's seat: `n` makes its token, which no client holds.
    pub fn cpu(n: u64, difficulty: Difficulty, style: Style) -> Self {
        let mut member = Self {
            token: format!("cpu:{n}"),
            conn: None,
            disconnect_at: None,
            user_id: None,
            name: String::new(),
            team: None,
            game_slot: None,
            cpu: None,
        };
        member.set_cpu(difficulty, style);
        member
    }

    /// Makes the CPU playing this seat this one, named after it.
    pub fn set_cpu(&mut self, difficulty: Difficulty, style: Style) {
        self.name = shared::cpu::name(difficulty, style);
        self.cpu = Some(CpuSeat { difficulty, style, game: None });
    }

    /// Whether someone, or a CPU, plays this seat now.
    pub const fn playing(&self) -> bool {
        self.conn.is_some() || self.cpu.is_some()
    }
}

pub struct Spectator {
    pub conn: ConnId,
    pub user_id: Option<Uuid>,
    pub name: String,
}

pub struct Series {
    pub users: [Uuid; 2],
    pub names: [String; 2],
    pub elos: [i32; 2],
    pub avatars: [Option<String>; 2],
    pub wins: [u8; 2],
    pub next_game_at: Option<Instant>,
    pub result: Option<SeriesResult>,
}

#[derive(Clone, Copy)]
pub struct SeriesResult {
    pub winner: Option<usize>,
    pub elo_changes: [i32; 2],
}

pub struct Room {
    pub id: RoomId,
    pub name: String,
    pub host: Token,
    pub members: Vec<Member>,
    pub settings: RoomSettings,
    pub phase: Phase,
    pub sim: Sim,
    pub series: Option<Series>,
    pub spectators: Vec<Spectator>,
    /// The board watched large by those without one of their own, by game
    /// slot: the first unless they picked another this game.
    pub follows: HashMap<ConnId, usize>,
    /// Who sits in each game slot, as the game started.
    pub seats: Vec<Seat>,
    /// Whether the host may seat CPUs: in a debug build only, so that games
    /// of CPUs never load the public server.
    pub cpu_seats: bool,
    /// Set in a Puyo 99 room, which has no host: it starts once full.
    pub puyo99: Option<Puyo99>,
}

/// What a Puyo 99 room waits for.
pub struct Puyo99 {
    /// When CPUs take the seats nobody took; none once they have.
    pub fill_at: Option<Instant>,
}

/// The countdown of a Puyo 99 game, longer than a room's: those who waited
/// see it fill up before it starts.
const PUYO99_COUNTDOWN_SECS: f32 = 5.0;

pub struct Seat {
    pub user_id: Option<Uuid>,
    pub name: String,
    pub cpu: bool,
}

/// The placements a room's CPUs judge in one tick at most: a placement
/// costs about a quarter of a millisecond on a standard board.
const CPU_PLACEMENTS_PER_TICK: usize = 24;

/// From this many boards, the others than the one watched large are sent as
/// thumbnails, one tick in `OTHERS_EVERY`, and smoothed between updates.
const SPARSE_FROM: usize = 3;
const OTHERS_EVERY: u32 = 6;

/// One tick's game state for one connection.
pub enum StateOut {
    /// In one message, on a link that keeps every message.
    Whole(Bytes),
    /// Messages of a few boards, each to go alone in a datagram.
    Boards(Vec<Bytes>),
}

/// What a packed state may weigh: under the datagram size of a path with
/// the smallest MTU QUIC allows, framing included.
pub const DATAGRAM_BUDGET: usize = 1100;

/// The boards in `slots`, as `encode` makes them, in as few datagrams as fit
/// `DATAGRAM_BUDGET`: boards compressed together cost a fraction of each
/// alone. A board too big on its own still goes, and takes the stream.
fn packed_all(slots: Range<usize>, encode: &impl Fn(Range<usize>) -> Vec<u8>) -> Vec<Bytes> {
    let mut out = Vec::new();
    packed(slots, encode, &mut out);
    out
}

/// Halves `slots` until each part's boards fit a datagram.
fn packed(slots: Range<usize>, encode: &impl Fn(Range<usize>) -> Vec<u8>, out: &mut Vec<Bytes>) {
    let bytes = encode(slots.clone());
    if bytes.len() <= DATAGRAM_BUDGET || slots.len() == 1 {
        out.push(Bytes::from(bytes));
        return;
    }
    let mid = slots.start + slots.len() / 2;
    packed(slots.start..mid, encode, out);
    packed(mid..slots.end, encode, out);
}

impl Room {
    pub fn new(id: RoomId, name: String, members: Vec<Member>, settings: RoomSettings, series: Option<Series>) -> Self {
        let members_len = members.len().max(2);
        Self {
            id,
            name,
            host: members[0].token.clone(),
            members,
            settings,
            phase: Phase::Lobby,
            sim: Sim::new(&settings, (0..members_len).map(slot_byte).collect()),
            series,
            spectators: Vec::new(),
            follows: HashMap::new(),
            seats: Vec::new(),
            cpu_seats: cfg!(debug_assertions),
            puyo99: None,
        }
    }

    /// A Puyo 99 lobby with its first player, whose seats CPUs take once
    /// it waited `config::PUYO99_WAIT_SECS`. Nobody hosts it or pauses it.
    pub fn puyo99(id: RoomId, first: Member, now: Instant) -> Self {
        let settings =
            RoomSettings { max_players: config::PUYO99_PLAYERS, pause: PausePolicy::Nobody, ..RoomSettings::default() };
        let mut room = Self::new(id, "Puyo 99".to_string(), vec![first], settings, None);
        room.cpu_seats = false;
        let wait = Duration::from_secs(u64::from(config::PUYO99_WAIT_SECS));
        room.puyo99 = Some(Puyo99 { fill_at: Some(now + wait) });
        room
    }

    /// Whether the room takes no one more as a Puyo 99 lobby: not one, or
    /// one whose countdown started.
    pub fn fill_puyo99_done(&self) -> bool {
        self.puyo99.as_ref().is_none_or(|p| p.fill_at.is_none()) || !matches!(self.phase, Phase::Lobby)
    }

    /// Starts the countdown of a Puyo 99 lobby once full, or once it waited
    /// long enough, CPUs then taking the seats left: each of a strength and
    /// a character picked at random. Returns whether the lobby is done
    /// waiting, which a room of another kind always is.
    pub fn fill_puyo99(&mut self, now: Instant) -> bool {
        let Some(puyo99) = &mut self.puyo99 else { return true };
        if !matches!(self.phase, Phase::Lobby) || puyo99.fill_at.is_none() {
            return true;
        }
        let seats = usize::from(config::PUYO99_PLAYERS);
        let due = puyo99.fill_at.is_some_and(|at| now >= at);
        if self.members.len() < seats && !due {
            return false;
        }
        puyo99.fill_at = None;
        while self.members.len() < seats {
            let difficulty = Difficulty::ALL[rand::random_range(0..Difficulty::ALL.len())];
            let style = Style::ALL[rand::random_range(0..Style::ALL.len())];
            self.members.push(Member::cpu(rand::random(), difficulty, style));
        }
        self.phase = Phase::CountingDown(PUYO99_COUNTDOWN_SECS);
        true
    }

    /// Seats every member for a new game, each on their team.
    pub fn start_game(&mut self) {
        for (i, m) in self.members.iter_mut().enumerate() {
            m.game_slot = Some(i);
            if let Some(seat) = &mut m.cpu {
                let cpu = Box::new(Cpu::new(seat.difficulty, seat.style, rand::random()));
                seat.game = Some(CpuPlayer { cpu, seq: 0 });
            }
        }
        self.follows.clear();
        self.seats = self
            .members
            .iter()
            .map(|m| Seat { user_id: m.user_id, name: m.name.clone(), cpu: m.cpu.is_some() })
            .collect();
        let teams = self.teams();
        let game = self.sim.game.wrapping_add(1);
        self.sim.reset_boards(&self.settings, teams);
        self.sim.game = game;
    }

    pub fn game_slot_of_conn(&self, conn: ConnId) -> Option<usize> {
        let slot = self.members.iter().find(|m| m.conn == Some(conn))?.game_slot?;
        (slot < self.sim.boards.len()).then_some(slot)
    }

    /// Whether the members make at least two sides.
    pub fn has_sides(&self) -> bool {
        let teams = self.teams();
        teams.iter().any(|&t| t != teams[0])
    }

    pub fn back_to_lobby(&mut self) {
        self.phase = Phase::Lobby;
        self.sim.finished = false;
        self.sim.set_paused(false);
    }

    pub fn lobby_payloads(&self) -> impl Iterator<Item = (ConnId, Bytes)> + '_ {
        let lobby = |info: LobbyInfo| encode(&ServerMessage::Lobby { info });
        let members =
            self.members.iter().enumerate().filter_map(move |(i, m)| Some((m.conn?, lobby(self.lobby_info_for(i)))));
        let watching = lobby(self.spectator_info());
        let spectators = self.spectators.iter().map(move |s| (s.conn, watching.clone()));
        members.chain(spectators)
    }

    /// The start of the running game as `conn` sees it: its own slot, 0 for
    /// one without a board, and every seat's name.
    pub fn game_start_for(&self, conn: ConnId) -> ServerMessage {
        let your_slot = self.game_slot_of_conn(conn).map_or(0, |s| slot_byte(s + 1));
        ServerMessage::GameStart {
            game: self.sim.game,
            your_slot,
            names: self.seats.iter().map(|s| s.name.clone()).collect(),
        }
    }

    /// A client starts each game it is told of afresh, so its slot does too.
    pub fn restart_client(&mut self, conn: ConnId) {
        if let Some(slot) = self.game_slot_of_conn(conn) {
            self.sim.restart_client(slot);
        }
    }

    /// The start of the game for everyone who sees the room.
    pub fn game_start_payloads(&mut self) -> impl Iterator<Item = (ConnId, Bytes)> + '_ {
        let Self { members, sim, .. } = self;
        for slot in members.iter().filter(|m| m.conn.is_some()).filter_map(|m| m.game_slot) {
            if slot < sim.boards.len() {
                sim.restart_client(slot);
            }
        }
        let room = &*self;
        room.audience().map(|c| (c, encode(&room.game_start_for(c))))
    }

    pub fn spectator_slot(&self, conn: ConnId) -> Option<usize> {
        self.spectators.iter().position(|s| s.conn == conn)
    }

    /// Returns whether the room list changed (the game started).
    pub fn tick_countdown(&mut self, dt: f32, outgoing: &mut Vec<(ConnId, Bytes)>) -> bool {
        let Phase::CountingDown(t) = &mut self.phase else {
            return false;
        };
        let before = t.ceil() as u8;
        *t -= dt;
        if *t <= 0.0 {
            self.phase = Phase::Playing;
            self.start_game();
            outgoing.extend(self.game_start_payloads());
            return true;
        }
        if t.ceil() as u8 != before {
            outgoing.extend(self.lobby_payloads());
        }
        false
    }

    /// Advances a running game by one step and sends its state. Returns the
    /// match record when this step ended the game.
    /// Advances a running game by one step and sends its state. The last
    /// state goes with the reliable messages, since no other comes after
    /// it. `split(conn)` tells a link that takes states board by board.
    /// Returns the match record when this step ended the game.
    pub fn tick_game(
        &mut self,
        do_broadcast: bool,
        split: impl Fn(ConnId) -> bool,
        states: &mut Vec<(ConnId, StateOut)>,
        outgoing: &mut Vec<(ConnId, Bytes)>,
    ) -> Option<db::MatchRecord> {
        if !matches!(self.phase, Phase::Playing) {
            return None;
        }
        let advanced = !self.sim.paused && !self.sim.finished;
        let mut record = None;
        let mut ended = false;
        if advanced {
            self.play_cpus();
            self.sim.advance();
            let alive = self.sim.teams_alive();
            if alive.len() <= 1 {
                self.sim.finished = true;
                ended = true;
                let rec = self.match_record();
                info!(
                    "Match terminé room #{} → {} ({:.0}s, inputs en retard {:?})",
                    self.id,
                    rec.winner_slot().map_or_else(|| "égalité".to_string(), |w| format!("slot {w} gagne")),
                    rec.duration_secs,
                    self.sim.late_inputs
                );
                record = self.recorded(rec);
            }
        }
        if ended {
            let last = encode(&self.sim.state_update());
            outgoing.extend(self.audience().map(|c| (c, last.clone())));
        } else if do_broadcast && advanced {
            self.send_states(split, states);
        }
        record
    }

    /// From `SPARSE_FROM` boards, players get their own board every tick and
    /// the others as thumbnails one tick in `OTHERS_EVERY`; those without a
    /// board the same, with the one they follow as their own. Below, everyone
    /// gets every board whole. Each message shared is made once.
    fn send_states(&mut self, split: impl Fn(ConnId) -> bool, sink: &mut Vec<(ConnId, StateOut)>) {
        let boards = self.sim.boards.len();
        let sparse = boards >= SPARSE_FROM;
        let thumbs = (sparse && self.sim.tick.is_multiple_of(OTHERS_EVERY)).then(|| self.sim.thumbs());
        let sim = &self.sim;
        let (mut whole, mut all, mut small, mut small_packed) = (None, None, None, None);
        let followed = |conn| self.follows.get(&conn).copied().unwrap_or(0);
        let seated = self.members.iter().filter_map(|m| Some((m.conn?, m.game_slot.filter(|&s| s < boards))));
        let watching = self.spectators.iter().map(|s| (s.conn, None));
        let audience = seated.chain(watching).map(|(conn, own)| {
            let large = own.unwrap_or_else(|| followed(conn));
            (conn, sparse.then_some(large))
        });
        for (conn, own) in audience {
            let datagrams = split(conn);
            let Some(slot) = own else {
                let out = if datagrams {
                    let all =
                        all.get_or_insert_with(|| packed_all(0..boards, &|r| shared::encode(&sim.state_update_of(r))));
                    StateOut::Boards(all.clone())
                } else {
                    StateOut::Whole(whole.get_or_insert_with(|| encode(&sim.state_update())).clone())
                };
                sink.push((conn, out));
                continue;
            };
            let mine = encode(&sim.state_update_of([slot]));
            let Some(msg @ ServerMessage::Thumbs { game, tick, thumbs: list }) = &thumbs else {
                sink.push((conn, if datagrams { StateOut::Boards(vec![mine]) } else { StateOut::Whole(mine) }));
                continue;
            };
            if datagrams {
                let encode = |r: Range<usize>| {
                    shared::encode(&ServerMessage::Thumbs { game: *game, tick: *tick, thumbs: list[r].to_vec() })
                };
                let others = small_packed.get_or_insert_with(|| packed_all(0..list.len(), &encode));
                let mut out = vec![mine];
                out.extend(others.iter().cloned());
                sink.push((conn, StateOut::Boards(out)));
            } else {
                sink.push((conn, StateOut::Whole(mine)));
                let others = small.get_or_insert_with(|| encode(msg));
                sink.push((conn, StateOut::Whole(others.clone())));
            }
        }
    }

    pub fn slot_of_conn(&self, conn: ConnId) -> Option<usize> {
        self.members.iter().position(|m| m.conn == Some(conn))
    }

    /// Whether `conn` hosts the room: nobody does a Puyo 99 room.
    pub fn is_host_conn(&self, conn: ConnId) -> bool {
        self.puyo99.is_none() && self.slot_of_conn(conn).is_some_and(|s| self.members[s].token == self.host)
    }

    /// The member in `slot`, from 1, if a CPU plays it.
    pub fn cpu_member(&mut self, slot: u8) -> Option<&mut Member> {
        let member = self.members.get_mut(usize::from(slot).checked_sub(1)?)?;
        member.cpu.is_some().then_some(member)
    }

    pub fn all_connected(&self) -> bool {
        self.members.iter().all(Member::playing)
    }

    /// The CPUs' inputs for the next step, each from its board as it is.
    /// They share `CPU_PLACEMENTS_PER_TICK`, from another one each tick, so
    /// that a room of CPUs thinking at once spreads its thinking over ticks.
    fn play_cpus(&mut self) {
        let Self { members, sim, .. } = self;
        let tick = sim.tick + 1;
        let mut budget = CPU_PLACEMENTS_PER_TICK;
        let first = sim.tick as usize % members.len().max(1);
        let (head, tail) = members.split_at_mut(first);
        for m in tail.iter_mut().chain(head) {
            let (Some(slot), Some(CpuSeat { game: Some(player), .. })) = (m.game_slot, &mut m.cpu) else {
                continue;
            };
            let Some(board) = sim.boards.get(slot) else {
                continue;
            };
            if let Some(kind) = player.cpu.input_within(board, sim.threat(slot), &mut budget) {
                player.seq += 1;
                sim.queue_input(slot, tick, player.seq, kind);
            }
        }
    }

    /// A game a CPU played in is not kept: neither history nor stats.
    fn recorded(&self, record: db::MatchRecord) -> Option<db::MatchRecord> {
        (!self.seats.iter().any(|s| s.cpu)).then_some(record)
    }

    /// Everyone who sees the room: its connected players, then its spectators.
    pub fn audience(&self) -> impl Iterator<Item = ConnId> + '_ {
        let players = self.members.iter().filter_map(|m| m.conn);
        players.chain(self.spectators.iter().map(|s| s.conn))
    }

    pub fn lobby_info_for(&self, idx: usize) -> LobbyInfo {
        LobbyInfo {
            your_slot: self.your_slot(idx),
            is_host: self.puyo99.is_none() && self.members[idx].token == self.host,
            ranked: self.series.as_ref().map(|s| RankedInfo {
                opponent: s.names[1 - idx].clone(),
                opponent_elo: s.elos[1 - idx],
                opponent_avatar: s.avatars[1 - idx].clone(),
                wins: s.wins,
            }),
            ..self.spectator_info()
        }
    }

    /// The lobby as someone without a seat sees it.
    pub fn spectator_info(&self) -> LobbyInfo {
        LobbyInfo {
            id: self.id,
            name: self.name.clone(),
            settings: self.settings,
            players: self.members.len() as u8,
            connected: self.members.iter().filter(|m| m.playing()).count() as u8,
            your_slot: 0,
            is_host: false,
            countdown: match self.phase {
                Phase::CountingDown(t) => Some(t.ceil() as u8),
                _ => None,
            },
            ranked: None,
            names: self.members.iter().map(|m| m.name.clone()).collect(),
            teams: self.members.iter().map(|m| m.team).collect(),
            cpu_seats: self.cpu_seats,
            cpus: self.members.iter().map(|m| m.cpu.as_ref().map(|c| (c.difficulty, c.style))).collect(),
            spectators: self.spectators.len() as u8,
            puyo99: self.puyo99.as_ref().map(|p| {
                let left = p.fill_at.map_or(Duration::ZERO, |at| at.saturating_duration_since(Instant::now()));
                u32::try_from(left.as_secs_f32().ceil() as u64).unwrap_or(u32::MAX)
            }),
        }
    }

    pub fn game_running(&self) -> bool {
        matches!(self.phase, Phase::Playing) && !self.sim.finished
    }

    fn match_record(&self) -> db::MatchRecord {
        let places = self.sim.places();
        let n = |v: &[u32], s: usize| v.get(s).copied().unwrap_or(0);
        let players = (0..self.sim.boards.len())
            .map(|s| db::PlayerRecord {
                user_id: self.seats.get(s).and_then(|seat| seat.user_id),
                slot: slot_byte(s + 1),
                team: self.sim.teams[s],
                place: places[s],
                won: self.sim.won(s),
                max_chain: n(&self.sim.max_chain, s),
                total_chains: n(&self.sim.total_chains, s),
                nuisance_sent: n(&self.sim.nuisance_sent, s),
                nuisance_received: n(&self.sim.nuisance_received, s),
                all_clears: n(&self.sim.all_clears, s),
                pieces_placed: n(&self.sim.pieces_placed, s),
            })
            .collect();
        let names =
            (0..self.sim.boards.len()).map(|s| self.seats.get(s).map_or_else(String::new, |seat| seat.name.clone()));
        db::MatchRecord {
            ranked: self.series.is_some(),
            duration_secs: self.sim.start.elapsed().as_secs_f64(),
            players,
            replay: Some(shared::encode(&self.sim.replay(names))),
        }
    }

    /// Takes `slot` out of a running game. The game ends when one team is
    /// left, which must still have someone connected to be credited.
    pub fn forfeit(&mut self, member: usize) -> Option<db::MatchRecord> {
        let slot = self.members.get(member)?.game_slot?;
        if !self.game_running() || slot >= self.sim.boards.len() {
            return None;
        }
        let team = self.sim.teams[slot];
        let others_connected = self
            .members
            .iter()
            .any(|m| m.playing() && m.game_slot.is_some_and(|s| s < self.sim.teams.len() && self.sim.teams[s] != team));
        if !others_connected {
            return None;
        }
        self.sim.eliminate(slot);
        let alive = self.sim.teams_alive();
        if alive.len() > 1 {
            return None;
        }
        self.sim.finished = true;
        self.recorded(self.match_record())
    }

    /// The game's team of each member: the one picked, or one of their own.
    pub fn teams(&self) -> Vec<u8> {
        self.members.iter().enumerate().map(|(i, m)| m.team.unwrap_or(shared::own_team(slot_byte(i)))).collect()
    }

    /// From 1 while the member plays the running game or waits in the lobby,
    /// 0 for one watching a game they came into late.
    fn your_slot(&self, member: usize) -> u8 {
        match (&self.phase, self.members[member].game_slot) {
            (Phase::Playing, Some(slot)) => slot_byte(slot + 1),
            (Phase::Playing, None) => 0,
            _ => slot_byte(member + 1),
        }
    }

    pub fn host_user(&self) -> Option<Uuid> {
        self.members.iter().find(|m| m.token == self.host).and_then(|m| m.user_id)
    }

    pub fn info(&self) -> RoomInfo {
        RoomInfo {
            id: self.id,
            name: self.name.clone(),
            players: self.members.len() as u8,
            max: self.settings.max_players,
            in_game: !matches!(self.phase, Phase::Lobby),
            friends_only: self.settings.friends_only,
            spectators: self.spectators.len() as u8,
            ranked: self.series.is_some(),
        }
    }
}
