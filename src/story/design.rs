//! Levels nobody recorded, designed after the patterns of the others.

use super::walk::*;
use super::*;

/// Bare floor that nothing else uses.
fn bare(b: &Board, i: usize) -> bool {
    b.t[i] == EMPTY && !b.used[i]
}

/// Whether one can hide around a corner from one's own bomb without blowing up blocks.
fn shelter(b: &Board, i: usize) -> bool {
    bare(b, i) && b.escape(i).is_some_and(|e| e.iter().all(|c| bare(b, *c)))
}

/// Power-ups lying in the open: bombs and range, in a symmetrical pattern.
fn lay_items(b: &mut Board, goal: Goal, stage: usize, rng: &mut Rng) {
    let seed = rng.next_u64();
    let fixed = match goal {
        Goal::Item(c) => item(c),
        // The recordings show different ones on every try.
        Goal::Coins | Goal::Boss => Some(POWER_UP),
        _ => None,
    };
    let special = [13, 14, 15, 16, 17, 10, 11, 12, 28][rng.below(if stage >= 60 { 9 } else { 8 })];
    let places = b.all(POWER_UP);
    let rare = if stage >= 10 && places.len() >= 6 {
        places.get(rng.below(places.len())).copied()
    } else {
        None
    };
    let same = |b: &Board, i: usize| (0..4).map(|m| mirror(b, i, m)).min().unwrap_or(i);
    let rare = rare.map(|i| same(b, i));
    for i in places {
        let twin = same(b, i);
        b.t[i] = fixed.unwrap_or_else(|| match Rng::new(seed ^ twin as u64).below(12) {
            _ if rare == Some(twin) => special,
            0..=5 => 9,
            6..=10 => 8,
            _ => 7,
        });
    }
}

/// Kinds of robots a world is known for, as often as they are listed.
fn roster(stage: usize) -> &'static [i32] {
    let late = stage % LEVELS >= 8;
    match stage / LEVELS {
        JUNGLE => &[DOG],
        PIRATES if late => &[DOG, HORNET],
        PIRATES => &[DOG, DOG, HORNET],
        DANCE if late => &[DOG, GRASSHOPPER, DRAGON],
        DANCE => &[DOG, GRASSHOPPER],
        _ if late => &[SNAIL, SNAIL, SCORPION, HORNET],
        _ => &[SNAIL, DOG],
    }
}

fn routes(b: &Board, ok: &dyn Fn(usize) -> bool) -> Vec<Route> {
    let mut out = vec![];
    for i in 0..b.t.len() {
        // Straight lines, as long as they can be.
        for d in [0, 1] {
            if !ok(i) || b.step(i, d + 2).is_some_and(ok) {
                continue;
            }
            let mut run = vec![i];
            while let Some(j) = b
                .step(run[run.len() - 1], d)
                .filter(|j| ok(*j) && run.len() < 11)
            {
                run.push(j);
            }
            if run.len() >= 3 {
                out.push(Route::new(b, vec![i, run[run.len() - 1]]));
            }
        }
        // Rectangles with something inside.
        for (dc, dr) in (2..7).flat_map(|c| (2..7).map(move |r| (c, r))) {
            let (c, r) = (i % b.w, i / b.w);
            if !ok(i) || c + dc >= b.w || r + dr >= b.h {
                continue;
            }
            let at = |c: usize, r: usize| r * b.w + c;
            let blocked = (c + 1..c + dc)
                .flat_map(|x| (r + 1..r + dr).map(move |y| at(x, y)))
                .filter(|i| !b.walkable(*i));
            if blocked.count() * 2 < (dc - 1) * (dr - 1) {
                continue;
            }
            let route = Route::new(b, vec![i, at(c, r + dr), at(c + dc, r + dr), at(c + dc, r)]);
            if route.cells.iter().all(|i| ok(*i)) {
                out.push(route);
            }
        }
    }
    out
}

