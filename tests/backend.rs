//! Plays through the requests of the game, without the game.

mod common;
use common::{decode, game_dir};
use serde_json::{Value, json};
use std::path::PathBuf;
use version::assets::{GameData, Grid, Item, Slot};
use version::backend::{Backend, steam_id_from_account, steam_id_from_ticket};
use version::config::Config;

const ME: u64 = 76_561_198_012_345_678;

struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let d = std::env::temp_dir().join(format!(
            "bzt_be_{}_{:?}",
            version::util::unix_nanos(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn data() -> GameData {
    let grid = || Grid {
        theme: 4,
        description: 1,
        cells: (0..143)
            .map(|i| {
                if i / 13 % 2 == 1 && i % 2 == 0 {
                    2
                } else {
                    (i % 3 == 0) as u16
                }
            })
            .collect(),
        original: None,
    };
    let mut g = GameData::default();
    for i in 1..=80 {
        g.story.insert(i, [grid(), grid(), grid()]);
        g.versus.insert(i, [grid(), grid(), grid()]);
    }
    let slots = [
        Slot::Hair,
        Slot::Body,
        Slot::Face,
        Slot::SkinColor,
        Slot::HairColor,
        Slot::EyeColor,
        Slot::Emote,
    ];
    // What new players had in videos: 2 heads, 1 face, 1 emote, 8 bodies for men and 7 for women,
    // and 7 colors.
    let starters = [
        "1", "8", "3", "23", "4", "1004", "2004", "3004", "6", "1006", "2006", "3006", "13", "18",
        "12", "97", "1011", "2011", "3011", "16", "1016", "3016", "4016", "10000", "10200",
        "10221", "10235", "10400", "10401", "10435",
    ];
    assert_eq!(
        version::save::starter_items(),
        starters.iter().map(|s| s.to_string()).collect()
    );
    for (i, id) in starters
        .iter()
        .map(|s| s.to_string())
        .chain((500..560).map(|n| n.to_string()))
        .enumerate()
    {
        let price = Some([25, 75, 250, 1000][i % 4]);
        g.items.insert(
            id,
            Item {
                name: format!("Item {i}"),
                slot: Some(slots[i % 7]),
                male: true,
                female: true,
                price,
            },
        );
    }
    g.items.insert(
        "400".into(),
        Item {
            name: "Not sold".into(),
            slot: Some(Slot::Body),
            male: false,
            female: true,
            price: None,
        },
    );
    g.items.insert(
        "MyMysteryBox".into(),
        Item {
            name: String::new(),
            slot: None,
            male: false,
            female: false,
            price: None,
        },
    );
    g
}

fn backend(d: &Dir, unlock_all: bool) -> Backend {
    Backend::new(data(), Config { unlock_all }, d.0.clone(), None)
}

/// Starts with this save file.
fn with_save(d: &Dir, save: Value) -> Backend {
    std::fs::write(d.0.join(format!("save_{ME}.json")), save.to_string()).unwrap();
    let mut b = backend(d, false);
    login(&mut b, ME);
    b
}

fn ticket(id: u64) -> String {
    let mut b = vec![0x14, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
    b.extend(id.to_le_bytes());
    b.extend([9; 200]);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn call(b: &mut Backend, method: &str, p: Value) -> Value {
    let r: Value =
        serde_json::from_str(&b.respond(&format!("/Client/{method}"), p.to_string().as_bytes()))
            .unwrap();
    assert_eq!(r["code"], 200, "{method}: {r}");
    r["data"].clone()
}

fn script(b: &mut Backend, name: &str, p: Value) -> Value {
    let r = call(
        b,
        "ExecuteCloudScript",
        json!({"FunctionName": name, "FunctionParameter": p, "GeneratePlayStreamEvent": true}),
    );
    assert_eq!(r["FunctionName"], name);
    assert!(r["Error"].is_null());
    r["FunctionResult"].clone()
}

fn login(b: &mut Backend, id: u64) -> Value {
    call(
        b,
        "LoginWithSteam",
        json!({"SteamTicket": ticket(id), "TitleId": "ED2D", "CreateAccount": true}),
    )
}

fn play(b: &mut Backend, mode: i32, (t, l, s): (i32, i32, i32), won: bool, score: i32) -> Value {
    let m = script(
        b,
        "StartOfflineMatch",
        json!({"Stage": {"ThemeIndex": t, "Level": l, "Star": s}, "GameMode": mode, "Offline": true}),
    );
    assert!(m["LevelData"].as_str().unwrap().len() > 500);
    let token = format!("{}_12345678", m["Token"].as_str().unwrap());
    let me = json!({"score": score, "playtime": 90, "startMatchToken": token, "winner": won, "hasParty": false, "teamIndex": 0, "platform": "steam"});
    script(
        b,
        "EndOfflineMatch",
        json!({"endOfMatch": true, "round": 1, "quitGame": false, "Players": [me, {"score": 1}]}),
    )
}

fn coins(b: &mut Backend) -> i64 {
    call(b, "GetUserInventory", json!({}))["VirtualCurrency"]["BZ"]
        .as_i64()
        .unwrap()
}

fn items(b: &mut Backend) -> Vec<String> {
    let inv = call(b, "GetUserInventory", json!({}));
    inv["Inventory"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["ItemId"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn steam_ids() {
    assert_eq!(steam_id_from_ticket(&ticket(ME)), Some(ME));
    assert_eq!(steam_id_from_ticket(&ticket(ME).to_uppercase()), Some(ME));
    for bad in [
        "",
        "14",
        &"zz".repeat(40),
        &"é".repeat(40),
        &ticket(5),
        &ticket(u64::MAX),
    ] {
        assert_eq!(steam_id_from_ticket(bad), None);
    }
    assert_eq!(steam_id_from_account((ME & 0xffff_ffff) as u32), Some(ME));
    assert_eq!(steam_id_from_account(0), None);
}

#[test]
fn login_and_first_start() {
    let d = Dir::new();
    let mut b = backend(&d, false);
    let r = login(&mut b, ME);
    assert_eq!(r["PlayFabId"].as_str().unwrap().len(), 16);
    assert_eq!(r["NewlyCreated"], true);
    assert_eq!(
        r["InfoResultPayload"]["AccountInfo"]["SteamInfo"]["SteamId"],
        ME.to_string()
    );
    assert!(d.0.join(format!("save_{ME}.json")).exists());

    let u = script(&mut b, "InitUser", json!({}));
    assert_eq!(
        (u["Level"].as_i64(), u["NewUser"].as_bool()),
        (Some(0), Some(true)),
        "the game shows one more than this"
    );
    assert_eq!(u["Backpacks"]["Content"].as_array().unwrap().len(), 8);
    assert_eq!(u["News2"].as_array().unwrap().len(), 13);
    assert_eq!(u["LevelUpXpTable"].as_array().unwrap().len(), 50);
    let stages = u["StoryModeStages"].as_array().unwrap();
    assert!(
        stages.len() == 4
            && stages
                .iter()
                .all(|t| t.as_array().unwrap().iter().all(|l| l == &json!([]))
                    && t.as_array().unwrap().len() == 20)
    );
    assert!(u["ClientGenericData"].is_null() && u["DisplayName"].is_null());
    // Everything the character wears is owned and in the catalog.
    let own = items(&mut b);
    for p in u["Backpacks"]["Content"].as_array().unwrap() {
        for g in ["Male", "Female"] {
            for (slot, id) in p[g].as_object().unwrap() {
                assert!(
                    own.contains(&id.as_str().unwrap().to_string()),
                    "{g} {slot} {id}"
                );
            }
        }
    }
    assert_eq!(own.iter().filter(|i| *i == "MyMysteryBox").count(), 1);
    assert_eq!(script(&mut b, "InitUser", json!({}))["NewUser"], false);

    let v = call(&mut b, "GetTitleData", json!({"Keys": ["Version"]}));
    let v: Value = serde_json::from_str(v["Data"]["Version"].as_str().unwrap()).unwrap();
    assert_eq!(v["MultiplayerAllowed"], false);
    let a = call(
        &mut b,
        "GetUserReadOnlyData",
        json!({"Keys": ["Achievements"]}),
    );
    let a: Vec<Value> =
        serde_json::from_str(a["Data"]["Achievements"]["Value"].as_str().unwrap()).unwrap();
    assert!(
        a.len() == 15
            && a.iter()
                .enumerate()
                .all(|(i, a)| a["AchievementID"] == i && a["Total"].as_array().unwrap().len() == 3)
    );
}

#[test]
fn settings_name_and_outfits_survive_a_restart() {
    let d = Dir::new();
    let mut b = backend(&d, false);
    login(&mut b, ME);
    call(
        &mut b,
        "UpdateUserData",
        json!({"Data": {"ClientGenericData": "{\"volume\":3}", "Ping": "x", "Gone": "y"}}),
    );
    call(&mut b, "UpdateUserData", json!({"Data": {"Gone": null}}));
    call(
        &mut b,
        "UpdateUserTitleDisplayName",
        json!({"DisplayName": "Péter 🎮"}),
    );
    script(
        &mut b,
        "SaveBackpacks",
        json!([null, null, {"Gender": "Female", "Male": {"Hair": "8"}, "Female": {"Hair": "18", "Body": "16", "Face": "17", "SkinColor": "10401", "HairColor": "10200", "EyeColor": "10000", "Emote": "95"}}]),
    );
    script(
        &mut b,
        "SaveSelectedBackpack",
        json!({"Gender": "Female", "BackpackIndex": 2}),
    );
    script(
        &mut b,
        "SaveSelectedBackpack",
        json!({"Gender": "Female", "BackpackIndex": 200}),
    );

    let mut b = backend(&d, false);
    assert_eq!(login(&mut b, ME)["NewlyCreated"], false);
    let u = script(&mut b, "InitUser", json!({}));
    assert_eq!(u["ClientGenericData"]["volume"], 3);
    assert_eq!(u["DisplayName"], "Péter 🎮");
    assert_eq!(
        u["Backpacks"]["Selected"],
        json!({"Gender": "Female", "BackpackIndex": 2})
    );
    let p = &u["Backpacks"]["Content"][2];
    assert_eq!(p["Female"]["Hair"], "18");
    assert!(
        !p["Male"]["Body"].as_str().unwrap().is_empty(),
        "incomplete outfit must not replace a complete one"
    );
    let got = call(&mut b, "GetUserData", json!({"Keys": ["Ping", "Gone"]}));
    assert_eq!(got["Data"]["Ping"]["Value"], "x");
    assert!(got["Data"].get("Gone").is_none() && got["Data"].get("ClientGenericData").is_none());
    // Another account starts from scratch.
    login(&mut b, ME + 1);
    assert!(script(&mut b, "InitUser", json!({}))["DisplayName"].is_null());
}

#[test]
fn story_progress() {
    let d = Dir::new();
    let mut b = backend(&d, false);
    login(&mut b, ME);
    assert_eq!(coins(&mut b), 0, "new players have no coins");
    let lost = play(&mut b, 0, (0, 0, 0), false, 10);
    let earned = |r: &Value| r["Xp"]["TotalXpGranted"].as_i64().unwrap();
    assert!(earned(&lost) == 0 && lost["Xp"]["Balance"].is_object());
    let won = play(&mut b, 0, (0, 0, 0), true, 500);
    let sum: i64 = won["Xp"]["Incrementations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["Amount"].as_i64().unwrap())
        .sum();
    // As in the videos: 60 for the challenge and 6 for each of the 90 seconds, but only once.
    assert_eq!((sum, earned(&won)), (600, 600));
    let again = play(&mut b, 0, (0, 0, 0), true, 300); // worse score
    assert_eq!(earned(&again), 0);
    play(&mut b, 0, (0, 0, 2), true, 900); // skips a star
    play(&mut b, 0, (0, 0, 1), true, 700);
    play(&mut b, 0, (3, 19, 0), true, 42);
    // Exhibition pays for the time, whoever wins.
    for won in [true, false] {
        assert_eq!(earned(&play(&mut b, 1, (0, 3, 0), won, 1)), 540);
    }
    let u = script(&mut b, "InitUser", json!({}));
    assert_eq!(u["StoryModeStages"][0][0], json!([500, 700]));
    assert_eq!(u["StoryModeStages"][3][19], json!([42]));
    let xp = &u["Xp"];
    let n = |k: &str| xp[k].as_i64().unwrap();
    assert!(
        n("BalanceRequiredForCurrentLevel") <= n("CurrentBalance")
            && n("CurrentBalance") < n("BalanceRequiredForNextLevel")
    );
    assert!(u["Level"].as_i64().unwrap() > 0);

    // The original paid coins for medals only, and one new level is worth one box.
    assert_eq!(coins(&mut b), 0);

    // Leaving early earns nothing.
    let before = b.peek();
    let r = script(
        &mut b,
        "EndOfflineMatch",
        json!({"endOfMatch": true, "quitGame": true, "Players": [{"score": 5, "winner": true, "startMatchToken": "story-1-1-0-ab_cd"}]}),
    );
    assert_eq!(r["Xp"]["TotalXpGranted"], 0);
    assert_eq!(b.peek(), before);
}

#[test]
fn level_cap_and_level_up_rewards() {
    // The first levels, and the way to the last one.
    for (from, matches, to) in [(1, 300, 16), (199, 60, 200), (2400, 60, 2401)] {
        climb(from, matches, to);
    }
}

fn climb(from: i64, matches: usize, to: i64) {
    let d = Dir::new();
    let xp = version::save::xp_for_level(from as i32);
    let mut b = with_save(&d, json!({"version": 3, "xp": xp}));
    let mut level = from;
    for _ in 0..matches {
        let boxes = b.peek().mystery_boxes;
        let r = play(&mut b, 1, (0, 3, 0), true, 1);
        let now = r["CurrentLevel"].as_i64().unwrap() + 1;
        assert_eq!(now - level, r["LevelDelta"].as_i64().unwrap());
        assert_eq!((b.peek().mystery_boxes - boxes) as i64, now - level);
        level = now;
        let x = &r["Xp"]["Balance"];
        assert!(x["CurrentBalance"].as_i64() <= x["BalanceRequiredForNextLevel"].as_i64());
        assert!(
            x["BalanceRequiredForCurrentLevel"].as_i64()
                < x["BalanceRequiredForNextLevel"].as_i64()
        );
    }
    assert_eq!(level, to);
}

#[test]
fn shop_and_mystery_boxes() {
    let d = Dir::new();
    let mut b = with_save(&d, json!({"coins": 250}));
    let buy = |b: &mut Backend, id: &str| -> Value {
        serde_json::from_str(
            &b.respond(
                "/Client/PurchaseItem",
                json!({"ItemId": id, "Price": 1, "VirtualCurrency": "BZ", "StoreId": "Main"})
                    .to_string()
                    .as_bytes(),
            ),
        )
        .unwrap()
    };
    let before = coins(&mut b);
    let cheap = data()
        .items
        .iter()
        .filter(|(id, i)| i.price == Some(75) && id.starts_with('5'))
        .map(|(id, _)| id.clone())
        .min()
        .unwrap();
    assert_eq!(buy(&mut b, &cheap)["data"]["Items"][0]["ItemId"], *cheap);
    assert_eq!(
        coins(&mut b),
        before - 75,
        "the store's price counts, not the game's"
    );
    buy(&mut b, &cheap);
    assert_eq!(
        coins(&mut b),
        before - 75,
        "nobody pays twice for the same item"
    );
    let dear = data()
        .items
        .iter()
        .filter(|(id, i)| i.price == Some(1000) && id.starts_with('5'))
        .map(|(id, _)| id.clone())
        .min()
        .unwrap();
    for id in [dear.as_str(), "400", "nope", "MyMysteryBox"] {
        assert_eq!(buy(&mut b, id)["errorCode"], 1000, "{id}");
    }
    assert_eq!(coins(&mut b), before - 75);

    let (had, money) = (b.peek().items.len(), coins(&mut b));
    let r = script(&mut b, "OpenMysteryBox", json!({}));
    let rewards = r["Rewards"].as_array().unwrap();
    assert_eq!((r["ResultType"].as_i64(), rewards.len()), (Some(1), 4));
    let gained = rewards.iter().filter(|r| r["Type"] == 0).count();
    assert_eq!(b.peek().items.len(), had + gained, "no duplicates");
    assert!(coins(&mut b) >= money + r["TotalMoneyGranted"].as_i64().unwrap());
    assert_eq!(script(&mut b, "OpenMysteryBox", json!({}))["ResultType"], 0);
    assert!(!items(&mut b).contains(&"MyMysteryBox".to_string()));
}

#[test]
fn mystery_boxes_hold_what_the_videos_show() {
    let d = Dir::new();
    let mut b = with_save(&d, json!({"mystery_boxes": 60}));
    let (mut had, mut items, mut paid, mut medal) = (b.peek().items.len(), 0, vec![], 0);
    for _ in 0..60 {
        let money = coins(&mut b);
        let r = script(&mut b, "OpenMysteryBox", json!({}));
        let mut sum = 0;
        for reward in r["Rewards"].as_array().unwrap() {
            let rarity = reward["Rarity"].as_i64().unwrap();
            if reward["Type"] == 0 {
                items += 1;
                had += 1;
                continue;
            }
            let n: i64 = reward["Value"].as_str().unwrap().parse().unwrap();
            assert!(matches!((n, rarity), (5 | 10, 0) | (30, 1)), "{reward}");
            sum += n;
            paid.push(n);
        }
        assert_eq!(b.peek().items.len(), had, "an item came twice");
        assert_eq!(r["TotalMoneyGranted"], sum);
        medal += coins(&mut b) - money - sum;
    }
    assert_eq!(medal, 5, "bronze for owning 60 items, once");
    assert_eq!(items + paid.len(), 240);
    // There are 60 items to win here. After that only coins are left.
    assert!([5, 10, 30].iter().all(|n| paid.contains(n)), "{paid:?}");
}

#[test]
fn medals_pay_as_in_the_original() {
    let progress = |b: &mut Backend| -> Vec<(i64, i64)> {
        let a = call(b, "GetUserReadOnlyData", json!({"Keys": ["Achievements"]}));
        let a: Vec<Value> =
            serde_json::from_str(a["Data"]["Achievements"]["Value"].as_str().unwrap()).unwrap();
        a.iter()
            .map(|a| {
                (
                    a["CurrentProgress"].as_i64().unwrap(),
                    a["Total"][0].as_i64().unwrap(),
                )
            })
            .collect()
    };
    let d = Dir::new();
    let mut b = with_save(&d, json!({"exhibition_matches": 8}));
    assert_eq!(progress(&mut b)[0], (1, 20));
    // As on the achievements page of a new player.
    assert_eq!(progress(&mut b)[2], (0, 60), "clothes from the start");
    for (played, paid) in [(9, 0), (10, 5), (11, 5)] {
        let r = play(&mut b, 1, (0, 3, 0), true, 1);
        assert_eq!(progress(&mut b)[12], (played, 10));
        assert_eq!(coins(&mut b), paid, "after {played} matches");
        // The game adds these coins by itself.
        assert_eq!(r["GrantedAchievementsCoins"], 0);
    }
    for i in 0..20 {
        assert_eq!(progress(&mut b)[1], (i, 20));
        play(&mut b, 0, (0, i as i32 / 3, i as i32 % 3), true, 1);
    }
    assert_eq!(coins(&mut b), 10, "bronze for 20 stars");
    assert_eq!(progress(&mut b)[14], (2, 10));
}

#[test]
fn unlock_all_is_only_a_view() {
    let d = Dir::new();
    let mut b = backend(&d, false);
    login(&mut b, ME);
    let real = b.peek();
    let mut b = backend(&d, true);
    login(&mut b, ME);
    let u = script(&mut b, "InitUser", json!({}));
    assert_eq!(u["Level"], 49);
    assert_eq!(coins(&mut b), 999_999);
    assert!(
        u["StoryModeStages"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|t| t.as_array().unwrap())
            .all(|l| l.as_array().unwrap().len() == 3)
    );
    let own = items(&mut b);
    assert!(
        data()
            .items
            .iter()
            .filter(|(_, i)| i.slot.is_some())
            .all(|(id, _)| own.contains(id))
    );
    call(&mut b, "PurchaseItem", json!({"ItemId": "501"}));
    assert_eq!(b.peek(), real);
    let r = play(&mut b, 0, (2, 5, 2), true, 9);
    assert_eq!(
        (r["CurrentLevel"].as_i64(), r["LevelDelta"].as_i64()),
        (Some(49), Some(0))
    );
    assert!(b.peek().story[2][5].is_empty());
    let mut b = backend(&d, false);
    login(&mut b, ME);
    assert!(
        coins(&mut b) < 1000
            && script(&mut b, "InitUser", json!({}))["Level"]
                .as_i64()
                .unwrap()
                < 49
    );
}

#[test]
fn odd_requests_get_an_answer() {
    let d = Dir::new();
    let mut b = backend(&d, false);
    // Before any login, with nonsense, with missing fields: always valid JSON, never a panic.
    for m in [
        "GetUserInventory",
        "GetFriendsList",
        "GetLeaderboard",
        "GetGameServerRegions",
        "WriteTitleEvent",
        "Whatever",
        "",
        "PurchaseItem",
        "GetCatalogItems",
        "GetStoreItems",
        "GetPhotonAuthenticationToken",
    ] {
        for p in ["", "{", "[]", "null", "{}", "\u{0}"] {
            let r: Value =
                serde_json::from_str(&b.respond(&format!("/Client/{m}"), p.as_bytes())).unwrap();
            assert!(r["code"] == 200 || r["errorCode"] == 1000, "{m}: {r}");
        }
    }
    for f in [
        "InitUser",
        "SaveBackpacks",
        "SaveSelectedBackpack",
        "StartOfflineMatch",
        "EndOfflineMatch",
        "OpenMysteryBox",
        "GetPlayerList",
        "Unknown",
    ] {
        for p in [
            Value::Null,
            json!([]),
            json!("x"),
            json!({"Stage": {"ThemeIndex": 99, "Level": -4}}),
            json!({"Players": 3}),
            json!([1, "a", {"Male": 4}]),
        ] {
            let r = b.respond(
                "/Client/ExecuteCloudScript",
                json!({"FunctionName": f, "FunctionParameter": p})
                    .to_string()
                    .as_bytes(),
            );
            serde_json::from_str::<Value>(&r).unwrap();
        }
    }
    let photon: Value =
        serde_json::from_str(&b.respond("/Client/GetPhotonAuthenticationToken", b"{}")).unwrap();
    assert_eq!(photon["errorCode"], 1000);
}

#[test]
fn with_the_installed_game() {
    let Some(dir) = game_dir() else { return };
    let d = Dir::new();
    let g = GameData::load(&dir.join("BZ_Data").join("resources.assets")).unwrap();
    let (sold, all) = (
        g.items.values().filter(|i| i.price.is_some()).count(),
        g.items.values().filter(|i| i.slot.is_some()).count(),
    );
    let slots: Vec<(String, Slot, bool, bool)> = g
        .items
        .iter()
        .filter_map(|(id, i)| Some((id.clone(), i.slot?, i.male, i.female)))
        .collect();
    let mut b = Backend::new(g, Config { unlock_all: true }, d.0.clone(), None);
    login(&mut b, ME);
    assert_eq!((sold, all, items(&mut b).len()), (1444, 1451, 1452));
    assert_eq!(
        call(&mut b, "GetCatalogItems", json!({}))["Catalog"]
            .as_array()
            .unwrap()
            .len(),
        1452
    );
    assert_eq!(
        call(&mut b, "GetStoreItems", json!({}))["Store"]
            .as_array()
            .unwrap()
            .len(),
        1444
    );

    // The outfits a new player gets put every item where it belongs.
    let u = script(&mut b, "InitUser", json!({}));
    for p in u["Backpacks"]["Content"].as_array().unwrap() {
        for (n, g) in ["Male", "Female"].iter().enumerate() {
            for (slot, id) in p[*g].as_object().unwrap() {
                let i = slots.iter().find(|i| i.0 == *id.as_str().unwrap()).unwrap();
                assert_eq!(format!("{:?}", i.1), *slot);
                assert!([i.2, i.3][n], "{id} does not fit {g}");
            }
        }
    }
    // Every story stage and star, and every multiplayer map, can be started.
    for t in 0..4 {
        for l in 0..20 {
            for s in 0..3 {
                play(&mut b, 0, (t, l, s), true, 1);
            }
        }
    }
    for l in 0..283 {
        let m = script(
            &mut b,
            "StartOfflineMatch",
            json!({"Stage": {"ThemeIndex": 0, "Level": l, "Star": 0}, "GameMode": 1}),
        );
        assert_eq!(decode(&unbase64(m["LevelData"].as_str().unwrap())).len(), 3);
    }
}

fn unbase64(s: &str) -> Vec<u8> {
    let v = |c: u8| {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
            .iter()
            .position(|x| *x == c)
    };
    let bits: Vec<usize> = s.bytes().filter_map(v).collect();
    bits.chunks(4)
        .flat_map(|c| {
            let n = c.iter().fold(0, |a, b| a << 6 | b) << (6 * (4 - c.len()));
            [(n >> 16) as u8, (n >> 8) as u8, n as u8][..c.len() - 1].to_vec()
        })
        .collect()
}

#[test]
fn ranks_follow_the_stars_as_in_the_videos() {
    // Stars, step of the rank (five names with five steps each), stars to the next one, season
    // score. All but the last two are profiles seen in videos.
    for (stars, step, to_next, score) in [
        (7, 1, 9, 20.42),
        (8, 1, 8, 23.33),
        (12, 1, 4, 35.0),
        (13, 1, 3, 37.92),
        (24, 3, 8, 70.0),
        (116, 14, 4, 338.33),
        (238, 29, 2, 694.17),
        (240, 30, 8, 700.0),
    ] {
        let d = Dir::new();
        let story: Vec<Vec<Vec<i32>>> = (0..4)
            .map(|t| {
                (0..20)
                    .map(|l| vec![1; (stars - (t * 20 + l) * 3).clamp(0, 3) as usize])
                    .collect()
            })
            .collect();
        let mut b = with_save(&d, json!({"story": story}));
        let r = script(&mut b, "GetUserSocialData", json!({"playfabID": "me"}));
        let rank = &r["Ranks"]["Story"];
        let n = |k: &str| rank[k].as_i64().unwrap();
        assert_eq!(n("RankCat") * 5 + n("SubRank") + 1, step, "{stars} stars");
        assert_eq!(rank["PointsToNextCap"], to_next as f64, "{stars} stars");
        assert_eq!(r["ELOs"]["Story"], stars);
        assert!((r["ELOs"]["Global"].as_f64().unwrap() - score).abs() < 0.006);
        assert_eq!((&r["Level"], &r["NumEarnedItems"]), (&json!(0), &json!(0)));
    }
    let d = Dir::new();
    let mut b = with_save(&d, json!({}));
    let u = script(&mut b, "InitUser", json!({}));
    assert_eq!(u["Ranks"]["Story"]["RankCat"], -1);
    let r = play(&mut b, 0, (0, 0, 0), true, 1);
    assert_eq!(r["PreviousRanks"]["Story"]["RankCat"], -1);
    assert_eq!(r["Ranks"]["Story"]["RankCat"], 0);
    assert_eq!(r["Ranks"]["RANKED_TEAM"]["RankCat"], -1);
}
