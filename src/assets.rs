//! Reads maps, catalog and store out of the player's own `BZ_Data\resources.assets`.
//! Nothing from the game is shipped with the mod.

use crate::zones::{self, Original};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const TEXT_ASSET: i32 = 49;
const MAX_ASSET: u32 = 64 << 20;

/// One tile grid as stored in the game: `theme`, and one small number per cell.
#[derive(Clone, Debug)]
pub struct Grid {
    pub theme: u16,
    pub description: u16,
    pub cells: Vec<u16>,
    /// What the original had on this map besides the grid, where the game still has it.
    pub original: Option<Original>,
}

/// The three variants of a map. For Story Mode these are the three stars.
pub type Map = [Grid; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Slot {
    Hair,
    Body,
    Face,
    Emote,
    SkinColor,
    HairColor,
    EyeColor,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub slot: Option<Slot>,
    pub male: bool,
    pub female: bool,
    /// `None` when the store does not sell it.
    pub price: Option<i64>,
}

#[derive(Default)]
pub struct GameData {
    /// Story maps by file number (1–80).
    pub story: BTreeMap<u16, Map>,
    /// Multiplayer maps by file number (1–283).
    pub versus: BTreeMap<u16, Map>,
    pub items: HashMap<String, Item>,
    pub catalog_json: String,
    pub store_json: String,
}

fn err<T>(m: impl Into<String>) -> Result<T, String> {
    Err(m.into())
}

/// Bounds-checked little-endian reader.
struct Cur<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> Cur<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let e = self
            .p
            .checked_add(n)
            .filter(|e| *e <= self.d.len())
            .ok_or("unexpected end of data")?;
        let r = &self.d[self.p..e];
        self.p = e;
        Ok(r)
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn align4(&mut self) {
        self.p = (self.p + 3) & !3;
    }
}

/// Calls `f(name, bytes)` for every TextAsset in a Unity 2018.2 serialized file (format 17).
fn each_text_asset(path: &Path, mut f: impl FnMut(&str, &[u8])) -> Result<(), String> {
    let io = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut file = File::open(path).map_err(io)?;
    let file_len = file.metadata().map_err(io)?.len();
    let mut head = [0u8; 16];
    file.read_exact(&mut head).map_err(io)?;
    let be = |i: usize| u32::from_be_bytes(head[i..i + 4].try_into().unwrap());
    let (meta_len, format, data_off) = (be(0), be(8), be(12));
    if format != 17 {
        return err(format!("unsupported asset file format {format}"));
    }
    if meta_len as u64 > file_len {
        return err("metadata larger than the file");
    }
    let mut meta = vec![];
    let mut rest = file.by_ref().take(meta_len as u64 + 4);
    rest.read_to_end(&mut meta).map_err(io)?;

    // Offsets below are relative to byte 16 of the file, which is itself 4-aligned.
    let mut c = Cur { d: &meta, p: 4 };
    while c.take(1)?[0] != 0 {} // Unity version string
    c.take(4)?; // platform
    if c.take(1)?[0] != 0 {
        return err("asset file has type trees, which this build of the game does not");
    }
    let mut classes = Vec::new();
    for _ in 0..c.u32()? {
        let class = c.u32()? as i32;
        c.take(3 + 16)?;
        if class == 114 {
            c.take(16)?;
        }
        classes.push(class);
    }
    let mut wanted = Vec::new();
    for _ in 0..c.u32()? {
        c.align4();
        c.take(8)?;
        let (off, size, ty) = (c.u32()?, c.u32()?, c.u32()?);
        if classes.get(ty as usize) == Some(&TEXT_ASSET) {
            wanted.push((data_off as u64 + off as u64, size));
        }
    }
    for (off, size) in wanted {
        if size > MAX_ASSET || off + size as u64 > file_len {
            continue;
        }
        let mut b = vec![0u8; size as usize];
        file.seek(SeekFrom::Start(off)).map_err(io)?;
        file.read_exact(&mut b).map_err(io)?;
        let mut c = Cur { d: &b, p: 0 };
        let n = c.u32()? as usize;
        let name = String::from_utf8_lossy(c.take(n)?).into_owned();
        c.align4();
        let n = c.u32()? as usize;
        f(&name, c.take(n)?);
    }
    Ok(())
}

