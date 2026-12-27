#![allow(dead_code)]
//! An independent reader of the level format, and checks every level has to pass.

use std::collections::HashSet;
use std::path::PathBuf;

pub struct Ai {
    pub commands: Vec<(u8, u8)>,
    pub class: i32,
    pub art: i32,
    pub cell: usize,
    pub difficulty: u32,
    pub devices: [i32; 4],
}

pub struct Block {
    pub w: usize,
    pub h: usize,
    pub cells: Vec<u16>,
    pub timer: i32,
    pub mode: u8,
    pub theme: u8,
    pub ais: Vec<Ai>,
    pub end_flag: i32,
    pub flags: u8,
    pub lives: i32,
    pub powerups: Vec<u8>,
    pub description: u16,
    /// Moving tiles: cell, target, seconds.
    pub movers: Vec<(usize, usize, u8)>,
    /// What switches change: switch, cell, its tile while the switch is on.
    pub switches: Vec<(usize, usize, u16)>,
    pub popups: Vec<Popup>,
}

pub struct Popup {
    pub title: i16,
    pub text: i16,
    pub mark: u16,
    pub until: u16,
    pub data: u8,
    pub flags: u64,
    pub speaker: u8,
}

struct R<'a>(&'a [u8]);
impl R<'_> {
    fn n<const N: usize>(&mut self) -> [u8; N] {
        let (a, b) = self.0.split_at(N);
        self.0 = b;
        a.try_into().unwrap()
    }
    fn u8(&mut self) -> u8 {
        self.n::<1>()[0]
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes(self.n())
    }
    fn i32(&mut self) -> i32 {
        i32::from_le_bytes(self.n())
    }
}

/// Follows the order in which the game reads a level.
pub fn decode(b: &[u8]) -> Vec<Block> {
    let mut r = R(b);
    assert!(r.i32() < 2000);
    let v = (0..3)
        .map(|_| {
            let n = r.u16() as usize;
            let (w, h) = match n {
                143 => (13, 11),
                187 => (17, 11),
                441 => (21, 21),
                _ => panic!("bad cell count {n}"),
            };
            let cells = (0..n).map(|_| r.u16()).collect();
            let timer = r.i32();
            let (mode, theme, num) = (r.u8(), r.u8(), r.u8());
            let ais = (0..num)
                .map(|_| {
                    let k = r.u8();
                    let commands = (0..k).map(|_| (r.u8(), r.u8())).collect();
                    let (class, art) = (r.i32(), r.i32());
                    assert!(r.u8() < 2);
                    let (cell, difficulty) = (r.u16() as usize, r.i32() as u32);
                    r.n::<21>();
                    Ai {
                        commands,
                        class,
                        art,
                        cell,
                        difficulty,
                        devices: [r.i32(), r.i32(), r.i32(), r.i32()],
                    }
                })
                .collect();
            let end_flag = r.i32();
            r.n::<14>(); // stamina 1, currency 2, experience 2, two rewards of 4, stamina reward 1
            let flags = r.u8();
            let lives = r.i32();
            assert_eq!(f32::from_le_bytes(r.n()), 1.0);
            let powerups = r.n::<24>().to_vec();
            let description = r.u16();
            let (mut movers, mut switches) = (vec![], vec![]);
            for _ in 0..r.u8() {
                let (cell, data, last) = (r.u8() as usize, r.u16(), r.u8());
                match r.u8() {
                    0 => movers.push((cell, data as usize, last)),
                    1 => switches.push((cell, last as usize, data)),
                    x => panic!("mover of kind {x}"),
                }
            }
            assert_eq!(r.u8(), 0);
            let popups = (0..r.u16())
                .map(|_| {
                    let (title, text) = (r.u16() as i16, r.u16() as i16);
                    let mark = r.u16();
                    r.n::<12>(); // the arrow: x, y, angle
                    let (until, data) = (r.u16(), r.u8());
                    let flags = r.i32() as u32 as u64 | (r.i32() as u32 as u64) << 32;
                    // Kind of arrow and two numbers for statistics.
                    assert_eq!((r.u8(), r.u16(), r.u16()), (0, 0, 0));
                    Popup {
                        title,
                        text,
                        mark,
                        until,
                        data,
                        flags,
                        speaker: r.u8(),
                    }
                })
                .collect();
            Block {
                w,
                h,
                cells,
                timer,
                mode,
                theme,
                ais,
                end_flag,
                flags,
                lives,
                powerups,
                description,
                movers,
                switches,
                popups,
            }
        })
        .collect();
    assert!(r.0.is_empty(), "{} bytes left over", r.0.len());
    v
}

