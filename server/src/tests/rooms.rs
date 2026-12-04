use shared::cpu::{Difficulty, Style};

use super::*;

#[test]
fn second_player_join_updates_both() {
    let mut mgr = new_mgr();
    let (_id, mut rx1, mut rx2) = two_player_room(&mut mgr);
    let joiner = last_lobby(&drain(&mut rx2)).expect("joiner Lobby");
    assert_eq!(joiner.players, 2);
    assert_eq!(joiner.your_slot, 2);
    assert!(!joiner.is_host);
    let host = last_lobby(&drain(&mut rx1)).expect("host updated Lobby");
    assert_eq!(host.players, 2);
}

#[test]
fn join_missing_room_fails() {
    let mut mgr = new_mgr();
    let mut rx1 = reg(&mut mgr, 1);
    hello(&mut mgr, 1, "A");
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::JoinRoom { id: 999 } });
    assert!(has(&drain(&mut rx1), |m| matches!(m, ServerMessage::JoinFailed { .. })));
}

#[test]
fn join_full_room_fails() {
    let mut mgr = new_mgr();
    let (_id, _rx1, _rx2) = two_player_room(&mut mgr);
    let mut rx3 = reg(&mut mgr, 3);
    hello(&mut mgr, 3, "C");
    mgr.handle(Command::Client { conn: 3, msg: ClientMessage::JoinRoom { id: 1 } });
    assert!(has(&drain(&mut rx3), |m| matches!(m, ServerMessage::JoinFailed { .. })));
    assert_eq!(mgr.rooms[&1].members.len(), 2);
}

#[test]
fn countdown_needs_two_players() {
    let mut mgr = new_mgr();
    let _rx1 = reg(&mut mgr, 1);
    hello(&mut mgr, 1, "A");
    create_room(&mut mgr, 1);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ToggleCountdown });
    assert!(matches!(mgr.rooms[&1].phase, Phase::Lobby));
}

#[test]
fn countdown_starts_game_after_delay() {
    let mut mgr = new_mgr();
    let (_id, mut rx1, _rx2) = two_player_room(&mut mgr);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ToggleCountdown });
    assert!(matches!(mgr.rooms[&1].phase, Phase::CountingDown(_)));
    mgr.tick(3.5, false);
    assert!(matches!(mgr.rooms[&1].phase, Phase::Playing));
    assert!(has(&drain(&mut rx1), |m| matches!(m, ServerMessage::GameStart { .. })));
}

#[test]
fn host_leaving_promotes_remaining_member() {
    let mut mgr = new_mgr();
    let (_id, _rx1, _rx2) = two_player_room(&mut mgr);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::LeaveRoom });
    let room = &mgr.rooms[&1];
    assert_eq!(room.members.len(), 1);
    assert_eq!(room.host.as_str(), "B");
}

#[test]
fn last_member_leaving_closes_room() {
    let mut mgr = new_mgr();
    let _rx1 = reg(&mut mgr, 1);
    hello(&mut mgr, 1, "A");
    create_room(&mut mgr, 1);
    assert!(mgr.rooms.contains_key(&1));
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::LeaveRoom });
    assert!(!mgr.rooms.contains_key(&1));
}

#[test]
fn opponent_disconnect_pauses_running_game() {
    let mut mgr = new_mgr();
    let (_id, mut rx1, _rx2) = two_player_room(&mut mgr);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ToggleCountdown });
    mgr.tick(3.5, false);
    assert!(matches!(mgr.rooms[&1].phase, Phase::Playing));
    let _ = drain(&mut rx1); // clear GameStart

    mgr.handle(Command::Unregister { conn: 2 }); // opponent drops mid-game
    assert!(mgr.rooms[&1].sim.paused, "game should pause when opponent drops");
    assert!(has(&drain(&mut rx1), |m| matches!(m, ServerMessage::OpponentDisconnected)));
}

pub(super) fn running_game(mgr: &mut Manager) -> (mpsc::Receiver<bytes::Bytes>, mpsc::Receiver<bytes::Bytes>) {
    let (_id, rx1, rx2) = two_player_room(mgr);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ToggleCountdown });
    mgr.tick(3.5, false);
    assert!(mgr.rooms[&1].game_running(), "setup: game must be running");
    assert!(mgr.take_unsaved_matches().is_empty(), "setup: nothing decided yet");
    (rx1, rx2)
}

#[test]
fn countdown_refused_while_a_player_is_disconnected() {
    let mut mgr = new_mgr();
    let (_id, _rx1, _rx2) = two_player_room(&mut mgr);
    mgr.handle(Command::Unregister { conn: 2 });
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ToggleCountdown });
    assert!(matches!(mgr.rooms[&1].phase, Phase::Lobby));
}

#[test]
fn disconnect_during_countdown_cancels_it() {
    let mut mgr = new_mgr();
    let (_id, _rx1, _rx2) = two_player_room(&mut mgr);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ToggleCountdown });
    mgr.handle(Command::Unregister { conn: 2 });
    assert!(matches!(mgr.rooms[&1].phase, Phase::Lobby));
    mgr.tick(3.5, false);
    assert!(matches!(mgr.rooms[&1].phase, Phase::Lobby), "must not start later either");
}

#[test]
fn leaving_a_running_game_is_a_forfeit() {
    let mut mgr = new_mgr();
    let (_rx1, _rx2) = running_game(&mut mgr);
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::TogglePause });
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::LeaveRoom });
    let recs = mgr.take_unsaved_matches();
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0].winner_slot(), Some(1), "the player who stayed wins");
}

