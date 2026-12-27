//! Multiplayer levels.
//!
//! The tile grids ship with the game, but where players start, where jump pads lead and which
//! way one-way tiles point came from the servers. The game files still hold that for the small
//! maps (see `zones`). `versus.txt` has what recordings of the original show of the others, and
//! the rest follows the same patterns.

use crate::assets::{Grid, Map};
use crate::board::*;
use crate::level::*;
use crate::util::Rng;
use crate::zones::{Original, plain_tile};

/// Most characters that can take part in a match on the small maps (11×13), the usual large
/// ones and the three giant ones (21×21).
pub const MAX_STARTS_SMALL: usize = 6;
const MAX_STARTS: usize = 8;
const MAX_STARTS_GIANT: usize = MAX_CHARACTERS;

/// The line of a map in versus.txt after its name.
fn seen(id: u32) -> &'static str {
    // The original reused some layouts in other themes, mostly with the same starts. Where only
    // one of them was seen, it stands in for the others.
    let id = match id {
        1 => 81,
        96 => 131,
        212 => 194,
        245 => 274,
        270 => 257,
        _ => id,
    };
    include_str!("versus.txt")
        .lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(head, _)| head.split(' ').next().and_then(|n| n.parse().ok()) == Some(id))
        .map_or("", |x| x.1)
}

/// Starts seen in recordings of the original game, or none.
pub fn seen_starts(id: u32, w: usize) -> Vec<usize> {
    let numbers = |s: &str| -> Vec<usize> { s.split(',').filter_map(|n| n.parse().ok()).collect() };
    let mut out = vec![];
    let words = seen(id).split_whitespace();
    for word in words.take_while(|w| !matches!(*w, "way" | "pad")) {
        if let Some((cols, rows)) = word.split_once('/') {
            for r in numbers(rows) {
                out.extend(numbers(cols).into_iter().map(|c| r * w + c));
            }
        } else if let [c, r] = numbers(word)[..] {
            out.push(r * w + c);
        }
    }
    out
}

/// Directions of the one-way tiles seen in recordings, row by row, or none.
pub fn seen_ways(id: u32) -> Vec<usize> {
    let (_, ways) = seen(id).split_once("way ").unwrap_or_default();
    let ways = ways.split(' ').next().unwrap_or_default();
    ways.chars().filter_map(|c| "DRUL".find(c)).collect()
}

/// Landing cells of the jump pads seen in recordings, row by row, or none.
pub fn seen_pads(id: u32, w: usize) -> Vec<usize> {
    let (_, pads) = seen(id).split_once("pad ").unwrap_or_default();
    pads.split(' ')
        .filter_map(|p| p.split_once(','))
        .filter_map(|(c, r)| Some(r.parse::<usize>().ok()? * w + c.parse::<usize>().ok()?))
        .collect()
}

/// Starts by the pattern of the original ones: most maps have small pockets of bare floor
/// closed in by blocks, one per player. In an L the player mostly stood at the end of
/// the horizontal arm, unless only that one is at the rim, and in a T at the end of the
/// stem. Pockets that mirror each other come
/// together, the outermost first.
pub fn pockets(b: &Board, want: usize) -> Vec<usize> {
    let n = b.t.len();
    let bare = |i: usize| b.t[i] == EMPTY && !b.used[i];
    let near = |i: usize| -> Vec<usize> {
        (0..4)
            .filter_map(|d| b.step(i, d))
            .filter(|j| bare(*j))
            .collect()
    };
    let row = |i: usize| i / b.w;
    let mut done = vec![false; n];
    let mut found = vec![];
    for i in 0..n {
        if done[i] || !bare(i) {
            continue;
        }
        let mut pocket = vec![i];
        done[i] = true;
        let mut k = 0;
        while k < pocket.len() {
            for j in near(pocket[k]) {
                if !done[j] {
                    done[j] = true;
                    pocket.push(j);
                }
            }
            k += 1;
        }
        let Some(&middle) = pocket.iter().max_by_key(|c| near(**c).len()) else {
            continue;
        };
        let (side, up): (Vec<usize>, Vec<usize>) = near(middle)
            .into_iter()
            .partition(|c| row(*c) == row(middle));
        let rim = |c: usize| {
            let (col, row) = (c % b.w, c / b.w);
            col.min(row).min(b.w - 1 - col).min(b.h - 1 - row)
        };
        match (pocket.len(), side.len(), up.len()) {
            (3, 1, 1) if rim(side[0]) == 0 && rim(up[0]) > 0 => found.push(up[0]),
            (3, 1, 1) | (4, 1, 2) => found.push(side[0]),
            (4, 2, 1) => found.push(up[0]),
            (4..=6, ..) => {
                let end = pocket
                    .iter()
                    .min_by_key(|c| (near(**c).len(), rim(**c), **c));
                found.extend(end);
            }
            _ => {}
        }
    }
    let mirrored = |i: usize| {
        let (c, r) = (i % b.w, row(i));
        let (c, r) = (c.min(b.w - 1 - c), r.min(b.h - 1 - r));
        (c + r, c, r)
    };
    found.sort_by_key(|i| (mirrored(*i), *i));
    let mut out = vec![];
    for group in found.chunk_by(|a, b| mirrored(*a) == mirrored(*b)) {
        if out.len() + group.len() <= want {
            out.extend(group);
        }
    }
    out
}

/// How many starts a map with `cells` cells has.
fn most_starts(cells: usize) -> usize {
    match cells {
        ..=143 => MAX_STARTS_SMALL,
        144..=200 => MAX_STARTS,
        _ => MAX_STARTS_GIANT,
    }
}

