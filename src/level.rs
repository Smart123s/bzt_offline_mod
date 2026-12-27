//! The level data the game downloads at the start of an offline match: what is in it, and its
//! file format. `versus` makes the multiplayer levels and `story` those of Story Mode.

use crate::util::Rng;

/// Format version. Anything below 2000 marks an offline level.
const VERSION: i32 = 124;

// Game modes.
/// All players against all enemies.
pub(crate) const MODE_TEAMS: u8 = 1;
/// Explosions paint the floor, the largest area wins.
pub(crate) const MODE_PAINT: u8 = 6;
/// The exit opens once enough coins are collected.
pub(crate) const MODE_COINS: u8 = 7;
/// The exit opens after all golden tiles were touched.
pub(crate) const MODE_GOLDEN: u8 = 11;

// What ends a level, apart from reaching an exit.
pub(crate) const END_WHEN_ENEMIES_DEAD: i32 = 2;
pub(crate) const END_BY_SCORE: i32 = 4;

/// Level flag: everyone comes back, however often they are knocked out.
pub(crate) const ENDLESS_LIVES: u8 = 2;

pub const CLASS_BOMBER: i32 = -3;
pub const CLASS_MONSTER: i32 = -4;

/// The most characters the game has room for, players included.
pub const MAX_CHARACTERS: usize = 32;

pub const POWERUPS: usize = 24;
/// Power-up type of a coin.
pub(crate) const COIN: usize = 12;

#[derive(Clone, Debug)]
pub struct Ai {
    pub commands: Vec<(u8, u8)>,
    pub class: i32,
    /// Monster kind in the low bits, facing (quarter turns) in the top four.
    pub art: i32,
    pub female: bool,
    pub cell: u16,
    /// 0–1000.
    pub difficulty: u32,
    /// Values from 0x40 up are power-ups the character starts with.
    pub devices: [i32; 4],
}

#[derive(Clone, Debug)]
pub struct Stage {
    pub theme: u8,
    pub mode: u8,
    /// Text id of the objective shown to the player.
    pub description: u16,
    pub cells: Vec<u16>,
    /// Seconds, or -1 for no limit.
    pub timer: i32,
    pub ais: Vec<Ai>,
    pub end: i32,
    pub flags: u8,
    pub lives: i32,
    pub powerups: [u8; POWERUPS],
    pub movers: Vec<Step>,
    pub popups: Vec<Popup>,
    /// Where player one begins. The other start tiles are for friends.
    pub start: Option<usize>,
}

