# Frog Crossing Specification

- **Game slug:** `frog-crossing`
- **One-line pitch:** Hop a frog across a busy road and a river of drifting logs, and fill all five home bays before the timer runs out.
- **Players:** 1, human.

## 1. World Geometry

All values are world units. The core never sees pixels.

| Item | Value |
| --- | --- |
| Origin and axes | top-left, +x right, +y down |
| Cell size (`CELL`) | 16.0 |
| Grid | 13 columns (0 to 12) by 13 rows (0 to 12) |
| Field width (`FIELD_W`) | 208.0 (13 * `CELL`) |
| Field height (`FIELD_H`) | 208.0 (13 * `CELL`) |
| Boundary behavior | frog: clamped on land, dies when carried off the field on the river. Lane objects: wrap on a ring (below) |

Column `c` has its center at `x = c * 16 + 8`, so column centers range from 8.0 to 200.0. Row `r` covers `y` in `[r * 16, r * 16 + 16)`.

Rows, from top to bottom:

| Rows | Kind | Notes |
| --- | --- | --- |
| 0 | home row | 5 home bays at columns 0, 3, 6, 9 and 12 (bay index 0 to 4, left to right). Every other column is a hedge |
| 1 to 5 | river | the frog must stand on a log or it drowns |
| 6 | median | safe |
| 7 to 11 | road | the frog dies if a vehicle overlaps it |
| 12 | start | safe |

| Entity | Shape | Size | Start position | Count or limit |
| --- | --- | --- | --- | --- |
| Frog | horizontal interval on one row | half-width 6.0 | column 6, row 12 (`x = 104.0`) | 1 |
| Vehicle | horizontal interval | length per lane (table in section 3) | lane layout | count per lane |
| Log | horizontal interval | length per lane | lane layout | count per lane |

Lane ring: every lane object has a center `x` in `[-32.0, 240.0)`. After moving, `x` is wrapped with `wrap(x) = (x + 32.0).rem_euclid(272.0) - 32.0`. The ring length 272 lets an object leave the field completely before it reappears on the other side.

Collision rules:
- Vehicle versus frog: only on the frog's row. They collide when `|frog_x - vehicle_x| < 6.0 + length / 2` (strict).
- Frog on a river row is supported when some log in that row has `|frog_x - log_x| <= length / 2` (inclusive). Otherwise it drowns.
- Objects never collide with each other.

## 2. Controls

Inputs reach the core as plain data: `Input { up: bool, down: bool, left: bool, right: bool }`. Each field is the held state for this tick. The core stores the previous tick's `Input` and acts only on a rising edge (held now, not held in the previous tick).

| Input | Core field | Effect | Held or pressed |
| --- | --- | --- | --- |
| Up | `input.up` | hop one row up (row - 1) | pressed (rising edge) |
| Down | `input.down` | hop one row down (row + 1), not below row 12 | pressed (rising edge) |
| Left | `input.left` | hop one column left (`x -= 16.0`), clamped to `x >= 8.0` | pressed (rising edge) |
| Right | `input.right` | hop one column right (`x += 16.0`), clamped to `x <= 200.0` | pressed (rising edge) |

- At most one hop per tick. When several rising edges arrive in the same tick, the priority is Up, then Down, then Left, then Right. The others are dropped.
- A hop is allowed only when the frog is alive and the hop cooldown is 0. A hop sets the cooldown to `HOP_COOLDOWN`.
- Up and Down hops snap the frog to the nearest column center first: `col = clamp(round((x - 8.0) / 16.0), 0, 12)`, then `x = col * 16 + 8`. Left and Right hops do not snap.
- The previous input is updated every tick, including ticks where the frog is dead or the hop is refused.
- Inputs are ignored after game over.

Desktop bindings: arrow keys or W/A/S/D. Escape quits. Enter restarts after game over.

Core public API (names are fixed so shells and tests agree):
- `Game::new(seed: u64) -> Game`
- `Game::from_layout(seed: u64, layout: &Layout) -> Result<Game, GameError>`, for tests and scenarios. `Layout { frog: (u8, u8), objects: Vec<ObjectInit>, filled_bays: [bool; 5] }`, with `frog` as `(column, row)`, and `ObjectInit { row: u8, x: f32 }`. The game starts in level 1 with exactly the given objects (rows with no objects stay empty) and the given bays filled. Speeds and lengths come from the lane table. `Layout::default()` is the frog at (6, 12), no objects and no filled bays. Returns `GameError::InvalidLayout` when the frog column is above 12, the frog row is outside 1 to 12, an object row is not a lane row, an object `x` is outside `[-32.0, 240.0)`, or all five bays are filled.
- `Game::tick(&mut self, dt: f32, input: Input) -> Result<(), GameError>`
- Read accessors: `frog() -> Frog { x: f32, row: u8, alive: bool }`, `objects() -> &[LaneObject]` with `LaneObject { row: u8, x: f32, length: f32 }`, `score() -> u32`, `lives() -> u8`, `level() -> u32`, `timer() -> f32`, `bays() -> [bool; 5]`, `phase() -> Phase`.
- `Phase { Playing, GameOver }`. `GameError { NonFiniteDt, InvalidLayout }`.

