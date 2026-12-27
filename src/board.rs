//! The grid of a level: tile codes, the shipped layouts, and what the servers added to them,
//! such as the directions of one-way tiles and the landing places of jump pads.

use crate::assets::Grid;
use crate::util::Rng;
use crate::zones::plain_tile;

// Tile codes in the low byte of a cell. The shipped grids use other numbers, see `Board::read`.
pub(crate) const EMPTY: u16 = 0;
pub(crate) const HARD: u16 = 1;
pub(crate) const SOFT: u16 = 2;
pub(crate) const HOLE: u16 = 3;
pub(crate) const JUMP_PAD: u16 = 4;
pub const ONE_WAY: u16 = 5;
pub(crate) const CRUMBLE: u16 = 6;
/// A power-up lying in the open; the game picks which one.
pub(crate) const POWER_UP: u16 = 20;
/// Player start. Only used by Story levels: elsewhere every AI entry is a start.
pub(crate) const SPAWN: u16 = 18;
/// Standing on it wins the level.
pub(crate) const EXIT: u16 = 19;
/// Switch that is worked with a bomb; the high byte is its number.
pub(crate) const SWITCH: u16 = 25;
/// Teleporter; the high byte is the cell it leads to.
pub(crate) const TELEPORTER: u16 = 26;
/// Golden tile; the high byte says in which order they have to be touched.
pub(crate) const GOLDEN: u16 = 29;

/// Width and height of a map with `cells` cells.
pub fn size_of(cells: usize) -> Option<(usize, usize)> {
    match cells {
        143 => Some((13, 11)),
        187 => Some((17, 11)),
        441 => Some((21, 21)),
        _ => None,
    }
}

/// Directions in the game's order (down, right, up, left): the index is also the monster
/// facing. Columns count from the left of the screen, which is the game's +X side.
pub(crate) const DIRS: [(i32, i32); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)]; // (column, row)
/// One-way tile bits for the same directions.
pub(crate) const ONE_WAY_BITS: [u16; 4] = [0x100, 0x200, 0x000, 0x400];

#[derive(Clone)]
pub struct Board {
    pub w: usize,
    pub h: usize,
    /// Tile codes, edited as the level is designed.
    pub t: Vec<u16>,
    pub one_way: Vec<Option<usize>>,
    pub pad: Vec<Option<usize>>,
    /// Cells something already relies on.
    pub used: Vec<bool>,
}

/// Tiles that are power-ups lying in the open.
pub(crate) fn is_item(t: u16) -> bool {
    matches!(t, 7..=17 | 20..=24 | 28 | 32)
}

impl Board {
    /// Reads a shipped grid. `gap` is what its holes become.
    pub fn read(g: &Grid, gap: u16) -> Option<Self> {
        let (w, h) = size_of(g.cells.len())?;
        let n = g.cells.len();
        let t = g.cells.iter().map(|c| match plain_tile(*c) {
            HOLE => gap,
            t => t,
        });
        Some(Board {
            w,
            h,
            t: t.collect(),
            one_way: vec![None; n],
            pad: vec![None; n],
            used: vec![false; n],
        })
    }

    /// Reads a shipped grid of a multiplayer map. Its holes stay if one can still get around,
    /// with the help of jump pads. Otherwise they become cracked floor, to be crossed (once).
    pub fn crossable(g: &Grid) -> Option<Self> {
        let mut trial = Self::read(g, HOLE)?;
        let mut rng = Rng::new(0);
        trial.aim_one_ways(&mut rng);
        let linked = trial.aim_jump_pads(&mut rng).len();
        let total = (0..trial.t.len()).filter(|i| trial.walkable(*i)).count();
        Self::read(
            g,
            if linked * 10 >= total * 8 {
                HOLE
            } else {
                CRUMBLE
            },
        )
    }

    /// All cells with the tile `t`.
    pub fn all(&self, t: u16) -> Vec<usize> {
        (0..self.t.len()).filter(|i| self.t[*i] == t).collect()
    }