/// Adds up to `n` patrolling robots. They keep away from the start and off each other.
fn add_patrols(d: &mut Draft, n: usize, stage: usize, star: usize, rng: &mut Rng) {
    let b = &d.b;
    let near = Walk::new(b).from(d.start);
    let away = |i: usize| b.dist(d.start, i) >= 4 || near.dist(i).is_none_or(|x| x >= 8);
    // The cell has to fit into one byte.
    let ok =
        |i: usize| i <= 255 && bare(b, i) && away(i) && d.exit != Some(i) && !d.golden.contains(&i);
    // Bombs that are kicked, punched or thrown get to places the player cannot.
    let toss = matches!(d.goal, Goal::Item(_));
    let hit = |i: usize| {
        near.has(i)
            || toss
                && (0..b.t.len()).any(|j| {
                    near.has(j) && b.dist(i, j) <= 5 && (i % b.w == j % b.w || i / b.w == j / b.w)
                })
    };
    let mut all: Vec<(usize, Route)> = routes(b, &ok)
        .into_iter()
        .map(|r| {
            let long = r.cells.len().min(9) * 2 + usize::from(r.corners.len() > 2) * 3;
            // A robot nobody can get at is only decoration.
            let met = r.cells.iter().any(|i| hit(*i));
            (long + rng.below(6) + usize::from(met) * 20, r)
        })
        .collect();
    all.sort_by_key(|r| std::cmp::Reverse(r.0));

    let kinds = roster(stage);
    let mut taken: Vec<usize> = d.ais.iter().map(|a| a.cell as usize).collect();
    let mut made: Vec<Ai> = vec![];
    let mut boss = star == 2 && (5..LEVELS).contains(&stage) && rng.chance(0.4);
    let clear = |r: &Route, taken: &[usize]| r.cells.iter().all(|i| ok(*i) && !taken.contains(i));
    for (_, r) in &all {
        if made.len() >= n {
            break;
        }
        if !clear(r, &taken) || !r.cells.iter().any(|i| hit(*i)) {
            continue;
        }
        let kind = if std::mem::take(&mut boss) {
            MEGA_DOG
        } else {
            kinds[rng.below(kinds.len())]
        };
        let wait = if r.corners.len() > 2 {
            [10, 20, 25][rng.below(3)]
        } else {
            [20, 25, 25, 30][rng.below(4)]
        };
        made.push(patrol(b, kind, &r.corners, wait));
        taken.extend(&r.cells);
        // The originals like to place the same robot on the other side as well.
        for how in [1, 2, 3] {
            let mut corners: Vec<usize> = r.corners.iter().map(|i| mirror(b, *i, how)).collect();
            if how != 3 && corners.len() == 2 {
                corners.reverse();
            }
            let twin = Route::new(b, corners);
            if made.len() < n
                && kind != MEGA_DOG
                && clear(&twin, &taken)
                && twin.cells.iter().any(|i| hit(*i))
            {
                made.push(patrol(b, kind, &twin.corners, wait));
                taken.extend(&twin.cells);
                break;
            }
        }
    }
    d.ais.extend(made);
}

/// Adds turrets with their back to a wall that fire across open floor. A turret cannot be
/// destroyed, so it must not stand in a passage.
fn add_turrets(d: &mut Draft, n: usize, goal: usize, rng: &mut Rng) {
    let mut busy = d.taken();
    let count = |b: &Board| {
        let walk = Walk::new(b);
        let (there, all) = (walk.between(d.start, goal), walk.from(d.start));
        (
            there.iter().filter(|x| **x).count(),
            (0..b.t.len()).filter(|i| all.has(*i)).count(),
        )
    };
    let mut placed = 0;
    let mut places: Vec<usize> = (0..d.b.t.len().min(256)).collect();
    rng.shuffle(&mut places);
    for i in places {
        if placed >= n {
            return;
        }
        let b = &d.b;
        if !bare(b, i) || busy.contains(&i) || b.dist(d.start, i) < 5 {
            continue;
        }
        let open = |i: usize| matches!(b.t[i], EMPTY | ONE_WAY | CRUMBLE | HOLE) || is_item(b.t[i]);
        let facing = (0..4).find(|f| {
            let wall = b.step(i, (f + 2) % 4).is_none_or(|j| b.t[j] == HARD);
            let mut at = i;
            let clear = (0..3)
                .take_while(|_| {
                    b.step(at, *f)
                        .filter(|j| open(*j))
                        .inspect(|j| at = *j)
                        .is_some()
                })
                .count();
            wall && clear == 3
        });
        let Some(facing) = facing else { continue };
        let mut blocked = d.b.clone();
        blocked.t[i] = HARD;
        let (before, after) = (count(&d.b), count(&blocked));
        if after.0 + 1 < before.0 || after.1 + 1 < before.1 {
            continue;
        }
        d.b.used[i] = true;
        d.b.t[i] = HARD; // For everything that is placed later; see `designed`.
        d.ais
            .push(turret(&[facing], [15, 20, 28][rng.below(3)], 3, i));
        busy.push(i);
        placed += 1;
    }
}

