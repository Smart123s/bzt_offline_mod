//! Level design, on made-up maps (runs anywhere) and on every map of the installed game.

mod common;
use common::{decode, game_dir};
use std::sync::atomic::{AtomicUsize, Ordering};
use version::assets::{GameData, Grid, Map};
use version::level::encode;
use version::story::{Goal, goal, is_written, story};
use version::util::Rng;
use version::versus::versus;

fn made_up(rng: &mut Rng, n: usize) -> Map {
    let w = version::board::size_of(n).unwrap().0;
    std::array::from_fn(|_| Grid {
        theme: 4 + rng.below(8) as u16,
        description: 1,
        cells: (0..n)
            .map(|i| {
                let (c, r) = (i % w, i / w);
                if c % 2 == 1 && r % 2 == 1 {
                    2
                } else {
                    [0, 0, 0, 1, 1, 1, 1, 1, 3, 4, 5, 6][rng.below(12)]
                }
            })
            .collect(),
        original: None,
    })
}

#[test]
fn made_up_maps() {
    let mut rng = Rng::new(7);
    for n in 0..150 {
        let map = made_up(&mut rng, [143, 187, 441][n % 3]);
        for b in decode(&encode(&versus(&map, n as u32).unwrap())) {
            b.check_versus(&format!("made up {n}"));
        }
        // Random maps can be impossible, but whatever comes out has to work.
        let Some(levels) = story(&map, n % 80) else {
            continue;
        };
        for (star, b) in decode(&encode(&levels)).into_iter().enumerate() {
            if !is_written(n % 80, star) {
                let start = levels[star].start.unwrap();
                b.check_story(&format!("made up {n}"), false, start);
            }
        }
    }
}

#[test]
fn hopeless_maps_do_not_panic() {
    for n in [143, 187, 441] {
        for fill in [0, 1, 3, 4, 5, 6, 99] {
            let map: Map = std::array::from_fn(|_| Grid {
                theme: 4,
                description: 0,
                cells: vec![fill; n],
                original: None,
            });
            let _ = versus(&map, 0);
            let _ = story(&map, 79);
        }
    }
    let odd: Map = std::array::from_fn(|_| Grid {
        theme: 4,
        description: 0,
        cells: vec![0; 5],
        original: None,
    });
    assert!(versus(&odd, 0).is_none() && story(&odd, 0).is_none());
}

fn game_data() -> Option<GameData> {
    Some(GameData::load(&game_dir()?.join("BZ_Data").join("resources.assets")).unwrap())
}

