//! Getting around: where one can walk in a level, and aiming jump pads and one-way tiles so
//! that everything can be reached.

use super::*;

/// Where one can walk. A one-way tile without a direction can be crossed either way, but
/// only straight. Each cell has five states: the direction one is bound to on a one-way
/// tile, or `FREE`.
pub struct Walk<'a> {
    pub b: &'a Board,
    pub next: Vec<Vec<(usize, u32)>>,
}

pub const FREE: usize = 4;

pub struct Reach {
    pub dist: Vec<u32>,
    pub prev: Vec<usize>,
}

impl Reach {
    pub fn state(&self, cell: usize) -> Option<usize> {
        (cell * 5..cell * 5 + 5)
            .filter(|s| self.dist[*s] != u32::MAX)
            .min_by_key(|s| self.dist[*s])
    }
    pub fn has(&self, cell: usize) -> bool {
        self.state(cell).is_some()
    }
    pub fn dist(&self, cell: usize) -> Option<u32> {
        self.state(cell).map(|s| self.dist[s])
    }
    /// All states on the way to `cell`.
    pub fn path(&self, cell: usize) -> Vec<usize> {
        let mut out: Vec<usize> = self.state(cell).into_iter().collect();
        while let Some(p) = out
            .last()
            .map(|s| self.prev[*s])
            .filter(|p| *p != usize::MAX)
        {
            out.push(p);
        }
        out
    }
}

impl<'a> Walk<'a> {
    pub fn new(b: &'a Board) -> Self {
        let mut next = vec![vec![]; b.t.len() * 5];
        for i in (0..b.t.len()).filter(|i| b.walkable(*i) || b.t[*i] == TELEPORTER) {
            for d in 0..4 {
                let from = match (b.t[i] == ONE_WAY, b.one_way[i]) {
                    (true, Some(o)) if o != d => continue,
                    (true, _) => i * 5 + d,
                    _ => i * 5 + FREE,
                };
                let Some(j) = b.step(i, d) else { continue };
                if matches!(b.t[j], JUMP_PAD | TELEPORTER) {
                    // A pad that leads to another pad throws on at once.
                    let mut to = b.pad[j];
                    for _ in 0..9 {
                        to = to.and_then(|t| if b.t[t] == JUMP_PAD { b.pad[t] } else { to });
                    }
                    if let Some(to) = to {
                        next[from].push((to * 5 + FREE, 2));
                    }
                } else if b.t[j] == ONE_WAY {
                    if b.one_way[j].is_none_or(|o| o == d) {
                        next[from].push((j * 5 + d, 1));
                    }
                } else if b.walkable(j) {
                    next[from].push((j * 5 + FREE, if b.t[j] == SOFT { 3 } else { 1 }));
                }
            }
        }
        Walk { b, next }
    }

    fn search(next: &[Vec<(usize, u32)>], from: usize) -> Reach {
        let mut r = Reach {
            dist: vec![u32::MAX; next.len()],
            prev: vec![usize::MAX; next.len()],
        };
        let mut heap = std::collections::BinaryHeap::from([std::cmp::Reverse((0, from))]);
        r.dist[from] = 0;
        while let Some(std::cmp::Reverse((d, s))) = heap.pop() {
            if d > r.dist[s] {
                continue;
            }
            for &(j, c) in &next[s] {
                if d + c < r.dist[j] {
                    r.dist[j] = d + c;
                    r.prev[j] = s;
                    heap.push(std::cmp::Reverse((d + c, j)));
                }
            }
        }
        r
    }

    pub fn from(&self, cell: usize) -> Reach {
        Self::search(&self.next, cell * 5 + FREE)
    }

    /// Cells that can get to `cell`.
    pub fn to(&self, cell: usize) -> Reach {
        let mut back = vec![vec![]; self.next.len()];
        for (i, v) in self.next.iter().enumerate() {
            v.iter().for_each(|(j, c)| back[*j].push((i, *c)));
        }
        Self::search(&back, cell * 5 + FREE)
    }

