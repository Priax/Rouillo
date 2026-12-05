use shared::{config, ClientMessage, LobbyInfo, PausePolicy, RoomSetting, RoomSettings};

use crate::connection::Connection;
use crate::cpu_seat::{self, CpuSeat};
use crate::state::{Invite, Room};
use crate::{board_size, http, ui};

mod browser;
mod lobby;

pub use browser::{
    show as show_browser, show_number as show_join_by_id, update as update_browser, update_number as update_entry,
};
pub use lobby::{show as show_lobby, update as update_lobby};

pub fn setting_label(setting: RoomSetting) -> &'static str {
    match setting {
        RoomSetting::StartingLevel => "Niveau de départ",
        RoomSetting::Colors => "Couleurs",
        RoomSetting::Columns => "Largeur",
        RoomSetting::Rows => "Hauteur",
        RoomSetting::FriendsOnly => "Amis seulement",
        RoomSetting::Pause => "Pause",
        RoomSetting::MaxPlayers => "Joueurs max",
    }
}

pub fn setting_value(settings: &RoomSettings, setting: RoomSetting) -> String {
    let rules = &settings.rules;
    match setting {
        RoomSetting::StartingLevel => match config::starting_garbage_rows(rules.starting_level) {
            0 => rules.starting_level.to_string(),
            1 => format!("{} (+1 ligne)", rules.starting_level),
            rows => format!("{} (+{rows} lignes)", rules.starting_level),
        },
        RoomSetting::Colors => rules.colors.to_string(),
        RoomSetting::Columns => rules.columns.to_string(),
        RoomSetting::Rows => rules.rows.to_string(),
        RoomSetting::FriendsOnly => if settings.friends_only { "Oui" } else { "Non" }.into(),
        RoomSetting::Pause => match settings.pause {
            PausePolicy::Everyone => "Tous",
            PausePolicy::HostOnly => "Hôte",
            PausePolicy::Nobody => "Personne",
        }
        .into(),
        RoomSetting::MaxPlayers => settings.max_players.to_string(),
    }
}

/// Whether the host may seat, change and remove CPUs now.
fn edits_cpus(info: &LobbyInfo) -> bool {
    info.cpu_seats && info.is_host && info.countdown.is_none() && info.ranked.is_none()
}

fn may_add_cpu(info: &LobbyInfo) -> bool {
    edits_cpus(info) && info.names.len() < usize::from(info.settings.max_players)
}

/// The CPU in lobby seat `i`, if a CPU plays it.
fn cpu_seat_at(info: &LobbyInfo, i: usize) -> Option<CpuSeat> {
    let (difficulty, style) = info.cpus.get(i).copied().flatten()?;
    Some(CpuSeat { slot: u8::try_from(i + 1).ok()?, difficulty, style, team: info.teams.get(i).copied().flatten() })
}

/// One's own row, while one may still change team on it.
fn team_picker(info: &LobbyInfo) -> Option<usize> {
    let open = info.ranked.is_none() && info.puyo99.is_none() && info.countdown.is_none();
    usize::from(info.your_slot).checked_sub(1).filter(|_| open)
}

/// The teams a player may pick, none first.
pub fn team_options() -> Vec<Option<u8>> {
    std::iter::once(None).chain((1..=shared::MAX_TEAMS).map(Some)).collect()
}

/// Solo, then each team in turn, then Solo again, the other way for `dir` < 0.
pub fn step_team(team: Option<u8>, dir: i32) -> Option<u8> {
    ui::cycle(&team_options(), team, dir)
}

/// Whether the players make two sides at least: one without a team is a side.
fn has_sides(info: &LobbyInfo) -> bool {
    let mut teams = info.teams.iter();
    let Some(first) = teams.next() else { return false };
    first.is_none() && info.teams.len() > 1 || teams.any(|t| t.is_none() || t != first)
}

fn apply_size(room: &mut Room, conn: &mut Connection, action: Option<board_size::Action>) {
    match action {
        Some(board_size::Action::Close) => room.sizing = false,
        Some(board_size::Action::Adjust(steps)) => {
            for (setting, dir) in steps {
                conn.send(&ClientMessage::SetRoomSetting { setting, dir });
            }
        }
        None => {}
    }
}

fn leave_room(room: &mut Room, conn: &mut Connection) {
    conn.send(&ClientMessage::LeaveRoom);
    room.invite = Invite::default();
}

fn open_invite(invite: &mut Invite, token: Option<String>) {
    invite.open = true;
    if invite.friends.is_empty() && invite.slot.is_none() {
        let slot = http::get(http::api_url("friends"), token);
        invite.slot = Some(slot.json());
    }
}

/// Runs the editor of the CPU in seat `i`, opened with `seats` taken; returns whether it stays open.
fn edit_cpu(
    ui: &mut aero::ui::Ui<'_>,
    sheet: &ui::paper::Sheet,
    info: &LobbyInfo,
    ((i, seats), (row, picking)): ((usize, usize), (&mut usize, &mut Option<usize>)),
    conn: &mut Connection,
) -> bool {
    let Some(seat) = cpu_seat_at(info, i).filter(|_| edits_cpus(info) && seats == info.names.len()) else {
        return false;
    };
    match cpu_seat::show(ui, sheet, seat, row) {
        Some(cpu_seat::Action::Close) => false,
        Some(cpu_seat::Action::Pick) => {
            *picking = Some(crate::solo::foes::cell_of(seat.style));
            true
        }
        Some(cpu_seat::Action::Send(msg)) => {
            conn.send(&msg);
            !matches!(msg, ClientMessage::RemoveCpu { .. })
        }
        None => true,
    }
}

#[cfg(test)]
mod team_tests {
    use super::*;

    fn lobby(teams: Vec<Option<u8>>) -> LobbyInfo {
        LobbyInfo {
            id: 1,
            name: "r".into(),
            settings: RoomSettings::default(),
            players: teams.len() as u8,
            connected: teams.len() as u8,
            your_slot: 1,
            is_host: true,
            countdown: None,
            ranked: None,
            names: teams.iter().map(|_| "p".into()).collect(),
            cpu_seats: true,
            cpus: vec![None; teams.len()],
            teams,
            spectators: 0,
            puyo99: None,
        }
    }

    #[test]
    fn a_puyo99_lobby_offers_no_team() {
        let mut info = lobby(vec![None]);
        info.puyo99 = Some(200);
        info.settings.max_players = shared::config::PUYO99_PLAYERS;
        assert_eq!(team_picker(&info), None, "a team was offered");
    }

    #[test]
    fn sides_are_teams_or_players_on_their_own() {
        assert!(!has_sides(&lobby(vec![None])));
        assert!(has_sides(&lobby(vec![None, None])));
        assert!(has_sides(&lobby(vec![Some(1), None])));
        assert!(has_sides(&lobby(vec![Some(1), Some(2)])));
        assert!(!has_sides(&lobby(vec![Some(3), Some(3), Some(3)])));
        assert!(has_sides(&lobby(vec![Some(3), Some(3), None])));
    }

    #[test]
    fn the_team_button_goes_round() {
        let mut team = None;
        let mut seen = Vec::new();
        for _ in 0..=shared::MAX_TEAMS {
            team = step_team(team, 1);
            seen.push(team);
        }
        assert_eq!(seen, [Some(1), Some(2), Some(3), Some(4), None]);
    }
}
