use aero::draw::Draw;
use aero::geom::Color;
use aero::image::Image;
use aero::input::KeyCode;
use shared::api::Profile;
use shared::{config, ClientMessage};

use crate::connection::{now_secs, Connection};
use crate::http::{self, Json};
use crate::nav::Transition;
use crate::state::{Screen, State};
use crate::theme::{self, paper};
use crate::tick::Tick;
use crate::ui::paper::{dashed_box, panel, Sheet};
use crate::ui::{Face, Fonts, Gui, Hint, Rect, Typeset};

#[derive(Default)]
pub enum Search {
    #[default]
    Idle,
    Searching {
        since: f64,
    },
    Found {
        since: f64,
        opponent: String,
        opponent_elo: i32,
        opponent_avatar: Option<String>,
        deadline: f64,
        accepted: bool,
    },
}

#[derive(Default)]
pub struct RankedView {
    pub search: Search,
    cooldown_until: Option<f64>,
    stats: Option<Profile>,
    stats_slot: Option<Json<Profile>>,
}

impl RankedView {
    fn cooldown_left(&self) -> Option<u64> {
        let left = self.cooldown_until? - now_secs();
        (left > 0.0).then(|| left.ceil() as u64)
    }

    fn casual_missing(&self) -> Option<i64> {
        let played = self.stats.as_ref()?.casual_matches;
        (played < config::RANKED_MIN_CASUAL).then(|| config::RANKED_MIN_CASUAL - played)
    }

    fn since(&self) -> Option<f64> {
        match self.search {
            Search::Idle => None,
            Search::Searching { since } | Search::Found { since, .. } => Some(since),
        }
    }

    pub fn match_found(
        &mut self,
        opponent: String,
        opponent_elo: i32,
        opponent_avatar: Option<String>,
        secs: u32,
    ) -> bool {
        let Some(since) = self.since() else {
            return false;
        };
        self.search = Search::Found {
            since,
            opponent,
            opponent_elo,
            opponent_avatar,
            deadline: now_secs() + f64::from(secs),
            accepted: false,
        };

        true
    }

    pub fn match_cancelled(&mut self, requeued: bool) {
        self.search = match self.since() {
            Some(since) if requeued => Search::Searching { since },
            _ => Search::Idle,
        };
    }

    pub fn cooldown(&mut self, secs: u32) {
        self.search = Search::Idle;
        self.cooldown_until = Some(now_secs() + f64::from(secs));
    }

    pub fn stop(&mut self) {
        self.search = Search::Idle;
    }

    pub fn resume_search(&mut self) -> bool {
        let Some(since) = self.since() else {
            return false;
        };
        self.search = Search::Searching { since };

        true
    }
}

/// The kit's panel in the middle, and under it the dashed box, the second button and the main one, as in the lobby.
const PANEL: Rect = Rect::new(250.0, 110.0, 460.0, 250.0);
const STATUS: Rect = Rect::new(70.0, 394.0, 400.0, 52.0);
const SECOND: Rect = Rect::new(500.0, 394.0, 150.0, 52.0);
const MAIN: Rect = Rect::new(680.0, 394.0, 230.0, 52.0);

pub fn enter(state: &mut State) -> Transition {
    state.notice.clear();
    state.room = None;
    let ranked = &mut state.ranked;
    ranked.search = Search::Idle;
    ranked.stats_slot = state.auth.as_ref().map(|auth| http::get_user(auth.user_id, Some(auth.token.clone())).json());

    Transition::To(Screen::Ranked)
}

fn exit(state: &mut State) -> Transition {
    state.net.conn.disconnect();

    Transition::To(Screen::PlayMenu)
}

fn start_search(state: &mut State) {
    state.notice.clear();
    state.ranked.search = Search::Searching { since: now_secs() };

    if state.net.conn.is_live() {
        state.net.conn.send(&ClientMessage::JoinQueue);
    } else {
        state.net.conn.connect(now_secs());
    }
}

fn stop_search(conn: &mut Connection, ranked: &mut RankedView) {
    conn.send(&ClientMessage::LeaveQueue);
    ranked.search = Search::Idle;
}

fn poll_stats(ranked: &mut RankedView) {
    if let Some(Ok(stats)) = http::take(&mut ranked.stats_slot) {
        ranked.stats = Some(stats);
    }
}

/// The screen's buttons, as they stand for the search's state.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pressed {
    /// Search, or accept the match found.
    Main,
    /// Back, or refuse the match found.
    Second,
    /// Cancel the search or the accepted match.
    Single,
    /// The sheet's back button: leave, or stop what is going on.
    Back,
}