#[test]
fn creating_another_room_mid_game_is_a_forfeit() {
    let mut mgr = new_mgr();
    let (_rx1, _rx2) = running_game(&mut mgr);
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::CreateRoom { name: "escape".into() } });
    let recs = mgr.take_unsaved_matches();
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0].winner_slot(), Some(1));
}

#[test]
fn host_returning_to_lobby_mid_game_is_a_forfeit() {
    let mut mgr = new_mgr();
    let (_rx1, _rx2) = running_game(&mut mgr);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ReturnToLobby });
    let recs = mgr.take_unsaved_matches();
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0].winner_slot(), Some(2), "the host abandoned, the guest wins");
    assert!(matches!(mgr.rooms[&1].phase, Phase::Lobby));
}

#[test]
fn never_coming_back_is_a_forfeit() {
    let mut mgr = new_mgr();
    let (_rx1, _rx2) = running_game(&mut mgr);
    mgr.handle(Command::Unregister { conn: 2 });
    assert!(mgr.take_unsaved_matches().is_empty(), "a drop alone decides nothing");
    let b = mgr.rooms.get_mut(&1).unwrap().members.iter_mut().find(|m| m.token == "B").unwrap();
    b.disconnect_at = Some(Instant::now() - GRACE - Duration::from_secs(1));
    mgr.tick(STEP, false);
    let recs = mgr.take_unsaved_matches();
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0].winner_slot(), Some(1));
}

#[test]
fn leaving_while_opponent_is_disconnected_voids_the_game() {
    let mut mgr = new_mgr();
    let (_rx1, _rx2) = running_game(&mut mgr);
    mgr.handle(Command::Unregister { conn: 2 });
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::LeaveRoom });
    assert!(mgr.take_unsaved_matches().is_empty());
}

#[test]
fn leaving_a_finished_game_records_nothing_more() {
    let mut mgr = new_mgr();
    let (_rx1, _rx2) = running_game(&mut mgr);
    mgr.rooms.get_mut(&1).unwrap().sim.finished = true;
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::LeaveRoom });
    assert!(mgr.take_unsaved_matches().is_empty());
}

#[test]
fn restart_refused_while_the_game_is_undecided() {
    let mut mgr = new_mgr();
    let (_rx1, _rx2) = running_game(&mut mgr);
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::RequestRestart });
    assert!(mgr.rooms[&1].sim.last_restart.is_none());

    mgr.rooms.get_mut(&1).unwrap().sim.finished = true;
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::RequestRestart });
    assert!(mgr.rooms[&1].sim.last_restart.is_some(), "allowed once decided");
}

#[test]
fn room_with_only_disconnected_members_is_closed() {
    let mut mgr = new_mgr();
    let (_rx1, _rx2) = running_game(&mut mgr);
    mgr.handle(Command::Unregister { conn: 2 });
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::LeaveRoom });
    assert!(!mgr.rooms.contains_key(&1));
    assert!(mgr.public_room_list().is_empty());
}

#[test]
fn reconnecting_to_a_closed_room_lands_on_the_room_list() {
    let mut mgr = new_mgr();
    let (_rx1, _rx2) = running_game(&mut mgr);
    mgr.handle(Command::Unregister { conn: 2 });
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::LeaveRoom });
    let mut rx3 = reg(&mut mgr, 3);
    hello(&mut mgr, 3, "B");
    assert_eq!(mgr.clients.room_of(3), None);
    assert!(has(&drain(&mut rx3), |m| matches!(m, ServerMessage::RoomList { .. })));
}

#[test]
fn joining_your_own_room_keeps_it() {
    let mut mgr = new_mgr();
    let _rx1 = reg(&mut mgr, 1);
    hello(&mut mgr, 1, "A");
    create_room(&mut mgr, 1);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::JoinRoom { id: 1 } });
    assert!(mgr.rooms.contains_key(&1));
    assert_eq!(mgr.clients.room_of(1), Some(1));
}

pub(super) fn set_pause_policy(mgr: &mut Manager, policy: PausePolicy) {
    for _ in 0..3 {
        if mgr.rooms[&1].settings.pause == policy {
            return;
        }
        mgr.handle(Command::Client {
            conn: 1,
            msg: ClientMessage::SetRoomSetting { setting: RoomSetting::Pause, dir: 1 },
        });
    }
    assert_eq!(mgr.rooms[&1].settings.pause, policy, "host could not set the pause policy");
}

#[test]
fn pause_policy_everyone() {
    let mut mgr = new_mgr();
    let (_rx1, _rx2) = running_game(&mut mgr);
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::TogglePause });
    assert!(mgr.rooms[&1].sim.paused);
}

#[test]
fn pause_policy_host_only() {
    let mut mgr = new_mgr();
    let (_id, _rx1, _rx2) = two_player_room(&mut mgr);
    set_pause_policy(&mut mgr, PausePolicy::HostOnly);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ToggleCountdown });
    mgr.tick(3.5, false);

    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::TogglePause });
    assert!(!mgr.rooms[&1].sim.paused, "guest may not pause");
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::TogglePause });
    assert!(mgr.rooms[&1].sim.paused, "host may");
}

#[test]
fn pause_policy_nobody() {
    let mut mgr = new_mgr();
    let (_id, _rx1, _rx2) = two_player_room(&mut mgr);
    set_pause_policy(&mut mgr, PausePolicy::Nobody);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ToggleCountdown });
    mgr.tick(3.5, false);

    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::TogglePause });
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::TogglePause });
    assert!(!mgr.rooms[&1].sim.paused);
}

