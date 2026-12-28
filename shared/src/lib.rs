#![warn(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap, clippy::cast_lossless)]

pub mod api;
mod board;
mod codec;
pub mod config;
pub mod cpu;
mod hash;
mod protocol;
mod replay;
mod room;

pub use board::{
    fallen_px, frames_to_fall, group_bonus, link_score, ActivePuyo, Board, CellFall, Events, Fall, GameState, Grid,
    IncomingGarbage, InputKind, PairState, Phase, PuyoType, Rotation, Rules, StampedInput,
};
pub use codec::{decode, decode_bounded, encode, frame_header, frame_len, FRAME_HEADER, MAX_DECODED_SIZE};
pub use hash::fnv1a;
pub use protocol::{
    valid_username, BoardThumb, ClientMessage, LobbyInfo, PlayerUpdate, RankedInfo, RoomId, RoomInfo, SentInput,
    ServerMessage, Targeting, Thumb, MAX_CHAT_CHARS, MAX_RESENT_INPUTS, MAX_SPECTATORS, MAX_USERNAME_CHARS,
    OUTDATED_FRAME, PROTOCOL_VERSION,
};
pub use replay::{Playback, Replay, ReplayPlayer};
pub use room::{
    own_team, PausePolicy, RoomSetting, RoomSettings, BOARD_COLUMNS, BOARD_ROWS, COLORS, MAX_ROOM_PLAYERS, MAX_TEAMS,
    ROOM_PLAYERS, STARTING_LEVELS,
};

// Grid coordinates and cell counts are tiny (the grid is 6 by 13), so they fit
// any integer type; this checks it rather than truncating silently, since a
// wrong value here would desync the two players.
fn small<T: TryFrom<usize>>(v: usize) -> T {
    T::try_from(v).unwrap_or_else(|_| panic!("{v} is not a grid-sized value"))
}

/// Returns `e` followed by the errors that caused it, on one line.
pub fn error_chain(e: &dyn std::error::Error) -> String {
    std::iter::successors(e.source(), |e| e.source()).fold(e.to_string(), |text, e| format!("{text}: {e}"))
}

#[cfg(test)]
mod tests;