/// What Enter and Escape stand for; the clicks are in [`show`].
pub fn update(tick: &Tick, state: &mut State) -> Transition {
    poll_stats(&mut state.ranked);
    if state.room.as_ref().is_some_and(|r| r.info.ranked.is_some()) {
        return Transition::Stay;
    }
    if tick.pressed(KeyCode::Enter) {
        act(state, Pressed::Main)
    } else if tick.back() {
        act(state, escape(&state.ranked))
    } else {
        Transition::Stay
    }
}

/// What Escape and the back button stand for.
const fn escape(ranked: &RankedView) -> Pressed {
    match ranked.search {
        Search::Idle | Search::Found { accepted: false, .. } => Pressed::Second,
        Search::Searching { .. } | Search::Found { accepted: true, .. } => Pressed::Single,
    }
}

fn act(state: &mut State, pressed: Pressed) -> Transition {
    match (&state.ranked.search, pressed) {
        (Search::Idle, Pressed::Main) => {
            if state.ranked.cooldown_left().is_none() && state.ranked.casual_missing().is_none() {
                start_search(state);
            }
        }
        (Search::Idle, Pressed::Second) => return exit(state),
        (Search::Found { accepted: false, .. }, Pressed::Main) => {
            if let Search::Found { accepted, .. } = &mut state.ranked.search {
                *accepted = true;
            }
            state.net.conn.send(&ClientMessage::AcceptMatch);
        }
        (Search::Searching { .. } | Search::Found { .. }, Pressed::Second | Pressed::Single) => {
            stop_search(&mut state.net.conn, &mut state.ranked);
        }
        _ => {}
    }
    Transition::Stay
}