    pub fn centre(&self) -> usize {
        self.h / 2 * self.w + self.w / 2
    }

    pub fn step(&self, i: usize, d: usize) -> Option<usize> {
        let c = (i % self.w) as i32 + DIRS[d].0;
        let r = (i / self.w) as i32 + DIRS[d].1;
        (c >= 0 && r >= 0 && c < self.w as i32 && r < self.h as i32)
            .then(|| r as usize * self.w + c as usize)
    }

    pub fn dist(&self, a: usize, b: usize) -> usize {
        (a % self.w).abs_diff(b % self.w) + (a / self.w).abs_diff(b / self.w)
    }

    /// Floor, or something that can be taken away to leave floor.
    pub fn plain(&self, i: usize) -> bool {
        matches!(self.t[i], EMPTY | SOFT) || is_item(self.t[i])
    }

    /// How much using a cell as bare floor would take away from the original map.
    pub fn cost(&self, i: usize) -> usize {
        usize::from(self.t[i] != EMPTY)
    }

    pub fn walkable(&self, i: usize) -> bool {
        matches!(self.t[i], EMPTY | SOFT | CRUMBLE | ONE_WAY) || is_item(self.t[i])
    }

    /// Whether one can walk from `i` one step in direction `d`. One-way tiles are only
    /// entered from behind and left to the front, the strictest reading of what they do.
    fn edge(&self, i: usize, d: usize) -> Option<usize> {
        let j = self.step(i, d)?;
        let ok = |c: usize| self.one_way[c].is_none_or(|o| o == d);
        (self.walkable(i) && self.walkable(j) && ok(i) && ok(j)).then_some(j)
    }

    /// Cells reachable from `from`, or cells that can reach it when `back` is set.
    fn flood(&self, from: usize, back: bool) -> Vec<bool> {
        let mut seen = vec![false; self.t.len()];
        seen[from] = true;
        let mut todo = vec![from];
        while let Some(i) = todo.pop() {
            for d in 0..4 {
                let next = if back {
                    self.step(i, d)
                        .filter(|j| self.edge(*j, (d + 2) % 4) == Some(i))
                } else {
                    self.edge(i, d)
                };
                if let Some(j) = next
                    && !seen[j]
                {
                    seen[j] = true;
                    todo.push(j);
                }
            }
        }
        seen
    }

    /// Splits the walkable cells into areas, largest first.
    fn areas(&self) -> Vec<Vec<usize>> {
        let mut done = vec![false; self.t.len()];
        let mut out = Vec::new();
        for i in 0..self.t.len() {
            if self.walkable(i) && !done[i] {
                let (a, b) = (self.flood(i, false), self.flood(i, true));
                let area: Vec<usize> = (0..done.len()).filter(|j| a[*j] && b[*j]).collect();
                area.iter().for_each(|j| done[*j] = true);
                out.push(area);
            }
        }
        out.sort_by_key(|a| std::cmp::Reverse(a.len()));
        out
    }

    /// Points every one-way tile in a direction that cuts nothing off. This holds even if
    /// all directions were reversed. Tiles where that is impossible become floor.
    pub fn aim_one_ways(&mut self, rng: &mut Rng) {
        let mut tiles = self.all(ONE_WAY);
        rng.shuffle(&mut tiles);
        for i in tiles {
            let before = self.flood(i, false);
            let whole = |b: &Board| b.flood(i, false) == before && b.flood(i, true) == before;
            let mut dirs = [0, 1, 2, 3];
            rng.shuffle(&mut dirs);
            // Prefer pointing between floor cells, where the tile is actually used.
            let found = dirs.into_iter().any(|d| {
                let open = |x: Option<usize>| x.is_some_and(|x| self.walkable(x));
                if !open(self.step(i, d)) || !open(self.step(i, (d + 2) % 4)) {
                    return false;
                }
                self.one_way[i] = Some(d);
                whole(self)
            });
            if !found {
                self.one_way[i] = None;
                self.t[i] = EMPTY;
            }
        }
    }

