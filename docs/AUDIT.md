# Zemmings v0.4.1 Full Codebase Audit

- **Repository:** `nhth-mibu/zemmings`
- **Commit:** `84fc1f9e2c03f231deb28a7d3f3d4c44455f9882` (`v0.4.1`, PR #31)
- **Date:** 2026-12-23
- **Scope:** Full read-only static audit of all Rust crates (`core/`, `src/`), WGSL shaders (`src/shaders/`), web frontend (`web/index.html`), build and packaging (`build.rs`, `Cargo.toml`, `Cargo.lock`, `scripts/`), CI/CD workflows (`.github/workflows/`), Python baking tools (`tools/bake/`), and asset parity/licensing (`assets/`, `LICENSE`, `README.md`), plus dynamic verification checks executable in this environment.

---

## Executive Summary

Zemmings has a notably clean foundation: a zero-dependency deterministic simulation crate (`zemmings_core`), careful copy-on-write snapshot sharing for rewind (`Arc<Level>` and `Arc<Vec<Move>>`), zero risky `unwrap()`/`expect()` calls in game runtime paths, valid ISO BMFF/MP4 box construction, well-aligned WebGL2 uniform buffers (`Vec4`-only structs), zero XSS sinks in `web/index.html`, and 1:1 desktop/web asset parity across all 118 audio files, GLB models, sky JPGs, and texture strips.

Most risks cluster in features added across v0.3–v0.4:
1. **Input validation & state invariants** (unbounded/overflowing `Input::Draw` coordinates in `zemmings_core`, festival level world-ID reuse breaking `Run::of`, cross-level rewind state transplant, `decor_only` despawning ink/flood meshes, and post-finish/mid-rewind mutations).
2. **Shader compliance & media recording** (inverted `smoothstep` and non-uniform `fwidth` in WGSL, unbounded desktop frame queue and unstoppable post-cancel OpenH264 encoding, small-window `Overlay::Film` soft-lock, and Web `MediaRecorder` codec/track mismatch + `onstop` race).
3. **Reliability & persistence** (permanent `NaN` camera poisoning on zero-width window, duplicate `"Sora"` breaking odd-length crew pairing, unsanitized `Progress::stars`/`crew.json`/`story.json`, non-atomic desktop writes, and silent WASM `localStorage` quota exhaustion).
4. **CI/CD, packaging & licensing** (workflow-wide `contents: write` in `release.yml`, unpinned actions/`wasm-opt`, 20 root-crate tests never run in CI, macOS zip omitting `LICENSE`/`README.md`, static `OpenH264API::from_source()` patent/BSD-2 notice gap, and missing SIL OFL 1.1 text for `Fredoka-SemiBold.ttf`).

### Severity Summary

| Severity | Count | Notes |
| --- | ---: | --- |
| **Critical** | 0 | No remote code execution or credential exposure identified |
| **High** | 16 | `H-01` – `H-16` (DoS/overflow, exploits/soft-locks, WGSL spec violations, Web/Media races, CI/licensing) |
| **Medium** | 25 | `M-01` – `M-25` (physics edge cases, state/input races, persistence, audio/UI bugs, build/tooling) |
| **Low / Info** | 14 | `L-01` – `L-14` (hardening, test coverage, Clippy/rustfmt findings, repo bloat, minor script hygiene) |

### Top 5 Priority Actions

1. **Harden untrusted replay & drawing bounds (`H-01`, `H-02`, `M-02`):** Clamp/validate `Input::Draw` coordinates in `Sim::plan`/`path`/`upright` and `Run::from_text` before allocating; give festival levels `EVENTS` as their logical world ID (or store `(world, index)` explicitly in `Run`); include `lv.world` in `print_of`.
2. **Close state-transition & crash bugs (`H-05`, `H-06`, `H-07`, `H-12`):** Guard `w.width().max(1.0)` in `camera_apply`; clear `Tape::pages` in `load_level` and verify level identity in `wind_back`; set `game.works_dirty = true` on `decor_only` rebuilds; guard `frame(w).z < 64` in `film::open` and keep `Escape`/Cancel reachable in `film::direct`.
3. **Fix WGSL spec violations (`H-09`, `H-10`, `M-17`):** Replace inverted `smoothstep(hi, lo, x)` calls with `1.0 - smoothstep(lo, hi, x)`, hoist `fwidth(local)` outside non-uniform branches in `detail.wgsl`, and guard degenerate dual-basis derivatives against `normalize(0)` / `Inf - Inf`.
4. **Bound & synchronize comic recording (`H-11`, `H-13`, `H-14`, `M-22`):** Replace the unbounded desktop `mpsc::channel` with a bounded `sync_channel` + `AtomicBool` cancel flag; on the web, pick a video-only `mimeType` when no audio track is available, stop tracks on error, scope audio taps per recording session, and deduplicate `#clip` modals.
5. **Tighten CI/CD, packaging & licensing (`H-15`, `H-16`, `M-24`):** Scope `contents: write` to the `publish` job, pin actions and `wasm-opt` to immutable versions/SHAs, run root-crate tests, `clippy`, `fmt --check`, and WASM checks in CI, fix macOS zip packaging to include `LICENSE`/`README.md`, add full SIL OFL 1.1 and OpenH264 BSD-2 notices, and evaluate switching OpenH264 to dynamic loading of Cisco's pre-built binary.

---

## Automated Verification Results

Executed against `84fc1f9` (`audit/v0.4.1-report` branched from `origin/main`):

| Check | Command | Exit | Result |
| --- | --- | ---: | --- |
| Core unit & integration tests (release) | `rustc --edition=2021 -O --test core/src/lib.rs -o /tmp/zemmings_core_tests && /tmp/zemmings_core_tests` | 0 | **29 passed, 0 failed** in 4.72s (note: `cargo` cannot reach `index.crates.io` in this offline VM, so the zero-dependency `zemmings_core` crate was compiled directly with `rustc 1.100.0`) |
| Core Clippy (`lib`) | `clippy-driver --edition=2021 --crate-type=lib --crate-name=zemmings_core core/src/lib.rs -D warnings --emit=metadata` | 0 | **0 warnings** (`clippy 0.1.100`) |
| Core Clippy (`--test`) | `clippy-driver --edition=2021 --crate-type=lib --crate-name=zemmings_core --test core/src/lib.rs -D warnings --emit=metadata` | 1 | **1 error** under `-D warnings`: `core/src/levels.rs:517:22` (`clippy::type_complexity` on `let grounds: [&[(i32, i32, i32, i32, Cell)]; 5] = [`) |
| Core Clippy (`watch` example) | `clippy-driver --edition=2021 --crate-name=watch core/examples/watch.rs --extern zemmings_core=... -D warnings --emit=metadata` | 0 | **0 warnings** |
| Workspace formatting | `cargo fmt --all -- --check` | 1 | **800 diff hunks across 39 files** (no `rustfmt.toml` present in repo) |
| Bake script syntax (11 scripts) | `python3 -m py_compile tools/bake/*.py` | 0 | All 11 Python scripts parsed cleanly (`__pycache__` cleaned up afterward) |
| Root crate (`zemmings`) tests / Clippy / WASM | `cargo test`, `cargo clippy --workspace`, `wasm32-unknown-unknown` | N/A | **Not runnable in this VM:** `libasound2-dev`, `libudev-dev`, `libwayland-dev`, `libxkbcommon-dev` are not installed, no Cargo crate cache exists locally, and outbound apt / `crates.io` hosts are unreachable (`Temporary failure resolving`). Note that `src/` contains **20 `#[test]` functions across 9 files** that CI does not run (`M-24`). |

---

## High Severity Findings

### Core Simulation (`H-01` – `H-04`)

#### `H-01` — Unbounded allocation & integer overflow panic in `Sim::plan` / `path` / `upright` via untrusted `Input::Draw` coordinates
- **Severity:** High · **Category:** Security / Validation & Crash/DoS
- **Locations:** `core/src/replay.rs:94-100` (`Run::from_text`), `core/src/works.rs:41-62` (`Sim::plan`), `core/src/works.rs:107-127` (`Sim::upright`), `core/src/works.rs:180-203` (`path`)
- **Details:**
  ```rust
  // core/src/replay.rs:95
  let n: Vec<f32> = rest.split(',').map(|v| v.parse().ok().filter(|f: &f32| f.is_finite())).collect::<Option<_>>()?;

  // core/src/works.rs:183-186 (path)
  let (x0, x1) = (a.0.floor() as i32, b.0.floor() as i32);
  let mut out: Vec<(i32, i32)> = Vec::new();
  for i in 0..=(x1 - x0).abs() {
  ```
  ```rust
  // core/src/works.rs:108-126 (upright)
  let (x, y0, y1) = (x.floor() as i32, y0.floor() as i32, y1.floor() as i32);
  for x in [x, x - 1, x + 1] {
      for top in [y1, y1 + 1, y1 - 1, y1 + 2, y1 - 2] { ... }
  }
  let up = (y0..=y1).map(|y| (x, y));
  (InkKind::Wall, if down { up.rev().collect() } else { up.collect() })
  ```
  `Run::from_text` only checks `f.is_finite()`, accepting arbitrary finite floats (`±1e9` to `±1e38`). Both `path()` and `upright()` materialize every integer cell across the entire span *before* `Sim::plan` filters and truncates at `works.rs:58-59`.
  - **OOM DoS from ~35-byte replay:** On any level with `ink > 0` (e.g., 0-2 "Look Up"), `"z1 0 2 <print> 10 0 0d0,5,1000000000,5"` iterates `10^9 + 1` times in `path()` (~8 GB `Vec<(i32, i32)>`), and `"z1 0 2 <print> 10 0 0d5,-1000000000,5,1000000000"` allocates ~16 GB in `upright()` via `Replay::step()`, `Ghost::new()`, or `highlights()`.
  - **Integer overflow panics (debug) / wrap (release):** `0d-1e20,5,1e20,5` saturates `x0 = i32::MIN, x1 = i32::MAX` (`x1 - x0` overflows at `works.rs:185`); `0d0,5,-2147483648,5` gives `x1 - x0 = i32::MIN` (`.abs()` overflows); `0d1e20,-1e20,1e20,1e20` overflows `x + 1`, `y1 ± 1/2`, `top - y0`, `y0 - 2` in `upright()` (`works.rs:109-115`).
  - **Non-finite `Sim::draw` poisons `sim.log`:** Direct callers of `pub fn Sim::plan`/`draw` are not checked for `is_finite()`, allowing `NaN` to map to `0` (`NaN as i32 == 0`) while emitting `"0dNaN,NaN"` in `Run::to_text()`, which `Run::from_text()` rejects.
- **Recommended Fix:** Reject non-finite or out-of-bounds coordinates (e.g., outside `[-1.0, self.w as f32 + 1.0]` × `[-1.0, self.h as f32 + 1.0]`, plus max point count) in both `Run::from_text` and `Sim::plan`/`draw`, and use checked/saturating integer arithmetic in `path()` and `upright()`.

#### `H-02` — Festival levels reuse main-world IDs (`0..=2`), breaking `Run::of` world routing and skipping `"Fire over the Seine"` in `levels_need_skills`
- **Severity:** High · **Category:** Correctness / Replay & Level Metadata
- **Locations:** `core/src/festivals.rs:8-11, 14, 30, 52, 71, 95, 114, 135, 149, 165`, `core/src/levels.rs:79-90` (`EVENTS`, `event_levels`, `whole_game`), `core/src/levels.rs:360` (`levels_need_skills`), `core/src/replay.rs:41-50` (`Run::of`), `core/src/replay.rs:176-196` (`every_solution_plays_again_from_its_text`)
- **Details:**
  ```rust
  // core/src/festivals.rs:8,14,30
  /// One per city, in the order of the worlds. `world` is only the ground they stand on here.
  draft(0, 0, "Fire over the Seine", ...)
  draft(2, 1, "Remember, Remember", ...)

  // core/src/replay.rs:41-49
  pub fn of(sim: &Sim) -> Run {
      Run { world: sim.level.world, index: sim.level.index, ... }
  }

  // core/src/levels.rs:358-362
  for w in whole_game() {
      for lv in w {
          if lv.world == 0 && lv.index == 0 {
              continue;
          }
  ```
  `whole_game()` places the 9 festival levels in row `EVENTS = 3`, while `festivals.rs` sets each festival `Level.world` to `0`, `1`, or `2` (for visual theme) and `index` to `0..=8`. Consequently `Run::of(&sim)` emits classic-level `(world, index)` pairs for every festival replay (failing `level_print` lookup or colliding with classic save slots if resolved via `whole_game()[run.world][run.index]`). Additionally, `core/src/levels.rs:360` accidentally skips `festivals::paris` (`"Fire over the Seine"`) in `levels_need_skills`. The test in `replay.rs:176-196` missed this because it passed `lv` directly instead of resolving `whole_game()[read.world][read.index]`.
- **Recommended Fix:** Separate terrain theme from logical world ID (or add `Run::of_slot(sim, world, index)`), fix `levels_need_skills` to skip only `(EVENTS != row && lv.index == 0)` / match `"First Steps"`, and assert `whole_game()[read.world][read.index]` lookup in `every_solution_plays_again_from_its_text`.

#### `H-03` — Dodging driller levitates into mid-air when already at safe distance (`far >= SAFE`)
- **Severity:** High · **Category:** Correctness / Physics
- **Locations:** `core/src/sim.rs:762-764` (`hoist`), `core/src/sim.rs:767-804` (`act_dodge`)
- **Details:**
  ```rust
  // core/src/sim.rs:762-764
  fn hoist(&self, w: &Walker, dir: i32) -> Option<i32> {
      (0..=HOIST).take_while(|k| self.get(w.x, w.y + k) == Cell::Air).find(|k| self.footing((w.x, w.y + k), dir).is_some())
  }
  // core/src/sim.rs:790-791, 801-803
  let far = (w.x - bx) * dir;
  let next = self.footing((w.x, w.y), dir).filter(|_| far < SAFE || (taken && far < 2 * SAFE));
  ...
  } else if shaft && next.is_none() && self.hoist(w, dir).is_some() {
      w.y += 1;
      wait(w, RUN);
  }
  ```
  When a driller in `State::Dodge` (`shaft == true`) is already at `far >= SAFE` from a second burning fuse (e.g., `nuke()` or multi-bomb setups) with `taken == false`, `.filter(...)` sets `next = None` even though footing exists at `k = 0`. Line 801 checks `self.hoist(w, dir).is_some()` without requiring `far < SAFE` or `hoist > Some(0)`, so `hoist()` returns `Some(0)` and line 802 increments `w.y += 1` into mid-air. Because `shaft` remains `true`, line 770 suppresses gravity, lifting the driller repeatedly until it hangs suspended above ground until the fuse blows.
- **Recommended Fix:** Require `(far < SAFE || (taken && far < 2 * SAFE)) && self.hoist(w, dir).is_some_and(|k| k > 0)` before climbing out of the shaft.

#### `H-04` — Premature level finish when freeing a `Blocking`/`Boost`/`Catch` walker by removing their floor (or assigning `Boost` as last skill)
- **Severity:** High · **Category:** Correctness / Gameplay
- **Locations:** `core/src/sim.rs:447-459` (`Sim::step`), `core/src/sim.rs:521-527`, `core/src/sim.rs:535-541`, `core/src/sim.rs:854-866` (`act_boost`), `core/src/sim.rs:1013-1015` (`frees`)
- **Details:**
  ```rust
  // core/src/sim.rs:447-459
  let busy = self.walkers.iter()
      .filter(|w| w.active() && (!(w.state == State::Blocking || w.helping()) || w.burst.is_some()))
      .count();
  let hope = self.walkers.iter().enumerate().any(|(i, w)| w.helping() && Skill::ALL.iter().any(|s| self.frees(i, *s)));
  self.idle = if busy == 0 { self.idle + 1 } else { 0 };
  if busy == 0 && (!hope || self.nuking || self.idle > PATIENCE) && (self.spawned >= self.level.count || self.nuking) && self.tick > START_DELAY {
      self.finished = true;
  }
  ```
  1. `Blocking` (`sim.rs:525`), `Catch` (`sim.rs:539`), and settled `Boost` (`sim.rs:864`) sleep for `wait(w, 10)` between checking `!self.firm(w.x, w.y - 1)`. When the last busy walker vanishes/removes the floor beneath them and `hope == false`, `busy` hits `0` on 9 of 10 ticks while the walker still sleeps, terminating the level before the released walker can fall and reach the exit.
  2. A newly assigned `Boost` walker walks up to `BOOST_SEARCH = 8` cells yet immediately reports `w.helping() == true`, so assigning `Boost` as the last skill with no other busy walkers ends the level on the very next tick.
  3. `frees(i, skill)` (`sim.rs:1013`) accepts `Skill::Block` (and `Skill::Catch` for a `Boost` helper) because they satisfy `skill.on_ground()`, causing a spurious `PATIENCE = 200` tick (10s) stall even though those skills cannot free a helper.
- **Recommended Fix:** Count a `Blocking`/`Boost`/`Catch` walker as `busy` if `!self.firm(w.x, w.y - 1)` or while a `Boost` walker is still walking to its post; restrict `frees()` to skills that actually transition the walker out of its helper state (excluding `Block` and `Catch` on `Boost`).

---

### Game Loop, State & Crew (`H-05` – `H-08`)

#### `H-05` — Permanent `NaN` camera poisoning on minimized / zero-width window
- **Severity:** High · **Category:** Reliability / Floating-Point Poisoning
- **Locations:** `src/game.rs:1789-1804, 1814, 1844-1849` (`camera_apply`)
- **Details:**
  ```rust
  let (aspect, short) = windows
      .single()
      .map(|w| (w.width() / w.height().max(1.0), w.width().min(w.height())))
      .unwrap_or((16.0 / 9.0, 900.0));
  ...
  let target_k = (1.6 / aspect).max(1.0).powf(0.75) * small;
  if *aspect_k == 0.0 || (*aspect_k - target_k).abs() > 0.3 {
      *aspect_k = target_k;
  }
  *aspect_k += (target_k - *aspect_k) * (1.0 - (-time.delta_secs() * 8.0).exp());
  ```
  `camera_apply` guards `w.height().max(1.0)` but leaves `w.width()` unguarded. On a minimized or `0×0` window, `aspect = 0.0` → `target_k = +inf` → `*aspect_k = +inf` → `target_k - *aspect_k = NaN`. Once restored, `*aspect_k == 0.0` and `(NaN - target_k).abs() > 0.3` are both `false`, so the `Local<f32>` stays `NaN` forever, producing `fit = NaN`, `far = NaN`, and `tf.translation = Vec3(NaN, NaN, NaN)` (permanent black screen until restart).
- **Recommended Fix:** Guard `w.width().max(1.0)` (or return early when `w.width() < 1.0 || w.height() < 1.0`) and add `|| !aspect_k.is_finite()` to the reset condition.

#### `H-06` — Cross-level & post-restart rewind state corruption (level-skip exploit)
- **Severity:** High · **Category:** State Transition Bug / Gameplay Integrity
- **Locations:** `src/rewind.rs:18, 41-50, 77-92, 119-124` (`RewindPlugin`, `record`, `wind_back`), `src/game.rs:1001-1033` (`load_level`)
- **Details:**
  ```rust
  // src/rewind.rs:18
  .add_systems(Update, ((wind_back, record).chain().before(Play), show_pages));
  // src/rewind.rs:43-50
  if tape.active || game.demo || game.film.is_some() { return; }
  let stale = tape.pages.back().is_some_and(|p| p.tick > sim.tick || p.level.name != sim.level.name);
  if stale { tape.pages.clear(); }
  // src/rewind.rs:77-81
  let can = !game.demo && ui.screen == Screen::Play && ui.overlay == Overlay::None;
  let held = keys.any_pressed([KeyCode::Backspace, KeyCode::KeyZ]) || buttons.iter().any(|i| *i == Interaction::Pressed);
  tape.active = can && (held || tape.auto > 0.0) && tape.pages.len() > 1;
  ```
  `load_level` never clears `Tape::pages`, `game.winding`, or `game.ghosts`; `record` skips stale clearing whenever `tape.active || game.demo`; and `wind_back` runs **before** `record` without checking level identity.
  - **Cross-level transplant:** Play Level 1-1 until 1s before winning, enter Level Select (`game.demo == true`), and open any other level (e.g., 3-13 or a festival) while holding `Z`/`Backspace`. On frame 1, `wind_back` sets `tape.active = true` and injects Level 1-1's `Sim` into Level 3-13, awarding completion and stars when 1-1 finishes.
  - **Restart undo:** Pressing `R` while holding `Z` restarts at tick 0, then on the next frame `wind_back` teleports the freshly restarted level back into the abandoned run.
- **Recommended Fix:** Clear `Tape` (and `game.winding`/`game.ghosts`) inside `load_level`, verify `p.level.name == game.sim.level.name && p.tick <= game.sim.tick` (plus a monotonic run generation ID) inside `wind_back`, and ignore `R` while rewinding or cancel rewind on restart.

#### `H-07` — Changing "Scenery detail" or "Quality preset" mid-level makes all ink strokes & flood water invisible (and re-pauses Coach)
- **Severity:** High · **Category:** State Transition / Rendering Desync
- **Locations:** `src/game.rs:996-1038, 2229-2233` (`load_level`, `apply_graphics`), `src/pen.rs:190-239` (`draw_works`), `src/coach.rs:149-158` (`coach`)
- **Details:** Changing "Scenery detail" or "Quality preset" during a level sets `game.decor_dirty = true` (`game.rs:2231`). `load_level` takes the `decor_only` path (`req.is_none()`), skips `game.works_dirty = true` (`game.rs:1024`), and despawns every `LevelEntity` — including `StrokeVis`, `FloodSurface`, and Coach's `Trail`. Because `draw_works` returns immediately when `!game.works_dirty`, all drawn ink bridges/walls/ropes and flood water stay **invisible** while their physics remain active, and Coach sees `trails.is_empty()` and forcibly sets `game.paused = true` and `rig.survey = true`.
- **Recommended Fix:** Set `game.works_dirty = true` in the `decor_only` branch (or tag `StrokeVis`, `FloodSurface`, and `Trail` separately from scenery-only entities so they are preserved).

#### `H-08` — Duplicate name `"Sora"` makes `full_crew()` odd (89), corrupting friendships & producing OOB `friend` index
- **Severity:** High · **Category:** Correctness / Crew State Corruption
- **Locations:** `src/crew.rs:115-116` (`NAMES`), `src/crew.rs:123-131` (`everyone`/`full_crew`), `src/crew.rs:185-196` (`Crew::line_up`)
- **Details:** `"Sora"` appears in both Tokyo (`NAMES[4][2]`) and Seoul (`NAMES[5][3]`), yielding `everyone().count() == 89` (odd). At 88 joined members (`names_left() == 1`), `Crew::line_up` recruits only **1** stranger (length 89), then unconditionally executes `self.members[at * 2..].rotate_right(2)` (`crew.rs:192`), splitting existing pair `(86, 87)` and placing member 86 at odd index `88` with `m.friend = 88 ^ 1 = 89 == self.members.len()` (out of bounds, violating the mutual-friendship invariant). Lines 183–184 (`split_off` immediately chained back) are also a no-op.
- **Recommended Fix:** Replace one duplicate `"Sora"` with a unique name (restoring 90 = even), and rotate by the actual number of newly recruited members (`self.members.len() - known`) rather than hardcoded `2`.

---

### GPU Shaders & Media Recording (`H-09` – `H-12`)

#### `H-09` — Inverted `smoothstep(low, high, x)` (`low > high`) undefined behavior in WGSL shaders
- **Severity:** High · **Category:** GPU / WGSL & WebGL2 Spec Violation
- **Locations:** `src/shaders/detail.wgsl:249`, `src/shaders/liquid.wgsl:37`, `src/shaders/liquid.wgsl:50`
- **Details:**
  ```wgsl
  // src/shaders/detail.wgsl:249
  let crack = smoothstep(0.30, 0.02, s.height);
  // src/shaders/liquid.wgsl:37
  let heat = smoothstep(0.62, 0.22, crust) + 0.12;
  // src/shaders/liquid.wgsl:50
  let foam_fall = smoothstep(0.45, 0.78, streak) * (0.55 + 0.45 * smoothstep(0.0, -4.0, p.y));
  ```
  WGSL (§17.3), SPIR-V, and GLSL ES 3.00 (§8.3) all define `smoothstep(edge0, edge1, x)` as **undefined behavior** when `edge0 >= edge1`. Strict WebGPU/Tint validators reject constant `edge0 >= edge1`, and WebGL2/mobile GPU drivers may produce clamped, inverted, or `NaN` lava heat, waterfall foam, and ember crack glow.
- **Recommended Fix:** Replace with `1.0 - smoothstep(0.02, 0.30, s.height)`, `1.0 - smoothstep(0.22, 0.62, crust)`, and `1.0 - smoothstep(-4.0, 0.0, p.y)`.

#### `H-10` — `fwidth()` called inside non-uniform control flow in `detail.wgsl`
- **Severity:** High · **Category:** GPU / WGSL Uniformity Violation
- **Locations:** `src/shaders/detail.wgsl:204-205` (`fragment`) calling `weave()` at `src/shaders/detail.wgsl:82-92`
- **Details:**
  ```wgsl
  if in.uv_b.y > 0.5 && detail.layers.y < 0.0 {
      let w = weave(local, in.uv_b.y);
      ...
  }
  // inside weave():
  let soft = clamp(length(fwidth(at)) / size, 0.02, 0.6);
  ```
  `in.uv_b.y` is a non-uniform interpolated vertex attribute. Calling `fwidth(at)` inside a branch depending on it violates WGSL Uniformity Analysis (§14.4.4) — rejected by strict WebGPU implementations — and yields undefined derivatives on 2×2 pixel quads straddling garment boundaries on WebGL2/Vulkan/Metal.
- **Recommended Fix:** Compute `let fw = fwidth(local);` once outside the `if` block (matching `lx`/`ly` on lines 192–193) and pass `fw` into `weave()`.

#### `H-11` — Unbounded frame queue and unstoppable post-cancel encoding on desktop (`src/reel.rs`)
- **Severity:** High · **Category:** Media Recording / Memory & Cancellation
- **Locations:** `src/reel.rs:107-137` (`Reel::start`, `shoot`, `cancel`), `src/reel.rs:159-178` (`record`)
- **Details:** `Reel::start` uses an unbounded `std::sync::mpsc::channel()` receiving full cropped RGB8 frames (~14 MB/frame at 4K) at 30 fps. If OpenH264 encoding falls behind CPU/HiDPI load, memory grows without bound. Moreover, `cancel()` drops `self.to`, but `record()` still drains and H.264-encodes every queued and in-flight `Page::Frame` before checking `save` — allowing rapid cancel/restart cycles to spawn multiple overlapping OpenH264 encoder threads.
- **Recommended Fix:** Switch to `sync_channel` with a small bound (dropping frames via `try_send` if full) and share an `Arc<AtomicBool>` cancel flag checked in both the screenshot observer and the `record()` loop.

#### `H-12` — Small window permanently soft-locks comic replay in `Overlay::Film`
- **Severity:** High · **Category:** UI / Playback Soft-Lock
- **Locations:** `src/film.rs:128-150` (`open`), `src/film.rs:212-235` (`direct`), `src/reel.rs:18, 32-37`
- **Details:** `open()` only checks `w.physical_height() == 0`, not `frame(w).z < 64`. On a narrow/small window (e.g., 260×200 logical px where `frame(w).z = 28`), `open()` switches to `Overlay::Film` and starts `Reel::start`, then `direct()` returns early on line 214 *before* checking `Escape`/Cancel/`ui.overlay != Overlay::Film` and *before* spawning the Cancel button — soft-locking the game until resized. Shrinking a window mid-replay also disables cancel and leaves stale WASM `FRAME` coordinates active (`src/reel.rs:18, 32-37`).
- **Recommended Fix:** Require `frame(w).z >= 64` in `open()`, always process `Escape`/Cancel even when the viewport drops below 64 px (cancelling cleanly or skipping only frame capture), and clear/update WASM `FRAME` on shrink.

---

### Web Frontend, CI/CD & Licensing (`H-13` – `H-16`)

#### `H-13` — Video-only `MediaRecorder` paired with audio+video `mimeType` silently breaks recording & leaks tracks on error
- **Severity:** High · **Category:** Web / Cross-Browser Reliability
- **Locations:** `web/index.html:83, 89, 96-108, 119, 140` (with `src/reel.rs:43, 48, 59-65`)
- **Details:** `kind` is selected before calling `zemmingsSound.open()`, preferring strings that explicitly require an audio codec (`mp4a.40.2`, `opus`). When `sound` is `null` (e.g., suspended/interrupted `AudioContext` on iOS Safari), `stream` has only video. On browsers validating codecs at `start()`, `new MediaRecorder(...)` succeeds (`start()` returns `true`), then `job.recorder.start(1000)` throws `NotSupportedError` every frame (swallowed by `.ok()` in `src/reel.rs:43`), and `finish()` silently closes with no clip or error. In `start()`'s `catch` block (`web/index.html:104-108`), `stream.getTracks()` are never `.stop()`ped, leaking live capture tracks.
- **Recommended Fix:** Call `zemmingsSound.open()` first and pick from video-only `KINDS` when `sound` is `null`; call `stream.getTracks().forEach(t => t.stop())` in the `catch` block; handle `recorder.start()` exceptions and notify the user.

#### `H-14` — Async `MediaRecorder.onstop` race kills next recording's audio tap & allows duplicate `#clip` overlays
- **Severity:** High · **Category:** Web / State & DOM Race
- **Locations:** `web/index.html:72, 122-125, 136-189` (with `src/film.rs:240, 256`)
- **Details:** `finish()` sets `job = null` immediately while `j.recorder.stop()` completes asynchronously, and `src/film.rs:256` restores `Overlay::Results` on the same frame. Triggering another replay before `j1.recorder.onstop` fires allows `j1`'s `close(j1)` to call global `window.zemmingsSound.close()` (`taps.clear()`), killing `j2`'s active audio tap. Additionally, `show()` never removes an existing `#clip` before appending a new `<div id="clip">`, causing duplicate IDs, stacked overlays, and stacked capture-phase `keydown` listeners.
- **Recommended Fix:** Return a per-session handle/token from `zemmingsSound.open()` so `close(token)` only removes its own tap, and close/replace any existing `#clip` overlay inside `show()`.

#### `H-15` — Over-broad CI/CD permissions, unpinned actions/`wasm-opt`, and missing release integrity verification
- **Severity:** High · **Category:** CI/CD Supply Chain Security
- **Locations:** `.github/workflows/release.yml:8-9, 18-20, 38-40, 57-61, 105`, `.github/workflows/web.yml:21-32, 42`, `.github/workflows/ci.yml:1-23`
- **Details:**
  - `release.yml:8-9` grants `contents: write` at workflow level to `linux`, `windows`, and `macos` build jobs executing `build.rs` and C++ builds (`openh264-sys2`), though only `publish` writes releases.
  - `ci.yml` omits `permissions:` entirely (inheriting repository defaults instead of `contents: read`).
  - All third-party actions use mutable tags/branches (`dtolnay/rust-toolchain@stable`, `Swatinem/rust-cache@v2`, `taiki-e/install-action@v2`, `softprops/action-gh-release@v2`) rather than full commit SHAs, and `web.yml:28` installs unpinned `wasm-opt`.
  - Release artifacts lack SHA-256 checksums and build provenance attestations.
- **Recommended Fix:** Set `permissions: contents: read` at workflow level (granting `contents: write` only on `publish`), pin all actions to full commit SHAs and pin `wasm-opt` version, and publish `SHA256SUMS` / attestations.

#### `H-16` — macOS release zip omits `LICENSE`/`README.md`, static OpenH264 patent/BSD-2 gap, and missing SIL OFL 1.1 text
- **Severity:** High · **Category:** Packaging & Licensing Compliance
- **Locations:** `Cargo.toml:26`, `Cargo.lock:3432-3446`, `src/reel.rs:161`, `src/ui.rs:193`, `assets/fonts/README.md:1-2`, `LICENSE:1-21`, `.github/workflows/release.yml:28, 47, 88-89`
- **Details:**
  1. `release.yml:88-89` copies `README.md` and `LICENSE` into `dist/`, then archives only `Zemmings.app` (`ditto -c -k --keepParent Zemmings.app ../Zemmings-macos-universal.zip`), dropping both files from the macOS release.
  2. `OpenH264API::from_source()` (`src/reel.rs:161`) statically compiles Cisco's OpenH264 C++ source into desktop binaries. Cisco's H.264 patent-royalty coverage applies only to Cisco's official pre-built binaries, and OpenH264's BSD-2-Clause license/copyright notice is absent from `LICENSE`, `README.md`, and all desktop archives.
  3. `Fredoka-SemiBold.ttf` (48,768 B) is embedded in all desktop and WASM binaries (`src/ui.rs:193`), yet `assets/fonts/README.md` only links to `https://openfontlicense.org` rather than shipping the full SIL OFL 1.1 license text and copyright notice in the repo and release zips.
- **Recommended Fix:** Include `LICENSE`, `README.md`, `THIRD_PARTY_NOTICES.md` (with full SIL OFL 1.1 + OpenH264 BSD-2-Clause texts) inside `Zemmings.app/Contents/Resources` and all release archives, and consider dynamic loading of Cisco's OpenH264 binary or documenting H.264 patent implications.

---

## Medium Severity Findings

| ID | Category | Locations | Summary & Recommended Fix |
| --- | --- | --- | --- |
| `M-01` | Core / Physics | `core/src/sim.rs:569-585, 886-895, 1061-1065, 1100-1102`, `core/src/works.rs:162-170` | Both-way blockers (`PR #30`) still let walkers slip past: (1) `assign` truncates blocker `period`/`wait` before `stand_firm`, moving `seen` backward up to `0.125` cells so trailing walkers pass `> 0.0`; (2) `stand_firm` skips stationary walkers (`from.0 == x`) in the blocker's cell; (3) `act_climb` and `act_rope` skip `anchor_at` on ledge tops. **Fix:** Run `stand_firm` before progress truncation (or compare against pre-truncation `seen`), handle `from.0 == x`, and check `anchor_at` in `act_climb`/`act_rope`. |
| `M-02` | Core / Determinism | `core/src/replay.rs:112-118`, `core/src/works.rs:857-895` | `print_of(lv)` omits `lv.world`, even though `run_water` checks `self.level.world == 2` to quench lava into `Cell::Crust`. Replays pass `level_print` across world-2/non-world-2 edits and silently diverge. **Fix:** Include `lv.world` (or a `lava: bool` physics rule) in `print_of` and bump the `"rules 4"` version tag. |
| `M-03` | Core / Physics | `core/src/works.rs:609-624`, `core/src/sim.rs:502-505`, `core/src/landmarks.rs:68-81`, `core/src/classic.rs:310-323` | `run_hand` unconditionally writes `Cell::Machine` over active walkers when `*swing == 0` (unlike `run_door`'s anti-crush check). Walkers entering a raising bascule/drawbridge get trapped inside and walk through the raised bridge into water/lava. **Fix:** Defer closing while any walker overlaps `g.cells()`, or push walkers safely off the bridge edge. |
| `M-04` | Core / Physics | `core/src/sim.rs:575, 655-697, 708-723, 748-751, 1066-1098`, `core/src/works.rs:591-594` | `w.lined` is only cleared inside `line_up()`, never on `assign`, `start_fall`, or climbing transitions. Lined workers ignore bomb dodging (`alarmed`), trailing walkers pass through lined `Tunnel`/`Climbing` workers, falling walkers skip `pace()` on landing, and `stand_firm` skips lined passengers on wide ride decks. **Fix:** Clear `w.lined = false` whenever transitioning out of `State::Walking`. |
| `M-05` | Core / Physics | `core/src/sim.rs:711-715` | `pace()` uses exclusive range `o.y..w.y`, omitting `y == w.y`. Walkers stepping *up* onto a solid 1-block step freeze forever if a driller works in air directly beneath that solid block. **Fix:** Use `o.y..=w.y` (or guard `!self.firm(nx, w.y)`). |
| `M-06` | Core / Physics | `core/src/sim.rs:903-938` | `act_stairs` omits checking ceiling `self.firm(w.x, w.y + 1)`, stepping diagonally through ceilings; both `act_stairs` and `act_bridge` can overwrite `self.level.exit` with `Cell::Brick` (sealing the exit). **Fix:** Check `!self.firm(w.x, w.y + 1)` in `act_stairs` and protect `entrance`/`exit` cells in both. |
| `M-07` | Core / Physics | `core/src/works.rs:510-531, 540-545` | `run_ride` converts falling walkers landing on a moving ride directly to `State::Walking` without checking `w.fall > MAX_SAFE_FALL`, resetting `w.fall = 0`, or emitting `Landed`/`Splat`. Non-vehicle rides skip `halted()` and upward/sideways collision checks, carrying passengers into solid blocks. **Fix:** Resolve fall impact via normal landing logic and apply collision checks to all rides. |
| `M-08` | Game / Schedule Race | `src/ui.rs:24-35, 386, 1509-1513`, `src/game.rs:46-78, 1903-1959`, `src/pen.rs:19, 133` | `UiPlugin`'s `Update` chain has no ordering vs `GamePlugin`/`PenPlugin`/`RewindPlugin`, allowing same-frame click-through when dismissing modals (`Overlay::Pause`/`Story`/`Help`/`Settings`), a tick race on `Action::UndoFail` (re-finishing before rewind runs), and 1-frame stale HUD flashes on level switches. **Fix:** Order `button_actions` cleanly relative to `wind_back`/`Play`/`use_pen`, consume clicks when closing modals, and set `game.winding = true` + `game.recorded = false` in `UndoFail`. |
| `M-09` | Game / Outro States | `src/game.rs:1473-1529, 1903-2033`, `src/rewind.rs:77`, `src/race.rs:135-153`, `core/src/sim.rs:357-394, 1042-1105`, `core/src/works.rs:82-93, 389-395` | During the `0.8s–5.0s` post-finish outro (after `progress.record` and `race::judge` already wrote saves), pausing freezes `finish()` indefinitely, rewinding a won run desyncs `progress.json`/`ghost-*.json` from `crew`/`story`, and `pick_and_assign`/`use_pen`/`keyboard_play`/HUD buttons mutate `Sim` after finish or mid-rewind. **Fix:** Guard mutators against `sim.finished` and `game.winding`, block rewinding once `sim.finished && sim.success()`, and keep advancing `outro` (or defer save writes until `Results`). |
| `M-10` | UI / Reliability | `src/main.rs:56-58, 89-91, 164-168`, `src/ui.rs:895-897, 1417-1420` | `ui.notice` is only rendered inside `Overlay::Settings`, but `Action::OpenSettings` unconditionally calls `ui.notice.clear()`, erasing CPU-fallback startup notices before users can ever see them. **Fix:** Clear `ui.notice` when *closing* Settings (or render startup notices on the title screen / toast). |
| `M-11` | Persistence / Quota | `src/settings.rs:182-214, 260-293`, `src/crew.rs:98, 134-144, 557`, `src/pen.rs:150-152`, `src/race.rs:150-152` | `Progress::load()` does not clamp `stars` dimensions or mask bits to `0b111` (allowing `"104 of 39"`). `Crew::load()` omits deduplicating `m.cities`, capping `members`/`lost`/`known`/`new`/`name`, and fixing odd-length `friend`; `crew.lost` grows unboundedly on every won level. Desktop `write_json` is non-atomic (silent reset on crash, overwritten by `main.rs:99`), and WASM discards `QuotaExceededError` while storing up to 48 uncapped ghosts + unbounded `Input::Draw` floats. **Fix:** Sanitize all loaded JSON structs, cap `crew.lost` and stroke points, write atomically via temp file + rename on desktop, and handle/surface WASM quota failures. |
| `M-12` | Audio / ECS Leak | `src/audio.rs:251-263, 288, 298-306` | `change_city` spawns `sounds.next` before checking whether `sounds.city` changed, allowing two cities' 3 music layers to overlap when loading completes on a switch frame. Without an audio output device, `AudioSink` is never attached so `leaving` `Music` entities never match `mix` and leak 3 entities per city switch. **Fix:** Check `sounds.city` first (discarding stale `next`), and query `Option<&mut AudioSink>` in `mix` to despawn `leaving` entities without sinks. |
| `M-13` | Audio / Replay | `src/effort.rs:62-66` | `effort::listen` only clears `heard` on backward tick jumps (`now.3 < last.3`), so forward highlight-shot cuts in comic replays trigger spurious bursts of voice SFX (`Halt`, `Phew`, `Yelp`, `Heave`, `Empty`, `Creak`) into recorded clips. **Fix:** Clear `heard` on large forward jumps (e.g., `now.3 > last.3 + 12`) or shot changes. |
| `M-14` | Input / Mobile | `src/game.rs:1711-1749, 1902-1905`, `src/pen.rs:99-137` | (1) Single-frame swipes leave `touch.moved == false` and fire `touch.tap` without checking release distance; (2) slow-frame quick UI taps miss `ui_hits` and bleed through to the world; (3) quick touch taps on landmark gizmos while Pen is active are discarded because `pen.rs:133` only checks `mouse.just_pressed`. **Fix:** Check `t.position().distance(touch.start) <= 14.0` on release, handle touch taps in `pen.rs` (or pass `touch.tap` through), and track press-start UI positions. |
| `M-15` | UI Layout | `src/ui.rs:243, 325-367, 801-916` | Desktop `Overlay::Settings` totals ~761–820 virtual px vertically inside a non-scrolling `center_root`, overflowing 1280×720 / 1366×768 screens (`760–768` virtual px) and clipping the title / "Done" / "Restart now" buttons when the restart warning or wrapped GPU name appears. **Fix:** Add `Overflow::scroll_y()` (or a compact two-column layout). |
| `M-16` | Dev Hooks / Release | `src/main.rs:160`, `src/dev.rs:80-126, 138, 182-214`, `src/game.rs:1001-1033, 1515`, `src/race.rs:149-152`, `src/crew.rs:558` | `DevPlugin` is enabled unconditionally in release builds: negative/`NaN`/`inf` env vars panic `Duration::from_secs_f32`; `ZEMMINGS_PARADE=u64::MAX` overflows `*i + 8`; `ZEMMINGS_AUTOPLAY` writes real `progress.json`/`ghost-*.json`/`crew.json` and stays stuck `true` across subsequent levels; `ZEMMINGS_SHOT`/`STEP`/`DATE` remain exposed in release binaries. **Fix:** Gate dev hooks behind a feature flag or `cfg!(debug_assertions)`, validate durations with `try_from_secs_f32`, reset `game.autoplay = false` in `load_level`, and skip save writes during autoplay. |
| `M-17` | GPU / Shader NaN | `src/shaders/detail.wgsl:192-203, 246-248`, `src/shaders/ink.wgsl:12-21` | Degenerate/grazing triangles or quad helper lanes produce `wn = vec3(0)` → `normalize(vec3(0)) = NaN` in `nl`, turning `triplanar()` black / full lava glow; near-collinear `lx`/`ly` amplify bump vectors by up to `1e24` (`Inf - Inf = NaN`), which `ink.wgsl` spreads across a 3×3 contour neighborhood. **Fix:** Guard `length(wn)` / `length(ln)` with safe fallback `n` / zero bump gradient when below threshold. |
| `M-18` | Terrain Cache | `src/terrain.rs:516-524, 574-581`, `src/game.rs:1405-1413` | `liquid_key()` only hashes `sim.solid(x, y - 1)` instead of `room()` (`(0..y).any(...)`) used by `liquid_mesh()`. Digging a tunnel 2+ cells below a `Cell::Hazard` pool does not invalidate the cache, leaving stale waterfalls hanging across the tunnel. **Fix:** Include `room()` (for hazard cells) in `liquid_key()`. |
| `M-19` | Landmarks / Sync | `src/landmarks.rs:710-733, 772-863` | `breeze()` and `steam()` do not clamp `delta_secs()` or cap `*owed` (tab resume executes tens of thousands of iterations and fills `Particles`), and ignore `settings.particles == 0`. `eased: Local<Vec<f32>>` and `was: Local<Vec<bool>>` persist across level loads, restarts, rewinds, and film cuts, causing doors/sluices to spawn airborne and levers to spin. **Fix:** Clamp `dt`, respect `particles == 0`, and reset `eased`/`was` on level/tick discontinuity. |
| `M-20` | Figures / Sync | `src/figure.rs:265-282, 644-653, 1066-1075, 1182-1192` | `change_clothes()` lacks `Without<Doomed>` (replacing animated limbs mid-death on outfit toggle) and does not reset `w.ghost = false` (dropping `MeshTag(1)` if ever re-dressed as a ghost). Uncapped crowd `spread` pushes ≥14 bunched walkers on one cell behind `BACK = -1.75` or off the front ledge. **Fix:** Add `Without<Doomed>`, reset `w.ghost = false`, and clamp/wrap `spread` within lane bounds. |
| `M-21` | Desktop File Safety | `src/reel.rs:139-145, 180-184` | `Reel::finish(name, ...)` does not sanitize `name` (safe only for current static caller), falls back to `./Zemmings/` in CWD when `video_dir()`/`home_dir()` are both `None`, overwrites same-second collisions via `std::fs::write` non-atomically, and follows symlinks. **Fix:** Sanitize `name`, fail loudly if no user directory exists, use `create_new` / unique suffix (or temp-file + atomic rename), and reject symlinks. |
| `M-22` | Web Audio | `web/index.html:50-76` | `AudioNode.prototype.connect` lacks `try/catch` around tapping and drops `outputIndex` (if tapping throws, speaker playback fails too); misses nodes already connected before `open()`; requires `state === 'running'` synchronously (fails on iOS `'interrupted'` or pending `resume()`); leaks `'closed'` `AudioContext` refs in `contexts`. **Fix:** Wrap tap in `try/catch`, forward `outputIndex`, prune closed contexts, and handle non-running states gracefully. |
| `M-23` | Web Loader | `web/index.html:195, 204, 214, 225-241` | `new TransformStream(...)` runs unconditionally before checking `res.body` (`ReferenceError` on older Safari/Firefox/WebViews); static ES `import` failures bypass `load().catch()`; the 20s timeout removes `#loader` even when `zemmingsReady` is never set (masking slow mobile loads, GLB errors, or panics); non-`Error` rejections render `"undefined"`. **Fix:** Guard `typeof TransformStream !== 'undefined'`, use dynamic `import()` inside `try/catch`, keep an error/retry message on load failure/timeout, and stringify `e?.message ?? String(e)`. |
| `M-24` | CI/CD & Builds | `.github/workflows/ci.yml`, `.github/workflows/release.yml:23,41,62-63,71-86,95-108`, `.github/workflows/web.yml:28-29`, `scripts/build-web.sh:6`, `Cargo.toml:30,32` | (1) 20 root-crate `#[test]` functions across 9 files never run in CI or release; (2) no PR `wasm32` check, `clippy`, `fmt --check`, or `--locked`; (3) `wasm-bindgen = "0.2"` unpinned/unasserted against `web.yml` (`0.2.130`), and `getrandom_backend="wasm_js"` missing from `.cargo/config.toml`; (4) macOS `Info.plist` uses raw `${GITHUB_REF_NAME#v}` (invalid version on `workflow_dispatch` branches and XML injection on `<`/`&`/`>`); (5) `publish` runs on `!cancelled()`, publishing untested or empty releases if `linux` tests or all builds fail. **Fix:** Run full workspace tests/clippy/wasm check in CI, assert `wasm-bindgen` lockfile version, extract & XML-escape version from `Cargo.toml`, and gate `publish` on tests passing + at least one artifact present. |
| `M-25` | Build & Tooling | `build.rs:10,14-22,41-59`, `src/audio.rs:350`, `scripts/build-web.sh:22`, `tools/bake/cities.py:19,1226,1280,1282,1303` | `build.rs` emits `rerun-if-changed` on directories rather than individual `.hdr` files (stale IBL on in-place edits), swallows `read_dir` errors via `.unwrap_or_default()`, and runs `audio()` on wasm targets. `src/audio.rs:350` calls `bytes.to_vec()`, copying **21.12 MiB** of `.ogg` data from `.rodata` to heap (unlike `&'static [u8]` in `src/library.rs:19`). `scripts/build-web.sh:22` mutates git-tracked `web/index.html` via fragile `sed`. `tools/bake/cities.py` uses hardcoded `/tmp/fast`, leaks `mkdtemp()` at import time, and silently renders all 9 cities on a CLI typo. **Fix:** Emit per-file rerun paths, propagate `read_dir` errors, gate `audio()` on non-wasm, pass `&'static [u8]` directly, write `size.json` or build to `dist/`, use `TemporaryDirectory`, and reject unknown city names. |

---

## Low & Informational Findings

- **`L-01` (`core/src/replay.rs:92, 103, 144, 149`, `core/src/sim.rs:386-394`) — Replay parsing edge cases:** `'n' => Input::Nuke` ignores trailing garbage (`"3nGARBAGE"`); `Run::from_text` does not enforce monotonic move ticks (stalling `Replay::step`); `Input::Rate(u32)` casts `*r as i32` (wrapping `> i32::MAX` to negative clamped to `min_rate`); `Sim::nuke()` logs duplicate no-op entries when already nuking.
- **`L-02` (`core/src/works.rs:663, 355, 450`, `core/src/highlights.rs:94-97, 106, 124-128`, `core/src/sim.rs:505-511, 983-993, 1053-1057`, `core/examples/watch.rs:7-8`) — Core minor hazards:** `run_plate` indexes `self.gizmos[target]` unchecked (unlike `run_lever`/`set_off`); public `Gizmo`/`Kind` fields allow `on: 0, off: 0` or `speed: 0` / empty `stops`; `highlights.rs` emits duplicate `Beat::Machine` for `Plate`, checks `w.fall == 3` instead of `>= 3` for gliders, and returns 1 shot when `most == 0`; snow burial leaves stale `w.back`; `act_drill` checks `b == Cell::Steel` rather than `b.solid()` and drops without incrementing `w.fall`; `watch.rs` panics on missing/zero/OOB CLI arguments.
- **`L-03` (`core/src/stars.rs:221-274`, `core/src/highlights.rs:184-203`, `core/src/levels.rs:517`) — Core test coverage & Clippy:** Star and highlight tests only run `all_levels()`, excluding all 9 `event_levels()`; `replay.rs` does not test `whole_game()` lookup; no edge tests exist for extreme/non-finite `Input::Draw` or removing the floor under blockers/helpers. Dynamic Clippy 0.1.100 run also flags `core/src/levels.rs:517:22` (`clippy::type_complexity`).
- **`L-04` (`src/audio.rs:165, 293, 297, 330-342`, `src/effort.rs:35-37, 116-119`) — Minor audio polish:** Frame-1 SFX/ambience uses hardcoded `Sounds.volume = 0.7` before `apply_graphics` runs; muted beds keep decoding at volume 0; `Overlay::Pause` does not duck music; `effort::Heard::new` initializes `again: 0.0` so existing blockers shout `Halt` immediately after rewind.
- **`L-05` (`src/rewind.rs:43-50, 80-90, 105-110`) — Rewind UX & memory:** When `Action::UndoFail` runs on a level failed in `< 8s`, reaching `pages.len() == 1` skips setting `game.paused = true`. `tape.pages` (~15–21 MB) is also retained while in menus/demo.
- **`L-06` (`src/game.rs:1969-2007`, `src/ui.rs:992-1051, 1374-1390, 1591-1600`) — Keyboard & HUD polish:** `Escape` is ignored outside `Screen::Play` (cannot close Settings/Help on menus); `Escape` in Settings or "Close" in Help opened from Pause jumps straight to live play instead of returning to Pause; keys `1..0` select hidden 0-count skills; `button_hover` omits `Action::Coach` from its skip list (1-frame flicker); long hints in portrait phone top HUD bars can push stats off-screen.
- **`L-07` (`src/pen.rs:91-93, 134, 147, 158-175, 337`, `src/story.rs:18, 150`, `src/game.rs:1916-1919, 2082`, `src/race.rs:112`) — Pen/story/race hardening:** Stationary pen preview rebuilds GPU mesh every frame; unclamped zero-window division in `pen.rs`/`game.rs`; `story.json` `Seen` vectors aren't deduplicated or bounds-checked (exact `whole.len() == CITIES.len()` check); `keep_smooth` doesn't guard `hz == 0.0`; `pen::tube` assumes `pts.len() >= 2` (true for all 29 current callers); `Ghost::new` runs synchronously on level load.
- **`L-08` (`src/mp4.rs:19-25, 58-77, 85-128`) — MP4 public API guards:** `Film::add` lacks timestamp monotonicity check (`t - s.at` underflow if called directly outside `reel.rs`); `boxed()`/`stco` cast to `u32` unchecked; `stss` can be empty if no IDR NALU is added; `concat()` doubles peak memory.
- **`L-09` (`src/shaders/detail.wgsl:90, 102, 206`) — Shader minor guards:** `atan2(0.0, 0.0)` is indeterminate at pattern centers/poles; `in.color.a` is read inside `#ifdef VERTEX_UVS_B` without `#ifdef VERTEX_COLORS` (safe for current meshes).
- **`L-10` (`src/crew_page.rs:264-269`, `src/wardrobe.rs:102, 135-140`, `src/figure.rs:250-261`) — Crew/wardrobe minor issues:** Unknown outfit/dance keys display `"No hat"` fallback label; `Item::won` indexes `p.done[self.city / 3]` unchecked (safe after `Progress::load()` padding); `crew.json` keys aren't cross-checked against `Progress::won`.
- **`L-11` (`src/fx.rs:369-517, 562, 612`, `src/figure.rs:683-687, 1294`, `src/crew.rs:459-466`, `src/festival.rs:79-85`, `src/landmarks.rs:496-498, 651-653`, `src/terrain.rs:228-265`, `src/look.rs:215-246`) — FX/animation/calendar/terrain minor items:** Several `Fx::*` arms ignore `settings.particles == 0` and `Fx::Boom` spawns uncapped `PointLight`s; `animate_doomed`/`move_debris`/`fade_flashes` advance while paused; speech bubbles survive rewind; `sync_walkers` has a `w.fall == 0` spawn clamp and dead `* 0.0` expression; pre-2026 dates disable lunar festivals; `Prop::Train` trestle lacks `.max(1)` (safe today, `n = 4`); `Ground::moving` allows duplicate entries; `landmarks.rs` allocates duplicate arrow meshes per gizmo; `build_surfaces` assumes matched power-of-two strip dimensions.
- **`L-12` (`web/index.html:84, 99-101, 111-120, 165-188`) — Web `#clip` hardening:** Missing `recorder.onerror`; unguarded `navigator.canShare` (can leak blob URL + `keydown` listener if it throws); `shut()` revokes `url` synchronously (can cut off an in-flight download / detached video decode); `frame()` lacks `try/catch` and `width > 0` check; `LINK` is hardcoded (mirrored in `src/film.rs:38`); missing favicon causes a `/favicon.ico` 404.
- **`L-13` (`Cargo.toml:13,17`, `Cargo.lock`, `assets/`, `tools/bake/figure.py:619,647`, `tools/bake/foliage.py:206`, `scripts/web-assets.sh:7`) — Dependencies & repository hygiene:** Unused Bevy `"hdr"` feature and default features (`bevy_gilrs`, `bevy_animation`, `bevy_sprite`, `bevy_gizmos`); `dirs` is compiled on wasm; transitive unmaintained crates (`paste 1.0.15` [RUSTSEC-2024-0436], `lewton 0.10.2`, `vec_map 0.8.2`); **67.27 MiB** (70,540,922 B) of generated binaries stored directly in git without LFS; `foliage.glb` (2.49 MiB) and `zemming_lo.glb` write `small=False` (`uint32`/`float32`); `figure.py:619` lacks `< 65535` vertex assertion before `uint16` cast (current max: 4,853); `scripts/web-assets.sh:7` runs `rm -rf "$out"` without guarding empty/root paths.
- **`L-14` (`README.md:135-139`, `tools/bake/*.py`, `build.rs:68-76`, `.github/workflows/release.yml:22`) — Bake script & build hygiene:** `README.md` lists unused `scikit-image` and omits required `fast-simplification`; `hats.py:215` mutates `cast.KEEP` globally on import; `cast.py:594` ignores `Piece.lo`/`hi`; `music.py:155, 255` have degenerate ternaries; `figure.py` documents unused `[preview.png]`; outdated docstrings in `cities.py:3` (`3840x1616` vs `3840x1620`) and `textures.py:1` (plus dead `warp()`); `synth.py:104-105` raises `IndexError` on all-zero signal; `build.rs` lacks `w > 0 && h > 0` / negative HDR clamping (and embeds 603 KiB of f16 IBL on wasm); Linux release job lacks `nasm` for OpenH264 SIMD.

---

## Verified Strengths

- **Zero-dependency deterministic simulation (`core/`):** Pure stdlib, integer tick stepping, no RNG, no `HashMap` ordering nondeterminism, no wall-clock calls; all 29 tests pass cleanly in 4.72s.
- **Exact rewind snapshot & ghost math:** `Sim` clones cleanly with immutable `Arc<Level>` and copy-on-write `Arc<Vec<Move>>`; `stand_firm` reversal timing and `Ghost` `Leg` compression match `Walker::progress(0.0)` exactly.
- **Zero risky `unwrap()`/`expect()` calls in runtime paths:** Only guaranteed-non-empty `pen.rs:296` and compile-time `include_bytes!` font at `ui.rs:194`.
- **Clean asset parity & WebGL2 discipline:** Every audio file (118 `.ogg`), shader, texture strip, sky JPG, and GLB/manifest (`cast.txt` 268 entries, `hats.txt` 19 entries, `zemming` 28 meshes, `foliage` 14 meshes) aligns 1:1 across desktop and web bundles; uniform structs are `Vec4`-only; `Particles` is capped at 5,000; `Debris` is capped per quality setting; `update_render_size` guards `0×0` and clamps to 4096/8192.
- **Valid MP4 container muxer & safe web rendering:** `src/mp4.rs` produces valid fast-start ISO 14496-12/15 boxes (`moov` before `mdat`) with Annex B 3/4-byte parsing; `web/index.html` uses `textContent` for all dynamic strings (no XSS sinks).
- **Safe dependency origins:** All 531 locked packages in `Cargo.lock` originate from `crates.io` (aside from workspace member `zemmings_core`).

---

## Prioritized Remediation Roadmap

1. **Immediate (Correctness, Security & Soft-Locks):** `H-01`, `H-02`, `H-03`, `H-04`, `H-05`, `H-06`, `H-07`, `H-08`, `H-12`, `M-01`, `M-02`.
2. **Next (Web, Media & Shader Spec Compliance):** `H-09`, `H-10`, `H-11`, `H-13`, `H-14`, `M-17`, `M-18`, `M-22`, `M-23`.
3. **CI/CD, Licensing & Persistence Hardening:** `H-15`, `H-16`, `M-08`, `M-09`, `M-11`, `M-16`, `M-24`, `M-25`.
4. **Polish & Maintenance:** `M-03` – `M-07`, `M-10`, `M-12` – `M-15`, `M-19` – `M-21`, and `L-01` – `L-14` (plus running `cargo fmt --all` and fixing `core/src/levels.rs:517` Clippy warning).