fn clock(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

pub fn show(ui: &mut aero::ui::Ui<'_>, gui: &mut Gui, state: &mut State) -> Transition {
    match paint(ui, gui, state) {
        Some(Pressed::Back) => act(state, escape(&state.ranked)),
        Some(pressed) => act(state, pressed),
        None => Transition::Stay,
    }
}

/// What the screen shows for the search's state: the panel's lines, the dashed box's text, and the buttons.
struct Look {
    panel: Panel,
    status: String,
    second: Option<&'static str>,
    /// The main button's label, and whether it may be pressed.
    main: Option<(String, bool)>,
}

enum Panel {
    /// The player's ELO and record, before a search.
    Own { elo: i32, record: Option<String> },
    /// The time waited.
    Searching { waited: String },
    /// The opponent, and what is left of the time to accept, from 1 down to 0.
    Found { name: String, elo: i32, left: Option<f32> },
}

fn look(state: &State, dots: &str) -> Look {
    let ranked = &state.ranked;
    let first_to = format!("Premier à {} manches.", config::RANKED_WINS);
    if let Some((lobby, series)) = state.room.as_ref().and_then(|r| Some((&r.info, r.info.ranked.as_ref()?))) {
        let status = match lobby.countdown {
            Some(n) => format!("La série commence dans {n}…"),
            None => format!("{first_to} La série va commencer."),
        };
        let panel = Panel::Found { name: series.opponent.clone(), elo: series.opponent_elo, left: None };
        return Look { panel, status, second: None, main: None };
    }
    match &ranked.search {
        Search::Idle => {
            let elo = state.auth.as_ref().map_or(0, |a| a.elo);
            let record = ranked
                .stats
                .as_ref()
                .map(|s| format!("Séries: {} gagnées sur {}", s.ranked_series_won, s.ranked_series));
            let (status, main) = match (ranked.casual_missing(), ranked.cooldown_left()) {
                (Some(n), _) => {
                    let plural = if n > 1 { "s" } else { "" };
                    let why = format!("Jouez encore {n} partie{plural} amicale{plural} pour débloquer le classé.");
                    (why, ("Rechercher".to_string(), false))
                }
                (None, Some(left)) => {
                    ("Vous avez manqué une partie: attendez un peu.".into(), (format!("Dans {}", clock(left)), false))
                }
                (None, None) => {
                    let secs = config::MATCH_ACCEPT_SECS;
                    (format!("{first_to} Une partie trouvée s'accepte en {secs} s."), ("Rechercher".to_string(), true))
                }
            };
            Look { panel: Panel::Own { elo, record }, status, second: None, main: Some(main) }
        }
        Search::Searching { since } => {
            let waited = clock((now_secs() - since).max(0.0) as u64);
            let status = format!("Recherche d'un adversaire{dots}");
            Look { panel: Panel::Searching { waited }, status, second: Some("Annuler"), main: None }
        }
        Search::Found { opponent, opponent_elo, deadline, accepted, .. } => {
            let total = f64::from(config::MATCH_ACCEPT_SECS);
            let left = ((deadline - now_secs()).clamp(0.0, total) / total) as f32;
            let panel = Panel::Found { name: opponent.clone(), elo: *opponent_elo, left: Some(left) };
            if *accepted {
                let status = format!("En attente de l'adversaire{dots}");
                Look { panel, status, second: Some("Annuler"), main: None }
            } else {
                let status = "Acceptez avant la fin du temps.".into();
                Look { panel, status, second: Some("Refuser"), main: Some(("Accepter".into(), true)) }
            }
        }
    }
}

/// Draws the screen; returns the button clicked.
fn paint(ui: &mut aero::ui::Ui<'_>, gui: &mut Gui, state: &State) -> Option<Pressed> {
    let dots = gui.stage.waiting_dots(ui.cx);
    let look = look(state, &dots);
    let picture = gui.images.get_opt(opponent_avatar(state));
    if matches!(look.panel, Panel::Found { left: Some(_), .. }) {
        ui.cx.request_redraw();
    } else {
        gui.stage.next_second(ui.cx);
    }
    let sheet = Sheet::new(gui.stage.view(), gui.stage.since_entered());
    let mut canvas = gui.stage.paper_canvas(ui);
    let ui = &mut *canvas;
    ui.draw.push_transform(sheet.transform());
    let mut hints = Vec::new();
    let escape = look.second.unwrap_or("Retour");
    hints.push((
        Hint { key: "Échap", label: escape, square: false },
        if look.second.is_some() { Pressed::Second } else { Pressed::Back },
    ));
    if let Some((label, true)) = &look.main {
        let label = if label == "Accepter" { "Accepter" } else { "Rechercher" };
        hints.push((Hint { key: "Entrée", label, square: false }, Pressed::Main));
    }
    let shown: Vec<_> = hints.iter().map(|(hint, _)| *hint).collect();
    let mut pressed = sheet.foot(ui, &shown).map(|k| hints[k].1);
    sheet.paper(ui.draw);

    ui.draw.push_transform(sheet.tilt());
    panel(ui.draw, PANEL);
    paint_panel(ui.draw, &mut ui.cx.fonts, &look.panel, picture.as_ref());
    let status = state.notice.shown_on_paper().unwrap_or((&look.status, paper::INK));
    // Without a second button, the box reaches where it would stand.
    let status_box = if look.second.is_some() {
        STATUS
    } else {
        Rect::new(STATUS.x(), STATUS.y(), SECOND.right() - STATUS.x(), STATUS.h())
    };
    dashed_box(ui.draw, &mut ui.cx.fonts, status_box, status, 1.0);
    if let Some(label) = look.second {
        if crate::ui::paper::button(ui, "second", SECOND, label, (false, true)) {
            pressed = Some(Pressed::Second);
        }
    }
    if let Some((label, enabled)) = &look.main {
        if crate::ui::paper::button(ui, "main", MAIN, label, (true, *enabled)) {
            pressed = Some(Pressed::Main);
        }
    }
    ui.draw.pop_transform();
    sheet.head(ui.draw, &mut ui.cx.fonts, ("Recherche", Some("Classé")), theme::paper::GREEN);
    if sheet.back(ui) {
        pressed = Some(Pressed::Back);
    }
    if let Some(n) = state.room.as_ref().and_then(|r| r.info.ranked.as_ref().and(r.info.countdown)) {
        let text = n.to_string();
        ui.cx
            .fonts
            .write(ui.draw, Face::Rounded, &text)
            .center(480.0, 270.0)
            .size(180.0)
            .color(theme::paper::ACCENT)
            .outlined(theme::paper::GREEN.shade);
    }
    ui.draw.pop_transform();
    pressed
}

/// The opponent's picture, once one is found.
fn opponent_avatar(state: &State) -> Option<&str> {
    match (state.room.as_ref().and_then(|r| r.info.ranked.as_ref()), &state.ranked.search) {
        (Some(series), _) => series.opponent_avatar.as_deref(),
        (None, Search::Found { opponent_avatar, .. }) => opponent_avatar.as_deref(),
        _ => None,
    }
}

/// The panel's lines, centred in it, right of the opponent's `picture` if there is one.
fn paint_panel(draw: &mut Draw, fonts: &mut Fonts, panel: &Panel, picture: Option<&Image>) {
    const PICTURE: Rect = Rect::new(PANEL.x() + 28.0, 170.0, 104.0, 104.0);
    let picture = picture.filter(|_| matches!(panel, Panel::Found { .. }));
    let x = match picture {
        Some(picture) => {
            draw.rect(Rect { min: PICTURE.min - 3.0, max: PICTURE.max + 3.0 }).color(paper::INK);
            draw.image(picture, PICTURE);
            (PICTURE.right() + PANEL.right()) / 2.0
        }
        None => PANEL.center().x,
    };
    let text = |draw: &mut Draw, fonts: &mut Fonts, text: &str, y: f32, size: f32, color: Color| {
        fonts.write(draw, Face::Text, text).center(x, y).size(size).color(color);
    };
    let big = |draw: &mut Draw, fonts: &mut Fonts, text: &str, y: f32, size: f32| {
        fonts
            .write(draw, Face::Rounded, text)
            .center(x, y)
            .size(size)
            .color(theme::paper::ACCENT)
            .outlined(theme::paper::GREEN.shade);
    };
    match panel {
        Panel::Own { elo, record } => {
            text(draw, fonts, "Votre ELO", 150.0, 22.0, paper::INK_2);
            big(draw, fonts, &elo.to_string(), 225.0, 96.0);
            if let Some(record) = record {
                text(draw, fonts, record, 305.0, 22.0, paper::INK);
            }
        }
        Panel::Searching { waited } => {
            text(draw, fonts, "Temps d'attente", 150.0, 22.0, paper::INK_2);
            big(draw, fonts, waited, 235.0, 96.0);
        }
        Panel::Found { name, elo, left } => {
            text(draw, fonts, "Adversaire", 150.0, 22.0, paper::INK_2);
            let name = fonts.fit(Face::Rounded, name, 44.0, 2.0 * (PANEL.right() - 20.0 - x));
            fonts.write(draw, Face::Rounded, &name).center(x, 205.0).size(44.0).color(paper::INK);
            text(draw, fonts, &format!("ELO {elo}"), 255.0, 22.0, paper::INK_2);
            if let Some(left) = left {
                // The time left to accept: an ink track that empties, red in its last seconds.
                let track = Rect::new(PANEL.x() + 40.0, 300.0, PANEL.w() - 80.0, 14.0);
                draw.rect(track).color(paper::INK);
                let inside = Rect { min: track.min + 3.0, max: track.max - 3.0 };
                let fill = if *left < 0.3 { paper::RED.base } else { paper::ACCENT };
                draw.rect(Rect::new(inside.x(), inside.y(), inside.w() * left, inside.h())).color(fill);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn searching(since: f64) -> RankedView {
        RankedView { search: Search::Searching { since }, ..RankedView::default() }
    }

    #[test]
    fn a_requeue_keeps_the_time_already_waited() {
        let mut view = searching(5.0);
        view.match_found("o".into(), 1000, None, 10);
        assert!(matches!(view.search, Search::Found { since: 5.0, accepted: false, .. }));
        view.match_cancelled(true);
        assert!(matches!(view.search, Search::Searching { since: 5.0 }));
    }

    #[test]
    fn a_missed_match_stops_the_search_and_waits_out_the_cooldown() {
        let mut view = searching(5.0);
        view.match_found("o".into(), 1000, None, 10);
        view.match_cancelled(false);
        view.cooldown(60);
        assert!(matches!(view.search, Search::Idle));
        assert!(view.cooldown_left().is_some_and(|s| (59..=60).contains(&s)));
    }

    #[test]
    fn a_match_found_after_cancelling_is_ignored() {
        let mut view = RankedView::default();
        assert!(!view.match_found("o".into(), 1000, None, 10));
        assert!(matches!(view.search, Search::Idle));
    }

    #[test]
    fn a_reconnection_resumes_only_an_ongoing_search() {
        let mut view = RankedView::default();
        assert!(!view.resume_search());
        let mut view = searching(5.0);
        view.match_found("o".into(), 1000, None, 10);
        assert!(view.resume_search());
        assert!(matches!(view.search, Search::Searching { since: 5.0 }));
    }

    #[test]
    fn too_few_casual_games_block_the_search() {
        let mut view = RankedView::default();
        assert_eq!(view.casual_missing(), None, "unknown until the profile loads");
        view.stats = Some(Profile { casual_matches: config::RANKED_MIN_CASUAL - 2, ..Profile::default() });
        assert_eq!(view.casual_missing(), Some(2));
    }
}
