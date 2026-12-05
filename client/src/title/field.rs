//! The title screen's field: one field across the bottom of the screen, where random pairs fall. Each pair is the best
//! of a few random ones, picked to build chains, so no chain is written in advance. When the field grows too high, it
//! breaks and falls out of the screen, and a new layer comes in.

use std::collections::HashSet;
use std::f32::consts::PI;

use aero::draw::Draw;
use aero::math::{vec2, Affine2, Vec2};
use shared::PuyoType;

use crate::sprites::{self, Mood, Puyo};
use crate::theme::paper;
use crate::ui::{Face, Fonts, Typeset};

const KINDS: [PuyoType; 4] = [PuyoType::Red, PuyoType::Green, PuyoType::Blue, PuyoType::Yellow];
/// Random pairs tried before each drop.
const TRIES: usize = 40;
/// The field breaks once a column is higher than this share of the rows.
const LIMIT: f32 = 0.45;
const WAIT_SECS: f32 = 0.12;
const POP_SECS: f32 = 0.5;
const COLLAPSE_SECS: f32 = 1.6;
const LABEL_SECS: f32 = 1.8;
/// Rows per second of a falling pair.
const DROP_SPEED: f32 = 34.0;
/// Half the acceleration of puyos falling after a pop, in rows per second squared.
const GRAVITY: f32 = 30.0;
const COLLAPSE_GRAVITY: f32 = 40.0;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Phase {
    #[default]
    Wait,
    Drop,
    Pop,
    Fall,
    Collapse,
}

/// A puyo on its way from row `from` to row `to` of column `x`, starting `delay` seconds into the phase.
#[derive(Clone, Copy)]
struct Moving {
    x: usize,
    from: f32,
    to: usize,
    kind: PuyoType,
    delay: f32,
}

/// The "N chaînes !" shown above a group popping, from the second link.
struct ChainLabel {
    chain: usize,
    /// The column the label is centered on, and the row its top starts at.
    at: Vec2,
    t: f32,
}

/// A pair to drop: side by side in columns `x` and `x + 1`, or `a` under `b` in column `x`.
#[derive(Clone, Copy)]
struct Pair {
    flat: bool,
    x: usize,
    a: PuyoType,
    b: PuyoType,
}

#[derive(Default)]
pub struct Field {
    /// The puyos of each column, bottom first.
    columns: Vec<Vec<PuyoType>>,
    rows: usize,
    phase: Phase,
    /// Seconds into the current phase.
    t: f32,
    /// The chain length the next pairs aim for.
    goal: usize,
    /// The links of the chain popping now.
    chain: usize,
    pair: Vec<Moving>,
    popping: Vec<(usize, usize)>,
    falling: Vec<Moving>,
    labels: Vec<ChainLabel>,
    /// Seconds since the title screen came up.
    age: f32,
    /// The clock at the last step.
    seen: Option<f64>,
}

impl Field {
    pub fn age(&self) -> f32 {
        self.age
    }

    /// Steps the field by `dt` seconds, at `now` on the stage's clock, for a field `cols` wide and `rows` high. A new
    /// size starts it over, and so does coming back to the title screen, logo landing included.
    pub fn step(&mut self, now: f64, dt: f32, cols: usize, rows: usize) {
        if self.seen.is_none_or(|seen| now - seen > 0.25) {
            self.age = 0.0;
            self.columns.clear();
        }
        self.seen = Some(now);
        if cols < 2 || rows < 6 {
            return;
        }
        if self.columns.len() != cols || self.rows != rows {
            self.rows = rows;
            self.refill(cols);
        }
        self.age += dt;
        self.t += dt;
        for label in &mut self.labels {
            label.t += dt;
        }
        self.labels.retain(|l| l.t < LABEL_SECS);
        let t = self.t;
        match self.phase {
            Phase::Wait if t > WAIT_SECS => self.drop_pair(),
            Phase::Drop if self.pair.iter().all(|m| drop_row(m, t) <= m.to as f32) => {
                for m in std::mem::take(&mut self.pair) {
                    self.columns[m.x].push(m.kind);
                }
                self.settle();
            }
            Phase::Pop if t > POP_SECS => self.clear_popped(),
            Phase::Fall if self.falling.iter().all(|m| fall_row(m, t) <= m.to as f32) => {
                self.falling.clear();
                self.settle();
            }
            Phase::Collapse if t > COLLAPSE_SECS => self.refill(cols),
            _ => {}
        }
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.t = 0.0;
    }