#[test]
fn pause_policy_is_host_and_lobby_only() {
    let mut mgr = new_mgr();
    let (_id, _rx1, _rx2) = two_player_room(&mut mgr);
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::SetRoomSetting { setting: RoomSetting::Pause, dir: 1 } });
    assert_eq!(mgr.rooms[&1].settings.pause, PausePolicy::Everyone, "guest cannot change it");

    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ToggleCountdown });
    mgr.tick(3.5, false);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::SetRoomSetting { setting: RoomSetting::Pause, dir: 1 } });
    assert_eq!(mgr.rooms[&1].settings.pause, PausePolicy::Everyone, "not mid-game");
}

#[test]
fn the_host_sets_the_board_size_the_match_is_played_on() {
    let mut mgr = new_mgr();
    let (_id, _rx1, _rx2) = two_player_room(&mut mgr);
    for (setting, dir) in [(RoomSetting::Columns, 1), (RoomSetting::Columns, 1), (RoomSetting::Rows, -1)] {
        mgr.handle(Command::Client { conn: 1, msg: ClientMessage::SetRoomSetting { setting, dir } });
    }
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ToggleCountdown });
    mgr.tick(3.5, false);
    let board = &mgr.rooms[&1].sim.boards[0];
    assert_eq!((board.width(), board.height()), (8, 12));
}

#[test]
fn opponent_cannot_lift_a_disconnect_pause() {
    let mut mgr = new_mgr();
    let (_rx1, _rx2) = running_game(&mut mgr);
    mgr.handle(Command::Unregister { conn: 2 });
    assert!(mgr.rooms[&1].sim.paused);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::TogglePause });
    assert!(mgr.rooms[&1].sim.paused);
}

#[test]
fn lobby_reports_disconnected_seats() {
    let mut mgr = new_mgr();
    let (_id, mut rx1, _rx2) = two_player_room(&mut mgr);
    let info = last_lobby(&drain(&mut rx1)).unwrap();
    assert_eq!((info.players, info.connected), (2, 2));

    mgr.handle(Command::Unregister { conn: 2 });
    let info = last_lobby(&drain(&mut rx1)).expect("host must be told");
    assert_eq!((info.players, info.connected), (2, 1));

    let _rx3 = reg(&mut mgr, 3);
    hello(&mut mgr, 3, "B");
    let info = last_lobby(&drain(&mut rx1)).expect("and told again on return");
    assert_eq!((info.players, info.connected), (2, 2));
}

#[test]
fn restart_refused_while_opponent_is_disconnected() {
    let mut mgr = new_mgr();
    let (_rx1, _rx2) = running_game(&mut mgr);
    mgr.rooms.get_mut(&1).unwrap().sim.finished = true;
    mgr.handle(Command::Unregister { conn: 2 });
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::RequestRestart });
    assert!(!mgr.rooms[&1].game_running());
    assert!(mgr.rooms[&1].sim.last_restart.is_none());
}

/// A room for up to `max` players, with `players` of them seated (conns 1..).
fn big_room(mgr: &mut Manager, max: u8, players: usize) -> Vec<mpsc::Receiver<bytes::Bytes>> {
    let mut rxs = vec![reg(mgr, 1)];
    hello(mgr, 1, "P1");
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::CreateRoom { name: "big".into() } });
    for _ in 2..max {
        mgr.handle(Command::Client {
            conn: 1,
            msg: ClientMessage::SetRoomSetting { setting: RoomSetting::MaxPlayers, dir: 1 },
        });
    }
    for conn in 2..=players as ConnId {
        rxs.push(reg(mgr, conn));
        hello(mgr, conn, &format!("P{conn}"));
        mgr.handle(Command::Client { conn, msg: ClientMessage::JoinRoom { id: 1 } });
    }
    rxs
}

/// A room where the host may seat CPUs, as on a debug server.
fn cpu_room(mgr: &mut Manager, max: u8, players: usize) -> Vec<mpsc::Receiver<bytes::Bytes>> {
    let rxs = big_room(mgr, max, players);
    mgr.rooms.get_mut(&1).expect("the room").cpu_seats = true;
    rxs
}

fn start(mgr: &mut Manager) {
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ToggleCountdown });
    mgr.tick(3.5, false);
}

#[test]
fn a_room_seats_as_many_players_as_its_setting() {
    let mut mgr = new_mgr();
    let _rxs = big_room(&mut mgr, 3, 3);
    assert_eq!(mgr.rooms[&1].members.len(), 3);
    let _rx = reg(&mut mgr, 9);
    hello(&mut mgr, 9, "late");
    mgr.handle(Command::Client { conn: 9, msg: ClientMessage::JoinRoom { id: 1 } });
    assert_eq!(mgr.rooms[&1].members.len(), 3, "the fourth is refused");
    start(&mut mgr);
    assert_eq!(mgr.rooms[&1].sim.boards.len(), 3);
}

#[test]
fn one_team_alone_cannot_start() {
    let mut mgr = new_mgr();
    let _rxs = big_room(&mut mgr, 3, 3);
    for conn in 1..=3 {
        mgr.handle(Command::Client { conn, msg: ClientMessage::SetTeam { team: Some(2) } });
    }
    start(&mut mgr);
    assert!(matches!(mgr.rooms[&1].phase, Phase::Lobby), "nobody to play against");
    mgr.handle(Command::Client { conn: 3, msg: ClientMessage::SetTeam { team: None } });
    start(&mut mgr);
    assert!(mgr.rooms[&1].game_running());
    assert_eq!(mgr.rooms[&1].sim.teams[0], mgr.rooms[&1].sim.teams[1]);
    assert_ne!(mgr.rooms[&1].sim.teams[0], mgr.rooms[&1].sim.teams[2]);
}