    /// Gives every jump pad a landing cell. Pads that can link separated areas do so in
    /// pairs, so nobody is ever stranded. Returns the cells of all linked areas.
    pub fn aim_jump_pads(&mut self, rng: &mut Rng) -> Vec<usize> {
        let areas = self.areas();
        if areas.is_empty() {
            return vec![];
        }
        let mut area_of = vec![usize::MAX; self.t.len()];
        for (n, a) in areas.iter().enumerate() {
            a.iter().for_each(|i| area_of[*i] = n);
        }
        let touches = |b: &Board, p: usize, a: usize| {
            (0..4).any(|d| b.step(p, d).is_some_and(|j| area_of[j] == a))
        };
        let mut pads = self.all(JUMP_PAD);
        rng.shuffle(&mut pads);
        let mut linked = vec![0];
        for a in 1..areas.len() {
            if areas[a].len() < 4 {
                continue;
            }
            let mut best: Option<(usize, usize, usize, usize)> = None;
            for &p in pads.iter().filter(|p| self.pad[**p].is_none()) {
                let Some(&from) = linked.iter().find(|l| touches(self, p, **l)) else {
                    continue;
                };
                for &q in pads
                    .iter()
                    .filter(|q| **q != p && self.pad[**q].is_none() && touches(self, **q, a))
                {
                    let d = self.dist(p, q);
                    if best.is_none_or(|(b, ..)| d < b) {
                        best = Some((d, p, q, from));
                    }
                }
            }
            if let Some((_, p, q, from)) = best
                && let Some(there) = self.landing(p, &areas[a])
            {
                self.used[there] = true;
                if let Some(back) = self.landing(q, &areas[from]) {
                    self.set_pad(p, there);
                    self.set_pad(q, back);
                    linked.push(a);
                } else {
                    self.used[there] = false;
                }
            }
        }
        for p in pads {
            if self.pad[p].is_some() {
                continue;
            }
            let own = (0..areas.len()).find(|a| touches(self, p, *a));
            match own.and_then(|a| self.landing(p, &areas[a])) {
                Some(to) => self.set_pad(p, to),
                None => self.t[p] = EMPTY,
            }
        }
        let mut cells: Vec<usize> = linked
            .into_iter()
            .flat_map(|a| areas[a].iter().copied())
            .collect();
        cells.sort_unstable();
        cells
    }

    /// Finds landing cells that connect all of `starts` in both directions without stranding
    /// anyone, for maps where one-way tiles lead out of an area and only a pad leads back.
    /// Opposite pads get opposite landing cells. Returns the connected cells.
    pub fn aim_jump_pads_for(&mut self, starts: &[usize]) -> Option<Vec<usize>> {
        let last = self.t.len() - 1;
        let areas = self.areas();
        let pads: Vec<usize> = (0..=last / 2)
            .filter(|i| self.t[*i] == JUMP_PAD && self.t[last - i] == JUMP_PAD)
            .collect();
        let mut tries = vec![self.clone()];
        for p in pads {
            let mut next = vec![];
            for b in &tries {
                for a in &areas {
                    let Some(to) = b.landing(p, a) else { continue };
                    if to == last - to || !b.plain(last - to) || b.used[last - to] {
                        continue;
                    }
                    let mut b = b.clone();
                    b.set_pad(p, to);
                    b.set_pad(last - p, last - to);
                    next.push(b);
                }
            }
            next.truncate(5000);
            tries = next;
        }
        let (b, cells) = tries
            .into_iter()
            .filter_map(|b| b.connected(starts).map(|c| (b, c)))
            .max_by_key(|(_, c)| c.len())?;
        *self = b;
        Some(cells)
    }