/// Steps as (column, row).
const SIDES: [(i32, i32); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];

impl Block {
    fn code(&self, i: usize) -> u16 {
        self.cells[i] & 0xff
    }

    fn step(&self, i: usize, dc: i32, dr: i32) -> Option<usize> {
        let (c, r) = ((i % self.w) as i32 + dc, (i / self.w) as i32 + dr);
        (c >= 0 && r >= 0 && c < self.w as i32 && r < self.h as i32)
            .then(|| r as usize * self.w + c as usize)
    }

    /// Direction of a one-way tile as (column, row).
    fn one_way(&self, i: usize) -> Option<(i32, i32)> {
        (self.code(i) == 5).then(|| match self.cells[i] & 0x700 {
            0x000 => (0, -1),
            0x100 => (0, 1),
            0x200 => (1, 0),
            0x400 => (-1, 0),
            x => panic!("bad direction {x:x}"),
        })
    }

    /// Everything a player at `from` can get to, bombing soft blocks and switches on the way.
    pub fn reach(&self, from: usize) -> HashSet<usize> {
        let mut now = self.cells.clone();
        // A switch can turn a jump pad and turn it back, so all its directions count.
        let mut turned: Vec<(usize, usize)> = vec![];
        let mut seen = HashSet::from([from]);
        let mut todo = vec![from];
        while let Some(i) = todo.pop() {
            for (d, j) in SIDES
                .into_iter()
                .filter_map(|d| Some((d, self.step(i, d.0, d.1)?)))
            {
                // A bomb next to a switch. Assume that opening one never closes the way.
                if now[j] & 0xff == 25 {
                    let changes = self.switches.iter().filter(|s| s.0 == j);
                    for (_, cell, code) in changes.filter(|s| matches!(s.2 & 0xff, 0 | 2 | 4..=6)) {
                        // A one-way tile can be crossed one way or the other, before or after.
                        let code = if code & 0xff == 5 { 0 } else { *code };
                        if code & 0xff == 4 && now[*cell] & 0xff == 4 {
                            let to = (cell.to_owned(), (code >> 8) as usize);
                            if !turned.contains(&to) {
                                turned.push(to);
                                todo.extend(seen.iter().copied());
                            }
                            continue;
                        }
                        if now[*cell] != code {
                            now[*cell] = code;
                            // Look again from all around it.
                            todo.extend(seen.iter().copied());
                        }
                    }
                }
                // One that keeps turning can be crossed at some point.
                let turns = |i: usize| {
                    let n = self.cells.len();
                    self.movers.iter().any(|m| m.0 == i && m.1 > n)
                };
                let one_way = |i: usize| {
                    self.one_way(i)
                        .filter(|_| now[i] == self.cells[i] && !turns(i))
                };
                let ok = !matches!(now[i] & 0xff, 4 | 26)
                    && !matches!(now[j] & 0xff, 1 | 3 | 25)
                    && !self.turret(j)
                    && one_way(i).is_none_or(|o| o == d)
                    && one_way(j).is_none_or(|o| o == d);
                if ok && seen.insert(j) {
                    todo.push(j);
                }
            }
            let to = (now[i] >> 8) as usize;
            if now[i] & 0xff == 4 {
                let others = turned.iter().filter(|t| t.0 == i).map(|t| t.1);
                todo.extend(others.chain([to]).filter(|to| seen.insert(*to)));
            }
            // One steps off the other teleporter to any side.
            if now[i] & 0xff == 26 {
                for j in SIDES.iter().filter_map(|d| self.step(to, d.0, d.1)) {
                    if !matches!(now[j] & 0xff, 1 | 3 | 25) && seen.insert(j) {
                        todo.push(j);
                    }
                }
            }
        }
        seen
    }