    /// Starts over with a low random layer, without any group of four, falling in from above.
    fn refill(&mut self, cols: usize) {
        self.columns = vec![Vec::new(); cols];
        self.pair.clear();
        self.popping.clear();
        self.labels.clear();
        for x in 0..cols {
            for _ in 0..rand::random_range(1..=3) {
                self.push_without_group(x);
            }
        }
        self.falling = self
            .cells()
            .map(|(x, y, kind)| Moving {
                x,
                from: (self.rows + 1 + y + rand::random_range(0..4)) as f32,
                to: y,
                kind,
                delay: 0.0,
            })
            .collect();
        self.goal = 2;
        self.enter(Phase::Fall);
    }

    /// Puts a random puyo on column `x`, one that makes no group of four if a few tries find one.
    fn push_without_group(&mut self, x: usize) {
        for _ in 0..8 {
            self.columns[x].push(random_kind());
            if groups(&self.columns).is_empty() {
                return;
            }
            self.columns[x].pop();
        }
    }

    fn cells(&self) -> impl Iterator<Item = (usize, usize, PuyoType)> + '_ {
        self.columns.iter().enumerate().flat_map(|(x, col)| col.iter().enumerate().map(move |(y, &kind)| (x, y, kind)))
    }

    fn drop_pair(&mut self) {
        let Some(Pair { flat, x, a, b }) = self.choose() else {
            self.collapse();
            return;
        };
        let start = (self.rows + 1) as f32;
        let at = |x: usize, from: f32, to: usize, kind| Moving { x, from, to, kind, delay: 0.0 };
        let height = self.columns[x].len();
        self.pair = if flat {
            vec![at(x, start, height, a), at(x + 1, start, self.columns[x + 1].len(), b)]
        } else {
            vec![at(x, start, height, a), at(x, start + 1.0, height + 1, b)]
        };
        self.chain = 0;
        self.enter(Phase::Drop);
    }

    /// Tries random pairs and keeps the best: one that links up with its neighbors, or makes a chain once it reaches
    /// the goal, with some luck. `None` if no pair fits under the top.
    fn choose(&self) -> Option<Pair> {
        let cols = self.columns.len();
        let mut best: Option<(f32, Pair)> = None;
        for _ in 0..TRIES {
            let flat = rand::random_range(0..3) == 0;
            let pair =
                Pair { flat, x: rand::random_range(0..cols - usize::from(flat)), a: random_kind(), b: random_kind() };
            let mut columns = self.columns.clone();
            let placed = place(&mut columns, pair);
            if placed.iter().any(|&(x, _)| columns[x].len() > self.rows - 3) {
                continue;
            }
            let same = |x: usize, y: usize, kind| columns.get(x).and_then(|c| c.get(y)) == Some(&kind);
            let links: usize = placed
                .iter()
                .map(|&(x, y)| {
                    let kind = columns[x][y];
                    usize::from(same(x + 1, y, kind))
                        + usize::from(x > 0 && same(x - 1, y, kind))
                        + usize::from(y > 0 && same(x, y - 1, kind))
                })
                .sum();
            let height = columns[pair.x].len() as f32;
            let chain = chain_length(columns);
            let reward = match chain {
                0 => 0.0,
                n if n >= self.goal => n as f32 * 12.0,
                _ => -6.0,
            };
            let score = reward + links as f32 * 1.5 - height * 0.3 + rand::random::<f32>() * 3.0;
            if best.is_none_or(|(s, _)| score > s) {
                best = Some((score, pair));
            }
        }
        best.map(|(_, pair)| pair)
    }

    /// Pops the groups of four, or waits for the next pair, or breaks the field if it got too high.
    fn settle(&mut self) {
        let found = groups(&self.columns);
        if !found.is_empty() {
            self.chain += 1;
            if self.chain >= 2 {
                let x = found.iter().map(|&(x, _)| x as f32).sum::<f32>() / found.len() as f32;
                let top = found.iter().map(|&(_, y)| y).max().unwrap_or(0) as f32;
                self.labels.push(ChainLabel { chain: self.chain, at: vec2(x, top + 1.6), t: 0.0 });
            }
            self.popping = found;
            self.enter(Phase::Pop);
            return;
        }
        if self.chain > 0 {
            self.goal = 2 + rand::random_range(0..3);
        }
        let high = self.columns.iter().map(Vec::len).max().unwrap_or(0);
        if high as f32 > (self.rows as f32 * LIMIT).floor().max(4.0) {
            self.collapse();
        } else {
            self.enter(Phase::Wait);
        }
    }

    /// Removes the popped puyos and lets the ones above them fall.
    fn clear_popped(&mut self) {
        let popped: HashSet<_> = std::mem::take(&mut self.popping).into_iter().collect();
        for (x, column) in self.columns.iter_mut().enumerate() {
            let mut kept = Vec::with_capacity(column.len());
            for (y, &kind) in column.iter().enumerate() {
                if popped.contains(&(x, y)) {
                    continue;
                }
                if kept.len() != y {
                    self.falling.push(Moving { x, from: y as f32, to: kept.len(), kind, delay: 0.0 });
                }
                kept.push(kind);
            }
            *column = kept;
        }
        if self.falling.is_empty() {
            self.settle();
        } else {
            self.enter(Phase::Fall);
        }
    }

    /// Breaks the field: every puyo falls out of the screen, each after its own short delay.
    fn collapse(&mut self) {
        self.falling = self
            .cells()
            .map(|(x, y, kind)| {
                let delay = rand::random::<f32>() * 0.35 + (self.columns[x].len() - y) as f32 * 0.03;
                Moving { x, from: y as f32, to: 0, kind, delay }
            })
            .collect();
        self.columns.iter_mut().for_each(Vec::clear);
        self.enter(Phase::Collapse);
    }

    /// Draws the puyos in columns `cell` wide from `left`, with the bottom row resting on `bottom`.
    pub fn draw(&self, draw: &mut Draw, left: f32, bottom: f32, cell: f32) {
        let at = |x: usize, row: f32| ((left + (x as f32 + 0.5) * cell), bottom - (row + 0.5) * cell);
        let radius = cell / 2.0;
        let t = self.t;
        // Puyos popping or falling are drawn on their own, out of the resting groups.
        let mut hidden: HashSet<(usize, usize)> = self.popping.iter().copied().collect();
        if self.phase == Phase::Fall {
            hidden.extend(self.falling.iter().map(|m| (m.x, m.to)));
        }
        let resting: Vec<_> = self.cells().filter(|&(x, y, _)| !hidden.contains(&(x, y))).collect();
        sprites::group(draw, &resting, at, cell);

        let mut single = |kind, (x, row): (usize, f32), mood| {
            let mut puyo = Puyo::new(kind, at(x, row), radius);
            puyo.mood = mood;
            sprites::single(draw, &puyo);
        };
        match self.phase {
            Phase::Fall => self.falling.iter().for_each(|m| single(m.kind, (m.x, fall_row(m, t)), Mood::Awake)),
            Phase::Drop => self.pair.iter().for_each(|m| single(m.kind, (m.x, drop_row(m, t)), Mood::Awake)),
            Phase::Collapse => {
                for m in &self.falling {
                    // Surprised once it starts falling, until it is out of the screen.
                    let s = (t - m.delay).max(0.0);
                    let row = m.from - COLLAPSE_GRAVITY * s * s;
                    let mood = if s > 0.0 { Mood::Surprised } else { Mood::Awake };
                    if row > -1.5 {
                        single(m.kind, (m.x, row), mood);
                    }
                }
            }
            _ => {}
        }
        let k = t / POP_SECS;
        for &(x, y) in &self.popping {
            let mut puyo = Puyo::new(self.columns[x][y], at(x, y as f32), radius * (1.0 + 0.25 * (k * PI).sin()));
            puyo.mood = Mood::Popping;
            puyo.alpha = if k < 0.75 { 1.0 } else { (1.0 - (k - 0.75) * 4.0).max(0.0) };
            sprites::single(draw, &puyo);
        }
    }

    /// Draws the "N chaînes !" labels above the groups that made them, `size` tall.
    pub fn draw_labels(&self, draw: &mut Draw, fonts: &mut Fonts, left: f32, bottom: f32, cell: f32, size: f32) {
        for label in &self.labels {
            let rise = (label.t * 6.0).min(1.0) * size * 0.4;
            let top = Vec2::new(left + (label.at.x + 0.5) * cell, bottom - label.at.y * cell - rise);
            let fade = if label.t > 1.3 { (1.0 - (label.t - 1.3) * 2.0).max(0.0) } else { 1.0 };
            draw.push_alpha(fade);
            draw.push_transform(Affine2::from_angle_translation(-4f32.to_radians(), top));
            fonts
                .write(draw, Face::Rounded, &format!("{} chaînes !", label.chain))
                .center(0.0, size / 2.0)
                .size(size)
                .color(paper::ACCENT)
                .outlined(paper::INK);
            draw.pop_transform();
            draw.pop_alpha();
        }
    }
}

