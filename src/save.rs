//! The player's progress, one JSON file per Steam account.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const THEMES: usize = 4;
pub const LEVELS: usize = 20;
pub const STARS: usize = 3;
pub const BACKPACKS: usize = 8;
/// The game shows "MAX" instead of a number from here on.
pub const MAX_LEVEL: i32 = 2401;
/// What `unlock_all` shows.
pub const UNLOCKED_LEVEL: i32 = 50;
/// Versions 2 and 3 changed how much experience the levels need.
const VERSION: u32 = 3;
pub const ACHIEVEMENTS: usize = 15;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Outfit {
    pub hair: String,
    pub body: String,
    pub face: String,
    pub skin_color: String,
    pub hair_color: String,
    pub eye_color: String,
    pub emote: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Backpack {
    pub gender: String,
    pub male: Outfit,
    pub female: Outfit,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Selected {
    pub gender: String,
    pub backpack_index: i32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Save {
    /// Files without one are from before there was a second version.
    #[serde(default = "first_version")]
    pub version: u32,
    pub display_name: Option<String>,
    pub coins: i64,
    /// Total experience ever earned. The level follows from it.
    pub xp: i64,
    pub items: BTreeSet<String>,
    pub mystery_boxes: u32,
    pub backpacks: Vec<Backpack>,
    pub selected: Selected,
    /// `[world][level]` holds the best score for each star beaten so far.
    pub story: Vec<Vec<Vec<i32>>>,
    /// Settings and the like that the game stores on the server as text.
    pub user_data: BTreeMap<String, String>,
    pub story_wins: i64,
    pub exhibition_matches: i64,
    /// Coin-paying tiers already granted for each achievement.
    pub achievement_tiers: Vec<usize>,
}

fn first_version() -> u32 {
    1
}

fn s(v: &str) -> String {
    v.to_string()
}

/// What every new player owned, as seen in videos of new accounts: hair, bodies, faces and emotes
/// for men and women, then the colors of skin, hair and eyes.
const MALE: [&[&str]; 4] = [
    &["1", "8"],
    &["4", "6", "1004", "1006", "2004", "2006", "3004", "3006"],
    &["3"],
    &["23"],
];
const FEMALE: [&[&str]; 4] = [
    &["18", "13"],
    &["16", "1011", "1016", "2011", "3016", "3011", "4016"],
    &["12"],
    &["97"],
];
const COLORS: [&[&str]; 3] = [
    &["10400", "10401", "10435"],
    &["10200", "10221", "10235"],
    &["10000"],
];

/// The first look is the one new players had. The others are made up from the same clothes, so
/// that local players can be told apart.
fn outfit([hair, body, face, emote]: [&[&str]; 4], look: usize) -> Outfit {
    let pick = |from: &[&str]| s(from[look % from.len()]);
    let [skin, hair_color, eyes] = COLORS;
    Outfit {
        hair: pick(hair),
        body: pick(body),
        face: pick(face),
        skin_color: pick(skin),
        hair_color: pick(hair_color),
        eye_color: pick(eyes),
        emote: pick(emote),
    }
}

impl Outfit {
    pub fn ids(&self) -> [&String; 7] {
        [
            &self.hair,
            &self.body,
            &self.face,
            &self.skin_color,
            &self.hair_color,
            &self.eye_color,
            &self.emote,
        ]
    }

    /// Replaces missing parts, which the game cannot handle, with those of `d`.
    fn fill(&mut self, d: Outfit) {
        let parts = [
            &mut self.hair,
            &mut self.body,
            &mut self.face,
            &mut self.skin_color,
            &mut self.hair_color,
            &mut self.eye_color,
            &mut self.emote,
        ];
        for (part, other) in parts.into_iter().zip(d.ids()) {
            if part.is_empty() {
                part.clone_from(other);
            }
        }
    }
}

impl Backpack {
    fn starter(i: usize) -> Self {
        Backpack {
            gender: s(if i % 2 == 0 { "Male" } else { "Female" }),
            male: outfit(MALE, i / 2),
            female: outfit(FEMALE, i / 2),
        }
    }
}

impl Default for Backpack {
    fn default() -> Self {
        Backpack::starter(0)
    }
}

impl Default for Selected {
    fn default() -> Self {
        Selected {
            gender: s("Male"),
            backpack_index: 0,
        }
    }
}

impl Default for Save {
    fn default() -> Self {
        let mut v = Save {
            version: VERSION,
            display_name: None,
            coins: 0,
            xp: 0,
            items: BTreeSet::new(),
            mystery_boxes: 1,
            backpacks: (0..BACKPACKS).map(Backpack::starter).collect(),
            selected: Selected::default(),
            story: vec![],
            user_data: BTreeMap::new(),
            story_wins: 0,
            exhibition_matches: 0,
            achievement_tiers: vec![],
        };
        v.repair();
        v
    }
}

impl Save {
    /// Brings hand-edited or older files into the shape the rest of the code relies on.
    fn repair(&mut self) {
        self.coins = self.coins.clamp(0, 999_999_999);
        if self.version < VERSION {
            // Levels need other amounts now. Keep the level and the way to the next one.
            let v = self.version;
            let level = (1..=OLD_MAX_LEVEL)
                .rev()
                .find(|l| self.xp >= old_xp_for_level(v, *l))
                .unwrap_or(1);
            let from = old_xp_for_level(v, level);
            let old = (old_xp_for_level(v, level + 1) - from).max(1);
            let done = (self.xp - from).clamp(0, old - 1);
            self.xp = xp_for_level(level) + done * xp_to_next(level) / old;
            self.version = VERSION;
        }
        self.xp = self.xp.clamp(0, xp_for_level(MAX_LEVEL));
        self.backpacks.truncate(BACKPACKS);
        while self.backpacks.len() < BACKPACKS {
            self.backpacks.push(Backpack::starter(self.backpacks.len()));
        }
        for (i, b) in self.backpacks.iter_mut().enumerate() {
            let d = Backpack::starter(i);
            b.male.fill(d.male);
            b.female.fill(d.female);
            if b.gender != "Male" && b.gender != "Female" {
                b.gender = d.gender;
            }
        }
        if !(0..BACKPACKS as i32).contains(&self.selected.backpack_index) {
            self.selected.backpack_index = 0;
        }
        if self.selected.gender != "Male" && self.selected.gender != "Female" {
            self.selected.gender = s("Male");
        }
        self.story.resize(THEMES, vec![]);
        for t in &mut self.story {
            t.resize(LEVELS, vec![]);
            t.iter_mut().for_each(|l| l.truncate(STARS));
        }
        self.achievement_tiers.resize(ACHIEVEMENTS, 0);
        self.items.extend(starter_items());
    }

    pub fn level(&self) -> i32 {
        let (mut level, mut left) = (1, self.xp);
        while level < MAX_LEVEL && left >= xp_to_next(level) {
            left -= xp_to_next(level);
            level += 1;
        }
        level
    }

    pub fn stars(&self) -> i64 {
        self.story.iter().flatten().map(|l| l.len() as i64).sum()
    }
}

/// The clothes everybody owns from the start.
pub fn starter_items() -> BTreeSet<String> {
    let all = MALE.iter().chain(&FEMALE).chain(&COLORS);
    all.flat_map(|ids| ids.iter().map(|id| s(id))).collect()
}

/// Experience needed to get from `level` to the next one.
pub fn xp_to_next(level: i32) -> i64 {
    // Read from videos for levels 1 to 7, 13, 18, 26, 27, 31, 36 and 41. Only one way of growing
    // by 1500, 1000 and 500 up to 20,000 fits them all.
    let l = level.max(1) as i64;
    (500 + 1500 * l)
        .min(2500 + 1000 * l)
        .min(8500 + 500 * l)
        .min(20_000)
}

/// Experience needed in total to be at `level`.
pub fn xp_for_level(level: i32) -> i64 {
    (1..level.min(MAX_LEVEL)).map(xp_to_next).sum()
}

/// The last level of saves before version 3.
const OLD_MAX_LEVEL: i32 = 50;

/// The same with the levels that older saves were earned with.
fn old_xp_for_level(version: u32, level: i32) -> i64 {
    let n = (level.clamp(1, OLD_MAX_LEVEL) - 1) as i64;
    if version < 2 {
        150 * n + 25 * n * (n - 1) / 2
    } else {
        500 * n + 750 * n * (n + 1)
    }
}

/// Where a save lives, and how to read and write it without ever losing it.
pub struct Store {
    path: PathBuf,
}

fn with_ext(p: &Path, ext: &str) -> PathBuf {
    let mut n = p.as_os_str().to_owned();
    n.push(ext);
    n.into()
}

impl Store {
    pub fn new(dir: &Path, steam_id: u64) -> Self {
        Store {
            path: dir.join(format!("save_{steam_id}.json")),
        }
    }

    fn read(p: &Path) -> Result<Option<Save>, String> {
        match std::fs::read(p) {
            Ok(b) => {
                let b = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b);
                let mut v: Save = serde_json::from_slice(b).map_err(|e| e.to_string())?;
                v.repair();
                Ok(Some(v))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Loads the save; the flag tells whether this is a new player.
    pub fn load(&self) -> (Save, bool) {
        let mut damaged = false;
        for p in [self.path.clone(), with_ext(&self.path, ".bak")] {
            match Store::read(&p) {
                Ok(Some(v)) => {
                    crate::log!("save: loaded {}", p.display());
                    if damaged {
                        // Keep the unreadable file for inspection instead of overwriting it.
                        let aside = with_ext(&self.path, ".damaged");
                        let _ = std::fs::rename(&self.path, aside);
                    }
                    return (v, false);
                }
                Ok(None) => {}
                Err(e) => {
                    crate::log!("save: {} is unreadable: {e}", p.display());
                    damaged = true;
                }
            }
        }
        if damaged {
            let _ = std::fs::rename(&self.path, with_ext(&self.path, ".damaged"));
        }
        crate::log!("save: starting a new one at {}", self.path.display());
        (Save::default(), true)
    }

    /// Writes to a second file first, so that a crash cannot leave half a save behind.
    pub fn save(&self, v: &Save) {
        if let Err(e) = self.try_save(v) {
            crate::log!("save: could not write {}: {e}", self.path.display());
        }
    }

    fn try_save(&self, v: &Save) -> std::io::Result<()> {
        if let Some(d) = self.path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = with_ext(&self.path, ".tmp");
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(v)?)?;
        f.sync_all()?;
        drop(f);
        if self.path.exists() {
            std::fs::copy(&self.path, with_ext(&self.path, ".bak"))?;
        }
        std::fs::rename(&tmp, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "bzt_save_{}_{:?}",
            crate::util::unix_nanos(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn levels() {
        let mut v = Save::default();
        assert_eq!(v.level(), 1);
        v.xp = 1999;
        assert_eq!(v.level(), 1);
        v.xp = 2000;
        assert_eq!(v.level(), 2);
        v.xp = 2000 + 3500;
        assert_eq!(v.level(), 3);
        assert_eq!(xp_for_level(5) - xp_for_level(4), 6500);
        v.xp = i64::MAX;
        assert_eq!(v.level(), MAX_LEVEL);
        // The game counts in 32 bits.
        assert!(xp_for_level(MAX_LEVEL) < i32::MAX as i64);
        for level in [1, 2, 49, 50, 199, 200, MAX_LEVEL] {
            v.xp = xp_for_level(level);
            assert_eq!(v.level(), level);
        }
        // Seen in videos.
        for (level, xp) in [
            (1, 2000),
            (2, 3500),
            (3, 5000),
            (4, 6500),
            (5, 7500),
            (6, 8500),
            (7, 9500),
            (13, 15000),
            (18, 17500),
            (26, 20000),
            (27, 20000),
            (31, 20000),
            (36, 20000),
            (41, 20000),
        ] {
            assert_eq!(xp_to_next(level), xp, "level {level}");
        }
    }

    #[test]
    fn older_saves_keep_their_level() {
        let d = dir();
        let a = Store::new(&d, 1);
        for level in 1..=OLD_MAX_LEVEL {
            let old = |v| old_xp_for_level(v, level);
            for (xp, version) in [
                (old(1), "\"version\":1,"),
                (old(1) + 70, ""),
                (old(2), "\"version\":2,"),
                (old(2) + 1999, "\"version\":2,"),
            ] {
                std::fs::write(&a.path, format!("{{{version}\"xp\":{xp}}}")).unwrap();
                let v = a.load().0;
                assert_eq!((v.level(), v.version), (level, VERSION), "{xp}");
                // Reading it again must not convert it again.
                a.save(&v);
                assert_eq!(a.load().0, v);
            }
        }
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn round_trip_and_accounts_are_separate() {
        let d = dir();
        let (a, b) = (Store::new(&d, 1), Store::new(&d, 2));
        let (mut v, new) = a.load();
        assert!(new);
        v.coins = 77;
        v.story[1][2] = vec![5, 6];
        a.save(&v);
        a.save(&v);
        assert_eq!(a.load(), (v, false));
        assert!(b.load().1);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn damaged_file_falls_back_to_backup_and_is_kept() {
        let d = dir();
        let a = Store::new(&d, 1);
        let mut v = Save {
            coins: 1,
            ..Save::default()
        };
        a.save(&v);
        v.coins = 2;
        a.save(&v);
        std::fs::write(&a.path, b"{\"coins\": 9").unwrap();
        assert_eq!(a.load().0.coins, 1);
        assert!(with_ext(&a.path, ".damaged").exists());
        a.save(&v);
        assert_eq!(a.load().0.coins, 2);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn repairs_odd_files() {
        let d = dir();
        let a = Store::new(&d, 1);
        std::fs::write(&a.path, br#"{"coins":-5,"xp":999999999,"backpacks":[{"Gender":"x","Male":{"Hair":""}}],"story":[[[1,2,3,4]]],"selected":{"BackpackIndex":99}}"#).unwrap();
        let v = a.load().0;
        assert_eq!(
            (
                v.coins,
                v.level(),
                v.backpacks.len(),
                v.selected.backpack_index
            ),
            (0, 50, 8, 0)
        );
        assert_eq!(
            (v.story.len(), v.story[3].len(), v.story[0][0].len()),
            (4, 20, 3)
        );
        assert!(v.backpacks.iter().all(|b| {
            b.male
                .ids()
                .iter()
                .chain(b.female.ids().iter())
                .all(|i| !i.is_empty())
        }));
        std::fs::remove_dir_all(d).unwrap();
    }
}