    /// Cells one can go to from `a` and still get to `b` from.
    pub fn between(&self, a: usize, b: usize) -> Vec<bool> {
        let (x, y) = (self.from(a), self.to(b));
        (0..self.b.t.len()).map(|i| x.has(i) && y.has(i)).collect()
    }
}

/// Groups of cells that are connected without jump pads, largest first.
pub fn islands(b: &Board) -> Vec<Vec<usize>> {
    let mut bare = b.clone();
    bare.pad.fill(None);
    let walk = Walk::new(&bare);
    let mut done = vec![false; b.t.len()];
    let mut out = vec![];
    for i in 0..b.t.len() {
        if b.walkable(i) && b.t[i] != ONE_WAY && !done[i] {
            let r = walk.from(i);
            let group: Vec<usize> = (0..b.t.len()).filter(|j| r.has(*j)).collect();
            group.iter().for_each(|j| done[*j] = true);
            out.push(group);
        }
    }
    out.sort_by_key(|g| std::cmp::Reverse(g.len()));
    out
}

/// The same cell seen in a mirror: left-right, top-bottom or both.
pub fn mirror(b: &Board, i: usize, how: usize) -> usize {
    let (c, r) = (i % b.w, i / b.w);
    let c = if how & 1 != 0 { b.w - 1 - c } else { c };
    let r = if how & 2 != 0 { b.h - 1 - r } else { r };
    r * b.w + c
}

/// Gives every jump pad a landing place. Islands are linked there and back where there are
/// pads for it. `strand` also allows links without a way back.
pub fn aim_pads(b: &mut Board, strand: bool, rng: &mut Rng) {
    let mut pads = b.all(JUMP_PAD);
    if pads.is_empty() {
        return;
    }
    rng.shuffle(&mut pads);
    let groups = islands(b);
    let near = |b: &Board, p: usize, g: &[usize]| {
        (0..4).any(|d| b.step(p, d).is_some_and(|j| g.contains(&j)))
    };
    let hub = groups
        .iter()
        .position(|g| pads.iter().any(|p| near(b, *p, g)))
        .filter(|_| strand);
    let mut linked = vec![hub.unwrap_or(0)];
    for back in [true, false] {
        if !back && !strand {
            break;
        }
        // Places without a pad of their own come last: there is no way on from them.
        let mut order: Vec<usize> = (0..groups.len()).collect();
        order.sort_by_key(|a| !pads.iter().any(|p| near(b, *p, &groups[*a])));
        for a in order {
            if linked.contains(&a) || groups[a].len() < 2 {
                continue;
            }
            let free = |b: &Board, p: &usize| b.pad[*p].is_none();
            let Some((p, from)) = pads.iter().filter(|p| free(b, p)).find_map(|p| {
                linked
                    .iter()
                    .find(|l| near(b, *p, &groups[**l]))
                    .map(|l| (*p, *l))
            }) else {
                continue;
            };
            let q = pads
                .iter()
                .copied()
                .find(|q| *q != p && free(b, q) && near(b, *q, &groups[a]));
            let there = landing(b, p, &groups[a]);
            let home = q.and_then(|q| landing(b, q, &groups[from]).map(|h| (q, h)));
            match (there, home) {
                (Some(t), Some((q, h))) if h != t => {
                    aim(b, p, t);
                    aim(b, q, h);
                }
                (Some(t), None) if !back => aim(b, p, t),
                _ => continue,
            }
            linked.push(a);
        }
    }
    for p in pads {
        if b.pad[p].is_some() {
            continue;
        }
        let own = groups.iter().find(|g| near(b, p, g));
        match own.and_then(|g| landing(b, p, g)) {
            Some(to) => aim(b, p, to),
            // A pad nobody can get to: any floor will do.
            None => match (0..b.t.len().min(256))
                .filter(|i| b.t[*i] == EMPTY)
                .min_by_key(|i| b.dist(p, *i))
            {
                Some(to) => aim(b, p, to),
                None => b.t[p] = EMPTY,
            },
        }
    }
}

pub fn aim(b: &mut Board, pad: usize, to: usize) {
    b.pad[pad] = Some(to);
    b.used[to] = true;
}