#[test]
fn a_team_is_picked_in_the_lobby_only_and_must_exist() {
    let mut mgr = new_mgr();
    let _rxs = big_room(&mut mgr, 3, 3);
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::SetTeam { team: Some(shared::MAX_TEAMS + 1) } });
    assert_eq!(mgr.rooms[&1].members[1].team, None);
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::SetTeam { team: Some(1) } });
    assert_eq!(mgr.rooms[&1].members[1].team, Some(1));
    start(&mut mgr);
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::SetTeam { team: None } });
    assert_eq!(mgr.rooms[&1].members[1].team, Some(1), "not during a game");
}

#[test]
fn the_seats_never_drop_below_who_is_seated() {
    let mut mgr = new_mgr();
    let _rxs = big_room(&mut mgr, 4, 3);
    for _ in 0..5 {
        mgr.handle(Command::Client {
            conn: 1,
            msg: ClientMessage::SetRoomSetting { setting: RoomSetting::MaxPlayers, dir: -1 },
        });
    }
    assert_eq!(mgr.rooms[&1].settings.max_players, 3);
}

#[test]
fn a_player_leaving_mid_game_is_out_and_the_others_play_on() {
    let mut mgr = new_mgr();
    let mut rxs = big_room(&mut mgr, 3, 3);
    start(&mut mgr);
    for rx in &mut rxs {
        drain(rx);
    }
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::LeaveRoom });
    assert!(mgr.rooms[&1].game_running(), "two players are still in");
    assert!(!mgr.rooms[&1].sim.alive(1));
    assert!(mgr.take_unsaved_matches().is_empty());
    for i in [0, 2] {
        assert!(last_lobby(&drain(&mut rxs[i])).is_none(), "nobody is sent back to the lobby");
    }
    mgr.handle(Command::Client { conn: 3, msg: ClientMessage::LeaveRoom });
    let recs = mgr.take_unsaved_matches();
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0].winner_slot(), Some(1));
    assert_eq!(recs[0].players.len(), 3);
}

#[test]
fn a_late_comer_watches_then_plays_the_next_game() {
    let mut mgr = new_mgr();
    let _rxs = big_room(&mut mgr, 3, 2);
    start(&mut mgr);
    let mut late = reg(&mut mgr, 9);
    hello(&mut mgr, 9, "late");
    mgr.handle(Command::Client { conn: 9, msg: ClientMessage::JoinRoom { id: 1 } });
    let info = last_lobby(&drain(&mut late)).expect("a lobby");
    assert_eq!(info.your_slot, 0, "watching the running game");
    let before = mgr.rooms[&1].sim.queued_inputs.iter().map(Vec::len).sum::<usize>();
    let now = mgr.rooms[&1].sim.tick;
    super::game::press(&mut mgr, 9, 1, now);
    let after = mgr.rooms[&1].sim.queued_inputs.iter().map(Vec::len).sum::<usize>();
    assert_eq!(before, after, "no board to play");

    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::LeaveRoom });
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ReturnToLobby });
    start(&mut mgr);
    assert_eq!(mgr.rooms[&1].sim.boards.len(), 2, "host and late comer");
    assert_eq!(mgr.rooms[&1].members[1].game_slot, Some(1));
}

/// The slot and the number of names of the last game start.
fn game_start(msgs: &[ServerMessage]) -> Option<(u8, usize)> {
    msgs.iter().rev().find_map(|m| match m {
        ServerMessage::GameStart { your_slot, names, .. } => Some((*your_slot, names.len())),
        _ => None,
    })
}

#[test]
fn a_restart_after_a_leave_tells_each_player_their_new_slot() {
    let mut mgr = new_mgr();
    let mut rxs = big_room(&mut mgr, 3, 3);
    start(&mut mgr);
    for (i, rx) in rxs.iter_mut().enumerate() {
        assert_eq!(game_start(&drain(rx)), Some((slot_byte(i + 1), 3)));
    }
    mgr.rooms.get_mut(&1).unwrap().sim.finished = true;
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::LeaveRoom });
    mgr.handle(Command::Client { conn: 3, msg: ClientMessage::RequestRestart });
    assert_eq!(game_start(&drain(&mut rxs[0])), Some((1, 2)));
    assert_eq!(game_start(&drain(&mut rxs[2])), Some((2, 2)));
}

#[test]
fn a_manual_target_is_a_slot_from_one() {
    let mut mgr = new_mgr();
    let _rxs = big_room(&mut mgr, 3, 3);
    start(&mut mgr);
    mgr.handle(Command::Client {
        conn: 1,
        msg: ClientMessage::SetTargeting { targeting: shared::Targeting::Manual(3) },
    });
    mgr.tick(0.02, true);
    assert_eq!(mgr.rooms[&1].sim.targets[0], Some(2));
}

/// The slots of a state, whole boards or thumbnails, as `('S', ..)` or
/// `('T', ..)`.
fn slots_of(msg: &ServerMessage) -> Option<(char, Vec<u8>)> {
    match msg {
        ServerMessage::StateUpdate { players, .. } => Some(('S', players.iter().map(|p| p.slot).collect())),
        ServerMessage::Thumbs { thumbs, .. } => Some(('T', thumbs.iter().map(|t| t.slot).collect())),
        _ => None,
    }
}

fn update_slots(msgs: &[ServerMessage]) -> Vec<Vec<u8>> {
    msgs.iter().filter_map(slots_of).filter(|(kind, _)| *kind == 'S').map(|(_, slots)| slots).collect()
}

