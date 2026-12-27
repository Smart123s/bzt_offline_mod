//! Answers the requests the game used to send to its servers (PlayFab).
//!
//! Everything here works without the game, which is how it is tested.

use crate::assets::GameData;
use crate::config::Config;
use crate::level;
use crate::save::{
    self, ACHIEVEMENTS, BACKPACKS, Backpack, LEVELS, MAX_LEVEL, STARS, Save, Selected, Store,
    THEMES, UNLOCKED_LEVEL, xp_for_level,
};
use crate::util::{self, Rng};
use crate::{story, versus};
use serde_json::{Map as Object, Value, json};
use std::path::PathBuf;

const MYSTERY_BOX: &str = "MyMysteryBox";
/// First SteamID64 of the range used for people.
const STEAM_BASE: u64 = 76_561_197_960_265_728;
const FALLBACK_ID: u64 = STEAM_BASE + 1;
const LANGUAGES: usize = 13;
const COINS_UNLOCKED: i64 = 999_999;

#[derive(Debug)]
pub struct Failure(pub String);

type Reply = Result<Value, Failure>;

fn fail(m: impl Into<String>) -> Reply {
    Err(Failure(m.into()))
}

pub struct Backend {
    data: GameData,
    config: Config,
    save_dir: PathBuf,
    /// Used when the login request does not say who is playing.
    fallback_id: u64,
    session: Option<Session>,
    rng: Rng,
}

struct Session {
    id: u64,
    store: Store,
    save: Save,
    new: bool,
}

/// Reads the player's SteamID64 from a hex-encoded Steam session ticket.
pub fn steam_id_from_ticket(hex: &str) -> Option<u64> {
    let b = hex.get(24..40)?;
    let mut id = 0u64;
    for i in 0..8 {
        id |= (u8::from_str_radix(b.get(2 * i..2 * i + 2)?, 16).ok()? as u64) << (8 * i);
    }
    is_steam_id(id).then_some(id)
}

pub fn is_steam_id(id: u64) -> bool {
    id >> 32 == 0x0110_0001 && id as u32 != 0
}

pub fn steam_id_from_account(account: u32) -> Option<u64> {
    (account != 0).then(|| STEAM_BASE + account as u64)
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

/// Numbers may arrive as numbers, floats or text.
fn int(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_f64().map(|f| f as i64))
        .or_else(|| v.as_str()?.trim().parse().ok())
}

fn truthy(v: &Value) -> bool {
    v.as_bool().unwrap_or_else(|| int(v).unwrap_or(0) != 0)
}

/// World, level and star from the token `start_match` gave to a Story level.
fn story_stage(token: &str) -> Option<(usize, usize, usize)> {
    let mut numbers = token.strip_prefix("story-")?.split('-').map(str::parse);
    let mut next = |end: usize| numbers.next()?.ok().filter(|n| *n < end);
    Some((next(THEMES)?, next(LEVELS)?, next(STARS)?))
}

/// Name and goals (bronze, silver, gold), in the order of the ids the game uses. The goals are
/// those of the original, from the list of achievements Steam keeps for the game and from the
/// page as seen in videos. The two differ for the bronze medals of Good Neighbor and Partier,
/// where most videos have these numbers. The game shows names and descriptions of its own.
const ACHIEVEMENT_LIST: [(&str, [i64; 3]); ACHIEVEMENTS] = [
    ("Leveler", [20, 200, 2000]),
    ("Challenger", [20, 120, 240]),
    ("Collector", [60, 600, 1200]),
    ("Battler", [10, 40, 160]),
    ("Boxer", [10, 40, 160]),
    ("Handyman", [10, 40, 160]),
    ("Gladiator", [1400, 1700, 2000]),
    ("Fighter", [1400, 1700, 2000]),
    ("Leader", [1400, 1700, 2000]),
    ("Champion", [1400, 1700, 2000]),
    ("Good Neighbor", [10, 50, 100]),
    ("Partier", [20, 100, 1000]),
    ("Exhibitionist", [10, 100, 1000]),
    ("MVP", [10, 100, 1000]),
    ("Completionist", [10, 20, 44]),
];
const COMPLETIONIST: usize = 14;
/// The game holds the same numbers.
const TIER_COINS: [i64; 3] = [5, 10, 20];

/// How often items and coins of each rarity came out of the 36 mystery boxes seen in videos.
const BOX_PRIZES: [(usize, usize); 4] = [(18, 10), (92, 1), (18, 0), (5, 0)];