fn random_kind() -> PuyoType {
    KINDS[rand::random_range(0..KINDS.len())]
}

fn drop_row(m: &Moving, t: f32) -> f32 {
    (m.from - DROP_SPEED * t).max(m.to as f32)
}

fn fall_row(m: &Moving, t: f32) -> f32 {
    (m.from - GRAVITY * t * t).max(m.to as f32)
}

/// Puts `pair` on top of `columns`. Returns where its two puyos went, as column and row.
fn place(columns: &mut [Vec<PuyoType>], Pair { flat, x, a, b }: Pair) -> [(usize, usize); 2] {
    let other = if flat { x + 1 } else { x };
    columns[x].push(a);
    columns[other].push(b);
    [(x, columns[x].len() - 1 - usize::from(!flat)), (other, columns[other].len() - 1)]
}

/// Returns the puyos in groups of four or more of one color, as column and row.
fn groups(columns: &[Vec<PuyoType>]) -> Vec<(usize, usize)> {
    let kind_at = |x: usize, y: usize| columns.get(x).and_then(|c| c.get(y)).copied();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (x, column) in columns.iter().enumerate() {
        for (y, &kind) in column.iter().enumerate() {
            if !seen.insert((x, y)) {
                continue;
            }
            let (mut stack, mut found) = (vec![(x, y)], Vec::new());
            while let Some((cx, cy)) = stack.pop() {
                found.push((cx, cy));
                let near = [(cx + 1, cy), (cx.wrapping_sub(1), cy), (cx, cy + 1), (cx, cy.wrapping_sub(1))];
                stack.extend(near.into_iter().filter(|&p| kind_at(p.0, p.1) == Some(kind) && seen.insert(p)));
            }
            if found.len() >= 4 {
                out.extend(found);
            }
        }
    }
    out
}