/// Where a pad throws to within a group: free floor a good jump away, most often straight
/// or to the mirrored side.
pub fn landing(b: &Board, p: usize, group: &[usize]) -> Option<usize> {
    group
        .iter()
        .copied()
        // The target has to fit into one byte.
        .filter(|c| {
            *c <= 255 && (b.t[*c] == EMPTY || is_item(b.t[*c])) && !b.used[*c] && b.dist(p, *c) >= 2
        })
        .min_by_key(|c| {
            let mirrored = (1..4).any(|m| b.dist(mirror(b, p, m), *c) <= 1);
            let straight = c % b.w == p % b.w || c / b.w == p / b.w;
            b.dist(p, *c).abs_diff(5) * 2
                + usize::from(!straight) * 3
                + usize::from(!mirrored) * 6
                + b.cost(*c) * 4
        })
}

/// Points all one-way tiles: along `path` first, the rest so that as much of the map as
/// possible stays connected with `start` and `goal`.
pub fn aim_ways(b: &mut Board, path: &[usize], start: usize, goal: usize) {
    for s in path {
        if b.t[s / 5] == ONE_WAY && s % 5 != FREE {
            b.one_way[s / 5] = Some(s % 5);
        }
    }
    for i in 0..b.t.len() {
        if b.t[i] != ONE_WAY || b.one_way[i].is_some() {
            continue;
        }
        let open = |d: usize| {
            b.step(i, d)
                .is_some_and(|j| b.walkable(j) || b.t[j] == JUMP_PAD)
        };
        let mut dirs: Vec<usize> = (0..4).filter(|d| open(*d) && open((d + 2) % 4)).collect();
        if dirs.is_empty() {
            // A tile that leads nowhere at least looks like a way out.
            b.one_way[i] = Some((0..4).find(|d| open(*d)).unwrap_or(2));
            continue;
        }
        // The originals alternate directions from tile to tile.
        if (i % b.w / 2 + i / b.w / 2) % 2 == 1 {
            dirs.reverse();
        }
        let mut best = (0, dirs[0]);
        for d in dirs {
            b.one_way[i] = Some(d);
            let good = Walk::new(b)
                .between(start, goal)
                .iter()
                .filter(|x| **x)
                .count();
            if good > best.0 {
                best = (good, d);
            }
        }
        b.one_way[i] = Some(best.1);
    }
}

/// The screen direction from `a` towards `b`.
pub fn heading(b: &Board, from: usize, to: usize) -> usize {
    let (dc, dr) = (
        (to % b.w) as i32 - (from % b.w) as i32,
        (to / b.w) as i32 - (from / b.w) as i32,
    );
    let d = if dc.abs() > dr.abs() {
        (dc.signum(), 0)
    } else {
        (0, dr.signum())
    };
    DIRS.iter().position(|x| *x == d).unwrap_or(0)
}

/// A route a robot can walk for ever over free floor: back and forth, or around blocks.
pub struct Route {
    pub corners: Vec<usize>,
    pub cells: Vec<usize>,
}

impl Route {
    pub fn new(b: &Board, corners: Vec<usize>) -> Self {
        let mut cells = vec![];
        for (n, &a) in corners.iter().enumerate() {
            let z = corners[(n + 1) % corners.len()];
            let d = heading(b, a, z);
            let mut i = a;
            while i != z {
                cells.push(i);
                let Some(j) = b.step(i, d) else { break };
                i = j;
            }
        }
        cells.sort_unstable();
        cells.dedup();
        Route { corners, cells }
    }
}

/// All cells robots pass on their rounds.
pub fn rounds(b: &Board, ais: &[Ai]) -> Vec<usize> {
    let mut out = vec![];
    for a in ais.iter().filter(|a| a.class == CLASS_MONSTER) {
        let corners: Vec<usize> = a
            .commands
            .iter()
            .filter(|c| c.0 == CMD_MOVE)
            .map(|c| c.1 as usize)
            .collect();
        if !corners.is_empty() {
            out.extend(Route::new(b, corners).cells);
        }
    }
    out
}