/// As in the newest recording. Older versions of the game gave 30 and 2, later 60 and 4.
const CHALLENGE_BEATEN_XP: i64 = 60;
const XP_PER_SECOND: i64 = 6;

impl Backend {
    pub fn new(
        data: GameData,
        config: Config,
        save_dir: PathBuf,
        fallback_id: Option<u64>,
    ) -> Self {
        Backend {
            data,
            config,
            save_dir,
            fallback_id: fallback_id.unwrap_or(FALLBACK_ID),
            session: None,
            rng: Rng::from_time(),
        }
    }

    /// Handles one request and returns the full JSON text the server would have sent.
    pub fn respond(&mut self, endpoint: &str, payload: &[u8]) -> String {
        let body: Value = serde_json::from_slice(payload).unwrap_or(Value::Null);
        let method = endpoint
            .split('?')
            .next()
            .unwrap_or("")
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("");
        let name = if method == "ExecuteCloudScript" {
            text(&body, "FunctionName")
        } else {
            method
        };
        if method.starts_with("LoginWith") {
            // Never write the session ticket to the log.
            crate::log!("request {name}");
        } else {
            let args = if method == "ExecuteCloudScript" {
                &body["FunctionParameter"]
            } else {
                &body
            };
            crate::log!("request {name} {}", util::clip(&args.to_string(), 700));
        }
        if method == "GetCatalogItems" && !self.data.catalog_json.is_empty() {
            // Large and unchanged: pass the game's own file through as it is.
            let catalog = &self.data.catalog_json;
            return format!(r#"{{"code":200,"status":"OK","data":{catalog}}}"#);
        }
        match self.handle(method, &body) {
            Ok(data) => {
                let r = json!({"code": 200, "status": "OK", "data": data}).to_string();
                crate::log!("reply   {name} {}", util::clip(&r, 300));
                r
            }
            Err(Failure(m)) => {
                crate::log!("refused {name}: {m}");
                error_reply(&m)
            }
        }
    }

    fn handle(&mut self, method: &str, b: &Value) -> Reply {
        if method.starts_with("LoginWith") {
            return self.login(b);
        }
        self.session();
        match method {
            "ExecuteCloudScript" => {
                let name = text(b, "FunctionName").to_string();
                let result = self.cloud_script(&name, &b["FunctionParameter"])?;
                Ok(json!({
                    "FunctionName": name, "Revision": 1, "FunctionResult": result, "Logs": [], "ExecutionTimeSeconds": 0.0,
                    "ProcessorTimeSeconds": 0.0, "MemoryConsumedBytes": 0, "APIRequestsIssued": 0, "HttpRequestsIssued": 0
                }))
            }
            "GetTitleData" => Ok(json!({"Data": {"Version": version().to_string()}})),
            "GetUserInventory" => Ok(self.inventory()),
            "GetUserReadOnlyData" => {
                let a = self.achievements().to_string();
                Ok(json!({"Data": {"Achievements": entry(&a)}, "DataVersion": 1}))
            }
            "GetUserData" => Ok(self.get_user_data(b)),
            "UpdateUserData" => Ok(self.update_user_data(b)),
            "UpdateUserTitleDisplayName" => {
                let name = text(b, "DisplayName").to_string();
                if !name.is_empty() {
                    self.edit(|s| s.display_name = Some(name.clone()));
                }
                Ok(json!({"DisplayName": name}))
            }
            "GetStoreItems" => {
                let v: Value = serde_json::from_str(&self.data.store_json).unwrap_or(Value::Null);
                Ok(if v[0].is_object() {
                    v[0].clone()
                } else {
                    json!({"StoreId": "Main", "Store": []})
                })
            }
            "PurchaseItem" => self.purchase(b),
            "GetFriendsList" => Ok(json!({"Friends": []})),
            "GetGameServerRegions" => Ok(json!({"Regions": []})),
            "GetPlayFabIDsFromSteamIDs"
            | "GetPlayFabIDsFromPSNAccountIDs"
            | "GetPlayFabIDsFromXboxLiveIDs" => Ok(json!({"Data": []})),
            m if m.contains("Leaderboard") => Ok(json!({"Leaderboard": [], "Version": 0})),
            "GetPhotonAuthenticationToken"
            | "Matchmake"
            | "StartGame"
            | "StartPurchase"
            | "PayForPurchase"
            | "ConfirmPurchase" => fail("Not available offline"),
            _ => Ok(json!({})),
        }
    }

    // ------------------------------------------------------------------ session

    fn login(&mut self, b: &Value) -> Reply {
        let id = match steam_id_from_ticket(text(b, "SteamTicket")) {
            Some(id) => id,
            None => {
                crate::log!(
                    "login: no usable Steam ticket, using account {}",
                    self.fallback_id
                );
                self.fallback_id
            }
        };
        self.open(id);
        let new = self.session().new;
        let player = format!("{id:016X}");
        Ok(json!({
            "PlayFabId": player,
            "SessionTicket": format!("{player}-offline"),
            "NewlyCreated": new,
            "SettingsForUser": {"NeedsAttribution": false, "GatherDeviceInfo": false, "GatherFocusInfo": false},
            "InfoResultPayload": {
                "AccountInfo": {
                    "PlayFabId": player,
                    "SteamInfo": {
                        "SteamId": id.to_string(), "SteamCountry": "US", "SteamCurrency": "USD",
                        "SteamActivationStatus": "None"
                    }
                },
                "UserDataVersion": 0, "UserReadOnlyDataVersion": 0
            }
        }))
    }

    fn open(&mut self, id: u64) {
        if self.session.as_ref().is_some_and(|s| s.id == id) {
            return;
        }
        let store = Store::new(&self.save_dir, id);
        let (save, new) = store.load();
        if new {
            store.save(&save);
        }
        self.session = Some(Session {
            id,
            store,
            save,
            new,
        });
    }

    fn session(&mut self) -> &mut Session {
        if self.session.is_none() {
            self.open(self.fallback_id);
        }
        self.session.as_mut().expect("opened above")
    }

    fn save(&mut self) -> &Save {
        &self.session().save
    }

    /// Changes the save and writes it out.
    fn edit<T>(&mut self, f: impl FnOnce(&mut Save) -> T) -> T {
        let s = self.session();
        let r = f(&mut s.save);
        s.store.save(&s.save);
        r
    }

    // ------------------------------------------------------------------ progress

    fn stars(&mut self) -> i64 {
        if self.config.unlock_all {
            (THEMES * LEVELS * STARS) as i64
        } else {
            self.save().stars()
        }
    }

    fn level(&mut self) -> i32 {
        if self.config.unlock_all {
            UNLOCKED_LEVEL
        } else {
            self.save().level()
        }
    }

    fn coins(&mut self) -> i64 {
        if self.config.unlock_all {
            COINS_UNLOCKED
        } else {
            self.save().coins
        }
    }

    fn xp(&mut self) -> Value {
        let level = self.level();
        let full = self.config.unlock_all || level == MAX_LEVEL;
        let from = xp_for_level(level.min(MAX_LEVEL - 1));
        let to = xp_for_level(level + 1);
        let now = if full { to } else { self.save().xp };
        json!({"CurrentBalance": now, "BalanceRequiredForCurrentLevel": from, "BalanceRequiredForNextLevel": to})
    }

    fn story(&mut self) -> Value {
        if !self.config.unlock_all {
            return json!(self.save().story);
        }
        let mut all = self.save().story.clone();
        all.iter_mut().flatten().for_each(|l| l.resize(STARS, 1));
        json!(all)
    }

    fn owned(&mut self) -> Vec<String> {
        let mut ids: Vec<String> = if self.config.unlock_all {
            self.data
                .items
                .iter()
                .filter(|(_, i)| i.slot.is_some())
                .map(|(id, _)| id.clone())
                .collect()
        } else {
            self.save().items.iter().cloned().collect()
        };
        if !self.data.items.is_empty() {
            // The game cannot handle items that are missing from its catalog.
            ids.retain(|id| self.data.items.contains_key(id));
        }
        ids.sort();
        ids
    }

    /// What everybody starts with does not count.
    fn earned_items(&mut self) -> i64 {
        let starters = save::starter_items();
        let owned = self.owned();
        owned.iter().filter(|id| !starters.contains(*id)).count() as i64
    }

    fn inventory(&mut self) -> Value {
        let mut items: Vec<Value> = self
            .owned()
            .into_iter()
            .map(|id| instance(&id, &id))
            .collect();
        for n in 0..self.save().mystery_boxes.min(999) {
            items.push(instance(MYSTERY_BOX, &format!("box-{n}")));
        }
        json!({"Inventory": items, "VirtualCurrency": {"BZ": self.coins()}, "VirtualCurrencyRechargeTimes": {}})
    }

    fn achievement_progress(&mut self) -> [i64; ACHIEVEMENTS] {
        let owned = self.earned_items();
        let level = self.level() as i64;
        let stars = self.stars();
        let mut p = [0; ACHIEVEMENTS];
        p[0] = level;
        p[1] = stars;
        p[2] = owned;
        p[9] = season_score(stars).round() as i64;
        p[12] = self.save().exhibition_matches;
        // Its own medals do not count: a player with 24 of them was at 22.
        p[COMPLETIONIST] = medals(&p).iter().sum::<usize>() as i64;
        p
    }

    fn achievements(&mut self) -> Value {
        let p = self.achievement_progress();
        ACHIEVEMENT_LIST
            .iter()
            .enumerate()
            .map(|(i, (name, goals))| {
                json!({
                    "AchievementID": i, "Name": name, "Description": "", "SpriteName": "",
                    "Total": goals, "CurrentProgress": p[i]
                })
            })
            .collect()
    }

    /// Pays out medals reached since the last time. The game adds the same amount on its own
    /// when the achievements page is opened.
    fn grant_achievements(&mut self) {
        if self.config.unlock_all {
            return; // Progress is only pretended then.
        }
        let p = self.achievement_progress();
        self.edit(|s| {
            for (i, reached) in medals(&p).into_iter().enumerate() {
                while s.achievement_tiers[i] < reached {
                    s.coins += TIER_COINS[s.achievement_tiers[i]];
                    s.achievement_tiers[i] += 1;
                }
            }
        });
    }

    // ------------------------------------------------------------------ stored settings

    fn get_user_data(&mut self, b: &Value) -> Value {
        let keys: Option<Vec<&str>> = b["Keys"]
            .as_array()
            .map(|k| k.iter().filter_map(Value::as_str).collect());
        let data: Object<String, Value> = self
            .save()
            .user_data
            .iter()
            .filter(|(k, _)| keys.as_ref().is_none_or(|w| w.contains(&k.as_str())))
            .map(|(k, v)| (k.clone(), entry(v)))
            .collect();
        json!({"Data": data, "DataVersion": 1})
    }

    fn update_user_data(&mut self, b: &Value) -> Value {
        self.edit(|s| {
            for (k, v) in b["Data"].as_object().into_iter().flatten() {
                match v {
                    Value::Null => drop(s.user_data.remove(k)),
                    Value::String(t) => drop(s.user_data.insert(k.clone(), t.clone())),
                    other => drop(s.user_data.insert(k.clone(), other.to_string())),
                }
            }
            for k in b["KeysToRemove"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                s.user_data.remove(k);
            }
        });
        json!({"DataVersion": 1})
    }

    // ------------------------------------------------------------------ shop

    fn purchase(&mut self, b: &Value) -> Reply {
        let id = text(b, "ItemId").to_string();
        let Some(item) = self.data.items.get(&id) else {
            return fail(format!("No such item {id}"));
        };
        let name = item.name.clone();
        let Some(price) = item.price else {
            return fail(format!("{id} is not for sale"));
        };
        if !self.config.unlock_all {
            let s = self.save();
            if !s.items.contains(&id) {
                if s.coins < price {
                    return fail(format!("{price} coins needed, {} available", s.coins));
                }
                self.edit(|s| {
                    s.coins -= price;
                    s.items.insert(id.clone());
                });
                self.grant_achievements();
            }
        }
        let mut i = instance(&id, &id);
        i["DisplayName"] = json!(name);
        Ok(json!({"Items": [i]}))
    }

    fn open_mystery_box(&mut self) -> Value {
        if self.save().mystery_boxes == 0 {
            return json!({"ResultType": 0, "Rewards": [], "TotalMoneyGranted": 0});
        }
        let mut pool: Vec<(String, i64)> = self
            .data
            .items
            .iter()
            .filter(|(_, i)| i.slot.is_some())
            .filter_map(|(id, i)| Some((id.clone(), i.price?)))
            .collect();
        pool.sort();
        let owned = self.owned();
        pool.retain(|(id, _)| owned.binary_search(id).is_err());
        let (mut money, mut items, mut rewards) = (0, vec![], vec![]);
        for _ in 0..4 {
            let (rarity, item) = self.draw_kind();
            match item.then(|| self.draw(&mut pool, rarity)).flatten() {
                Some((id, rarity)) => {
                    rewards.push(json!({"Type": 0, "Value": id, "Rarity": rarity}));
                    items.push(id);
                }
                None => {
                    // Four times 5, six times 10, and once 30 on a blue pad.
                    let coins = match rarity {
                        0 if self.rng.chance(0.4) => 5,
                        0 => 10,
                        _ => 30,
                    };
                    rewards.push(json!({
                        "Type": 1, "Value": coins.to_string(), "Rarity": rarity.min(1)
                    }));
                    money += coins;
                }
            }
        }
        self.rng.shuffle(&mut rewards);
        self.edit(|s| {
            s.mystery_boxes -= 1;
            s.coins += money;
            s.items.extend(items);
        });
        self.grant_achievements();
        json!({"ResultType": 1, "Rewards": rewards, "TotalMoneyGranted": money})
    }

    /// Rarity of a prize in a mystery box, and whether it is an item or coins.
    fn draw_kind(&mut self) -> (usize, bool) {
        let mut at = self.rng.below(BOX_PRIZES.iter().map(|(i, c)| i + c).sum());
        for (rarity, (items, coins)) in BOX_PRIZES.into_iter().enumerate() {
            if at < items + coins {
                return (rarity, at < items);
            }
            at -= items + coins;
        }
        (0, true)
    }

    /// Takes a random item of this rarity out of `pool`, or of any if there is none left.
    fn draw(&mut self, pool: &mut Vec<(String, i64)>, wanted: usize) -> Option<(String, usize)> {
        let mut fits: Vec<usize> = (0..pool.len())
            .filter(|i| rarity(pool[*i].1) == wanted)
            .collect();
        if fits.is_empty() {
            fits = (0..pool.len()).collect();
        }
        if fits.is_empty() {
            return None;
        }
        let (id, price) = pool.swap_remove(fits[self.rng.below(fits.len())]);
        Some((id, rarity(price)))
    }

    // ------------------------------------------------------------------ cloud script

    fn cloud_script(&mut self, name: &str, p: &Value) -> Reply {
        Ok(match name {
            "InitUser" => self.init_user(),
            "SaveBackpacks" => {
                self.save_backpacks(p);
                Value::Null
            }
            "SaveSelectedBackpack" => {
                if let Ok(sel) = serde_json::from_value::<Selected>(p.clone())
                    && (0..BACKPACKS as i32).contains(&sel.backpack_index)
                    && ["Male", "Female"].contains(&sel.gender.as_str())
                {
                    self.edit(|s| s.selected = sel);
                }
                Value::Null
            }
            "StartOfflineMatch" => self.start_match(p)?,
            "EndOfflineMatch" => self.end_match(p),
            "OpenMysteryBox" => self.open_mystery_box(),
            "GetUserSocialData" => self.profile(p),
            "GetStoryModeLeaderboards" | "GetPlatformIDs" | "GetPlayerList" => json!([]),
            _ => Value::Null,
        })
    }

    fn init_user(&mut self) -> Value {
        // The game never looks at this table.
        let table: Vec<i64> = (1..=UNLOCKED_LEVEL).map(xp_for_level).collect();
        let (level, xp, story) = (self.level(), self.xp(), self.story());
        let ranks = ranks(self.stars());
        let new = std::mem::take(&mut self.session().new);
        let s = self.save();
        let generic = s
            .user_data
            .get("ClientGenericData")
            .and_then(|t| serde_json::from_str::<Value>(t).ok());
        json!({
            // The game counts levels from zero and adds one on the screen.
            "Level": level - 1,
            "Backpacks": {"Content": s.backpacks, "Selected": s.selected},
            "StoryModeStages": story,
            "ClientGenericData": generic.filter(Value::is_object),
            "LevelUpXpTable": table,
            "Ranks": ranks,
            "News": "",
            "News2": vec![""; LANGUAGES],
            "DisplayName": s.display_name,
            "Xp": xp,
            "Version": version(),
            "NewUser": new,
            "Forex": {"USD": 1.0},
            "ServerKey": "offline"
        })
    }

    /// The page with ranks and numbers under "Career". There are no other players to ask for.
    fn profile(&mut self, p: &Value) -> Value {
        let stars = self.stars();
        let (level, items) = (self.level(), self.earned_items());
        let earned: usize = medals(&self.achievement_progress()).iter().sum();
        let s = self.save();
        let look = &s.backpacks[s.selected.backpack_index as usize];
        let male = s.selected.gender == "Male";
        json!({
            "playfabID": p["playfabID"],
            "Backpack": if male { &look.male } else { &look.female },
            "Gender": s.selected.gender,
            "ELOs": {
                "Global": season_score(stars), "Story": stars,
                "RANKED_SOLO": 0.0, "RANKED_TEAM": 0.0, "POTPOURRI": 0.0
            },
            "Ranks": ranks(stars),
            "Level": level - 1,
            "NumEarnedItems": items,
            "NumAchievements": earned,
            "Username": s.display_name,
            "IsFriend": false
        })
    }

    fn save_backpacks(&mut self, p: &Value) {
        // Either the list itself or an object that contains it.
        let list = p
            .as_array()
            .or_else(|| p.as_object()?.values().find_map(Value::as_array));
        let Some(list) = list else { return };
        let packs: Vec<(usize, Backpack)> = list
            .iter()
            .take(BACKPACKS)
            .enumerate()
            .filter(|(_, v)| v.is_object())
            .filter_map(|(i, v)| Some((i, serde_json::from_value(v.clone()).ok()?)))
            .collect();
        self.edit(|s| {
            for (i, mut b) in packs {
                // Keep what we have for anything the game leaves out.
                let old = &s.backpacks[i];
                for (new, old) in [(&mut b.male, &old.male), (&mut b.female, &old.female)] {
                    if new.ids().iter().any(|id| id.is_empty()) {
                        *new = old.clone();
                    }
                }
                s.backpacks[i] = b;
            }
        });
    }

    fn start_match(&mut self, p: &Value) -> Reply {
        let stage = &p["Stage"];
        let field = |k: &str| int(&stage[k]).unwrap_or(0).max(0) as usize;
        let (theme, lvl, star) = (field("ThemeIndex"), field("Level"), field("Star"));
        let story = match &p["GameMode"] {
            Value::String(s) => s == "Story" || s == "0",
            v => int(v).unwrap_or(0) == 0,
        };
        let seed = self.rng.next_u64();
        let (stages, token) = if story {
            if theme >= THEMES || lvl >= LEVELS || star >= STARS {
                return fail(format!("No story stage {theme}-{lvl}-{star}"));
            }
            let n = theme * LEVELS + lvl;
            let map = self.data.story.get(&(n as u16 + 1));
            (
                map.and_then(|m| story::story(m, n)),
                format!("story-{theme}-{lvl}-{star}-{seed:08x}"),
            )
        } else {
            let map = self.data.versus.get(&(lvl as u16 + 1));
            (
                map.and_then(|m| versus::versus(m, lvl as u32 + 1)),
                format!("exhibition-{lvl}-{seed:08x}"),
            )
        };
        let Some(stages) = stages else {
            return fail(format!("No map for {stage}"));
        };
        let bytes = level::encode(&stages);
        let played = &stages[if story { star } else { 0 }];
        crate::game::set_main_start(played.start);
        crate::log!(
            "match {token}: {} bytes, {} enemies/starts",
            bytes.len(),
            played.ais.len()
        );
        Ok(json!({"Token": token, "LevelDownloadURL": "", "LevelData": util::base64(&bytes)}))
    }

    fn end_match(&mut self, p: &Value) -> Value {
        let me = &p["Players"][0];
        let won = truthy(&me["winner"]);
        let score = int(&me["score"]).unwrap_or(0).clamp(0, i32::MAX as i64) as i32;
        let seconds = int(&me["playtime"]).unwrap_or(0).clamp(0, 3600);
        // A round in the middle of a match reports with endOfMatch=false.
        let counts =
            !truthy(&p["quitGame"]) && (p["endOfMatch"].is_null() || truthy(&p["endOfMatch"]));
        let stage = story_stage(text(me, "startMatchToken"));

        let before = self.save().level();
        let old_ranks = ranks(self.stars());
        let mut xp: Vec<(&str, i64)> = vec![];
        let sum = |xp: &[(&str, i64)]| xp.iter().map(|x| x.1).sum::<i64>();
        if counts {
            self.edit(|s| {
                // The bonus and the rate per second are read from videos.
                let time = ("xpPerSecond", XP_PER_SECOND * seconds);
                if let Some((t, l, star)) = stage {
                    // Lost challenges and those beaten before earn nothing.
                    if won {
                        s.story_wins += 1;
                        let best = &mut s.story[t][l];
                        if star < best.len() {
                            best[star] = best[star].max(score);
                        } else if star == best.len() {
                            best.push(score);
                            xp = vec![("completeMatchBonus", CHALLENGE_BEATEN_XP), time];
                        }
                        // Otherwise unlock_all let the player skip ahead: nothing to record.
                    }
                } else {
                    s.exhibition_matches += 1;
                    xp.push(time);
                }
                s.xp = (s.xp + sum(&xp)).min(xp_for_level(MAX_LEVEL));
                let gained = (s.level() - before) as i64;
                s.mystery_boxes += gained as u32;
            });
            self.grant_achievements();
        }
        let gained = if self.config.unlock_all {
            0
        } else {
            self.save().level() - before
        };
        json!({
            "CurrentLevel": self.level() - 1,
            "LevelDelta": gained,
            "Xp": {
                "Incrementations": xp.iter().map(|(l, a)| json!({"Label": l, "Amount": a})).collect::<Vec<_>>(),
                "PartyMultiplier": {"Multiplier": 1.0, "MultiplierAmount": 0.0, "HasParty": false},
                "TotalXpGranted": sum(&xp),
                "NumVictoriesToday": i32::from(won),
                "Balance": self.xp()
            },
            "Ranks": ranks(self.stars()),
            "PreviousRanks": old_ranks,
            // The original paid no coins for the match itself. Those for medals would count twice
            // here: the game only reads its balance at the start and adds them on its own.
            "GrantedAchievementsCoins": 0
        })
    }

    #[doc(hidden)]
    pub fn peek(&mut self) -> save::Save {
        self.save().clone()
    }
}

fn rarity(price: i64) -> usize {
    match price {
        ..=25 => 0,
        26..=75 => 1,
        76..=250 => 2,
        _ => 3,
    }
}

fn instance(id: &str, instance: &str) -> Value {
    json!({"ItemId": id, "ItemInstanceId": instance, "CatalogVersion": "Main"})
}

fn entry(value: &str) -> Value {
    json!({"Value": value, "LastUpdated": "2019-01-01T00:00:00.000Z", "Permission": "Private"})
}

/// Any client version is fine, and there is no online multiplayer.
fn version() -> Value {
    json!({"Versions": [], "MinClientVersion": "0_0_0", "MultiplayerAllowed": false})
}

/// How many medals each achievement has given at this progress.
fn medals(progress: &[i64; ACHIEVEMENTS]) -> [usize; ACHIEVEMENTS] {
    std::array::from_fn(|i| {
        let goals = &ACHIEVEMENT_LIST[i].1;
        goals.iter().filter(|g| progress[i] >= **g).count()
    })
}

/// The season score. In the original, online play counted for up to 3000 points or so more.
fn season_score(stars: i64) -> f64 {
    stars as f64 * 700.0 / (THEMES * LEVELS * STARS) as f64
}

/// Rank for the stars in Story Mode and for the season. Online ranks stay empty. The rules are
/// read from the profiles of ten players in videos.
fn ranks(stars: i64) -> Value {
    let rank = |step: i64, to_next: f64| {
        let step = step.clamp(1, 30) - 1;
        json!({"RankCat": step / 5, "SubRank": step % 5, "PointsToNextCap": to_next})
    };
    let none = json!({"RankCat": -1, "SubRank": -1, "PointsToNextCap": 0.0});
    let (story, season) = if stars > 0 {
        let step = (stars / 8).max(1);
        let score = season_score(stars);
        let part = ((score - 400.0) / 80.0).floor().max(1.0);
        (
            rank(step, ((step + 1) * 8 - stars) as f64),
            rank(part as i64, 480.0 + 80.0 * part - score),
        )
    } else {
        (none.clone(), none.clone())
    };
    json!({"Global": season, "Story": story, "RANKED_TEAM": none, "RANKED_SOLO": none, "POTPOURRI": none})
}

/// Error 1000 is one the game neither retries nor treats as a lost session.
pub fn error_reply(message: &str) -> String {
    json!({"code": 400, "status": "BadRequest", "error": "InvalidParams", "errorCode": 1000, "errorMessage": message}).to_string()
}