/// One step of a moving tile. All steps with the same `tile` form a program that repeats.
/// The game keeps what a switch does in the same list.
#[derive(Clone, Copy, Debug)]
pub enum Step {
    Move(Move),
    /// While the switch in cell `switch` is on, `cell` holds the tile `code` instead of the
    /// one from the level.
    Switch {
        switch: u8,
        cell: u8,
        code: u16,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Move {
    pub tile: u8,
    /// A cell to glide to in a straight line, or the number of cells + 1 + a direction to
    /// turn a one-way tile to.
    pub data: u16,
    pub seconds: u8,
}

/// What the player has to do to get to the next popup.
pub mod until {
    /// Press the key that closes a message.
    pub const CLOSED: u16 = 1;
    /// Stand on a cell.
    pub const AT: u16 = 2;
    /// Have a number of bombs on the field.
    pub const BOMBS: u16 = 4;
    /// Wait for a number of tenths of a second.
    pub const TIME: u16 = 8;
    /// Leave no more than a number of power-ups on the field.
    pub const ITEMS: u16 = 64;
    /// Leave exactly a number of breakable blocks.
    pub const BLOCKS: u16 = 128;
    /// Be out of reach of every bomb.
    pub const SAFE: u16 = 512;
    /// Carry no bomb.
    pub const THROWN: u16 = 1024;
}

/// How a popup behaves.
pub mod show {
    /// The player cannot walk.
    pub const NO_WALKING: u64 = 1;
    /// The player cannot use bombs.
    pub const NO_BUTTONS: u64 = 2;
    pub const FREEZE_BOMBS: u64 = 4;
    /// A box in the corner that says what to do, instead of a message to close.
    pub const GOAL: u64 = 8;
    /// Starts the clock of a match that is already running.
    pub const START_CLOCK: u64 = 0x8_0000;
    /// Lets everyone move, with the clock standing still.
    pub const START_PLAYING: u64 = 0x40_0000;
    /// "Ready, go!". A level with popups does not start without it.
    pub const COUNTDOWN: u64 = 0x100_0000;
    pub const PAUSE_BUTTON: u64 = 0x400_0000;
}

/// One popup of a level: the host and the bosses talking, or a step of a tutorial.
#[derive(Clone, Copy, Debug, Default)]
pub struct Popup {
    /// Numbers in the game's own list of texts.
    pub title: Option<u16>,
    pub text: Option<u16>,
    /// Cell that flashes.
    pub mark: Option<usize>,
    pub until: u16,
    pub until_data: u8,
    pub flags: u64,
    /// Whose picture is shown.
    pub speaker: u8,
}

/// Power-up amounts are indexed by power-up type minus one.
pub(crate) fn start_with(powerup_type: i32) -> i32 {
    0x40 + powerup_type
}

/// Hands out `total` power-ups, never more than there are blocks to hide them in.
pub(crate) fn powerups(blocks: usize, total: usize, special: f64, rng: &mut Rng) -> [u8; POWERUPS] {
    let mut out = [0u8; POWERUPS];
    for n in 0..total.min(blocks) {
        // Types: 1 range, 2 bombs, 3 speed, 4 kick, 5 punch, 6 carry, 7–9 maximum of 1–3,
        // 10 spike bomb, 11 power bomb, 16 remote bomb.
        let kind = match n {
            0 | 3 => 2,
            1 | 4 => 1,
            2 => 3,
            _ if rng.chance(special) => [4, 4, 5, 6, 7, 8, 9, 10, 11, 16][rng.below(10)],
            _ => [1, 1, 1, 2, 2, 2, 2, 3, 3, 3][rng.below(10)],
        };
        out[kind - 1] += 1;
    }
    out
}

/// No text or cell in a popup.
const NONE: u16 = 0xffff;

/// Serializes a level the way `SPManager::ReceiveLevelData` reads it.
pub fn encode(stages: &[Stage; 3]) -> Vec<u8> {
    let mut o = Vec::with_capacity(4096);
    let i32s = |o: &mut Vec<u8>, v: i32| o.extend(v.to_le_bytes());
    let u16s = |o: &mut Vec<u8>, v: u16| o.extend(v.to_le_bytes());
    i32s(&mut o, VERSION);
    for s in stages {
        u16s(&mut o, s.cells.len() as u16);
        s.cells.iter().for_each(|c| u16s(&mut o, *c));
        i32s(&mut o, s.timer);
        o.extend([s.mode, s.theme, s.ais.len() as u8]);
        for a in &s.ais {
            o.push(a.commands.len() as u8);
            a.commands.iter().for_each(|(c, d)| o.extend([*c, *d]));
            i32s(&mut o, a.class);
            i32s(&mut o, a.art);
            o.push(a.female as u8);
            u16s(&mut o, a.cell);
            i32s(&mut o, a.difficulty as i32);
            o.extend([0u8; 12]); // outfit: the game dresses them itself
            o.extend([0u8; 9]); // colours
            a.devices.iter().for_each(|d| i32s(&mut o, *d));
        }
        i32s(&mut o, s.end);
        o.push(0); // stamina cost
        u16s(&mut o, 0); // currency
        u16s(&mut o, 0); // experience
        i32s(&mut o, 0); // reward item, male
        i32s(&mut o, 0); // reward item, female
        o.push(0); // stamina reward
        o.push(s.flags);
        i32s(&mut o, s.lives);
        o.extend(1.0f32.to_le_bytes()); // timer multiplier
        o.extend(s.powerups);
        u16s(&mut o, s.description);
        o.push(s.movers.len() as u8);
        for m in &s.movers {
            // The last byte only has to differ from 0 for the game not to move the tile.
            let (tile, data, last, kind) = match *m {
                Step::Move(m) => (m.tile, m.data, m.seconds, 0),
                Step::Switch { switch, cell, code } => (switch, code, cell, 1),
            };
            let [low, high] = data.to_le_bytes();
            o.extend([tile, low, high, last, kind]);
        }
        o.push(0); // falling blocks
        u16s(&mut o, s.popups.len() as u16);
        for p in &s.popups {
            u16s(&mut o, p.title.unwrap_or(NONE));
            u16s(&mut o, p.text.unwrap_or(NONE));
            u16s(&mut o, p.mark.map_or(NONE, |c| c as u16));
            o.extend([0u8; 12]); // place and angle of an arrow: none
            u16s(&mut o, p.until);
            o.push(p.until_data);
            o.extend(p.flags.to_le_bytes()); // two halves, the lower one first
            o.push(0); // kind of arrow
            u16s(&mut o, 0); // statistics
            u16s(&mut o, 0);
            o.push(p.speaker);
        }
    }
    o
}