    /// Whether a bomb that gets to a place in `walk`, or is kicked away from there, can hit cell `i`.
    /// Blasts and kicked bombs cross holes, but no solid blocks.
    fn in_range(&self, i: usize, walk: &HashSet<usize>, kick: bool) -> bool {
        let far = if kick { self.w } else { 8 };
        SIDES.into_iter().any(|d| {
            let line = std::iter::successors(Some(i), |j| self.step(*j, d.0, d.1));
            line.take(far + 1)
                .take_while(|j| self.code(*j) != 1)
                .any(|j| walk.contains(&j))
        })
    }

    fn turret(&self, i: usize) -> bool {
        self.ais
            .iter()
            .any(|a| a.cell == i && a.class == -4 && a.art & 15 == 4)
    }

    pub fn starts(&self) -> Vec<usize> {
        (0..self.cells.len())
            .filter(|i| self.cells[*i] == 18)
            .collect()
    }

    pub fn dist(&self, a: usize, b: usize) -> usize {
        (a % self.w).abs_diff(b % self.w) + (a / self.w).abs_diff(b / self.w)
    }

    /// In recorded levels a jump pad can lead to another one, which throws on at once.
    fn check_common(&self, what: &str, recorded: bool) {
        let landing = |to: usize| {
            let code = self.code(to);
            let filled = self.switches.iter().any(|s| s.1 == to);
            recorded && (code == 4 || filled) || !matches!(code, 1..=6 | 25)
        };
        for (i, c) in self.cells.iter().enumerate() {
            match c & 0xff {
                // Nothing is hidden in a block with a high byte.
                2 => assert!(matches!(c >> 8, 0 | 8), "{what}: odd block at {i}"),
                26 => {
                    let to = (c >> 8) as usize;
                    assert_eq!(
                        self.cells[to],
                        26 | (i as u16) << 8,
                        "{what}: teleporter {i} has no partner"
                    );
                }
                0..=3 | 6..=20 | 22 | 28 => assert!(*c < 0x100, "{what}: stray high byte at {i}"),
                4 => {
                    let to = (c >> 8) as usize;
                    assert!(
                        to < self.cells.len() && landing(to),
                        "{what}: jump pad {i} lands badly on {to}"
                    );
                    assert!(!self.turret(to), "{what}: jump pad {i} lands on a turret");
                }
                5 => drop(self.one_way(i)),
                25 => assert!((c >> 8) < 8, "{what}: switch {}", c >> 8),
                29 => assert!(
                    (1..=15).contains(&(c >> 8)),
                    "{what}: golden tile {}",
                    c >> 8
                ),
                x => panic!("{what}: unknown tile {x}"),
            }
        }
        for (switch, cell, code) in &self.switches {
            assert_eq!(self.code(*switch), 25, "{what}: no switch at {switch}");
            assert!(*cell < self.cells.len() && self.cells[*cell] != *code);
            assert!(!matches!(self.code(*cell), 18 | 19 | 25));
            let to = (code >> 8) as usize;
            match code & 0xff {
                0..=3 | 6 => assert_eq!(to, 0),
                5 => assert!([0, 1, 2, 4].contains(&to), "{what}: one-way {to}"),
                4 => assert!(landing(to), "{what}: pad of a switch"),
                x => panic!("{what}: a switch puts tile {x}"),
            }
        }
        let mut seen = HashSet::new();
        for a in &self.ais {
            assert!(a.cell < self.cells.len(), "{what}: AI outside");
            assert!(
                self.cells[a.cell] == 0 || recorded && self.cells[a.cell] == 19,
                "{what}: AI on a blocked cell {},{}\n{}",
                a.cell % self.w,
                a.cell / self.w,
                self.draw()
            );
            assert!(seen.insert(a.cell), "{what}: two AIs on cell {}", a.cell);
            assert!(a.difficulty <= 1000 && a.commands.len() <= 31);
            assert!(
                a.devices
                    .iter()
                    .all(|d| *d == 0 || (0x41..=0x44).contains(d))
            );
        }
        self.check_popups(what);
        // The game deals them to all blocks. Those with a high byte swallow theirs.
        let soft = self.cells.iter().filter(|c| **c & 0xff == 2).count();
        let ups: usize = self.powerups.iter().map(|p| *p as usize).sum();
        assert!(
            ups <= soft,
            "{what}: {ups} power-ups for {soft} blocks\n{}",
            self.draw()
        );
        assert!(
            (4..=11).contains(&self.theme),
            "{what}: theme {}",
            self.theme
        );
        assert!(
            self.starts().len() + self.ais.len() <= 32,
            "{what}: too many characters"
        );
    }