/// What `rx` got over 12 ticks: how often each board came whole and how
/// often the thumbnails came.
fn twelve_ticks(mgr: &mut Manager, rx: &mut mpsc::Receiver<bytes::Bytes>) -> (Vec<(char, Vec<u8>)>, usize) {
    drain(rx);
    for _ in 0..12 {
        mgr.tick(1.0 / 60.0, true);
    }
    let seen: Vec<_> = drain(rx).iter().filter_map(slots_of).collect();
    let small = seen.iter().filter(|s| **s == ('T', vec![1, 2, 3])).count();
    (seen.into_iter().filter(|(kind, _)| *kind == 'S').collect(), small)
}

#[test]
fn with_three_boards_the_others_come_small_ten_times_a_second() {
    let mut mgr = new_mgr();
    let mut rxs = big_room(&mut mgr, 3, 3);
    start(&mut mgr);
    let mut watcher = reg(&mut mgr, 8);
    hello(&mut mgr, 8, "W");
    mgr.handle(Command::Client { conn: 8, msg: ClientMessage::Spectate { id: 1 } });
    for rx in &mut rxs {
        drain(rx);
    }
    let (whole, small) = twelve_ticks(&mut mgr, &mut rxs[1]);
    assert_eq!(whole, vec![('S', vec![2]); 12], "a player's own board every tick");
    assert_eq!(small, 2);
    let (whole, small) = twelve_ticks(&mut mgr, &mut watcher);
    assert_eq!(whole, vec![('S', vec![1]); 12], "a spectator follows the first board");
    assert_eq!(small, 2);
}

#[test]
fn a_late_comer_in_a_big_room_watches_like_a_spectator() {
    let mut mgr = new_mgr();
    let _rxs = big_room(&mut mgr, 4, 3);
    start(&mut mgr);
    let mut late = reg(&mut mgr, 9);
    hello(&mut mgr, 9, "late");
    mgr.handle(Command::Client { conn: 9, msg: ClientMessage::JoinRoom { id: 1 } });
    assert_eq!(mgr.rooms[&1].game_slot_of_conn(9), None, "setup: no board this game");
    let (whole, small) = twelve_ticks(&mut mgr, &mut late);
    assert_eq!(whole, vec![('S', vec![1]); 12]);
    assert_eq!(small, 2);
    mgr.handle(Command::Client { conn: 9, msg: ClientMessage::Follow { slot: 2 } });
    let (whole, _) = twelve_ticks(&mut mgr, &mut late);
    assert_eq!(whole, vec![('S', vec![2]); 12]);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::Follow { slot: 3 } });
    assert!(!mgr.rooms[&1].follows.contains_key(&1), "a player watches their own board");
}

#[test]
fn a_spectator_picks_the_board_it_watches_large_until_the_next_game() {
    let mut mgr = new_mgr();
    let _rxs = big_room(&mut mgr, 3, 3);
    start(&mut mgr);
    let mut watcher = reg(&mut mgr, 8);
    hello(&mut mgr, 8, "W");
    mgr.handle(Command::Client { conn: 8, msg: ClientMessage::Spectate { id: 1 } });
    mgr.handle(Command::Client { conn: 8, msg: ClientMessage::Follow { slot: 3 } });
    let (whole, _) = twelve_ticks(&mut mgr, &mut watcher);
    assert_eq!(whole, vec![('S', vec![3]); 12]);
    for slot in [0, 4] {
        mgr.handle(Command::Client { conn: 8, msg: ClientMessage::Follow { slot } });
    }
    assert_eq!(mgr.rooms[&1].follows[&8], 2, "no such board");
    sim_of(&mut mgr).finished = true;
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::RequestRestart });
    let (whole, _) = twelve_ticks(&mut mgr, &mut watcher);
    assert_eq!(whole, vec![('S', vec![1]); 12], "a new game starts on the first board");
}

#[test]
fn a_duel_sends_both_boards_every_tick() {
    let mut mgr = new_mgr();
    let (_rx1, mut rx2) = running_game(&mut mgr);
    drain(&mut rx2);
    for _ in 0..4 {
        mgr.tick(1.0 / 60.0, true);
    }
    let seen = update_slots(&drain(&mut rx2));
    assert!(seen.len() == 4 && seen.iter().all(|s| s.len() == 2));
}

fn games_seen(msgs: &[ServerMessage]) -> (Vec<u32>, Vec<u32>) {
    let starts = msgs
        .iter()
        .filter_map(|m| match m {
            ServerMessage::GameStart { game, .. } => Some(*game),
            _ => None,
        })
        .collect();
    let mut states: Vec<u32> = msgs
        .iter()
        .filter_map(|m| match m {
            ServerMessage::StateUpdate { game, .. } => Some(*game),
            _ => None,
        })
        .collect();
    states.dedup();
    (starts, states)
}

#[test]
fn each_game_of_a_room_has_its_number() {
    let mut mgr = new_mgr();
    let (mut rx1, _rx2) = running_game(&mut mgr);
    mgr.tick(1.0 / 60.0, true);
    let (_, first) = games_seen(&drain(&mut rx1));
    mgr.rooms.get_mut(&1).unwrap().sim.finished = true;
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::RequestRestart });
    mgr.tick(1.0 / 60.0, true);
    let (starts, states) = games_seen(&drain(&mut rx1));
    assert_eq!(first.len(), 1);
    assert_eq!(starts, [first[0] + 1]);
    assert_eq!(states, starts, "the new game's updates carry its number");
}

fn datagram_slots(boards: &[bytes::Bytes]) -> Vec<(char, Vec<u8>)> {
    boards.iter().map(|b| shared::decode(b).as_ref().and_then(slots_of).expect("a state")).collect()
}

