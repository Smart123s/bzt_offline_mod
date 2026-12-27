//! The small multiplayer maps as the original developers built them.
//!
//! Next to the tile grids, the asset files of the seven themes still hold an unused export of
//! the 140 small maps with everything the grids leave out: starts, where jump pads lead,
//! which way one-way tiles point, and cracked floor. For each map there is a list of placed
//! objects (`zoneactors_X`) and one of flight paths (`zonepaths_X`).

use crate::assets::Grid;
use crate::board::{CRUMBLE, EMPTY, HARD, HOLE, JUMP_PAD, ONE_WAY, POWER_UP, SOFT, size_of};
use std::collections::BTreeMap;

/// `sharedassetsN.assets` and the number of the map before its first one.
pub const FILES: [(u16, u16); 7] = [
    (4, 20),
    (5, 60),
    (6, 80),
    (7, 120),
    (8, 100),
    (9, 40),
    (10, 0),
];

const COLUMNS: usize = 13;
const ROWS: usize = 11;
/// Object class of a start.
const START: u16 = 805;

/// What the grid of a map does not tell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Original {
    pub starts: Vec<usize>,
    /// Cell and direction (index into `DIRS`).
    pub ways: Vec<(usize, usize)>,
    /// Cell and landing cell.
    pub pads: Vec<(usize, usize)>,
    pub cracks: Vec<usize>,
}

/// One small map.
#[derive(Clone, Debug)]
pub struct Zone {
    /// Tile codes.
    pub tiles: Vec<u16>,
    pub original: Original,
}

/// Every theme has its own objects, but they never mean different things.
fn tile(class: u16) -> Option<u16> {
    Some(match class {
        START => EMPTY,
        814..=831 | 857 | 1111 | 1112 => POWER_UP,
        849 | 850 | 851 | 855 | 899 | 908 | 1187 => HARD,
        804 | 806 | 840..=842 | 858 | 900 | 901 | 905 | 909 | 913 | 914 | 1186 => SOFT,
        1016..=1021 | 1203 => JUMP_PAD,
        1046..=1051 | 1089 => ONE_WAY,
        1158 | 1166..=1170 | 1206 => HOLE,
        1160..=1165 | 1204 => CRUMBLE,
        _ => return None,
    })
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    let b = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(b.try_into().ok()?) as usize)
}

fn f32_at(b: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_bits(u32_at(b, at)? as u32))
}

/// The cell that covers a point on the ground. One cell is one unit wide.
fn cell(x: f32, z: f32) -> Option<usize> {
    let (c, r) = (x.floor(), z.floor());
    let inside = (0.0..COLUMNS as f32).contains(&c) && (0.0..ROWS as f32).contains(&r);
    inside.then(|| r as usize * COLUMNS + c as usize)
}

/// Reads a list of objects. The walls around the map are in there as well and left out.
fn read_actors(b: &[u8]) -> Option<Zone> {
    /// A matrix, the class and a number.
    const OBJECT: usize = 68;
    const OBJECTS: usize = 0x7e00;
    let mut zone = Zone {
        tiles: vec![EMPTY; COLUMNS * ROWS],
        original: Original::default(),
    };
    for entry in 0..u32_at(b, 8)?.min(1000) {
        let at = 32 + entry * 16;
        if u32_at(b, at)? != OBJECTS {
            continue;
        }
        let (start, count) = (u32_at(b, at + 4)?, u32_at(b, at + 8)? & 0xfff_ffff);
        let objects = b.get(start..start.checked_add(count.checked_mul(OBJECT)?)?)?;
        for o in objects.as_chunks::<OBJECT>().0 {
            let Some(i) = cell(f32_at(o, 48)?, f32_at(o, 56)?) else {
                continue;
            };
            let class = u16::from_le_bytes([o[64], o[65]]);
            let Some(t) = tile(class) else { continue };
            if class == START {
                zone.original.starts.push(i);
                continue;
            }
            zone.tiles[i] = t;
            if t == CRUMBLE {
                zone.original.cracks.push(i);
            }
            if t == ONE_WAY {
                // The turn of the object, read from its matrix.
                let way = match (f32_at(o, 0)?.round() as i32, f32_at(o, 8)?.round() as i32) {
                    (-1, 0) => 0,
                    (0, 1) => 1,
                    (1, 0) => 2,
                    (0, -1) => 3,
                    _ => continue,
                };
                zone.original.ways.push((i, way));
            }
        }
    }
    zone.original.starts.sort_unstable();
    zone.original.ways.sort_unstable();
    zone.original.cracks.sort_unstable();
    Some(zone)
}