## 3. Physics and Timing Bounds

| Quantity | Value | Unit |
| --- | --- | --- |
| Maximum step (`MAX_DT`) | 0.05 | seconds |
| Hop cooldown (`HOP_COOLDOWN`) | 0.12 | seconds |
| Life timer (`LIFE_TIME`) | 30.0 | seconds |
| Respawn delay | 1.0 | seconds |
| Start lives (`MAX_LIVES`) | 3 | lives |
| Lane ring length | 272.0 | units |
| Level speed multiplier | `1.0 + 0.15 * (min(level, 6) - 1)` | factor |

Lane table (velocity at level 1, positive is rightward):

| Row | Kind | Velocity (units/s) | Length | Count in `Game::new` |
| --- | --- | --- | --- | --- |
| 11 | vehicle | -24.0 | 16.0 | 3 |
| 10 | vehicle | +32.0 | 16.0 | 3 |
| 9 | vehicle | -40.0 | 16.0 | 4 |
| 8 | vehicle | +28.0 | 32.0 | 2 |
| 7 | vehicle | -56.0 | 16.0 | 2 |
| 5 | log | +20.0 | 48.0 | 3 |
| 4 | log | -28.0 | 32.0 | 4 |
| 3 | log | +36.0 | 64.0 | 2 |
| 2 | log | -24.0 | 48.0 | 3 |
| 1 | log | +32.0 | 32.0 | 3 |

Lane velocity in level `n` is the table velocity times the level speed multiplier. All objects in one lane share that velocity.

`Game::new` layout: for each lane in the table order above (row 11 first, row 1 last), draw `offset = next_range(272) as f32`, then place the lane's `count` objects at `wrap(offset + i * 272.0 / count)` for `i` in `0..count`. No other random draws happen in `Game::new` or `tick`.

Rules the core must follow:
- `tick(dt, input)` clamps `dt` to `[0, MAX_DT]` at the top, before any use. Negative `dt` is treated as 0. Non-finite `dt` returns `GameError::NonFiniteDt` and leaves the state unchanged.
- All randomness comes from the seeded `Rng` stored in `Game`. The same seed and inputs always produce the same state.
- Integration order per tick, with the clamped `dt`:
  1. If phase is `GameOver`, return `Ok(())` with no change.
  2. Decrease the hop cooldown and the respawn timer by `dt`, and the life timer by `dt` while the frog is alive. None goes below 0.
  3. Move every lane object by `velocity * dt`, then wrap.
  4. Drift: if the frog is alive and on a river row, `frog_x += lane_velocity * dt` for its row.
  5. Hop: apply at most one hop from the rising edges (section 2). An Up hop to a row smaller than the furthest row reached this life adds 10 points and updates the furthest row. Then store this tick's input as the previous input.
  6. Checks, only if the frog is alive, in this order:
     1. Row 0: resolve the home row (section 4).
     2. Road row: if any vehicle in the row collides with the frog, the frog dies.
     3. River row: if `frog_x` is outside `[0.0, FIELD_W)`, the frog dies. Otherwise, if no log supports it, the frog dies.
     4. If the life timer is 0, the frog dies.
  7. Respawn: if the frog is dead, lives are above 0 and the respawn timer is 0, place the frog at column 6, row 12. Then set the life timer to `LIFE_TIME`, the cooldown to 0 and the furthest row to 12.
- Numeric bounds: lane object `x` stays in `[-32.0, 240.0)`. A live frog has `x` in `[0.0, FIELD_W)` and a row from 1 to 12. Score uses `u32` with saturating addition.

## 4. Win and Loss States

| State | Condition | Result |
| --- | --- | --- |
| Playing | initial state | ticks advance |
| Win | none, levels continue without end | not applicable |
| Loss (`GameOver`) | the frog dies and `lives` is 0 after the decrement | ticks are ignored, score, level and bays stay readable |

Home row resolution (step 6.1): the frog's column is `col = round((x - 8.0) / 16.0)`, which is exact because an Up hop snaps.
- Column is a bay (0, 3, 6, 9 or 12) and that bay is empty: the bay is filled. Add 50 points plus `10 * floor(life timer)` points. Then the frog returns to column 6, row 12, with the life timer at `LIFE_TIME`, cooldown 0 and furthest row 12. Lives are unchanged.
- Column is a bay that is already filled, or a hedge column: the frog dies.
- When the fill makes all five bays full: add 1000 points, increase `level` by 1, and clear all bays. Lane objects keep their positions. Their velocities use the new level multiplier from the next tick.

Frog death: `lives -= 1`, the frog becomes not alive, and the respawn timer is set to 1.0. If `lives` is 0, the phase becomes `GameOver` immediately and no respawn happens. Lane objects keep moving while the frog is dead.

Scoring summary: 10 per forward hop to a new furthest row in this life, 50 per bay, 10 per whole second left on the life timer when a bay is filled, and 1000 per level cleared. Points from a hop are added before the checks in step 6, so a hop that ends in death still scores.

