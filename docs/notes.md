# Notes for working on the mod

How the game behaves, found in its code and by comparing with recordings. Where the content of the mod comes from is in [progress.md](progress.md), and the footage in [videos.md](videos.md).

## Adding levels

- **Where the code is:** `src/board.rs` has the grid and its tiles, `src/level.rs` the file format, `src/versus.rs` Exhibition, and `src/story.rs` with the folder `src/story/` Story Mode (`written.rs` reads `story.txt`, `design.rs` makes up the rest, `walk.rs` finds the way). `src/backend.rs` answers the game's requests and `src/game.rs` hooks into it.
- **Story levels** go into `src/story.txt`; the format is explained at the top of the file. A level found there replaces the made-up one.
- **Exhibition starts** go into `src/versus.txt`. The maps listed under [Made up](progress.md#made-up) help most.
- `cargo test` reports entries that do not fit the map, if the game is installed.
- Update [progress.md](progress.md) and [videos.md](videos.md) as well.

## Exhibition options

Checked in the game's code on 27 December 2026. The game applies every option itself, on top of the level it gets. The mod is only told the map number, not the mode or the options, so one level per map has to suit all of them.

| Option | What the game does with it | What the mod has to supply |
|---|---|---|
| Lives, bombs, power, speed, ultimates | Overwrites the level's values. Defaults: 1 life, 1 bomb, power 1, speed 4, no ultimate | Nothing |
| Bots: number, skill, team, outfit | Overwrites the level's entries | One entry per start |
| Fuse, movement speed | Multiplies its own values (fuse ×0.33 to ×2, movement ×0.5 to ×1.7) | Nothing |
| Time limit | Multiplies the level's clock by ×0.5 to ×2 | A clock of 120 s, or 180 s on 21×21 maps |
| Closing walls | On normal maps they start when the clock runs out and take 35 s. On 21×21 maps they start after 4 s and take 60 s. Both scale with the time limit | Nothing |
| Power-downs, burnable items | Decides when it hands out and burns items | Nothing |
| Mode | Decides who respawns and what wins | An end rule that suits all modes ("no enemies left") |

## Quirks to know about

Things that look like bugs or invite wrong conclusions when working on the mod.

**Exhibition**

- **The old 3D scenes of the small maps are not turned or mirrored.** Column and row are the whole parts of x and z. Some maps look alike in several orientations, which first hid this. The scenes in `sharedassets11` belong to no map that can be played.
- **Bombs take 3 s**, as the tutorial says. The fuse option changes this, and some online matches in videos used a shorter one.
- **Offline and online run different code.** Online, the walls take 40 s off the clock. Offline they do not. An earlier version of the mod added those 40 s and showed 2:40.
- **Starts are fixed per map, but players are shuffled.** The game assigns players to starts at random. Because of that, a map seems to have random starts. An earlier version of the mod really did change starts between matches, on 93 maps.
- **The level's list of hidden items is ignored.** The game rolls its own: about 23 items, or 33 on maps with more than 143 cells, minus the ones lying in the open.
- **Bot skill in the level is ignored** too, as the menu overwrites it.
- **Modes without closing walls:** zombies, paint, coins and the respawning modes ignore that option and end when the clock reaches zero.
- **"No enemies left" does not end respawning modes early**, because players waiting to respawn still count.
- **Many layouts exist in several themes**, for example number 1 in Military, Race Track, Jungle and Graveyard. Their starts are mostly the same, but not always.
- **Nearly all maps look the same after half a turn**, starts included. Exceptions are Disco 10 and Pirate Ship 18.
- **Small and large maps order the themes differently.** Small (11×13): Military, Pirate Ship, Race Track, Disco, Jungle, Candyland, Graveyard. Large (11×17): Military, Pirate Ship, Disco, Race Track, Candyland, Jungle, Graveyard.
- **Levels are not locked by XP.** The hero level only gives rewards.
- **The menu picks the map size by the number of players.** With more than 6, a small map becomes a large one, and with more than 8 a 21×21 one. It only checks this when the number or the size is changed, not when somebody joins.
- **Unused in the game itself:** the revenge update is empty, and a special 120 s limit on 21×21 maps never applies, because the code compares the wrong map numbers.

**Story**

- **A time limit means endless lives.** Levels without one have 0 or 1 extra lives.
- **Switches and moving tiles share one list** in the level. A type byte tells them apart.
- **Switches with the same number work together.** In Pirates 15-3 all five do; everywhere else each one needs its own number. A switch does nothing while something stands on a cell it would change.
- **A level holds at most 255 changes by switches.** Pirates 15-3 uses exactly that many.
- **Bombs in Jungle 1-1 explode after 1.2 s.** That is the game's own code, for this level only. The original's tutorial holds every bomb until the player stands in safety, and only then the 1.2 s begin.
- **A pop-up step ends as soon as one of its conditions is met**, not all of them.
- **Held bombs are only released when another step begins**, not when the last one ends. The mod adds an empty step after a tutorial that ends with held bombs.
- **Every tutorial step sets anew whether the player can walk and use bombs.** A step without the lock gives the controls back. An early bomb counts for a later step and puts all pop-ups one behind, so the mod locks bombs in every step before the last one that asks for a bomb. The original did the same in Jungle 1-1.
- **The game has a lowest skill for contestants** (`AIBomber.SetDifficulty`). With `t` from 0 to 1 over the 80 stages, it is 0.125 to 0.6 for the first star, 0.5 to 0.8 for the second and 0.8 to 1 for the third. Jungle 20 is left out. The level's own value only counts if it is higher. Above 1, the contestant starts at its best and loses 0.1 every 10 s. Robots always have 0.
- **At most 32 characters fit into a level**, players included. Jungle 20-1 has 31 opponents, so it has a start for one player only.
- **A defeated robot can drop a random power-up** (range, bombs or speed). The level has no say in it.
- **Jungle 1-1 would be won after one dog.** That is a rule in the game's own code, for this level only. In the videos both dogs blow up together, so it goes unnoticed there. The mod changes the rule to two dogs. All other levels end by the general rules.
- **Hidden items are shuffled at every start, in every level.** The kinds and amounts are fixed, the blocks are not. The code does this, and two recordings each of Jungle 2-1 and Pirates 6-1 show it. A block can be marked as always empty, as in Jungle 1-1.
- **Open items are always the same**, except for "random" tiles, which are rolled at every start (for example in Pirates 6-1).
- **Player one gets the first start in reading order.** The mod corrects this where a friend's start would come first.
- **Pop-ups hold back the match.** A level with pop-ups only starts when one of them says so.

**Progression**

- **The game reads the coin balance only once, at the start**, and then counts along by itself: purchases, mystery boxes, and the coins in the answer to a finished match. It adds the coins of new medals when the achievements page is opened. If the mod also reported them after a match, they would show twice.
- **Names and descriptions of achievements in the server's answer are ignored.** The game puts its own texts there.
- **The daily bonus is XP, not coins**, and only for online wins.
- **The game counts levels from zero** and adds one on the screen. Achievements count from one.
- **The career page asks for `GetUserSocialData`.** Without an answer it stays empty. `Level` counts from zero there too.
- **Ranks are numbers in the answer:** `RankCat` is the name and `SubRank` the step within it, both from zero, and -1 for unranked.
- **The number behind the name of an item** ("Alt 2") is the color number of its third color plus one. It is not the item's id.
- **The game never reads the table of XP per level.** It only uses the three numbers for the current level.
