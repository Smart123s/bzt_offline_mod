//! Story Mode levels.
//!
//! `story.txt` holds the levels that could be reconstructed from recordings of the original
//! game. The others are designed here after the same patterns: the objective comes from the
//! map's own text, robots walk fixed straight routes, contestants start in the empty
//! corners the map leaves for them, and so on. The shipped layout is never changed.

use crate::assets::{Grid, Map};
use crate::board::*;
use crate::level::*;
use crate::util::Rng;

mod design;
mod walk;
mod written;

pub use written::{is_written, written};

use design::designed;
use walk::{Walk, heading, rounds};

/// Stages per world.
const LEVELS: usize = 20;
const JUNGLE: usize = 0;
const PIRATES: usize = 1;
const DANCE: usize = 2;

// Robots with a model in the released game. The gorilla (9) has none.
const DOG: i32 = 1;
const MEGA_DOG: i32 = 2;
const HORNET: i32 = 3;
const TURRET: i32 = 4;
const DRAGON: i32 = 5;
const GRASSHOPPER: i32 = 6;
const SCORPION: i32 = 7;
const SNAIL: i32 = 8;
const SCIENTIST: i32 = 10;

// Robot commands. A program repeats from the start after its last command.
pub const CMD_MOVE: u8 = 1;
const CMD_WAIT: u8 = 2;
const CMD_CHASE_WAIT: u8 = 5;
const CMD_CHASE: u8 = 6;
const CMD_ROTATE: u8 = 7;
const CMD_BLAST: u8 = 8;
const CMD_CHASE_RET: u8 = 9;
const CMD_JUMP: u8 = 14;

/// How far a hornet sees and follows, in cells.
const HORNET_RANGE: u8 = 5;

/// Player starts per level, if the enemies leave room for them: as many as can play together on
/// one machine or in a party.
const PLAYERS: usize = 4;

/// Letters for tiles in `story.txt`.
const ITEMS: [(char, u16); 19] = [
    ('S', 7),
    ('P', 8),
    ('B', 9),
    ('s', 10),
    ('p', 11),
    ('b', 12),
    ('X', 13),
    ('C', 14),
    ('K', 15),
    ('N', 16),
    ('T', 17),
    ('?', POWER_UP),
    ('d', 22),
    ('M', 28),
    ('o', SOFT),
    ('~', CRUMBLE),
    ('#', HARD),
    ('.', EMPTY),
    ('_', HOLE),
];