#[test]
fn a_datagram_link_gets_its_own_board_alone_and_the_others_small() {
    let mut mgr = new_mgr();
    let (tx, _rx) = mpsc::channel(CLIENT_CHAN_CAP);
    let (states_tx, mut states) = mpsc::channel(64);
    mgr.handle(Command::Register { conn: 9, sender: tx, states: Some(states_tx) });
    let _rxs = big_room(&mut mgr, 3, 3);
    start(&mut mgr);
    hello(&mut mgr, 9, "W");
    mgr.handle(Command::Client { conn: 9, msg: ClientMessage::Spectate { id: 1 } });
    let mut player = mgr.rooms[&1].members[1].conn.expect("seated");
    let (ptx, _prx) = mpsc::channel(CLIENT_CHAN_CAP);
    let (pstates_tx, mut pstates) = mpsc::channel(64);
    mgr.handle(Command::Unregister { conn: player });
    player = 10;
    mgr.handle(Command::Register { conn: player, sender: ptx, states: Some(pstates_tx) });
    hello(&mut mgr, player, "P2");
    for _ in 0..6 {
        mgr.tick(1.0 / 60.0, true);
    }
    for (rx, own) in [(&mut states, 1), (&mut pstates, 2)] {
        let got: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).map(|b| datagram_slots(&b)).collect();
        let alone = [('S', vec![own])];
        let with_thumbs = [('S', vec![own]), ('T', vec![1, 2, 3])];
        assert_eq!(got.iter().filter(|t| t.as_slice() == alone).count(), 5, "{got:?}");
        assert_eq!(got.iter().filter(|t| t.as_slice() == with_thumbs).count(), 1, "{got:?}");
    }
}

#[test]
fn the_thumbnails_of_a_big_room_are_packed_into_datagrams_that_fit() {
    let mut mgr = new_mgr();
    let players = 99;
    let _rxs = big_room(&mut mgr, 2, 1);
    mgr.rooms.get_mut(&1).unwrap().settings.max_players = players;
    let _rxs: Vec<_> = (2..=ConnId::from(players))
        .map(|conn| {
            let rx = reg(&mut mgr, conn);
            hello(&mut mgr, conn, &format!("P{conn}"));
            mgr.handle(Command::Client { conn, msg: ClientMessage::JoinRoom { id: 1 } });
            rx
        })
        .collect();
    assert_eq!(mgr.rooms[&1].members.len(), usize::from(players), "setup");
    start(&mut mgr);
    let colours = [PuyoType::Red, PuyoType::Green, PuyoType::Blue, PuyoType::Yellow, PuyoType::Purple];
    let mut noise = 7u32;
    for board in &mut sim_of(&mut mgr).boards {
        let h = board.height();
        for cell in board.cells_mut().rows_mut().skip(h - 10).flatten() {
            noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            *cell = Some(colours[(noise >> 16) as usize % colours.len()]);
        }
    }
    let (tx, _rx) = mpsc::channel(CLIENT_CHAN_CAP);
    let (states_tx, mut states) = mpsc::channel(64);
    mgr.handle(Command::Register { conn: 500, sender: tx, states: Some(states_tx) });
    hello(&mut mgr, 500, "W");
    mgr.handle(Command::Client { conn: 500, msg: ClientMessage::Spectate { id: 1 } });
    for _ in 0..6 {
        mgr.tick(1.0 / 60.0, true);
    }
    let datagrams =
        std::iter::from_fn(|| states.try_recv().ok()).find(|d| d.len() > 1).expect("thumbnails within six ticks");
    assert!(datagrams.iter().all(|d| d.len() <= DATAGRAM_BUDGET));
    let thumbs: Vec<_> = datagram_slots(&datagrams).into_iter().filter(|(kind, _)| *kind == 'T').collect();
    assert!(thumbs.len() > 1, "99 boards in one datagram");
    let slots: Vec<u8> = thumbs.into_iter().flat_map(|(_, s)| s).collect();
    assert_eq!(slots, (1..=players).collect::<Vec<_>>());
}

#[test]
fn a_new_game_aims_at_random_as_the_client_shows() {
    let mut mgr = new_mgr();
    let _rxs = big_room(&mut mgr, 3, 3);
    start(&mut mgr);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::SetTargeting { targeting: shared::Targeting::Danger } });
    assert_eq!(mgr.rooms[&1].sim.targeting[0], shared::Targeting::Danger);
    mgr.rooms.get_mut(&1).unwrap().sim.finished = true;
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::RequestRestart });
    assert_eq!(mgr.rooms[&1].sim.targeting[0], shared::Targeting::Random);
}

#[test]
fn only_the_host_seats_cpus_and_only_up_to_the_seats() {
    let mut mgr = new_mgr();
    let _rxs = cpu_room(&mut mgr, 3, 2);
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::AddCpu });
    assert_eq!(mgr.rooms[&1].members.len(), 2, "a guest seated a CPU");
    for _ in 0..3 {
        mgr.handle(Command::Client { conn: 1, msg: ClientMessage::AddCpu });
    }
    let room = &mgr.rooms[&1];
    assert_eq!(room.members.len(), 3, "past the seats");
    assert!(room.members[2].cpu.is_some() && room.members[2].conn.is_none());
    assert_eq!(room.spectator_info().connected, 3, "a CPU counts as there");
}

