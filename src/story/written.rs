//! Levels known from recordings, as described in `story.txt`.

use super::*;

const WRITTEN: &str = include_str!("../story.txt");

/// Who can speak in a popup, in the order of the game.
const SPEAKERS: [&str; 6] = ["host", "pain", "boom", "phillip", "tammy", "cletus"];

/// The text about one level in `story.txt`, or `None` if there is none.
fn notes(stage: usize, star: usize) -> Option<&'static str> {
    let world = ["J", "P", "D", "R"].get(stage / LEVELS)?;
    let head = format!("[{world} {}-{}]", stage % LEVELS + 1, star + 1);
    let rest = &WRITTEN[WRITTEN.find(&head)? + head.len()..];
    Some(rest.split("\n[").next().unwrap_or(rest))
}

/// Whether a level is reconstructed from recordings.
pub fn is_written(stage: usize, star: usize) -> bool {
    notes(stage, star).is_some()
}

fn facings(s: &str) -> Result<Vec<usize>, String> {
    s.chars()
        .map(|c| "DRUL".find(c).ok_or(format!("bad direction {c}")))
        .collect()
}

/// A level from `story.txt`, if it is in there.
pub fn written(g: &Grid, stage: usize, star: usize) -> Option<Result<Stage, String>> {
    let text = notes(stage, star)?;
    let rng = &mut Rng::new((stage * 3 + star) as u64 + 1);
    Some(read(g, text, share(stage), skill(stage, star), rng))
}

fn read(g: &Grid, text: &str, share: f64, skill: u32, rng: &mut Rng) -> Result<Stage, String> {
    let b = Board::read(g, HOLE).ok_or("odd size")?;
    let mut r = Reader {
        ways: b.all(ONE_WAY),
        pads: b.all(JUMP_PAD),
        ups: b.all(POWER_UP),
        d: Draft::new(b, g),
        start: None,
        fight: Fight::Later,
        skill,
    };
    let lines = text
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim());
    for line in lines.filter(|l| !l.is_empty()) {
        r.line(line, rng)?;
    }
    let mut d = r.d;
    d.start = r.start.ok_or("no start")?;
    finish_popups(&mut d.popups, r.fight)?;
    if d.movers.len() > u8::MAX as usize {
        return Err(format!("{} changes are too many", d.movers.len()));
    }
    // Kicks and the like only turn up later.
    let special = if share < 1.0 { 0.1 } else { 0.0 };
    Ok(d.finish(special, share, rng))
}

fn number(s: &str) -> Result<u8, String> {
    s.parse().map_err(|_| format!("bad number {s}"))
}

fn tile(letter: char) -> Result<u16, String> {
    item(letter).ok_or(format!("bad item {letter}"))
}

fn robot_kind(word: &str) -> Option<i32> {
    Some(match word {
        "dog" => DOG,
        "mega" => MEGA_DOG,
        "hornet" => HORNET,
        "dragon" => DRAGON,
        "grasshopper" => GRASSHOPPER,
        "scorpion" => SCORPION,
        "snail" => SNAIL,
        "scientist" => SCIENTIST,
        _ => return None,
    })
}

/// A level while its text is being read.
struct Reader {
    d: Draft,
    start: Option<usize>,
    fight: Fight,
    skill: u32,
    /// One-way tiles, jump pads and open power-ups of the layout, in reading order.
    ways: Vec<usize>,
    pads: Vec<usize>,
    ups: Vec<usize>,
}

impl Reader {
    fn cell(&self, s: &str) -> Result<usize, String> {
        let (c, r) = s.split_once(',').ok_or(format!("bad cell {s}"))?;
        let number = |s: &str| s.parse::<usize>().map_err(|_| s.to_string());
        let (c, r) = (number(c)?, number(r)?);
        let (w, n) = (self.d.b.w, self.d.b.t.len());
        if c < w && r * w + c < n {
            Ok(r * w + c)
        } else {
            Err(format!("cell {s} is outside"))
        }
    }

    fn cells(&self, a: &[&str]) -> Result<Vec<usize>, String> {
        a.iter().map(|s| self.cell(s)).collect()
    }