    /// Nobody can get stuck in a popup, and the match starts exactly once.
    fn check_popups(&self, what: &str) {
        const COUNTDOWN: u64 = 0x100_0000;
        const PLAY: u64 = 0x40_0000;
        const CLOCK: u64 = 0x8_0000;
        let Some(last) = self.popups.last() else {
            return;
        };
        let with = |flag: u64| self.popups.iter().filter(|p| p.flags & flag != 0).count();
        let first_level = self.lives == 0 && self.description == 737 && with(PLAY) == 0;
        assert!(
            with(COUNTDOWN) + with(PLAY) == 1 || first_level && with(COUNTDOWN) == 0,
            "{what}: popups start the match {} + {} times",
            with(COUNTDOWN),
            with(PLAY)
        );
        // Without a countdown the clock has to be started separately.
        assert_eq!(with(CLOCK), with(PLAY), "{what}: clock");
        // Nothing would let go of the bombs any more.
        assert!(last.flags & 4 == 0, "{what}: bombs frozen for ever");
        // A bomb dropped before a tutorial asks for it would put all later steps out of order.
        let bombs = |p: &Popup| p.until & 4 != 0;
        let lesson = self.popups.iter().rposition(bombs).unwrap_or(0);
        for (i, p) in self.popups.iter().enumerate() {
            let can_drop = p.flags & 2 == 0;
            let wanted = if i < lesson { bombs(p) } else { p.until != 1 };
            assert_eq!(can_drop, wanted, "{what}: bombs in step {i}");
        }
        for p in &self.popups {
            let goal = p.flags & 8 != 0;
            let locked = p.flags & 1 != 0;
            assert!(p.speaker < 10 && p.text >= -1 && p.title >= -1);
            assert!(!goal || p.text > 0, "{what}: empty box");
            assert!(p.title < 0 || goal, "{what}: title on a message");
            // Whoever cannot move can only close a message.
            assert_eq!(locked, p.until == 1, "{what}: stuck");
            assert_eq!(locked, p.text > 0 && !goal, "{what}: message");
            assert!(p.until & !(1 | 2 | 4 | 8 | 64 | 128 | 512 | 1024) == 0);
            assert!(
                p.until != 0 || std::ptr::eq(p, last),
                "{what}: endless step"
            );
            assert!(p.until & 8 == 0 || p.data > 0, "{what}: no time");
            if p.mark != 0xffff {
                let mark = p.mark as usize;
                assert!(mark < self.cells.len() && !matches!(self.code(mark), 1 | 3));
                assert!(p.until & 2 == 0 || mark == p.data as usize, "{what}: mark");
            }
        }
    }