#[test]
fn the_host_changes_and_removes_a_cpu_in_the_lobby() {
    let mut mgr = new_mgr();
    let _rxs = cpu_room(&mut mgr, 3, 2);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::AddCpu });
    let set = |conn, slot, team| Command::Client {
        conn,
        msg: ClientMessage::SetCpu { slot, difficulty: Difficulty::Pro, style: Style::Counter, team },
    };
    mgr.handle(set(1, 2, Some(1)));
    assert!(mgr.rooms[&1].members[1].cpu.is_none(), "slot 2 is a player, not a CPU");
    mgr.handle(set(2, 3, Some(1)));
    assert_eq!(mgr.rooms[&1].spectator_info().cpus[2], Some((Difficulty::Normal, Style::ALL[2])));
    mgr.handle(set(1, 3, Some(1)));
    let info = mgr.rooms[&1].spectator_info();
    assert_eq!(info.cpus[2], Some((Difficulty::Pro, Style::Counter)));
    assert_eq!((info.teams[2], info.names[2].as_str()), (Some(1), "Personnage 4 (Pro)"));
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::RemoveCpu { slot: 2 } });
    assert_eq!(mgr.rooms[&1].members.len(), 3, "a player is not removed as a CPU");
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::RemoveCpu { slot: 3 } });
    assert_eq!(mgr.rooms[&1].members.len(), 2);
}

#[test]
fn a_cpu_plays_its_seat_and_the_game_is_not_kept() {
    let mut mgr = new_mgr();
    let mut rxs = cpu_room(&mut mgr, 2, 1);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::AddCpu });
    start(&mut mgr);
    assert!(mgr.rooms[&1].game_running(), "the CPU did not count as a side");
    let first = mgr.rooms[&1].sim.boards[1].piece_id;
    for _ in 0..5 * 60 * 60 {
        mgr.tick(1.0 / 60.0, false);
        if mgr.rooms[&1].sim.finished {
            break;
        }
    }
    let room = &mgr.rooms[&1];
    assert!(room.sim.boards[1].piece_id > first + 3, "the CPU placed no pairs");
    assert!(room.sim.finished, "the idle player never lost");
    assert!(room.sim.won(1) && !room.sim.won(0));
    assert!(mgr.take_unsaved_matches().is_empty(), "a game against a CPU was recorded");
    let last = drain(&mut rxs[0])
        .into_iter()
        .rev()
        .find_map(|m| match m {
            ServerMessage::StateUpdate { players, .. } => Some(players),
            _ => None,
        })
        .expect("the end of the game was never sent");
    let board = |slot| &last.iter().find(|p| p.slot == slot).expect("every board").board;
    assert_eq!(board(1).state(), shared::GameState::GameOver);
    assert_ne!(board(2).state(), shared::GameState::GameOver, "the winner shown out");
}

#[test]
fn a_room_left_to_its_cpus_closes() {
    let mut mgr = new_mgr();
    let _rxs = cpu_room(&mut mgr, 3, 2);
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::AddCpu });
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::LeaveRoom });
    assert_eq!(mgr.rooms[&1].host.as_str(), "P2", "a CPU became host");
    mgr.handle(Command::Client { conn: 2, msg: ClientMessage::LeaveRoom });
    assert!(!mgr.rooms.contains_key(&1));
}

#[test]
#[ignore = "prints what a tick of a room full of CPUs costs"]
fn report_cpu_room_cost() {
    for difficulty in [Difficulty::Normal, Difficulty::Pro] {
        let mut mgr = new_mgr();
        let _rxs = cpu_room(&mut mgr, 16, 1);
        for _ in 0..15 {
            mgr.handle(Command::Client { conn: 1, msg: ClientMessage::AddCpu });
        }
        for slot in 2..=16 {
            mgr.handle(Command::Client {
                conn: 1,
                msg: ClientMessage::SetCpu { slot, difficulty, style: Style::Balanced, team: None },
            });
        }
        start(&mut mgr);
        let ticks = 60 * 60;
        let mut times: Vec<(f64, u32)> = (0..ticks)
            .map(|i| {
                let tick = std::time::Instant::now();
                mgr.tick(1.0 / 60.0, true);
                (tick.elapsed().as_secs_f64() * 1000.0, i)
            })
            .collect();
        let average = times.iter().map(|t| t.0).sum::<f64>() / f64::from(ticks);
        times.sort_by(|a, b| a.0.total_cmp(&b.0));
        let at = |q: f64| times[((times.len() - 1) as f64 * q) as usize].0;
        let worst: Vec<String> = times.iter().rev().take(5).map(|(ms, i)| format!("{ms:.1} ms at tick {i}")).collect();
        println!(
            "{difficulty:?}: {average:.2} ms per tick on average, p99 {:.2} ms, p99.9 {:.2} ms, worst {worst:?}",
            at(0.99),
            at(0.999)
        );
    }
}

#[test]
fn a_release_server_seats_no_cpu() {
    let mut mgr = new_mgr();
    let mut rxs = big_room(&mut mgr, 3, 1);
    mgr.rooms.get_mut(&1).expect("the room").cpu_seats = false;
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::AddCpu });
    assert_eq!(mgr.rooms[&1].members.len(), 1, "a CPU was seated");
    mgr.handle(Command::Client {
        conn: 1,
        msg: ClientMessage::SetRoomSetting { setting: RoomSetting::MaxPlayers, dir: 1 },
    });
    let lobby = last_lobby(&drain(&mut rxs[0])).expect("a lobby");
    assert!(!lobby.cpu_seats, "the client was offered CPUs");
}

/// `n` guests, each sent to the Puyo 99 lobby.
fn puyo99_guests(mgr: &mut Manager, n: ConnId) -> Vec<mpsc::Receiver<bytes::Bytes>> {
    (1..=n)
        .map(|conn| {
            let rx = reg(mgr, conn);
            hello(mgr, conn, &format!("P{conn}"));
            mgr.handle(Command::Client { conn, msg: ClientMessage::JoinPuyo99 });
            rx
        })
        .collect()
}