    /// All cells one can get to from `starts`, on foot or by jump pad, if there is a way back
    /// from each of them.
    fn connected(&self, starts: &[usize]) -> Option<Vec<usize>> {
        let (to, from) = self.links();
        let first = &starts[..1.min(starts.len())];
        let (out, back) = (reach(&to, first), reach(&from, first));
        let n = self.t.len();
        let fits = (0..n).all(|i| !out[i] || back[i]) && starts.iter().all(|i| out[*i]);
        fits.then(|| (0..n).filter(|i| out[*i]).collect())
    }

    /// Where one can step or jump from each cell, and from where one can come.
    fn links(&self) -> (Vec<Vec<usize>>, Vec<Vec<usize>>) {
        let n = self.t.len();
        let (mut to, mut from) = (vec![vec![]; n], vec![vec![]; n]);
        for i in (0..n).filter(|i| self.walkable(*i)) {
            for d in 0..4 {
                let pad = self
                    .step(i, d)
                    .filter(|_| self.one_way[i].is_none_or(|o| o == d))
                    .and_then(|j| self.pad[j]);
                if let Some(j) = self.edge(i, d).or(pad) {
                    to[i].push(j);
                    from[j].push(i);
                }
            }
        }
        (to, from)
    }

    /// All cells one can get to from any of `starts` and that lead back to one of them.
    pub fn around(&self, starts: &[usize]) -> Vec<usize> {
        let (to, from) = self.links();
        let (out, back) = (reach(&to, starts), reach(&from, starts));
        (0..self.t.len()).filter(|i| out[*i] && back[*i]).collect()
    }

    /// Sets the landing cell of a pad to that of the original, which could have a power-up.
    pub fn lead(&mut self, pad: usize, to: usize) {
        self.pad[pad] = Some(to);
        self.used[to] = true;
        if self.t[to] == SOFT {
            self.t[to] = EMPTY;
        }
    }

    fn set_pad(&mut self, p: usize, to: usize) {
        self.pad[p] = Some(to);
        self.used[to] = true;
        self.t[to] = EMPTY;
    }

    /// Best landing cell for pad `p` within `area`: a short, straight hop onto free floor.
    fn landing(&self, p: usize, area: &[usize]) -> Option<usize> {
        area.iter()
            .copied()
            // The target has to fit into one byte.
            .filter(|c| *c <= 255 && self.plain(*c) && !self.used[*c] && self.dist(p, *c) >= 2)
            .min_by_key(|c| {
                let straight = c % self.w == p % self.w || c / self.w == p / self.w;
                self.dist(p, *c).abs_diff(4) * 2 + usize::from(!straight) * 5 + self.cost(*c) * 6
            })
    }

    /// Some maps are lattices of one-way tiles without two free cells side by side. Turns
    /// tiles into floor until there is room to stand, to hide and to patrol.
    pub fn loosen(&mut self, rng: &mut Rng) {
        let mut tiles = self.all(ONE_WAY);
        rng.shuffle(&mut tiles);
        for i in tiles {
            if (0..self.t.len())
                .filter(|i| self.free(*i) && self.escape(*i).is_some())
                .count()
                >= 40
            {
                return;
            }
            self.t[i] = EMPTY;
        }
    }

    /// Fills holes with floor along the shortest way between areas until most of the map
    /// hangs together. Without this, some maps would leave the players on a small island.
    pub fn bridge_islands(&mut self) {
        if self.t.contains(&JUMP_PAD) {
            return; // Pads do the job, see `aim_jump_pads`.
        }
        for _ in 0..8 {
            let areas = self.areas();
            let total: usize = areas.iter().map(Vec::len).sum();
            if areas.is_empty() || areas[0].len() * 10 >= total * 6 {
                return;
            }
            let n = self.t.len();
            let mut from = vec![usize::MAX; n];
            let mut queue = std::collections::VecDeque::new();
            for &i in &areas[0] {
                from[i] = i;
                queue.push_back(i);
            }
            let mut goal = None;
            while let Some(i) = queue.pop_front() {
                if self.walkable(i) && from[i] != i {
                    // Reached another area; ignore specks that would gain nothing.
                    if areas.iter().any(|a| a.len() >= 3 && a.contains(&i)) {
                        goal = Some(i);
                        break;
                    }
                }
                for d in 0..4 {
                    if let Some(j) = self.step(i, d)
                        && from[j] == usize::MAX
                        && self.t[j] != HARD
                        && self.t[j] != JUMP_PAD
                    {
                        from[j] = i;
                        queue.push_back(j);
                    }
                }
            }
            let Some(mut i) = goal else { return };
            while from[i] != i {
                if self.t[i] == HOLE {
                    self.t[i] = EMPTY;
                }
                i = from[i];
            }
        }
    }