#[test]
fn game_maps() {
    let Some(g) = game_data() else { return };
    assert_eq!((g.story.len(), g.versus.len()), (80, 283));
    assert!(
        (1..=80).all(|i| g.story.contains_key(&i)) && (1..=283).all(|i| g.versus.contains_key(&i))
    );
    assert_eq!(g.items.values().filter(|i| i.price.is_some()).count(), 1444);

    let done = AtomicUsize::new(0);
    let versus_maps: Vec<_> = g.versus.iter().collect();
    std::thread::scope(|s| {
        for part in versus_maps.chunks(versus_maps.len().div_ceil(6)) {
            let done = &done;
            s.spawn(move || {
                for (id, m) in part {
                    for (k, b) in decode(&encode(&versus(m, **id as u32).unwrap()))
                        .iter()
                        .enumerate()
                    {
                        b.check_versus(&format!("multiplayer map {id}/{k}"));
                    }
                    done.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    println!("{} multiplayer levels", done.into_inner());
}

#[test]
fn story_levels() {
    let Some(g) = game_data() else { return };
    let mut kinds = std::collections::BTreeMap::new();
    let mut goals = std::collections::BTreeMap::new();
    let mut recorded = 0;
    let mut late = 0;
    // Lists every problem at once.
    let mut problems = vec![];
    for (id, m) in &g.story {
        let stage = *id as usize - 1;
        let name = |star: usize| {
            format!(
                "{} {}-{}",
                ["Jungle", "Pirates", "Dance", "Racing"][stage / 20],
                stage % 20 + 1,
                star + 1
            )
        };
        let Some(levels) = story(m, stage) else {
            problems.push(format!("no levels for {}", name(0)));
            continue;
        };
        for (star, b) in decode(&encode(&levels)).into_iter().enumerate() {
            let (what, known) = (name(star), is_written(stage, star));
            let check = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                b.check_story(&what, known, levels[star].start.unwrap());
                b.check_layout(&m[star].cells, &what);
                assert_eq!(b.description, m[star].description);
            }));
            if let Err(e) = check {
                problems.push(
                    e.downcast_ref::<String>()
                        .cloned()
                        .unwrap_or_else(|| format!("{what}: failed")),
                );
            }
            // A recorded level that cannot be read would quietly be replaced by a made up one.
            recorded += usize::from(known);
            late += usize::from(levels[star].start != Some(b.starts()[0]));
            for a in b.ais.iter().filter(|a| a.class == -4) {
                *kinds.entry(a.art & 0xfff_ffff).or_insert(0) += 1;
            }
            let goal = goal(m[star].description);
            *goals.entry(format!("{goal:?}")).or_insert(0) += 1;
            if goal == Goal::Boss {
                assert!(b.ais.len() >= 3, "{what}: boss alone");
            }
            println!(
                "{}{what}: {goal:?}, {} lives, {} s, hidden {:?}\n{}",
                if known { "* " } else { "" },
                b.lives,
                b.timer,
                b.powerups,
                b.draw()
            );
        }
    }
    println!("{late} levels where the start of player one is not the first start tile");
    println!("{recorded} recorded levels, robots by kind {kinds:?}, goals {goals:?}");
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn recorded_levels_can_be_read() {
    let Some(g) = game_data() else { return };
    let mut bad = vec![];
    for (id, m) in &g.story {
        for (star, grid) in m.iter().enumerate() {
            if let Some(Err(e)) = version::story::written(grid, *id as usize - 1, star) {
                bad.push(format!("{id}-{}: {e}", star + 1));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The small maps carry the data of the original, and it agrees with the recordings.
#[test]
fn small_maps_are_original() {
    use version::board::{Board, ONE_WAY};
    use version::versus::{seen_starts, seen_ways};
    let Some(g) = game_data() else { return };
    let (mut seen, mut pads, mut ways, mut cracks) = (0, 0, 0, 0);
    for id in 1..=140u16 {
        let m = &g.versus[&id];
        for (grid, b) in m
            .iter()
            .zip(decode(&encode(&versus(m, id.into()).unwrap())))
        {
            let o = grid.original.as_ref().unwrap();
            assert_eq!((o.starts.len(), b.ais.len()), (6, 6), "map {id}");
            assert!(
                (o.starts.iter()).all(|i| b.ais.iter().any(|a| a.cell == *i)),
                "map {id}: starts\n{}",
                b.draw()
            );
            let board = Board::read(grid, 3).unwrap();
            let tiles = |t: u16| board.t.iter().filter(|x| **x == t).count();
            assert_eq!(o.ways.len(), tiles(ONE_WAY), "map {id}: one-way tiles");
            assert_eq!(o.pads.len(), tiles(4), "map {id}: jump pads");
            for (i, d) in &o.ways {
                assert_eq!(b.cells[*i], 5 | [0x100, 0x200, 0, 0x400][*d], "map {id}");
            }
            for (i, to) in &o.pads {
                assert_eq!(b.cells[*i], 4 | (*to as u16) << 8, "map {id}");
            }
            assert!(
                o.cracks.iter().all(|i| b.cells[*i] == 6),
                "map {id}: cracks"
            );
        }
        let o = m[0].original.as_ref().unwrap();
        let recorded = seen_starts(id.into(), 13);
        assert!(recorded.iter().all(|i| o.starts.contains(i)), "map {id}");
        let recorded_ways = seen_ways(id.into());
        let original: Vec<usize> = o.ways.iter().map(|w| w.1).collect();
        assert!(
            recorded_ways.is_empty() || recorded_ways == original,
            "map {id}"
        );
        seen += usize::from(!recorded.is_empty());
        pads += o.pads.len();
        ways += o.ways.len();
        cracks += o.cracks.len();
    }
    println!("{seen} maps seen; {pads} pads, {ways} one-way tiles, {cracks} cracks");
    assert!(seen >= 22 && pads > 80 && cracks > 150);
}

#[test]
fn starts_seen_in_recordings() {
    use version::board::{Board, ONE_WAY, size_of};
    use version::versus::{pockets, seen_pads, seen_starts, seen_ways};
    let Some(g) = game_data() else { return };
    let (mut maps, mut cells, mut same, mut close, mut by_rule) = (0, 0, 0, 0, 0);
    for (id, m) in &g.versus {
        let n = m[0].cells.len();
        let w = size_of(n).unwrap().0;
        let board = Board::read(&m[0], 3).unwrap();
        let rule = pockets(&board, 32);
        by_rule += usize::from(rule.len() >= 4);
        let seen = seen_starts(*id as u32, w);
        if seen.is_empty() {
            continue;
        }
        // Fewer than eight if the match had fewer players.
        assert!(
            seen.len() == 32 || n != 441 && (3..=8).contains(&seen.len()),
            "map {id}"
        );
        let tiles = board.t.iter().filter(|t| **t == ONE_WAY).count();
        let ways = seen_ways(*id as u32).len();
        assert!(ways == 0 || ways == tiles, "map {id}: {ways} of {tiles}");
        let pads: Vec<usize> = (0..n).filter(|i| board.t[*i] == 4).collect();
        let landings = seen_pads(*id as u32, w);
        assert!(
            landings.is_empty() || landings.len() == pads.len(),
            "map {id}: pads"
        );
        for b in decode(&encode(&versus(m, *id as u32).unwrap())) {
            for (i, to) in pads.iter().zip(&landings) {
                assert_eq!(b.cells[*i], 4 | (*to as u16) << 8, "map {id}: pads");
                assert!(matches!(b.cells[*to], 0 | 20), "map {id}: landing");
            }
        }
        for i in &seen {
            assert_eq!(board.t[*i], 0, "map {id}: {},{} is not floor", i % w, i / w);
        }
        for b in decode(&encode(&versus(m, *id as u32).unwrap())) {
            let kept = seen
                .iter()
                .filter(|i| b.ais.iter().any(|a| a.cell == **i))
                .count();
            assert!(
                kept == seen.len(),
                "map {id}: only {kept} of {} starts kept\n{}",
                seen.len(),
                b.draw()
            );
        }
        maps += 1;
        cells += seen.len();
        // The same cell, or another one in the same pocket.
        let near = |i: usize, j: &usize| (i % w).abs_diff(j % w) + (i / w).abs_diff(j / w) <= 2;
        let hits = seen.iter().filter(|i| rule.contains(i)).count();
        close += seen
            .iter()
            .filter(|i| rule.iter().any(|j| near(**i, j)))
            .count();
        same += hits;
        println!("map {id}: rule finds {hits} of {}", seen.len());
    }
    println!(
        "{maps} maps seen, rule finds {same} of {cells} starts, {close} with their neighbours; {by_rule} maps have pockets"
    );
    assert!(maps >= 30);
}