/// Picks places for contestants among `room`, as symmetrical to `start` as possible.
fn add_contestants(
    d: &mut Draft,
    n: usize,
    room: &[bool],
    stage: usize,
    star: usize,
    rng: &mut Rng,
) {
    let skill = skill(stage, star);
    let mut cells: Vec<usize> = vec![];
    let fits = |b: &Board, i: usize, min: usize, cells: &[usize]| {
        room[i] && bare(b, i) && cells.iter().chain([&d.start]).all(|c| b.dist(*c, i) >= min)
    };
    for how in [1, 2, 3] {
        let i = mirror(&d.b, d.start, how);
        if cells.len() < n && fits(&d.b, i, 5, &cells) && shelter(&d.b, i) {
            cells.push(i);
        }
    }
    for (min, hide) in [
        (6, true),
        (5, true),
        (4, true),
        (5, false),
        (4, false),
        (3, false),
    ] {
        while cells.len() < n {
            let far = |i: usize| {
                cells
                    .iter()
                    .chain([&d.start])
                    .map(|c| d.b.dist(*c, i))
                    .min()
                    .unwrap_or(0)
            };
            let next = (0..d.b.t.len())
                .filter(|i| fits(&d.b, *i, min, &cells) && (!hide || shelter(&d.b, *i)))
                .max_by_key(|i| (far(*i), d.b.dist(d.b.centre(), *i)));
            match next {
                Some(i) => cells.push(i),
                None => break,
            }
        }
    }
    if cells.is_empty() {
        // No free floor away from the player: clear some.
        let area: Vec<usize> = (0..d.b.t.len()).filter(|i| room[*i]).collect();
        cells = d.b.spread(&area, &[d.start], n, 4, rng);
    }
    for i in cells {
        // Later opponents have already picked up a few things.
        let mut devices = [0; 4];
        let gifts = (stage / 25 + star).min(4);
        for (d, kind) in devices.iter_mut().zip([2, 1, 3, 4]).take(gifts) {
            *d = start_with(kind);
        }
        d.ais.push(contestant(i, skill, devices, rng));
        d.b.used[i] = true;
    }
}

/// Cracked floor in a symmetrical pattern, as in the later Jungle levels.
fn add_cracks(d: &mut Draft, rng: &mut Rng) {
    let mut busy = d.taken();
    busy.push(d.start);
    let ok = |b: &Board, i: usize| bare(b, i) && busy.iter().all(|x| b.dist(*x, i) >= 2);
    let mut places: Vec<usize> = (0..d.b.t.len()).filter(|i| ok(&d.b, *i)).collect();
    rng.shuffle(&mut places);
    for i in places.into_iter().take(3) {
        for how in 0..4 {
            let j = mirror(&d.b, i, how);
            if ok(&d.b, j) {
                d.b.t[j] = CRUMBLE;
            }
        }
    }
}

/// Some one-way tiles keep turning around, which never closes a passage for good.
fn add_flips(d: &mut Draft, n: usize, rng: &mut Rng) {
    let cells = d.b.t.len();
    let mut ways = d.b.all(ONE_WAY);
    ways.retain(|i| *i < 256);
    rng.shuffle(&mut ways);
    for i in ways.into_iter().take(n) {
        let Some(f) = d.b.one_way[i] else { continue };
        let seconds = 3 + rng.below(2) as u8;
        d.movers.extend([
            turn(cells, i, f, seconds),
            turn(cells, i, (f + 2) % 4, seconds),
        ]);
    }
}