    pub fn check_versus(&self, what: &str) {
        self.check_common(what, false);
        let want = match self.cells.len() {
            143 => 6,
            441 => 32,
            _ => 8,
        };
        assert_eq!(self.ais.len(), want, "{what}: starts\n{}", self.draw());
        assert!(
            self.starts().is_empty(),
            "{what}: start tiles would add extra starts"
        );
        assert!(
            self.ais
                .iter()
                .all(|a| a.class == -3 && a.commands.is_empty())
        );
        assert_eq!(
            self.timer,
            if want == 32 { 180 } else { 120 },
            "{what}: clock"
        );
        assert!(self.mode == 1 && self.end_flag == 2);
        assert!(self.movers.is_empty() && self.switches.is_empty() && self.popups.is_empty());
        for s in &self.ais {
            let r = self.reach(s.cell);
            if let Some(x) = self.ais.iter().find(|x| !r.contains(&x.cell)) {
                panic!(
                    "{what}: cannot get from {} to {}\n{}",
                    s.cell,
                    x.cell,
                    self.draw()
                );
            }
        }
    }

    /// Cells a robot passes on its rounds, checking the program on the way.
    fn rounds(&self, a: &Ai, what: &str) -> Vec<usize> {
        let kind = a.art & 0x0fff_ffff;
        assert!(
            [1, 2, 3, 4, 5, 6, 7, 8, 10].contains(&kind),
            "{what}: robot {kind}"
        );
        assert!(((a.art as u32) >> 28) < 4 && !a.commands.is_empty());
        // Some kinds keep their reaction to players behind the loop.
        let extra = match kind {
            3 => 3,
            5 | 6 => 1,
            _ => 0,
        };
        let (program, tail) = a.commands.split_at(a.commands.len() - extra);
        assert!(!program.is_empty(), "{what}: no loop");
        match kind {
            3 => assert_eq!(
                (tail[0].0, tail[1].0, tail[2].0),
                (9, 5, 6),
                "{what}: hornet"
            ),
            5 => assert_eq!(tail[0].0, 8, "{what}: dragon"),
            _ => {}
        }
        let mut at = a.cell;
        let mut seen = vec![at];
        for (c, d) in program {
            match c {
                1 => {
                    let to = *d as usize;
                    let (dc, dr) = (
                        (to % self.w) as i32 - (at % self.w) as i32,
                        (to / self.w) as i32 - (at / self.w) as i32,
                    );
                    assert!(
                        at == to || (dc == 0) != (dr == 0),
                        "{what}: diagonal move {at}->{to}"
                    );
                    while at != to {
                        at = self.step(at, dc.signum(), dr.signum()).unwrap();
                        assert!(
                            matches!(self.cells[at], 0 | 7..=17 | 19 | 20)
                                || self.one_way(at) == Some((dc.signum(), dr.signum())),
                            "{what}: route blocked at {},{}\n{}",
                            at % self.w,
                            at / self.w,
                            self.draw()
                        );
                        seen.push(at);
                    }
                }
                2 => assert!(*d > 0),
                7 => assert!(*d < 4),
                8 => assert!((1..=12).contains(d) && kind == 4),
                x => panic!("{what}: command {x} in a loop"),
            }
        }
        assert_eq!(at, a.cell, "{what}: route does not close");
        seen
    }