    // -----------------------------------------------------------------------------------
    // Starting positions
    // -----------------------------------------------------------------------------------

    pub fn free(&self, i: usize) -> bool {
        self.plain(i) && !self.used[i]
    }

    /// Two cells next to `i`, around a corner, where one can hide from one's own bomb.
    pub fn escape(&self, i: usize) -> Option<[usize; 2]> {
        let mut best = None;
        for d in 0..4 {
            let Some(n) = self.step(i, d).filter(|n| self.free(*n)) else {
                continue;
            };
            for e in [(d + 1) % 4, (d + 3) % 4] {
                let Some(c) = self.step(n, e).filter(|c| self.free(*c)) else {
                    continue;
                };
                let cost = self.cost(n) + self.cost(c);
                if best.is_none_or(|(b, _)| cost < b) {
                    best = Some((cost, [n, c]));
                }
            }
        }
        best.map(|(_, v)| v)
    }

    pub fn claim(&mut self, cells: &[usize]) {
        for &i in cells {
            self.t[i] = EMPTY;
            self.used[i] = true;
        }
    }

    /// Picks up to `n` starts in `area`, as far as possible from each other and from
    /// `avoid`, each with room to dodge the first bomb.
    pub fn spread(
        &mut self,
        area: &[usize],
        avoid: &[usize],
        n: usize,
        min: usize,
        rng: &mut Rng,
    ) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        let mut area = area.to_vec();
        rng.shuffle(&mut area);
        while out.len() < n {
            let best = area
                .iter()
                .copied()
                .filter(|i| self.free(*i))
                .filter_map(|i| {
                    let near = out.iter().chain(avoid).map(|o| self.dist(i, *o)).min();
                    if near.is_some_and(|d| d < min) {
                        return None;
                    }
                    let esc = self.escape(i)?;
                    // The first start goes to the rim, the others follow from it.
                    // Open corners are where the original starts were.
                    let cost = self.cost(i) + self.cost(esc[0]) + self.cost(esc[1]);
                    let score =
                        near.unwrap_or(0) * 100 + self.dist(i, self.centre()) * 10 + 90 - cost * 30;
                    Some((score, i, esc))
                })
                .max_by_key(|(s, ..)| *s);
            let Some((_, i, [a, b])) = best else { break };
            self.claim(&[i, a, b]);
            out.push(i);
        }
        out
    }

    pub fn encode(&self) -> Vec<u16> {
        (0..self.t.len())
            .map(|i| match (self.t[i], self.one_way[i], self.pad[i]) {
                (ONE_WAY, Some(d), _) => ONE_WAY | ONE_WAY_BITS[d],
                (t @ (JUMP_PAD | TELEPORTER), _, Some(to)) => t | (to as u16) << 8,
                (ONE_WAY | JUMP_PAD, ..) => EMPTY,
                (t, ..) => t,
            })
            .collect()
    }
}

/// The cells one gets to from `from` by way of `next`.
fn reach(next: &[Vec<usize>], from: &[usize]) -> Vec<bool> {
    let mut seen = vec![false; next.len()];
    let mut todo = from.to_vec();
    while let Some(i) = todo.pop() {
        if !std::mem::replace(&mut seen[i], true) {
            todo.extend(&next[i]);
        }
    }
    seen
}