fn parse_map(b: &[u8]) -> Result<Map, String> {
    let mut c = Cur { d: b, p: 4 };
    let mut grid = || -> Result<Grid, String> {
        let (theme, description, n) = (c.u16()?, c.u16()?, c.u16()?);
        if crate::board::size_of(n as usize).is_none() {
            return err(format!("unknown map size {n}"));
        }
        let cells = (0..n).map(|_| c.u16()).collect::<Result<_, _>>()?;
        Ok(Grid {
            theme,
            description,
            cells,
            original: None,
        })
    };
    Ok([grid()?, grid()?, grid()?])
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CatalogFile {
    catalog: Vec<CatalogItem>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CatalogItem {
    item_id: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct StoreFile {
    store: Vec<StoreItem>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct StoreItem {
    item_id: String,
    #[serde(default)]
    virtual_currency_prices: Option<HashMap<String, i64>>,
}

fn utf8(b: &[u8]) -> String {
    String::from_utf8_lossy(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b)).into_owned()
}

impl GameData {
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut g = GameData::default();
        let mut bad = 0;
        each_text_asset(path, |name, data| match name {
            "catalog" => g.catalog_json = utf8(data),
            "store" => g.store_json = utf8(data),
            _ => {
                if let Ok(id) = name.parse::<u16>() {
                    match parse_map(data) {
                        // Only Story maps carry a description text id.
                        Ok(m) if m[0].description != 0 => drop(g.story.insert(id, m)),
                        Ok(m) => drop(g.versus.insert(id, m)),
                        Err(_) => bad += 1,
                    }
                }
            }
        })?;
        if bad > 0 {
            crate::log!("assets: {bad} maps could not be read");
        }
        g.add_originals(path);
        if let Err(e) = g.parse_items() {
            crate::log!("assets: item catalog unavailable: {e}");
        }
        Ok(g)
    }

    /// Adds what the asset files next to `path` know about the small maps.
    fn add_originals(&mut self, path: &Path) {
        // Story levels reuse some of the maps, with small changes.
        const ALIKE: usize = 125;
        let mut zones = BTreeMap::new();
        for (file, before) in zones::FILES {
            let path = path.with_file_name(format!("sharedassets{file}.assets"));
            let add = |name: &str, data: &[u8]| zones::collect(&mut zones, before, name, data);
            if let Err(e) = each_text_asset(&path, add) {
                crate::log!("assets: {e}");
            }
        }
        for (id, zone) in &zones {
            for g in self.versus.get_mut(id).into_iter().flatten() {
                if zone.alike(g) * 10 >= g.cells.len() * 8 {
                    g.original = Some(zone.fitting(g));
                }
            }
        }
        for g in self.story.values_mut().flatten() {
            let best = zones.values().max_by_key(|z| z.alike(g));
            g.original = best.filter(|z| z.alike(g) >= ALIKE).map(|z| z.fitting(g));
        }
    }

    fn parse_items(&mut self) -> Result<(), String> {
        let store: Vec<StoreFile> =
            serde_json::from_str(&self.store_json).map_err(|e| format!("store: {e}"))?;
        let mut prices: HashMap<String, i64> = store
            .into_iter()
            .flat_map(|s| s.store)
            .filter_map(|i| Some((i.item_id, *i.virtual_currency_prices?.get("BZ")?)))
            .collect();
        let cat: CatalogFile =
            serde_json::from_str(&self.catalog_json).map_err(|e| format!("catalog: {e}"))?;
        for i in cat.catalog {
            let tags = i.tags.unwrap_or_default();
            let has = |t: &str| tags.iter().any(|x| x == t);
            let slot = [
                ("Hair", Slot::Hair),
                ("Body", Slot::Body),
                ("Face", Slot::Face),
                ("Emote", Slot::Emote),
                ("SkinColor", Slot::SkinColor),
                ("HairColor", Slot::HairColor),
                ("EyeColor", Slot::EyeColor),
            ]
            .into_iter()
            .find(|(t, _)| has(t))
            .map(|(_, s)| s);
            let item = Item {
                slot,
                male: has("Male") || has("BothGenders"),
                female: has("Female") || has("BothGenders"),
                price: prices.remove(&i.item_id),
                name: i.display_name.unwrap_or_default(),
            };
            self.items.insert(i.item_id, item);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_garbage_without_panicking() {
        assert!(parse_map(&[]).is_err());
        assert!(parse_map(&[0; 40]).is_err());
        let p = std::env::temp_dir().join(format!("bzt_assets_{}", crate::util::unix_nanos()));
        for body in [vec![], vec![0; 16], vec![0xff; 64], {
            let mut v = vec![0u8; 64];
            v[3] = 200;
            v[11] = 17;
            v
        }] {
            std::fs::write(&p, body).unwrap();
            assert!(GameData::load(&p).is_err());
        }
        let _ = std::fs::remove_file(&p);
        assert!(GameData::load(&p).is_err());
    }
}