    /// `recorded` levels come from videos, so whatever they show is right.
    /// `start` is where player one begins.
    pub fn check_story(&self, what: &str, recorded: bool, start: usize) {
        self.check_common(what, recorded);
        let starts = self.starts();
        assert_eq!(
            starts.len(),
            4.min(32 - self.ais.len()),
            "{what}: player starts\n{}",
            self.draw()
        );
        assert!(starts.contains(&start), "{what}: no start at {start}");
        assert!((0..=1).contains(&self.lives));
        assert!(
            self.timer == -1 && self.flags == 0 || self.timer >= 40 && self.flags == 2,
            "{what}: time {}",
            self.timer
        );
        let find = |t: u16| (0..self.cells.len()).filter(move |i| self.code(*i) == t);
        let exits: Vec<usize> = find(19).collect();
        let mut golden: Vec<usize> = find(29).collect();
        golden.sort_by_key(|i| self.cells[*i] >> 8);
        assert!(
            golden
                .iter()
                .enumerate()
                .all(|(n, i)| (self.cells[*i] >> 8) as usize == n + 1),
            "{what}: golden order"
        );
        let exit = match (self.mode, self.end_flag) {
            (1, 2) => false,
            (1, 0) => true,
            (7, 0) => {
                assert!(
                    self.powerups[11] >= 5 && self.timer > 0,
                    "{what}: coins {}",
                    self.powerups[11]
                );
                true
            }
            (11, 0) => {
                assert!(golden.len() >= 2 && self.timer > 0, "{what}: golden tiles");
                true
            }
            (6, 4) => {
                assert!(self.timer > 0);
                false
            }
            x => panic!("{what}: mode and end {x:?}"),
        };
        assert_eq!(exits.len(), usize::from(exit), "{what}: exits");
        assert_eq!(golden.is_empty(), self.mode != 11);
        assert_eq!(self.powerups[11] > 0, self.mode == 7);

        // The level can be finished from where player one begins.
        let mut at = start;
        for to in golden.iter().chain(&exits) {
            assert!(
                self.reach(at).contains(to),
                "{what}: cannot get from {at} to {to}\n{}",
                self.draw()
            );
            at = *to;
        }
        let mut reach = self.reach(start);
        // Kicked, punched and thrown bombs hit places next to where the player can go.
        if (758..=778).contains(&self.description) {
            let all: Vec<usize> = (0..self.cells.len()).collect();
            let near = all.iter().filter(|i| {
                reach.iter().any(|j| {
                    self.dist(**i, *j) <= 5
                        && (*i % self.w == j % self.w || *i / self.w == j / self.w)
                })
            });
            reach = near.copied().collect();
        }
        let mut foes = 0;
        for a in &self.ais {
            match a.class {
                -3 => {
                    foes += 1;
                    assert!(a.commands.is_empty());
                    assert!(
                        recorded || reach.contains(&a.cell),
                        "{what}: cannot get to {}\n{}",
                        a.cell,
                        self.draw()
                    );
                    assert!(
                        self.dist(start, a.cell) >= 3,
                        "{what}: contestant next to the player\n{}",
                        self.draw()
                    );
                }
                -4 => {
                    let rounds = self.rounds(a, what);
                    assert!(
                        rounds.iter().all(|i| *i != start),
                        "{what}: robot runs over the start\n{}",
                        self.draw()
                    );
                    if a.art & 15 != 4 {
                        foes += 1;
                        assert!(
                            recorded || rounds.iter().any(|i| reach.contains(i)),
                            "{what}: robot out of reach\n{}",
                            self.draw()
                        );
                        assert!(
                            recorded || self.dist(start, a.cell) >= 3,
                            "{what}: robot next to the player\n{}",
                            self.draw()
                        );
                    }
                }
                x => panic!("{what}: class {x}"),
            }
        }
        assert!(foes > 0 || exit, "{what}: nobody to fight\n{}", self.draw());

        // Everybody but turrets has to go, except in Jungle 1-1: there two dogs are enough,
        // as the scientist and his big robot cannot be reached.
        if !exit && self.end_flag == 2 {
            let kick = (758..=759).contains(&self.description);
            let safe: Vec<usize> = self
                .ais
                .iter()
                .filter(|a| a.class == -3 || a.art & 15 != 4)
                .filter(|a| match a.class {
                    -3 => !reach.contains(&a.cell),
                    _ => !self
                        .rounds(a, what)
                        .iter()
                        .any(|i| self.in_range(*i, &reach, kick)),
                })
                .map(|a| a.cell)
                .collect();
            if what == "Jungle 1-1" {
                assert_eq!((foes, safe.len()), (4, 2), "{what}: two dogs to knock out");
            } else {
                assert!(
                    safe.is_empty(),
                    "{what}: cannot be won, {safe:?} are out of reach\n{}",
                    self.draw()
                );
            }
        }

        let n = self.cells.len();
        let mut last = None;
        for (k, (tile, to, seconds)) in self.movers.iter().enumerate() {
            assert!(*seconds > 0);
            if *to < n {
                assert!(
                    !matches!(self.code(*tile), 1 | 2),
                    "{what}: mover in a block"
                );
                let from = last.filter(|(t, _)| t == tile).map_or(*tile, |(_, c)| c);
                let straight = from % self.w == to % self.w || from / self.w == to / self.w;
                let back = self.movers.get(k + 1).is_none_or(|m| m.0 != *tile);
                assert!(straight || back, "{what}: mover {from}->{to}");
                last = Some((*tile, *to));
            } else {
                assert!(
                    self.code(*tile) == 5 && (n + 1..n + 5).contains(to),
                    "{what}: mover turns {tile} to {to}"
                );
            }
        }
    }