/// Finds a start and an exit with a long way between them, and points the one-way tiles
/// along it.
fn plan_race(b: &mut Board, rng: &mut Rng) -> Option<(usize, usize)> {
    let (w, h) = (b.w, b.h);
    let rim = |i: usize| i % w < 2 || i % w + 2 >= w || i / w < 2 || i / w + 2 >= h;
    let mut starts: Vec<usize> = (0..b.t.len()).filter(|i| bare(b, *i) && rim(*i)).collect();
    if starts.is_empty() {
        starts = (0..b.t.len()).filter(|i| bare(b, *i)).collect();
    }
    let walk = Walk::new(b);
    let mut best: Vec<(u32, usize, usize)> = vec![];
    for &s in &starts {
        let r = walk.from(s);
        // Recorded races start at the left or at the top, and have room to dodge a bomb.
        let good = if s % w < 3 { 4 } else { 0 }
            + if s / w < 3 { 2 } else { 0 }
            + if shelter(b, s) { 4 } else { 0 };
        let far = (0..b.t.len())
            .filter(|e| *e != s && (bare(b, *e) || is_item(b.t[*e])) && b.dist(s, *e) >= 4)
            .filter_map(|e| {
                Some((
                    r.dist(e)?.min(45) + if rim(e) { 3 } else { 0 } + bare(b, e) as u32 * 3,
                    e,
                ))
            })
            .max();
        if let Some((d, e)) = far {
            best.push((d + good + rng.below(3) as u32, s, e));
        }
    }
    best.sort_unstable_by_key(|x| std::cmp::Reverse(x.0));
    for (_, s, e) in best.into_iter().take(12) {
        let path = Walk::new(b).from(s).path(e);
        let mut trial = b.clone();
        aim_ways(&mut trial, &path, s, e);
        if Walk::new(&trial).from(s).has(e) {
            *b = trial;
            return Some((s, e));
        }
    }
    None
}

/// A start with room to dodge, most often in the top left.
fn plan_start(b: &Board, group: &[usize], wanted: Option<u16>, rng: &mut Rng) -> Option<usize> {
    let corner = rng.below(4);
    let items: Vec<usize> = group
        .iter()
        .copied()
        .filter(|i| Some(b.t[*i]) == wanted)
        .collect();
    let score = |i: &usize| {
        let c = [0, 0, b.w - 1, (b.h - 1) * b.w][corner];
        let fetch = items.iter().map(|x| b.dist(*i, *x)).min().unwrap_or(0) * 5;
        b.dist(*i, c) * 2 + fetch + usize::from(!shelter(b, *i)) * 30 + b.cost(*i) * 60
    };
    group
        .iter()
        .copied()
        .filter(|i| (b.plain(*i)) && !b.used[*i])
        .min_by_key(score)
}

/// Golden tiles in the order they should be run over, and the exit behind the last.
fn plan_golden(
    b: &Board,
    start: usize,
    room: &[bool],
    n: usize,
    rng: &mut Rng,
) -> Option<(Vec<usize>, usize)> {
    let walk = Walk::new(b);
    let mut tiles: Vec<usize> = vec![];
    let mut at = start;
    while tiles.len() < n + 1 {
        let r = walk.from(at);
        let next = (0..b.t.len())
            .filter(|i| room[*i] && bare(b, *i) && *i != start && !tiles.contains(i))
            .filter_map(|i| Some((r.dist(i)?, i)))
            .filter(|(d, _)| *d >= 2)
            .map(|(d, i)| {
                (
                    d.abs_diff(5 + rng.below(4) as u32) * 4 + rng.below(4) as u32,
                    i,
                )
            })
            .min();
        let Some((_, i)) = next else { break };
        tiles.push(i);
        at = i;
    }
    let exit = tiles.pop()?;
    (tiles.len() >= 3).then_some((tiles, exit))
}