Restart: the shell builds a new `Game::new(seed)` with a fresh seed. Nothing carries over.

## 5. Acceptance Criteria

1. WHEN a game is created with `Game::new(seed)`, THE game SHALL have phase `Playing`, 3 lives, score 0, level 1, no bays filled, the life timer at 30.0, the frog alive at column 6, row 12, and the lane object counts from the lane table.
2. WHEN Up is pressed (a rising edge) while the frog is alive and the cooldown is 0, THE frog SHALL move one row up, and SHALL score 10 points if that row is a new furthest row for this life.
3. WHEN an input is held for several ticks, THE game SHALL hop at most once, on the first tick.
4. WHEN Left or Right would move the frog past column 0 or column 12, THE frog SHALL stay at the edge column.
5. WHEN the frog shares a road row with an overlapping vehicle, THE frog SHALL die.
6. WHEN the frog is on a river row and no log supports it, THE frog SHALL die.
7. WHEN the frog is on a log, THE frog SHALL move with the log's velocity, and SHALL die if it is carried outside `[0.0, FIELD_W)`.
8. WHEN the frog hops into an empty home bay, THE game SHALL fill the bay, add 50 plus `10 * floor(timer)` points, and return the frog to the start.
9. WHEN the frog hops into a hedge column or a filled bay, THE frog SHALL die.
10. WHEN the fifth bay is filled, THE game SHALL add 1000 points, increase the level by 1 and clear the bays.
11. WHEN the life timer reaches 0, THE frog SHALL die.
12. WHEN the frog dies and lives remain, THE game SHALL respawn it at the start after 1.0 second with a full timer.
13. WHEN the frog dies with no lives left, THE game SHALL set phase `GameOver` and ignore all later ticks.
14. WHEN the game is created with seed `S` and replays the same inputs twice, THE game SHALL end in identical states.
15. WHEN `tick` receives a `dt` larger than `MAX_DT`, THE game SHALL advance by `MAX_DT`.
16. WHEN `tick` receives a non-finite `dt`, THE game SHALL return `GameError::NonFiniteDt` and leave the state unchanged.
17. WHEN `from_layout` receives an invalid layout, THE game SHALL return `GameError::InvalidLayout`.

Replay scenarios in `scenarios.md` name the criterion they prove in the `Proves` column. Criteria 3, 9 (filled bay) and 17 are covered by unit tests.

## 6. Pre-Code Invariants

| ID | Invariant | Check by |
| --- | --- | --- |
| INV-1 | A live frog has a row from 1 to 12 and `x` in `[0.0, FIELD_W)`. On rows 6 to 12 its `x` is in `[8.0, 200.0]` | proptest |
| INV-2 | Every lane object has `x` in `[-32.0, 240.0)` | proptest |
| INV-3 | Score never decreases | proptest |
| INV-4 | `lives` is within `0..=MAX_LIVES`, and `phase == GameOver` if and only if `lives == 0` | proptest and Kani |
| INV-5 | The life timer is within `[0.0, LIFE_TIME]` | proptest |
| INV-6 | Fewer than 5 bays are filled after every tick | proptest and Kani |
| INV-7 | A game in `GameOver` never changes on later ticks | proptest |
| INV-8 | Ticking with `dt > MAX_DT` gives the same state as ticking with `MAX_DT` | proptest |
| INV-9 | The hop target function keeps the frog column in `0..=12` and the row in `0..=12` for every start cell and direction | Kani |
| INV-10 | Lane object counts never change in games built with `Game::new` | proptest |

Input generators for proptest: seed `any::<u64>()`, `dt` in `0.0..=0.2` (including values above `MAX_DT`), input sequences of up to 900 frames with each of the four booleans random per frame.

Kani scope, with no float physics modelled:
- The pure hop target function on `(column, row, direction)` with column and row in `0..=12` (INV-9).
- The pure bay-fill function on `([bool; 5], column)`, returning fill, death or level clear (INV-6).
- The lives and phase transition on frog death with `lives` in `0..=MAX_LIVES` (INV-4).
- Use `#[kani::unwind(6)]`.

## Consistency Checklist

- [x] Ranges are written as half-open or closed explicitly, and the rules use the same forms: `[0.0, FIELD_W)` for the frog, `[-32.0, 240.0)` for lane objects.
- [x] Start, respawn and spawn positions satisfy the invariants when created. The frog starts and respawns at `x = 104.0`, row 12. `Game::new` objects are placed through `wrap`, and `from_layout` rejects anything outside the bounds.
- [x] Every constant used in a rule appears in a table with a value and a unit.
- [x] Each expected value in `scenarios.md` follows from the integration order in section 3. Hand-computed floats carry a tolerance.
- [x] Every random draw states its order and range (`Game::new` lane offsets only).
- [x] Tests can build any state a scenario needs through `Game::from_layout`.
- [x] The public API names that shells and tests depend on are listed in section 2.

## 7. Out of Scope

- Turtles that dive, crocodiles, snakes, bonus flies and a lady frog.
- Extra lives, a high-score table and sound. Shells may add sound without core changes.
- Hop animation. A hop moves the frog in a single tick.
- More than one player.