/// Starts from recordings, how many they are, and then those by the pattern of the map.
fn likely_starts(b: &Board, id: u32, want: usize) -> (Vec<usize>, usize) {
    let mut starts = seen_starts(id, b.w);
    starts.retain(|i| b.t.get(*i) == Some(&EMPTY));
    // Only some of the starts are known if few players took part. The starts of nearly all
    // maps are the same after half a turn, which gives the opposite ones. The rest are in
    // other pockets.
    for i in starts.clone() {
        let opposite = b.t.len() - 1 - i;
        if starts.len() < want && b.t[opposite] == EMPTY && !starts.contains(&opposite) {
            starts.push(opposite);
        }
    }
    let known = starts.len();
    for i in pockets(b, want) {
        if starts.len() < want && starts[..known].iter().all(|j| b.dist(i, *j) > 2) {
            starts.push(i);
        }
    }
    (starts, known)
}

/// A multiplayer level. Every AI entry marks one starting position. The game shuffles the
/// players over them and overwrites the rest of the entry with what was picked in the menu.
fn versus_stage(g: &Grid, id: u32) -> Option<Stage> {
    // The original maps never changed, so nothing here may depend on the match.
    let rng = &mut Rng::new(u64::from(id));
    if let Some(o) = g.original.as_ref().filter(|o| !o.starts.is_empty()) {
        return original_stage(g, o);
    }
    let mut known_pads = seen_pads(id, size_of(g.cells.len())?.0);
    let pads = g.cells.iter().filter(|c| plain_tile(**c) == JUMP_PAD);
    if known_pads.len() != pads.count() {
        known_pads.clear();
    }
    let mut b = if known_pads.is_empty() {
        Board::crossable(g)?
    } else {
        Board::read(g, HOLE)?
    };
    b.loosen(rng);
    b.bridge_islands();
    for (i, to) in b.all(JUMP_PAD).into_iter().zip(&known_pads) {
        b.lead(i, *to);
    }
    let want = most_starts(g.cells.len());
    let (mut starts, known) = likely_starts(&b, id, want);
    for &i in &starts {
        let room = b.escape(i);
        b.claim(&[i]);
        b.claim(room.as_ref().map_or(&[], |r| &r[..]));
    }
    let ways = seen_ways(id);
    if ways.is_empty() {
        b.aim_one_ways(rng);
    } else {
        for (i, d) in b.all(ONE_WAY).into_iter().zip(ways) {
            b.one_way[i] = Some(d);
        }
    }
    let before = b.clone();
    let mut area = if known_pads.is_empty() {
        b.aim_jump_pads(rng)
    } else {
        b.around(&starts[..known])
    };
    if known_pads.is_empty() && starts[..known].iter().any(|i| !area.contains(i)) {
        // The way back leads over a jump pad, or the start would not have been there.
        let mut other = before;
        if let Some(a) = other.aim_jump_pads_for(&starts[..known]) {
            (b, area) = (other, a);
        }
    }
    starts.retain(|i| area.contains(i));
    // Relax the spacing only if the map leaves no other choice.
    for min in [3, 2, 1] {
        let more = b.spread(&area, &starts.clone(), want - starts.len(), min, rng);
        starts.extend(more);
    }
    if starts.len() < want {
        fill_starts(&mut b, &area, &mut starts, want);
    }
    versus_match(g, &b, &starts, want)
}

/// A small map as it was, with its six starts. The menu does not allow more players there.
fn original_stage(g: &Grid, o: &Original) -> Option<Stage> {
    let mut b = Board::read(g, HOLE)?;
    o.cracks.iter().for_each(|i| b.t[*i] = CRUMBLE);
    o.ways.iter().for_each(|(i, d)| b.one_way[*i] = Some(*d));
    for &(i, to) in &o.pads {
        b.lead(i, to);
    }
    versus_match(g, &b, &o.starts, MAX_STARTS_SMALL)
}

fn versus_match(g: &Grid, b: &Board, starts: &[usize], want: usize) -> Option<Stage> {
    if starts.len() < want {
        return None; // The game would fail with more players than starts.
    }
    let ais = starts
        .iter()
        .map(|&cell| Ai {
            commands: vec![],
            class: CLASS_BOMBER,
            art: 0,
            female: false,
            cell: cell as u16,
            difficulty: 600,
            devices: [0; 4],
        })
        .collect();
    Some(Stage {
        theme: g.theme as u8,
        mode: MODE_TEAMS,
        description: 0,
        cells: b.encode(),
        // As in the recordings. The walls close when this runs out, or right from the start
        // on large maps. The menu's time limit multiplies it.
        timer: if g.cells.len() > 200 { 180 } else { 120 },
        ais,
        end: END_WHEN_ENEMIES_DEAD,
        flags: 0,
        lives: 1,
        // The game rolls its own for multiplayer maps.
        powerups: [0; POWERUPS],
        movers: vec![],
        popups: vec![],
        start: None,
    })
}

/// Last resort for very cramped maps: any free cell, then cells already set aside as room.
fn fill_starts(b: &mut Board, area: &[usize], starts: &mut Vec<usize>, want: usize) {
    let landings: Vec<usize> = b.pad.iter().flatten().copied().collect();
    for reuse in [false, true] {
        for &i in area {
            if starts.len() == want {
                return;
            }
            if b.plain(i) && (reuse || !b.used[i]) && !starts.contains(&i) && !landings.contains(&i)
            {
                b.claim(&[i]);
                starts.push(i);
            }
        }
    }
}

/// `id` is the number of the map in the game's files.
pub fn versus(map: &Map, id: u32) -> Option<[Stage; 3]> {
    Some([
        versus_stage(&map[0], id)?,
        versus_stage(&map[1], id)?,
        versus_stage(&map[2], id)?,
    ])
}