    /// One line, without its comment. The format is explained in `story.txt`.
    fn line(&mut self, line: &str, rng: &mut Rng) -> Result<(), String> {
        if line == "play" {
            self.fight = Fight::Next;
            return Ok(());
        }
        let mut words = line.split_whitespace();
        let key = words.next().unwrap_or("");
        let a: Vec<&str> = words.collect();
        let first = *a.first().ok_or(format!("nothing after {key}"))?;
        match key {
            "start" => self.start = Some(self.cell(first)?),
            "lives" => self.d.lives = number(first)? as i32,
            "time" => self.d.time = number(first)? as i32,
            "coins" => self.d.coins = number(first)? as usize,
            "exit" => self.d.exit = Some(self.cell(first)?),
            "gold" => self.d.golden = self.cells(&a)?,
            "up" => self.open_items(&a.concat())?,
            "hide" => self.d.hidden = Some(hidden(&a.concat())?),
            "put" => self.put(first, &a[1..])?,
            "way" => self.aim_ways(&a.concat())?,
            "pad" => self.aim_pads(&a)?,
            "warp" if a.len() == 2 => self.link(self.cell(a[0])?, self.cell(a[1])?),
            "say" => self.say(line, first, &a[1..])?,
            "goal" => self.goal(first, &a[1..])?,
            "then" => {
                let p = self.popup(&a)?;
                self.show(p, 0);
            }
            "foe" => {
                for i in self.cells(&a)? {
                    let foe = contestant(i, self.skill, [0; 4], rng);
                    self.d.ais.push(foe);
                }
            }
            "turret" if a.len() > 3 => {
                let (dirs, wait, reach) = (facings(first)?, number(a[1])?, number(a[2])?);
                for i in self.cells(&a[3..])? {
                    self.d.ais.push(turret(&dirs, wait, reach, i));
                }
            }
            "flip" if a.len() == 3 => {
                let (i, dirs, seconds) = (self.cell(first)?, facings(a[1])?, number(a[2])?);
                let n = self.d.b.t.len();
                let turns = dirs.iter().map(|f| turn(n, i, *f, seconds));
                self.d.movers.extend(turns);
            }
            "carry" => self.carry(self.cell(first)?, &a[1..])?,
            "switch" => self.switch(first, &a[1..])?,
            _ => match robot_kind(key) {
                Some(kind) if facings(first).is_ok() => {
                    let facing = facings(first)?[0];
                    let cells = self.cells(&a[1..])?;
                    let guards = cells.into_iter().map(|i| guard(kind, facing, i));
                    self.d.ais.extend(guards);
                }
                Some(kind) if a.len() > 2 => {
                    let route = self.cells(&a[1..])?;
                    let robot = patrol(&self.d.b, kind, &route, number(first)?);
                    self.d.ais.push(robot);
                }
                _ => return Err(format!("cannot read \"{line}\"")),
            },
        }
        Ok(())
    }

    fn open_items(&mut self, letters: &str) -> Result<(), String> {
        let (n, places) = (letters.chars().count(), self.ups.len());
        if n != places {
            return Err(format!("{n} power-ups for {places} places"));
        }
        for (i, c) in self.ups.iter().zip(letters.chars()) {
            self.d.b.t[*i] = tile(c)?;
        }
        Ok(())
    }

    fn put(&mut self, what: &str, cells: &[&str]) -> Result<(), String> {
        // An O is a breakable block that is always empty.
        let bare = what == "O";
        let letter = what.chars().next().unwrap_or(' ');
        let t = if bare { SOFT } else { tile(letter)? };
        for i in self.cells(cells)? {
            self.d.b.t[i] = t;
            self.d.bare.extend(bare.then_some(i));
        }
        Ok(())
    }

    fn aim_ways(&mut self, letters: &str) -> Result<(), String> {
        let (dirs, n) = (facings(letters)?, self.ways.len());
        if dirs.len() != n {
            return Err(format!("{} directions for {n} one-way tiles", dirs.len()));
        }
        for (i, d) in self.ways.iter().zip(dirs) {
            self.d.b.one_way[*i] = Some(d);
        }
        Ok(())
    }

