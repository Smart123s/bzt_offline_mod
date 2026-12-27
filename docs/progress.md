# Progress: what is original, what is rebuilt, what is made up

The original servers sent part of the game's content: where players and enemies start, what the robots do, where jump pads lead, rewards and more. That part went away with them. This page records where each piece of the mod comes from, so that nobody takes a guess for the original.

- [videos.md](videos.md): all videos and other sources that were searched.
- [notes.md](notes.md): how the game behaves, for working on the mod.

Last updated: 27 December 2026.

| | From the game files | Rebuilt from videos and Steam | Made up |
|---|---|---|---|
| **Story** (240 levels) | All layouts, objectives and texts, skill of the opponents | 58 levels | Everything on top of the layout in the other 182 |
| **Exhibition** (283 maps) | All layouts, match rules, menu options, hidden items, bot skill. On the 140 small maps also starts, one-way directions, jump pads and cracked floor | On 119 large maps: starts, one-way directions and most jump pads. Match clock, pause before the podium | Starts on 24 large maps, jump pads on 7, one-way directions on 1 |
| **Progression** | Shop items and prices, names and rewards of achievements | XP per match, XP per level, coins, mystery boxes, goals of achievements, Single Player rank, starting clothes | What mystery boxes give when a rarity runs out, looks of local players 3 to 8 |

## Status

- Story Mode, Exhibition with local multiplayer, the shop, customization and progression work without a server.
- The automated tests build every Story level and every Exhibition map from an installed copy of the game and check them. For the made-up Story levels this includes that they can be finished.
- Not yet tried in the running game: the pop-ups, the corrected starts, the teleporters, the eleven newest levels, both dogs in Jungle 1-1, the end of the tutorial in Jungle 1-1, the new XP values, levels, coins and achievement goals, the original starts, directions and jump pads in Exhibition, the limit of six players on small maps, the bomb lock in the tutorials, the 31 opponents of Jungle 20-1, the ranks and the career page, the starting clothes, and the skill of Story opponents. They only passed the automated tests.
- Not yet played through by hand: most Story levels, including Pirates 13-1 to 20-1 with their switches.

## From the game files

Read from the player's own copy when the game runs. None of it is in this repository or in `version.dll`.