/// Makes the Puyo 99 lobby `id` due to fill.
fn puyo99_due(mgr: &mut Manager, id: RoomId) {
    let room = mgr.rooms.get_mut(&id).expect("the lobby");
    room.puyo99.as_mut().expect("a Puyo 99 room").fill_at = Some(Instant::now());
}

#[test]
fn puyo99_seats_everyone_in_one_unlisted_lobby_with_no_host() {
    let mut mgr = new_mgr();
    let mut rxs = puyo99_guests(&mut mgr, 3);
    assert_eq!(mgr.rooms.len(), 1);
    let info = last_lobby(&drain(&mut rxs[2])).expect("a lobby");
    assert_eq!((info.players, info.settings.max_players), (3, config::PUYO99_PLAYERS));
    let left = info.puyo99.expect("a Puyo 99 lobby");
    assert!(left > config::PUYO99_WAIT_SECS - 5 && left <= config::PUYO99_WAIT_SECS, "{left} s left");
    let first = last_lobby(&drain(&mut rxs[0])).expect("a lobby");
    assert!(!first.is_host, "the first one in was made host");
    assert!(mgr.public_room_list().is_empty(), "the lobby is listed");

    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::ToggleCountdown });
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::SetTeam { team: Some(1) } });
    mgr.handle(Command::Client { conn: 1, msg: ClientMessage::AddCpu });
    mgr.tick(1.0 / 60.0, false);
    let room = &mgr.rooms[&1];
    assert!(matches!(room.phase, Phase::Lobby), "a player started it");
    assert!(room.members.iter().all(|m| m.team.is_none() && m.cpu.is_none()));
}

#[test]
fn puyo99_fills_with_cpus_of_all_kinds_when_due_and_starts() {
    let mut mgr = new_mgr();
    let mut rxs = puyo99_guests(&mut mgr, 2);
    mgr.tick(1.0 / 60.0, false);
    assert_eq!(mgr.rooms[&1].members.len(), 2, "filled before it was due");
    puyo99_due(&mut mgr, 1);
    mgr.tick(1.0 / 60.0, false);
    let room = &mgr.rooms[&1];
    assert_eq!(room.members.len(), usize::from(config::PUYO99_PLAYERS));
    let cpus: Vec<_> = room.members.iter().filter_map(|m| m.cpu.as_ref()).collect();
    assert_eq!(cpus.len(), 97);
    // 97 picks at random leave out one of 6 characters about once in 10 million.
    assert!(Style::ALL.iter().all(|&s| cpus.iter().any(|c| c.style == s)), "a character is missing");
    assert!(Difficulty::ALL.iter().all(|&d| cpus.iter().any(|c| c.difficulty == d)), "a strength is missing");
    let info = last_lobby(&drain(&mut rxs[0])).expect("a lobby");
    assert_eq!((info.puyo99, info.players), (Some(0), config::PUYO99_PLAYERS));
    assert!(info.countdown.is_some(), "no countdown");

    // The one who comes now opens the next lobby; a disconnection stops nothing.
    let _late = puyo99_guests_from(&mut mgr, 50);
    assert_eq!(mgr.clients.room_of(50), Some(2));
    mgr.handle(Command::Unregister { conn: 2 });
    mgr.tick(6.0, false);
    assert!(mgr.rooms[&1].game_running(), "the game did not start");
    mgr.tick(1.0 / 60.0, false);
    assert!(!mgr.rooms[&1].sim.paused, "a disconnection paused 98 others");
}

/// A guest numbered `conn`, sent to the Puyo 99 lobby.
fn puyo99_guests_from(mgr: &mut Manager, conn: ConnId) -> mpsc::Receiver<bytes::Bytes> {
    let rx = reg(mgr, conn);
    hello(mgr, conn, &format!("P{conn}"));
    mgr.handle(Command::Client { conn, msg: ClientMessage::JoinPuyo99 });
    rx
}

#[test]
fn a_full_puyo99_lobby_starts_without_waiting() {
    let mut mgr = new_mgr();
    let _rxs = puyo99_guests(&mut mgr, ConnId::from(config::PUYO99_PLAYERS));
    assert_eq!(mgr.rooms.len(), 1);
    mgr.tick(1.0 / 60.0, false);
    let room = &mgr.rooms[&1];
    assert!(matches!(room.phase, Phase::CountingDown(_)), "a full lobby still waits");
    assert!(room.members.iter().all(|m| m.cpu.is_none()));
}

#[test]
#[ignore = "prints what a tick of a Puyo 99 room of CPUs costs"]
fn report_puyo99_cost() {
    let mut mgr = new_mgr();
    let _rxs = puyo99_guests(&mut mgr, 1);
    puyo99_due(&mut mgr, 1);
    mgr.tick(1.0 / 60.0, false);
    mgr.tick(6.0, false);
    assert!(mgr.rooms[&1].game_running());
    let ticks = 60 * 60;
    let mut times: Vec<f64> = (0..ticks)
        .map(|_| {
            let tick = std::time::Instant::now();
            mgr.tick(1.0 / 60.0, true);
            tick.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    let average = times.iter().sum::<f64>() / f64::from(ticks);
    times.sort_by(f64::total_cmp);
    let alive = mgr.rooms[&1].sim.teams_alive().len();
    let placed: u32 = mgr.rooms[&1].sim.pieces_placed.iter().sum();
    println!(
        "Puyo 99: {average:.2} ms per tick on average, p99 {:.2} ms, worst {:.2} ms; {alive} alive after a minute, {placed} pieces placed",
        times[times.len() * 99 / 100],
        times[times.len() - 1]
    );
}