/// Returns how many links pop, one after the other, once `columns` settles.
fn chain_length(mut columns: Vec<Vec<PuyoType>>) -> usize {
    let mut links = 0;
    loop {
        let found: HashSet<_> = groups(&columns).into_iter().collect();
        if found.is_empty() {
            return links;
        }
        links += 1;
        for (x, column) in columns.iter_mut().enumerate() {
            let mut y = 0;
            column.retain(|_| {
                y += 1;
                !found.contains(&(x, y - 1))
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use PuyoType::{Blue as B, Red as R};

    use super::*;

    #[test]
    fn four_touching_puyos_pop_and_others_stay() {
        let columns = vec![vec![R, R], vec![R, B], vec![R, B], vec![B]];
        let mut found = groups(&columns);
        found.sort_unstable();
        assert_eq!(found, vec![(0, 0), (0, 1), (1, 0), (2, 0)]);
    }

    #[test]
    fn a_pop_that_lets_another_group_fall_together_is_a_chain_of_two() {
        // The reds pop; the blue above them falls next to three blues.
        let columns = vec![vec![B], vec![B], vec![B], vec![R, R, R, R, B]];
        assert_eq!(chain_length(columns), 2);
    }

    #[test]
    fn a_field_keeps_running_without_breaking() {
        let mut field = Field::default();
        for _ in 0..20_000 {
            field.step(0.0, 1.0 / 60.0, 16, 12);
            assert!(field.columns.iter().all(|c| c.len() <= 12));
        }
    }
}