/// Golden tiles along the way of a race, for maps that can only be crossed once.
fn golden_on_path(b: &Board, start: usize, exit: usize) -> Vec<usize> {
    let mut path: Vec<usize> = Walk::new(b)
        .from(start)
        .path(exit)
        .iter()
        .map(|s| s / 5)
        .collect();
    path.reverse();
    let mut out: Vec<usize> = vec![];
    for i in path {
        // Landing places of jump pads are fine too.
        if i != start
            && i != exit
            && b.t[i] == EMPTY
            && out.last().is_none_or(|l| b.dist(*l, i) >= 2)
            && out.len() < 14
        {
            out.push(i);
        }
    }
    out
}

/// Reads the grid and decides what its gaps are: holes, unless that would tear the map
/// into pieces no jump pad can link.
fn terrain(g: &Grid, original: bool) -> Option<Board> {
    let mut b = Board::read(g, HOLE)?;
    // Where a Story level shares its layout with a multiplayer map, the one-way tiles pointed
    // the same way in all recordings. Jump pads and cracks often differed.
    if original && let Some(o) = &g.original {
        o.ways.iter().for_each(|(i, d)| b.one_way[*i] = Some(*d));
    }
    let groups = islands(&b);
    let total: usize = groups.iter().map(Vec::len).sum();
    let pads = b.t.iter().filter(|t| **t == JUMP_PAD).count();
    let linked: usize = groups.iter().take(1 + pads).map(Vec::len).sum();
    let floor = b.t.iter().filter(|t| **t != HARD).count();
    // A map that is mostly gap with only specks of floor is meant to be run across.
    if linked * 10 >= total * 5 && linked * 5 >= floor {
        Some(b)
    } else {
        let one_way = b.one_way;
        Board::read(g, CRUMBLE).map(|b| Board { one_way, ..b })
    }
}

/// Golden tiles and the exit. A map that is too small or too broken for a tour gets a new
/// start and is crossed from one end to the other.
fn golden_tour(
    d: &mut Draft,
    g: &Grid,
    stage: usize,
    star: usize,
    original: bool,
    room: &[bool],
    rng: &mut Rng,
) -> Option<(Vec<usize>, usize)> {
    if !d.b.t.contains(&CRUMBLE)
        && room.iter().filter(|x| **x).count() >= 30
        && let Some(tour) = plan_golden(&d.b, d.start, room, 7 + 2 * star, rng)
    {
        return Some(tour);
    }
    let mut b = terrain(g, original)?;
    lay_items(&mut b, d.goal, stage, rng);
    aim_pads(&mut b, true, rng);
    let (start, exit) = plan_race(&mut b, rng)?;
    b.used[start] = true;
    (d.b, d.start) = (b, start);
    let tiles = golden_on_path(&d.b, start, exit);
    (tiles.len() >= 2).then_some((tiles, exit))
}