    fn aim_pads(&mut self, to: &[&str]) -> Result<(), String> {
        let (to, n) = (self.cells(to)?, self.pads.len());
        if to.len() != n {
            return Err(format!("{} targets for {n} jump pads", to.len()));
        }
        for (i, to) in self.pads.iter().zip(to) {
            self.d.b.pad[*i] = Some(to);
        }
        Ok(())
    }

    /// Two teleporters.
    fn link(&mut self, a: usize, b: usize) {
        for (i, to) in [(a, b), (b, a)] {
            self.d.b.t[i] = TELEPORTER;
            self.d.b.pad[i] = Some(to);
        }
    }

    /// Messages to be closed one after the other, given as text numbers.
    fn say(&mut self, line: &str, who: &str, a: &[&str]) -> Result<(), String> {
        let speaker = SPEAKERS.iter().position(|s| *s == who);
        let speaker = speaker.ok_or(format!("who is {who}"))? as u8;
        let count = (a.iter()).take_while(|s| s.parse::<u16>().is_ok()).count();
        if count == 0 {
            return Err(format!("nobody says anything in \"{line}\""));
        }
        let (texts, rest) = a.split_at(count);
        for text in texts {
            let p = Popup {
                text: text.parse().ok(),
                speaker,
                until: until::CLOSED,
                ..self.popup(rest)?
            };
            self.show(p, show::NO_WALKING | show::NO_BUTTONS);
        }
        Ok(())
    }

    /// A box in the corner: `text` or `text/title`, both numbers.
    fn goal(&mut self, texts: &str, rest: &[&str]) -> Result<(), String> {
        let (text, title) = match texts.split_once('/') {
            Some((text, title)) => (text, Some(title)),
            None => (texts, None),
        };
        let text_of = |s: &str| s.parse::<u16>().map_err(|_| format!("bad text {s}"));
        let p = Popup {
            text: Some(text_of(text)?),
            title: title.map(text_of).transpose()?,
            ..self.popup(rest)?
        };
        self.show(p, show::GOAL);
        Ok(())
    }

    /// Adds a popup with more flags. The first one after "play" also starts the match.
    fn show(&mut self, mut p: Popup, flags: u64) {
        p.flags |= flags;
        if self.fight == Fight::Next {
            self.fight = Fight::On;
            p.flags |= show::START_PLAYING;
        }
        self.d.popups.push(p);
    }

    /// The part of a popup that says when it ends and what flashes meanwhile.
    fn popup(&self, a: &[&str]) -> Result<Popup, String> {
        let mut p = Popup::default();
        let mut a = a.iter();
        while let Some(key) = a.next() {
            let mut value = || a.next().copied().ok_or(format!("nothing after {key}"));
            let (until, data) = match *key {
                "mark" => {
                    p.mark = Some(self.cell(value()?)?);
                    continue;
                }
                "freeze" => {
                    p.flags |= show::FREEZE_BOMBS;
                    continue;
                }
                "at" => (until::AT, self.cell(value()?)? as u8),
                "bombs" => (until::BOMBS, number(value()?)?),
                "time" => (until::TIME, number(value()?)?),
                "items" => (until::ITEMS, number(value()?)?),
                "blocks" => (until::BLOCKS, number(value()?)?),
                "safe" => (until::SAFE, 0),
                "thrown" => (until::THROWN, 0),
                _ => return Err(format!("cannot read {key}")),
            };
            p.until |= until;
            p.until_data = p.until_data.max(data);
        }
        Ok(p)
    }

    /// An item that glides along `steps`, each written as `seconds:cell`.
    fn carry(&mut self, from: usize, steps: &[&str]) -> Result<(), String> {
        let go = |to: usize, seconds: u8| {
            Step::Move(Move {
                tile: from as u8,
                data: to as u16,
                seconds,
            })
        };
        let mut last = from;
        for s in steps {
            let (seconds, to) = s.split_once(':').ok_or(format!("bad step {s}"))?;
            last = self.cell(to)?;
            self.d.movers.push(go(last, number(seconds)?));
        }
        if last != from {
            // The program repeats, and its first step sets out from where the last one ended.
            // So wait at the end for a long time, then go back.
            self.d.movers.extend([go(last, 250), go(from, 1)]);
        }
        Ok(())
    }

