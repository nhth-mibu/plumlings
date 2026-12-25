# Plumlings

A hand-inked 3D puzzle game written in Rust with [Bevy](https://bevyengine.org).
Plumlings drop from a floating ring and march forward without a care.
Hand out skills so they bridge, dig, climb and glide their way to the glowing gate.

| | |
| --- | --- |
| ![King's Guards crossing Big Ben's clock hands in London](docs/screenshots/london.jpg) | ![Plumlings parachuting past the minarets of Istanbul at sunset](docs/screenshots/istanbul.jpg) |
| ![Plumlings in hanbok boarding a cable car in Seoul](docs/screenshots/seoul.jpg) | ![Father Christmas and friends parachuting off a cliff in Paris](docs/screenshots/paris-christmas.jpg) |

- **Living ink**: draw a line and it turns real, as a bridge, a ramp, a wall or a rope. Every level gives you a few drops
- **City events**: nine more levels that open around each city's big day, from Tet in Hanoi to Christmas in Copenhagen
- **Nine landmark levels**, one per city, each with its own machinery: ride the Eiffel Tower's lift, stop Big Ben's hands,
  topple an emperor's column, catch the bullet train, glide on the Bosphorus wind
- **Puzzles that build up**: levers and doors, doors that fall shut again, vents that blow on the beat, a boulder on the loose.
  Later levels chain several of them and ask for good timing
- **Picture hints**: the hardest levels have a Hint button that draws the way home and shows what to do where
- **Rewind**: hold a button and the comic flips back, friends included
- **Stars and ghost races**: three stars per level (everyone home, few tools, fast), and your fastest run walks along as a blue ghost to beat
- **Share it as a comic**: one tap turns a rescue or a disaster into a short clip with captions and big sound words. It is made
  on your own device, and nothing is uploaded until you share it. On a computer, the first clip downloads Cisco's video
  encoder (about 1 MB, once); *Comic clips* in Settings switches it off
- **A crew with names**: they have natures and friends, they cheer, panic and mourn, and those you save travel on to the next city
- **A story**: the ink has run out of the world's cities. Every rescue soaks colour back into the skyline and adds a part to its tune
- **Chain reactions**: snow slides, water floods tunnels and turns lava to rock, columns fall where you push them
- **3 worlds × 13 levels**, set before nine cities: Paris, London and Rome in the Meadow Isles; Copenhagen, Tokyo and
  Seoul on the Frost Glacier; Istanbul, Shanghai and Hanoi among the Ember Peaks
- **Inked comic look**: pen lines, hatched violet shade and engraved skies over sculpted figures, water, lava and smoke
- **Dressed for the city**: two traditional outfits for each of the nine cities, from Breton sailor and King's Guard to kimono, hanbok and ao dai
- **Eight languages**: English, Danish, German, French, Vietnamese, Simplified Chinese, Japanese and Korean. The game starts in
  the language of your device; the *Language* button on the main menu changes it. The texts live in `src/lang`
- **Christmas figures**: Father and Mrs Christmas, elf, reindeer, snowman and gingerbread figure take over in December; switch them on or off in Settings at any time
- **Figures with feelings**: they skip, hop, wave and cheer like glad children, and trudge along with a tear when they are stuck, until you help them
- **Physical feel**: ground crumbles where it is dug, rubble bounces and settles, planks give underfoot, parachutes swing,
  and hands and feet stay planted through inverse kinematics
- **Sound with a place**: effects come from where they happen, each world has its own air, and every city plays its own
  arrangement of a traditional local melody. The crew is heard too: heaving at work, a "phew" when a job is done, a knock
  when the planks run out, a whistle from whoever blocks, and a tired sigh when somebody is stuck
- **Hold 120 FPS**: eases the 3D resolution whenever the graphics processor falls behind
- **Cartoon slapstick** when a rescue goes wrong: pancake splats, flailing sinks and sky launches
- **10 skills**: Climb, Glide, Burst, Block, Stairs, Bridge, Tunnel, Drill, Boost, Catch
- **Teamwork**: rock that only a blast breaks, plates somebody has to stand on, a leg-up at a wall, a blanket for those
  who jump, and ferries, coal carts and a stagecoach that need a clear road
- **Render resolution up to 4K** (720p, 1080p, 1440p, 2160p or native), independent of window size
- **Graphics processor choice**: automatic, high-performance GPU, power-saving GPU, or CPU software rendering
- **Quality presets** (Low, Medium, High, Ultra) plus custom shadows, anti-aliasing, scenery detail and particles
- Every level ships with a scripted solution that the test suite plays through, so all 48 are verified solvable

## Play in the browser

The web version runs on phones, tablets and foldables (iPhone, Android, Galaxy Z Fold and similar) and on desktop browsers:
**https://nhth-mibu.github.io/plumlings/** (published by the *Web* workflow on every push to `main`).
Tap a skill, tap a plumling to give it the skill, drag with one finger to pan, pinch to zoom.
The layout re-fits instantly when you rotate, fold or unfold the device.

Install it to play in full screen, also without a connection:

- **iPhone and iPad**: open the page in Safari, tap *Share*, then *Add to Home Screen*.
- **Android**: open the page in Chrome, tap the menu, then *Install app* or *Add to Home screen*.

Start it once from its icon while online and leave it open for a minute or so: it then downloads the whole game (about 45 MB).
It looks for a newer version at every start. Progress in the installed game can be separate from the browser's.

## Download

Grab the latest build for Windows, macOS (universal) or Linux from the **Releases** page.

- **macOS**: the app is not notarized. Right-click `Plumlings.app` and choose *Open* the first time,
  or run `xattr -dr com.apple.quarantine Plumlings.app`.
- **Linux**: needs Vulkan or OpenGL drivers. For CPU rendering, install Mesa's lavapipe (`mesa-vulkan-drivers`).

## Controls

| Action | Input |
| --- | --- |
| Pick a skill | `1`–`9`, `0` or click the skill bar |
| Give a skill | Left-click a plumling |
| Draw with ink | `I` or the pen button, then drag |
| Work a landmark | Click it when it has a gold arrow |
| Rewind | Hold `Z`, `Backspace` or the *Rewind* button |
| Pan camera | Right/middle drag, `WASD` or arrow keys |
| Zoom / turn | Mouse wheel / `Q` and `E` (`C` recentres). The starting zoom is in Settings |
| Pause / fast-forward | `Space` or `P` / `F` |
| Release rate | `+` / `-` |
| Restart / menu | `R` / `Esc` |

## City events

Each city has one special level that opens around its big day, by the date on your device.
Finish it while it is on, and it stays open all year. The dates of the moon festivals are in `src/festival.rs`.

| City | Event | Open |
| --- | --- | --- |
| Hanoi | Tet | A week before to two weeks after the lunar new year |
| Tokyo | Cherry blossom | 20 March to 10 April |
| Istanbul | Tulip festival | April |
| Shanghai | Dragon Boat Festival | A week either side |
| Paris | Bastille Day | 7 to 21 July |
| Rome | Ferragosto | 8 to 22 August |
| Seoul | Chuseok | A week either side |
| London | Bonfire Night | 29 October to 12 November |
| Copenhagen | Christmas | December |

## Your crew

Every plumling that gets home joins your crew and travels on with you; two strangers from the city walk along in each new
level. *My crew* on the title screen shows who they are and lets you dress them. Each city has things to win:

| Finish in a city | You win |
| --- | --- |
| One level, two levels | Its two outfits, each with a hat |
| The landmark level | Its dance |
| Every level | A souvenir hat |
| The city event | A festive hat |

Whoever you do not dress wears the outfit of the city, or a Christmas figure while that switch is on. The crew is saved on
your device in `crew.json`.

## Graphics processor

The processor setting is applied when the game starts (there is a *Restart now* button).
*CPU (software rendering)* uses the system's software adapter (WARP on Windows, lavapipe/llvmpipe on Linux).
If it fails to start, the next launch falls back to automatic. Run with `--safe` to force automatic,
or `--processor 0|1|2|3` to choose from the command line.

Settings and progress are saved in your config folder under `plumlings/`.

## Build from source

```sh
# Web version: rustup target add wasm32-unknown-unknown && cargo install wasm-bindgen-cli --version 0.2.130
./scripts/build-web.sh   # then serve site/ with any static file server

# Linux needs: libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev pkg-config
cargo run --release          # or --profile quick for faster builds while editing
cargo test -p plumlings_core --release   # plays all 48 level solutions
cargo test -p plumlings                  # languages, crew, clips, saved progress
```

## Pictures, models and sound

Everything under `assets/` except the fonts is made by the scripts in `tools/bake`; nothing is sampled or downloaded.
Run them only to change something, then rebuild the game.

```sh
pip install bpy==5.0.1 numpy scipy pillow fast-simplification    # Python 3.11; the sound scripts also need ffmpeg
python tools/bake/textures.py   # surface library: soil, turf, ice, basalt, cloth, skin...
python tools/bake/figure.py     # the plumling, tools, parachute, gate, hatch
python tools/bake/cast.py       # city outfits and Christmas figures
python tools/bake/hats.py       # the hats to win: a souvenir and a festive one per city
python tools/bake/foliage.py    # trees, grass, lamps
python tools/bake/cities.py     # nine skylines and their sky light (about 10 minutes each; --fast for previews)
python tools/bake/cards.py      # world-select pictures, cut from the skylines
python tools/bake/web.py        # smaller pictures for the browser version (after textures.py or cities.py)
python tools/bake/icon.py       # app icons for phones
python tools/bake/sounds.py     # effects and ambience
python tools/bake/music.py      # city music, three layers per city
```

| City | Melody (traditional or long out of copyright; arrangements made for this game) |
| --- | --- |
| Paris | Au clair de la lune, as a musette waltz |
| London | Greensleeves, with the Westminster Quarters |
| Rome | Santa Lucia (Neapolitan, published by Teodoro Cottrau, 1849) |
| Copenhagen | Det var en lørdag aften |
| Tokyo | Sakura Sakura |
| Seoul | Arirang |
| Istanbul | Üsküdar'a gider iken (Kâtibim) |
| Shanghai | Mo Li Hua (Jasmine Flower) |
| Hanoi | Trống cơm |

## License

Code: MIT. Fonts and the desktop video encoder have their own licences: see `THIRD_PARTY_NOTICES.md`.