fn item(letter: char) -> Option<u16> {
    ITEMS.iter().find(|i| i.0 == letter).map(|i| i.1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// Knock out all robots.
    Enemies,
    /// The same, with an item that is new to the player.
    Item(char),
    /// Knock out all contestants.
    Contestants,
    Boss,
    Race,
    Coins,
    Paint,
    Golden,
}

/// The objective by its text in the game.
pub fn goal(description: u16) -> Goal {
    match description {
        758..=759 => Goal::Item('K'),
        769..=771 => Goal::Item('N'),
        775..=778 => Goal::Item('T'),
        737..=744 | 797..=799 | 964..=965 | 980 | 2245 => Goal::Enemies,
        20611..=20613 | 20651..=20653 | 20711..=20713 | 20751..=20753 => Goal::Enemies,
        745..=747 | 751..=753 | 763..=765 | 782..=784 | 788..=790 => Goal::Race,
        806..=808 | 851..=853 | 963 => Goal::Race,
        800..=802 | 812..=814 | 830..=832 | 836..=838 | 842..=844 => Goal::Coins,
        20641..=20643 | 20701..=20703 | 20781..=20783 => Goal::Coins,
        935..=937 | 20661..=20663 | 20741..=20743 => Goal::Paint,
        20631..=20633 | 20691..=20693 | 20731..=20733 | 20771..=20773 | 20791..=20793 => {
            Goal::Golden
        }
        794..=796 | 854..=856 | 938..=940 | 20801..=20803 => Goal::Boss,
        _ => Goal::Contestants,
    }
}

/// How many of the breakable blocks hide something: in recordings all of them in most levels up
/// to Jungle 11, and between 54% and 74% in those after it.
fn share(stage: usize) -> f64 {
    if stage < 11 { 1.0 } else { 0.65 }
}

/// Skill of contestants, 0–1000. The game has this formula itself, as the least it accepts in any
/// level but Jungle 20, where it is a guess. More than 1000 would make a
/// boss that starts at its best and gets worse. For robots the game always takes 0.
fn skill(stage: usize, star: usize) -> u32 {
    let (from, to) = [(125.0, 600.0), (500.0, 800.0), (800.0, 1000.0)][star.min(2)];
    (from + (to - from) * stage as f64 / 79.0).ceil() as u32
}

/// Random numbers for a level, the same every time.
fn dice(stage: usize, star: usize, attempt: u64) -> Rng {
    Rng::new((stage * 3 + star) as u64 + 1 + attempt * 1000)
}

/// `stage` counts 0–79 over all worlds. Levels always come out the same, so that they can
/// be learned.
pub fn story(map: &Map, stage: usize) -> Option<[Stage; 3]> {
    let one = |star: usize| {
        let g = &map[star];
        match written(g, stage, star) {
            Some(Ok(s)) => return Some(s),
            Some(Err(e)) => crate::log!("story level {}-{}: {e}", stage + 1, star + 1),
            None => {}
        }
        // Another seed can help where the first attempt runs into a dead end.
        (0..12).find_map(|n| designed(g, stage, star, n < 6, &mut dice(stage, star, n)))
    };
    Some([one(0)?, one(1)?, one(2)?])
}

// ---------------------------------------------------------------------------------------
// Putting a level together
// ---------------------------------------------------------------------------------------

/// Everything known about a level before it is turned into a `Stage`.
struct Draft {
    b: Board,
    goal: Goal,
    description: u16,
    theme: u8,
    start: usize,
    ais: Vec<Ai>,
    exit: Option<usize>,
    /// Golden tiles in order.
    golden: Vec<usize>,
    coins: usize,
    /// Seconds, 0 for no limit.
    time: i32,
    lives: i32,
    /// Contents of the soft blocks, if known.
    hidden: Option<[u8; POWERUPS]>,
    movers: Vec<Step>,
    popups: Vec<Popup>,
    /// Soft blocks that never hide anything.
    bare: Vec<usize>,
}

impl Draft {
    fn new(b: Board, g: &Grid) -> Self {
        Draft {
            b,
            goal: goal(g.description),
            description: g.description,
            theme: g.theme as u8,
            start: 0,
            ais: vec![],
            exit: None,
            golden: vec![],
            coins: 0,
            time: 0,
            lives: 0,
            hidden: None,
            movers: vec![],
            popups: vec![],
            bare: vec![],
        }
    }

    /// Cells that are taken by enemies, on their rounds too, by the exit and golden tiles.
    fn taken(&self) -> Vec<usize> {
        let mut out = rounds(&self.b, &self.ais);
        out.extend(self.ais.iter().map(|a| a.cell as usize));
        out.extend(self.golden.iter().chain(&self.exit));
        out
    }

    /// Player starts: the main one, and room for friends close to it.
    fn starts(&self) -> Vec<usize> {
        let mut busy = self.taken();
        busy.extend(self.b.pad.iter().flatten());
        let walk = Walk::new(&self.b);
        let reach = walk.from(self.start);
        let mut near: Vec<(usize, usize)> = (0..self.b.t.len())
            .filter(|i| *i != self.start && self.b.plain(*i) && !busy.contains(i))
            .map(|i| {
                let apart = if reach.has(i) { 0 } else { 40 };
                let safety = busy.iter().map(|b| self.b.dist(*b, i)).min().unwrap_or(9);
                let exposed = 3usize.saturating_sub(safety) * 6;
                let far = self.b.dist(self.start, i);
                (far + apart + exposed + self.b.cost(i) * 4, i)
            })
            .collect();
        near.sort_unstable();
        std::iter::once(self.start)
            .chain(near.into_iter().map(|n| n.1))
            .take(PLAYERS.min(MAX_CHARACTERS - self.ais.len()))
            .collect()
    }

    /// `share` of the breakable blocks hide something.
    fn finish(mut self, special: f64, share: f64, rng: &mut Rng) -> Stage {
        let starts = self.starts();
        starts.iter().for_each(|i| self.b.t[*i] = EMPTY);
        let mut cells = self.b.encode();
        starts.iter().for_each(|i| cells[*i] = SPAWN);
        if let Some(e) = self.exit {
            cells[e] = EXIT;
        }
        for (n, i) in self.golden.iter().enumerate() {
            cells[*i] = GOLDEN | (n as u16 + 1) << 8;
        }
        // The game only hides power-ups in blocks without a high byte.
        self.bare.iter().for_each(|i| cells[*i] |= 0x800);
        let soft = self.b.all(SOFT).len() - self.bare.len();
        let coins = self.coins.min(soft);
        let mut powerups = self.hidden.unwrap_or_else(|| {
            let blocks = soft - coins;
            let total = (blocks as f64 * share).ceil() as usize;
            powerups(blocks, total, special, rng)
        });
        if self.goal == Goal::Coins {
            powerups[COIN - 1] = coins as u8;
        }
        let (mode, end) = match self.goal {
            Goal::Race => (MODE_TEAMS, 0),
            Goal::Coins => (MODE_COINS, 0),
            Goal::Golden => (MODE_GOLDEN, 0),
            Goal::Paint => (MODE_PAINT, END_BY_SCORE),
            _ => (MODE_TEAMS, END_WHEN_ENEMIES_DEAD),
        };
        Stage {
            theme: self.theme,
            mode,
            description: self.description,
            cells,
            timer: if self.time > 0 { self.time } else { -1 },
            ais: self.ais,
            end,
            flags: if self.time > 0 { ENDLESS_LIVES } else { 0 },
            lives: self.lives,
            powerups,
            movers: self.movers,
            popups: self.popups,
            start: Some(self.start),
        }
    }
}

fn robot(kind: i32, facing: usize, cell: usize, commands: Vec<(u8, u8)>) -> Ai {
    Ai {
        commands,
        class: CLASS_MONSTER,
        art: kind | (facing as i32) << 28,
        female: false,
        cell: cell as u16,
        difficulty: 0,
        devices: [0; 4],
    }
}

fn contestant(cell: usize, skill: u32, devices: [i32; 4], rng: &mut Rng) -> Ai {
    Ai {
        commands: vec![],
        class: CLASS_BOMBER,
        art: 0,
        female: rng.chance(0.5),
        cell: cell as u16,
        difficulty: skill,
        devices,
    }
}

/// Commands some kinds need after their loop: the game looks them up when they react to a
/// player, and never runs them as part of the route.
fn reaction(kind: i32) -> Vec<(u8, u8)> {
    match kind {
        HORNET => vec![
            (CMD_CHASE_RET, HORNET_RANGE),
            (CMD_CHASE_WAIT, 10),
            (CMD_CHASE, HORNET_RANGE + 2),
        ],
        DRAGON => vec![(CMD_BLAST, 3)],
        GRASSHOPPER => vec![(CMD_JUMP, 0)],
        _ => vec![],
    }
}

/// A robot that walks `route` over and over, waiting at every corner.
fn patrol(b: &Board, kind: i32, route: &[usize], wait: u8) -> Ai {
    let mut commands = vec![];
    for i in 1..=route.len() {
        commands.push((CMD_MOVE, route[i % route.len()] as u8));
        if wait > 0 {
            commands.push((CMD_WAIT, wait));
        }
    }
    commands.extend(reaction(kind));
    robot(
        kind,
        heading(b, route[0], route[1 % route.len()]),
        route[0],
        commands,
    )
}

/// A robot that stays where it is.
fn guard(kind: i32, facing: usize, cell: usize) -> Ai {
    let mut commands = vec![(CMD_ROTATE, facing as u8), (CMD_WAIT, 50)];
    commands.extend(reaction(kind));
    robot(kind, facing, cell, commands)
}

fn turret(dirs: &[usize], wait: u8, reach: u8, cell: usize) -> Ai {
    let mut commands = vec![];
    for d in dirs {
        if dirs.len() > 1 {
            commands.push((CMD_ROTATE, *d as u8));
        }
        commands.extend([(CMD_WAIT, wait), (CMD_BLAST, reach)]);
    }
    robot(TURRET, dirs[0], cell, commands)
}

/// A mover step that turns a one-way tile on a map with `n` cells.
fn turn(n: usize, tile: usize, facing: usize, seconds: u8) -> Step {
    Step::Move(Move {
        tile: tile as u8,
        data: (n + 1 + facing) as u16,
        seconds,
    })
}