    /// Switches in the cells `at`, joined by +, and what they change.
    fn switch(&mut self, at: &str, changes: &[&str]) -> Result<(), String> {
        // Numbered, as switches with the same number work together.
        let at = self.cells(&at.split('+').collect::<Vec<_>>())?;
        let taken = self.d.b.t.iter().filter(|t| **t & 0xff == SWITCH);
        let number = taken.map(|t| (t >> 8) + 1).max().unwrap_or(0);
        for i in &at {
            self.d.b.t[*i] = SWITCH | number << 8;
        }
        let mut code = None;
        for s in changes {
            if let Some(tile) = self.switched_tile(s)? {
                code = Some(tile);
                continue;
            }
            // The game looks up the changes by the switch that was hit, also when switches
            // share a number.
            for i in &at {
                self.d.movers.push(Step::Switch {
                    switch: *i as u8,
                    cell: self.cell(s)? as u8,
                    code: code.ok_or(format!("no tile for {s}"))?,
                });
            }
        }
        Ok(())
    }

    /// What a switch turns cells into, or nothing if `s` is not a tile but a cell.
    fn switched_tile(&self, s: &str) -> Result<Option<u16>, String> {
        if let Some(to) = s.strip_prefix('>') {
            return Ok(Some(JUMP_PAD | (self.cell(to)? as u16) << 8));
        }
        let mut letters = s.chars();
        Ok(match (letters.next(), letters.next()) {
            (Some('H'), None) => Some(HARD),
            (Some(c), None) => match "DRUL".find(c) {
                Some(d) => Some(ONE_WAY | ONE_WAY_BITS[d]),
                None => item(c),
            },
            _ => None,
        })
    }
}

/// How many of each kind the breakable blocks hold.
fn hidden(letters: &str) -> Result<[u8; POWERUPS], String> {
    let mut all = [0; POWERUPS];
    for c in letters.chars().filter(|c| *c != '-') {
        let kind = "PBSKNT".find(c).ok_or(format!("cannot hide {c}"))?;
        all[kind] += 1;
    }
    Ok(all)
}

/// Adds what the game needs around the popups that were written down.
fn finish_popups(popups: &mut Vec<Popup>, fight: Fight) -> Result<(), String> {
    // A tutorial hands out bombs only in the steps that ask for one, until the last of them.
    // One dropped earlier would count for a later step and leave every popup a step behind.
    let asks = |p: &Popup| p.until & until::BOMBS != 0;
    let lesson = popups.iter().rposition(asks).unwrap_or(0);
    for p in popups[..lesson].iter_mut().filter(|p| !asks(p)) {
        p.flags |= show::NO_BUTTONS;
    }
    let wait = |tenths: u8, flags: u64| Popup {
        until: until::TIME,
        until_data: tenths,
        flags,
        ..Popup::default()
    };
    // The game lets go of bombs only when another popup begins, not after the last one.
    if (popups.last()).is_some_and(|p| p.flags & show::FREEZE_BOMBS != 0) {
        popups.push(wait(1, 0));
    }
    // Jungle 1-1 is running from the beginning, every other level waits for its popups.
    let Some(last) = popups.last_mut() else {
        return Ok(());
    };
    match fight {
        Fight::On => last.flags |= show::START_CLOCK | show::PAUSE_BUTTON,
        Fight::Next => return Err("nothing after \"play\"".into()),
        Fight::Later if last.until == until::CLOSED => {
            popups.push(wait(10, show::COUNTDOWN | show::PAUSE_BUTTON));
        }
        Fight::Later => {}
    }
    Ok(())
}

/// When a level with popups starts to run.
#[derive(PartialEq)]
enum Fight {
    /// After the last popup, with "Ready, go!".
    Later,
    /// With the popup that comes next.
    Next,
    On,
}