- **Layouts:** breakable and solid blocks, holes, and the positions of jump pads, one-way tiles and open power-ups. They matched the recordings wherever they were compared.
- **Behaviour:** bomber AI, how robots chase, shoot and jump, bombs, physics and power-up effects. This is the game's own code; the mod only supplies the data it works with.
- **Small Exhibition maps (11×13):** the game still has an older set of these maps as 3D scenes. They hold the starts, the directions of the one-way tiles, the jump pads with their targets, and the cracked floor. Everything seen in videos of 22 small maps agrees with them. The mod reads them in [`src/zones.rs`](../src/zones.rs).
- **Match rules:** game modes, respawning, revenge, closing walls, and the pause after the last knockout (2 s in Story, 0.25 s in Exhibition).
- **Six players on small maps:** the menu turns to a large map when more are chosen. It misses people who join afterwards, so the mod tells it.
- **Skill of Story opponents:** the game's code holds a lowest skill for every level and star, rising from level to level. The mod uses exactly that. Only Jungle 20 is left out there, so its skill is a guess.
- **Exhibition options:** the game applies all of them itself, see [notes.md](notes.md#exhibition-options).
- **Achievements:** names, descriptions, and 5, 10 and 20 coins for bronze, silver and gold. The goals are not in the game's files, see [below](#progression).
- **Texts, items and prices.**

## Rebuilt from videos and Steam

### Story

58 of 240 levels are in [`src/story.txt`](../src/story.txt), with starts, enemies, patrol routes, timers, lives, exits, jump pad targets and visible items.

| World | Levels |
|---|---|
| Jungle | All first stars, and 1-2, 1-3, 2-2, 2-3, 3-2, 4-2, 5-2, 11-2 |
| Pirates | All first stars, and 10-2, 10-3, 15-3, 16-2, 19-2 |
| Dance | 8-1, 9-3 |
| Racing | 7-3, 9-2, 9-3 |

**Pop-ups:** the host and the bosses talk in all first stars of Jungle and Pirates as in the videos, and Jungle 1-1, 8-1, 12-1 and 14-1 have their tutorials. The marked tiles, the moments when the pop-ups come and go, and the clock of these four were compared with the recordings step by step. The game's code and texts for this are still there; only the order and the conditions came from the server. `src/story.txt` holds text numbers, not the texts.

Not everything in them was visible:

- **Jungle 1-1:** the original highlights three of the tiles 1.4 s before it shows what to do there. The mod shows both at once, because otherwise the highlight stays on after a quick pickup.
- **Jungle 8-1:** the original also shows an arrow next to the kick power-up. The mod leaves it out, as its exact place is unknown.
- **Jungle 20-1:** all 31 opponents were seen, three of them partly or fully covered by the webcam or the chat. Major Pain looks like any other contestant here. With 32 characters the level is full, so friends cannot join it.
- **Racing 7-3:** comes from a few seconds of trailer. The start, the time limit and the full robot routes are guesses. The start is at the edge, because the one-way tiles only lead into the middle.
- **Dance 9-3:** the start and some scorpion routes are guesses.
- **Jungle 4-2:** the way of the third moving power-up is only visible for its first cells.
- **Dance 8-1:** comes from a single screenshot with a box over the top right, which is filled in to mirror the left. A jump pad at 6,5 is left out, as nothing shows where it leads.
- **Jungle 2-2:** the far end of two dog routes was not visible.
- **Pirates 13-1:** the dogs' routes were only visible in part. The rest follows the corridors.
- **Pirates 14-1:** nobody uses the four jump pads. Their arrows point towards the exit, so they lead there.
- **Pirates 17-1:** the switch on the right is never used, so it does nothing. The far end of the dog's route is a guess.
- **Pirates 19-1:** one of the outer jump pads and one of the four switches are never used. They mirror the others.
- **Pirates 20-1:** the boss looks and plays like any other contestant. The original had a pirate captain.
- **Hidden items:** counted in up to 16 recordings of each level, from what opened blocks held.
  - Every block holds something in Jungle 1-2, 2-1, 2-2, 2-3, 3-1, 5-1, 7-1, 9-1 and 11-1, and nearly every one in 10-1.
  - Jungle 4-1 hides nothing at all, 8-1 one kick, and 14-1 one power-up.
  - In Jungle 12-1, 13-1, 15-1 and 17-1 between half and three quarters of the blocks hold something.
  - The kinds in these levels were seen. How many there are of each is worked out from the share among the opened blocks.
  - Everywhere else both are estimates. In Jungle 16-1 and 19-1 too few blocks were opened to tell.

Pirates 9-3 was filmed too, but in an older layout than the one in the game files, so it is not used.

### Exhibition

The large maps (11×17 and 21×21) are in [`src/versus.txt`](../src/versus.txt):

- **Starts on 119 of 143 maps.** Where fewer players took part, or something covered them, only some of the starts were seen. The mod then adds the opposite cells. Three of the 119 were not filmed themselves, but have the same layout as one that was.
- **One-way directions on 16 of 17 maps.**
- **Jump pad targets on 18 of 25 maps.** The arrow on a pad points exactly at its landing cell, and players were seen landing on most of these maps. Military 19 and Race Track 1 take theirs from maps with the same layout and starts.
- **Match clock:** 2:00 on normal maps, 3:00 on the 21×21 maps.
- **Pause before the podium:** the original showed a frozen picture for a little over a second while its server answered. The mod waits 1.2 s.

### Progression

Read from result screens, menus and opened boxes in the videos, and from Steam:

- **Story:** 60 XP plus 6 per second for beating a challenge the first time. Losing, or beating it again, gives nothing. These are the values of July 2019; earlier versions gave less.
- **Exhibition:** 6 XP per second, whether won or lost. The original added bonuses online, for example for the first wins of the day. The mod leaves them out.
- **Levels:** the XP bar was seen on 14 levels:

  | Level | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 13 | 18 | 26, 27, 31, 36 and 41 |
  |---|---|---|---|---|---|---|---|---|---|---|
  | XP to the next one | 2,000 | 3,500 | 5,000 | 6,500 | 7,500 | 8,500 | 9,500 | 15,000 | 17,500 | 20,000 |

  Each level needs 1,500 more than the one before up to level 4, 1,000 more up to 12, 500 more up to 23, and 20,000 from then on. No other way of growing in these steps fits. The game shows "MAX" from level 2,401, so the mod ends there.
- **Coins:** new players have none. Matches, stars and new levels pay nothing. The balance was 0 after hours of play in several videos, and only changed by what was in a mystery box. So coins come from mystery boxes and medals alone. The daily bonus for the first five wins was XP, and only online.
- **Mystery boxes:** one per new level, with four prizes. The mod uses the odds of 36 boxes seen in videos, with 144 prizes:

  | Rarity | Items | Coins |
  |---|---|---|
  | White | 18 | 10 (four times 5, six times 10) |
  | Blue | 92 | 1 (30) |
  | Pink | 18 | – |
  | Yellow | 5 | – |

- **Goals of achievements:** from the list Steam keeps for the game, and from the achievements page in three videos. They agree except for two bronze medals: 10 friends and 20 party matches in two videos, 20 and 10 in the third one and on Steam. The mod uses the first pair.
- **Single Player rank:** one step for every 8 stars, five steps per name, unranked without stars. The season score is 700 points for all 240 stars. This fits the profiles of ten players. The page under "Career" shows both. Online ranks stay empty.
- **Starting clothes:** the 12 hairstyles, bodies, faces and emotes of new men, the 11 of new women, and 7 colors, each seen on at least two new accounts. Saves from before keep the clothes they had.
- **What counts for them:** the clothes everyone starts with do not count for Collector, as new players have 0 items. Completionist leaves out its own medals, as a player with 24 medals was at 22.

## Made up

### Story

The other 182 levels are designed by [`src/story/design.rs`](../src/story/design.rs) in the style of the recorded ones, on the original layouts:

- Player starts, exits, time limits and lives.
- Which enemies appear, where they stand and which routes they walk.
- Coins, the order of golden tiles, jump pad targets and one-way directions. Ten of these levels have nearly the same layout as a small Exhibition map and take its directions: Jungle 19-2, Pirates 2-2, 6-2 and 18-2, Dance 2-2, 5-3, 8-3 and 10-2, Racing 4-2 and 16-2.
- Which power-ups lie in the open and which are hidden.

They come out the same every time, so they can be learned.

### Exhibition

- **Starts on 24 large maps:** Military 2, 3, 5, 10, 13 and 14, Pirate Ship 4, 9 and 12, Disco 2, 13 and 16, Race Track 2, 6, 9, 11 and 13, Candyland 4, 7 and 8, Jungle 3, 15 and 20, Graveyard 16. The mod looks for small pockets of empty floor, as most original maps have one per player. Tried on the maps with known starts, this finds the exact cell for about half of the starts, and a cell at most two steps away for 80%.
- **Jump pad targets on 7 large maps:** Military 5, Pirate Ship 19 and 20, Race Track 5, 13 and 16, Jungle 15. They are chosen so that no player is cut off.
- **One-way directions on Jungle 15.**
- **Small terrain changes:** on some large maps a few holes or one-way tiles become floor, or holes become cracked floor, so that nobody is stranded.

These are the same in every match on a map. Open power-ups are picked at random by the game. This fits the videos, where they differ between two matches on the same map.

### Progression

- **Mystery boxes when a rarity runs out:** once every item of a rarity is owned, the box gives one of another rarity, or coins if nothing is left.
- **Looks of the other local players:** put together from the starting clothes, so that they can be told apart.

## Missing

- **Pop-ups in Dance and Racing.** No footage of their first stars was found, apart from the screenshot of Dance 8-1.
- **Teleporters in made-up levels.** Trailers show them in Racing 17-2 and Dance 18-2, but not which ones connect. Only Racing 9-2 has them.
- **The other 182 original Story levels.** Footage of Dance, Racing and the second and third stars is very rare.
- **Online features:** matchmaking, online ranks, leaderboards, friends and Steam invites. Without them, only 5 of the 15 achievements make progress: Leveler, Challenger, Collector, Exhibitionist and Completionist.
- **Medals on Steam.** The original's servers gave them out. The mod only counts them inside the game.

New footage helps most for Dance, Racing, and the second and third stars of all worlds.

## Sources

- **The game itself:** its files and code, in the version last on Steam.
- **122 videos** from YouTube. 30 of them gave Story levels, and most others Exhibition maps, coins or mystery boxes. [videos.md](videos.md) lists each with what it shows.
- **Steam:** the list of achievements, and one screenshot for Dance 8-1.
