# Blast Zone! Tournament — Offline Mod

A client-only offline mod for **Blast Zone! Tournament** that lets you play **Singleplayer (Story Mode)**, **Local Multiplayer**, **Customization**, and **Progression** now that the official game servers are offline.

Most of the singleplayer content was stored on those servers: the game files contain the level layouts, but not where players and enemies start, what the robots do, or the rewards. These parts were reconstructed with AI from online videos of the original game. Where no video was found, they are AI guesses, so many levels differ from the original. [docs/progress.md](docs/progress.md) lists which is which.

---

## Installation

1. Download **[version.dll](https://github.com/Smart123s/bzt_offline_mod/releases/latest/download/version.dll)** from the [latest release](https://github.com/Smart123s/bzt_offline_mod/releases/latest).
2. Copy `version.dll` into your *Blast Zone! Tournament* install folder (next to `BZ.exe`), by default:
   ```text
   C:\Program Files (x86)\Steam\steamapps\common\Blast Zone! Tournament
   ```
   *(If you installed the game to another Steam library, right-click the game in Steam -> **Manage** -> **Browse local files**.)*
3. Launch **Blast Zone! Tournament** normally from Steam.

To uninstall, simply delete `version.dll` (and `bzt_offline.ini`) from the game folder. No original game files are ever modified.

### Linux / Steam Deck (Proton)
Copy `version.dll` next to `BZ.exe` and set the game's Steam Launch Options to:
```text
WINEDLLOVERRIDES="version=n,b" %command%
```

### Why is it called `version.dll`?
Windows comes with its own `version.dll`, which programs use to read the version number of files. The game's `UnityPlayer.dll` loads it every time the game starts.

Windows searches for it in the game folder first, and if it doesn't find one there, it uses the one in the system folder. Normally, the game folder has no `version.dll`, so the system one is loaded. With the mod installed, Windows finds the mod's `version.dll` first, loads it and executes its code in the game's process. This way, no game files have to be changed.

The game can still use the original functions, because the mod forwards them to the real `version.dll`. The mod only works under this name, so don't rename the file.

---

## Save Files & Logs

Saves and logs are stored in Unity's persistent data folder:
- **Saves:** `%USERPROFILE%\AppData\LocalLow\Victory Lap Games\BZ\OfflineSaves\save_<SteamID64>.json`
- **Log:** `%USERPROFILE%\AppData\LocalLow\Victory Lap Games\BZ\bzt_offline.log`

Saves are separated by Steam user ID, so multiple Steam accounts on the same PC won't mix up their progress.

---

## Configuration (`bzt_offline.ini`)

On first launch, `version.dll` automatically creates `bzt_offline.ini` next to `BZ.exe` if it doesn't exist yet:

```ini
# Set unlock_all=true to unlock all cosmetics, 999,999 BZ coins, level 50, and all 80 Story Mode stages.
unlock_all=false
```

---

## Building from Source (Rust)

Needs [Rust](https://rustup.rs) with the default Windows (MSVC) toolchain.

```cmd
cargo test
cargo build --release
```

The result is `target\release\version.dll`. If the game is installed, the tests also check every map in it and the hooks against its code, without starting it. Set `BZT_GAME_DIR` if it is not in the default folder.

---

## AI Notice

This project was created with Claude Code using Claude Opus 5.6.