/// Reads flight paths: first and last cell of each.
fn read_paths(b: &[u8]) -> Option<Vec<(usize, usize)>> {
    const LIST: usize = 0x80;
    let mut at = LIST.checked_add(u32_at(b, LIST + 20)?)?;
    let mut out = vec![];
    for _ in 0..u32_at(b, LIST + 8)?.min(1000) {
        let points = u32_at(b, at)?;
        at = at.checked_add(8)?;
        let next = at.checked_add(points.checked_mul(16)?)?;
        if points > 0 {
            let point = |p: usize| Some((f32_at(b, p)?, f32_at(b, p + 8)?));
            let (from, to) = (point(at)?, point(next - 16)?);
            if let (Some(from), Some(to)) = (cell(from.0, from.1), cell(to.0, to.1)) {
                out.push((from, to));
            }
        }
        at = next;
    }
    out.sort_unstable();
    Some(out)
}

/// Collects the maps of one asset file: call with every text in it.
pub fn collect(zones: &mut BTreeMap<u16, Zone>, before: u16, name: &str, data: &[u8]) {
    let number = |prefix: &str| match name.strip_prefix(prefix)?.as_bytes() {
        [l @ b'C'..=b'V'] => Some(before + u16::from(l - b'C') + 1),
        _ => None,
    };
    let (id, paths, actors) = if let Some(id) = number("zoneactors_") {
        (id, None, read_actors(data))
    } else if let Some(id) = number("zonepaths_") {
        (id, read_paths(data), None)
    } else {
        return;
    };
    let zone = zones.entry(id).or_insert_with(|| Zone {
        tiles: vec![],
        original: Original::default(),
    });
    if let Some(a) = actors {
        zone.tiles = a.tiles;
        zone.original = Original {
            pads: std::mem::take(&mut zone.original.pads),
            ..a.original
        };
    }
    if let Some(p) = paths {
        zone.original.pads = p;
    }
}

impl Zone {
    /// Whether this is the map in `g`, up to cells changed later. The grids have no number
    /// for cracked floor, there it is plain.
    pub fn alike(&self, g: &Grid) -> usize {
        if size_of(g.cells.len()) != Some((COLUMNS, ROWS)) || self.tiles.len() != g.cells.len() {
            return 0;
        }
        self.tiles
            .iter()
            .zip(&g.cells)
            .filter(|(t, c)| (if **t == CRUMBLE { EMPTY } else { **t }) == plain_tile(**c))
            .count()
    }

    /// The part of the original that still fits `g`.
    pub fn fitting(&self, g: &Grid) -> Original {
        let is = |i: &usize, t: u16| plain_tile(g.cells[*i]) == t;
        let o = &self.original;
        Original {
            starts: o.starts.iter().filter(|i| is(i, EMPTY)).copied().collect(),
            ways: (o.ways.iter().filter(|w| is(&w.0, ONE_WAY)))
                .copied()
                .collect(),
            pads: (o.pads.iter())
                .filter(|p| {
                    is(&p.0, JUMP_PAD) && [EMPTY, SOFT, POWER_UP].iter().any(|t| is(&p.1, *t))
                })
                .copied()
                .collect(),
            cracks: o.cracks.iter().filter(|i| is(i, EMPTY)).copied().collect(),
        }
    }
}

/// Tile code of a number in a shipped grid.
pub fn plain_tile(c: u16) -> u16 {
    // The numbering of SPLevel.GetDataFromSPLevel in the game's code.
    match c & 0xff {
        0 => EMPTY,
        1 => SOFT,
        3 => POWER_UP,
        4 => JUMP_PAD,
        5 => ONE_WAY,
        6 => HOLE,
        _ => HARD,
    }
}