/// Makes up a level. `None` if this attempt runs into a dead end.
pub fn designed(
    g: &Grid,
    stage: usize,
    star: usize,
    original: bool,
    rng: &mut Rng,
) -> Option<Stage> {
    let (world, level) = (stage / LEVELS, stage % LEVELS);
    let mut d = Draft::new(terrain(g, original)?, g);
    let goal = d.goal;
    lay_items(&mut d.b, goal, stage, rng);
    // Recordings: one spare life in the Jungle, none after it. The levels made up here were
    // never tuned by anyone, so be a little kinder.
    d.lives = 1;
    let race = goal == Goal::Race;
    aim_pads(&mut d.b, race, rng);

    // Where to begin and what has to stay connected.
    let end;
    if race {
        let (s, e) = plan_race(&mut d.b, rng)?;
        (d.start, d.exit, end) = (s, Some(e), e);
    } else {
        let groups = islands(&d.b);
        let wanted = match goal {
            Goal::Item(c) => item(c),
            _ => None,
        };
        let has = |x: &[usize]| wanted.is_none() || x.iter().any(|i| Some(d.b.t[*i]) == wanted);
        let room = |x: &[usize]| x.iter().any(|i| shelter(&d.b, *i));
        let main = groups
            .iter()
            .find(|x| has(x) && room(x))
            .or(groups.iter().find(|x| room(x)))
            .or(groups.first())?;
        d.start = plan_start(&d.b, main, wanted, rng)?;
        d.b.t[d.start] = EMPTY;
        end = d.start;
        aim_ways(&mut d.b, &[], d.start, d.start);
    }
    d.b.used[d.start] = true;
    let room = Walk::new(&d.b).between(d.start, end);

    // The giant maps are Jungle 20, where the recorded level is packed. Leave room for friends.
    let giant = g.cells.len() > 200;
    let crowd = if giant { MAX_CHARACTERS - PLAYERS } else { 3 };
    match goal {
        Goal::Race => {
            let far = Walk::new(&d.b).from(d.start).dist(end)?;
            // Cracked floor does not come back, so such levels end with the clock.
            if d.b.t.contains(&CRUMBLE) || (star > 0 && level % 2 == 1) {
                d.time = ((40 + far as i32 * 3 / 2 + 5) / 10 * 10).clamp(60, 150);
            }
            add_patrols(&mut d, 1 + star + usize::from(level >= 9), stage, star, rng);
            if level >= 3 && world < DANCE {
                add_turrets(&mut d, 1 + star, end, rng);
            }
        }
        Goal::Enemies | Goal::Item(_) => {
            if let Goal::Item(c) = goal {
                d.time = 120;
                if !d.b.t.iter().any(|t| Some(*t) == item(c)) {
                    // The player needs the item to get anywhere.
                    let r = Walk::new(&d.b).from(d.start);
                    let spot = (0..d.b.t.len())
                        .filter(|i| bare(&d.b, *i))
                        .min_by_key(|i| r.dist(*i).map(|x| x.abs_diff(3)))?;
                    d.b.t[spot] = item(c)?;
                }
            }
            let n = 2 + star + usize::from(level >= 8);
            add_patrols(&mut d, n, stage, star, rng);
            let few = if goal == Goal::Enemies { 2 } else { 1 };
            if d.ais.len() < few {
                add_contestants(&mut d, 2 + star, &room, stage, star, rng);
            }
            if level >= 3 && world < DANCE && star > 0 {
                add_turrets(&mut d, star, end, rng);
            }
        }
        Goal::Contestants | Goal::Boss | Goal::Coins | Goal::Paint => {
            if goal == Goal::Coins {
                let r = Walk::new(&d.b).from(d.start);
                let exit = (0..d.b.t.len())
                    .filter(|i| room[*i] && bare(&d.b, *i) && r.has(*i))
                    .min_by_key(|i| d.b.dist(d.b.centre(), *i))?;
                d.exit = Some(exit);
                d.b.used[exit] = true;
                let soft = d.b.all(SOFT).len();
                d.coins = [10, 12, 12][star].min(soft * 2 / 3);
                d.time = 120 + 20 * star as i32;
            }
            if goal == Goal::Paint {
                d.time = [90, 100, 120][star];
            }
            add_contestants(&mut d, crowd, &room, stage, star, rng);
        }
        Goal::Golden => {
            let (tiles, exit) = golden_tour(&mut d, g, stage, star, original, &room, rng)?;
            d.time = 60 + 5 * tiles.len() as i32;
            (d.golden, d.exit) = (tiles, Some(exit));
            add_patrols(&mut d, 1 + star, stage, star, rng);
        }
    }
    if d.ais.is_empty() && !matches!(goal, Goal::Race | Goal::Golden) {
        return None;
    }
    if world == JUNGLE && level >= 15 && goal == Goal::Contestants {
        add_cracks(&mut d, rng);
    }
    if world == PIRATES && level >= 10 {
        add_flips(&mut d, 2 + 2 * star, rng);
    }
    // Turrets were kept free by calling them walls.
    for a in d
        .ais
        .iter()
        .filter(|a| a.art & 15 == TURRET && a.class == CLASS_MONSTER)
    {
        d.b.t[a.cell as usize] = EMPTY;
    }
    Some(d.finish(0.1 + 0.2 * stage as f64 / 79.0, share(stage), rng))
}