    /// What was added must not change the shipped layout.
    pub fn check_layout(&self, shipped: &[u16], what: &str) {
        for (i, c) in shipped.iter().enumerate() {
            let (was, now) = (c & 0xff, self.code(i));
            let ok = match was {
                0 => !matches!(now, 1 | 3 | 4 | 5) && (now != 25 || !self.switches.is_empty()),
                1 => matches!(now, 2 | 18) || self.ais.iter().any(|a| a.cell == i) || now == 0,
                2 => now == 1,
                3 => (7..=28).contains(&now) || now == 0 || now == 29,
                4 => now == 4,
                5 => now == 5,
                _ => matches!(now, 3 | 6),
            };
            assert!(ok, "{what}: cell {i} was {was}, now {now}\n{}", self.draw());
        }
        let cleared = shipped
            .iter()
            .zip(&self.cells)
            .filter(|(a, b)| **a == 1 && **b & 0xff != 2)
            .count();
        assert!(
            cleared <= 12,
            "{what}: {cleared} blocks removed\n{}",
            self.draw()
        );
    }

    pub fn draw(&self) -> String {
        let mut s = String::new();
        for r in 0..self.h {
            for c in 0..self.w {
                let i = r * self.w + c;
                let ai = self.ais.iter().find(|a| a.cell == i);
                s.push(match (ai, self.code(i)) {
                    (Some(a), _) if a.class == -4 => b"0123456789S"[(a.art & 15) as usize] as char,
                    (Some(_), _) => 'B',
                    (_, 0) => '.',
                    (_, 1) => '#',
                    (_, 25) => 'X',
                    (_, 26) => 'W',
                    (_, 7..=17 | 20..=28) => '+',
                    (_, 2) => 'o',
                    (_, 3) => '_',
                    (_, 4) => 'J',
                    (_, 5) => match self.cells[i] >> 8 {
                        0 => '^',
                        1 => 'v',
                        2 => '>',
                        _ => '<',
                    },
                    (_, 6) => '~',
                    (_, 18) => 'P',
                    (_, 19) => 'E',
                    (_, 29) => (b'a' + (self.cells[i] >> 8) as u8 - 1) as char,
                    _ => '?',
                });
            }
            s.push('\n');
        }
        s
    }
}

/// The installed game, or `None` (with a note) where there is none, as on GitHub.
pub fn game_dir() -> Option<PathBuf> {
    let d = std::env::var_os("BZT_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            r"C:\Program Files (x86)\Steam\steamapps\common\Blast Zone! Tournament".into()
        });
    if d.join("BZ_Data").join("resources.assets").is_file() {
        return Some(d);
    }
    eprintln!("SKIPPED: the game is not installed at {}", d.display());
    None
}
