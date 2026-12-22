# Space Attack Specification

- **Game slug:** `space-attack`
- **One-line pitch:** Rotate and thrust a small ship in a wrapping arena, shoot drifting rock shards that split into smaller ones, and survive wave after wave.
- **Players:** 1, human.

## 1. World Geometry

All values are world units. The core never sees pixels.

| Item | Value |
| --- | --- |
| Origin and axes | top-left, +x right, +y down |
| Field width (`FIELD_W`) | 320.0 |
| Field height (`FIELD_H`) | 240.0 |
| Boundary behavior | wrap on all four sides for ship, bullets and shards |

Wrap rule: after movement, `x` is mapped into `[0, FIELD_W)` and `y` into `[0, FIELD_H)` with `rem_euclid`. Collisions use the unwrapped distance between centers (no collision across the wrap seam).

Angles are radians in `[0, 2*PI)`. Angle 0 points along +x. Because +y is down, increasing the angle turns the ship clockwise on screen. Heading vector is `(cos a, sin a)`.

| Entity | Shape | Size | Start position | Count or limit |
| --- | --- | --- | --- | --- |
| Ship | circle | radius 6.0 | (160.0, 120.0), heading `3*PI/2` (up), velocity 0 | 1 |
| Bullet | circle | radius 1.5 | ship center + heading * 6.0 at the moment of firing | at most `MAX_BULLETS` = 4 alive |
| Large shard | circle | radius 20.0 | wave spawn (see section 3) | wave size, at most 10 |
| Medium shard | circle | radius 12.0 | position of the destroyed large shard | from splits |
| Small shard | circle | radius 6.0 | position of the destroyed medium shard | from splits |

At most 40 shards are alive at once (10 large split into 20 medium, then 40 small).

Collision rules:
- Bullet versus shard: circles overlap when `distance <= r_bullet + r_shard`. On contact the bullet is removed, the shard is destroyed and splits (section 4).
- Ship versus shard: circles overlap when `distance <= r_ship + r_shard`, only while the ship is alive and not invulnerable. On contact the ship is destroyed. The shard is not affected.
- Shards do not collide with each other. Bullets do not collide with the ship.
- One bullet destroys at most one shard. One shard is destroyed at most once per tick. When a bullet overlaps several shards, the one with the lowest index in the shard list is destroyed.

## 2. Controls

Inputs reach the core as plain data: `Input { left: bool, right: bool, thrust: bool, fire: bool }`. All four are held inputs, sampled once per tick.

| Input | Core field | Effect | Held or pressed |
| --- | --- | --- | --- |
| Left | `input.left` | angle decreases by `TURN_SPEED * dt` (counter-clockwise on screen) | held |
| Right | `input.right` | angle increases by `TURN_SPEED * dt` | held |
| Thrust | `input.thrust` | acceleration of `THRUST` along the heading | held |
| Fire | `input.fire` | spawn one bullet if cooldown is 0 and fewer than `MAX_BULLETS` are alive | held, limited by cooldown |

Desktop bindings: Left/A, Right/D, Up/W for thrust, Space for fire, Escape quits, Enter restarts after game over.
Conflicting inputs: Left and Right together cancel (no rotation).
Inputs are ignored while the ship is destroyed, and after game over.

Core public API (names are fixed so shells and tests agree):
- `Game::new(seed: u64) -> Game`
- `Game::from_layout(seed: u64, shards: &[ShardInit]) -> Game`. Builds a game in wave 1 with the ship at its start state and exactly the given shards, and spawns no wave 1 shards. Used by tests and scenarios. `ShardInit { size: ShardSize, pos: (f32, f32), vel: (f32, f32) }`.
- `Game::tick(&mut self, dt: f32, input: Input) -> Result<(), GameError>`
- Read accessors for ship (position, velocity, angle, alive, invulnerable), bullets, shards, `score()`, `lives()`, `wave()`, `phase()`.
- `Phase { Playing, GameOver }`, `ShardSize { Large, Medium, Small }`.

## 3. Physics and Timing Bounds

| Quantity | Value | Unit |
| --- | --- | --- |
| Maximum step (`MAX_DT`) | 0.05 | seconds |
| Turn speed (`TURN_SPEED`) | 3.5 | rad/s |
| Thrust acceleration (`THRUST`) | 140.0 | units/s^2 |
| Drag (`DRAG`) | 0.4 | 1/s |
| Ship max speed (`MAX_SPEED`) | 180.0 | units/s |
| Bullet speed | 260.0 | units/s |
| Bullet lifetime | 1.0 | seconds |
| Fire cooldown | 0.2 | seconds |
| Large shard speed (min, max) | 20.0, 40.0 | units/s |
| Medium shard speed (min, max) | 35.0, 65.0 | units/s |
| Small shard speed (min, max) | 55.0, 95.0 | units/s |
| Respawn delay after ship destroyed | 1.5 | seconds |
| Invulnerability after respawn | 3.0 | seconds |
| Wave break after last shard destroyed | 1.0 | seconds |
| Start lives | 3 | lives |
| Maximum lives (`MAX_LIVES`) | 5 | lives |

Rules the core must follow:
- `tick(dt, input)` clamps `dt` to `[0, MAX_DT]` at the top, before any use. Negative `dt` is treated as 0. Non-finite `dt` returns `GameError::NonFiniteDt` and leaves state unchanged.
- All randomness comes from the seeded `Rng` stored in `Game`. The same seed and inputs always produce the same state.
- Integration order per tick, with the clamped `dt`:
  1. If phase is `GameOver`, return `Ok(())` with no change.
  2. Decrease timers (fire cooldown, bullet ages, respawn timer, invulnerability timer, wave break timer) by `dt`, not below 0.
  3. Ship input, only if alive: apply rotation, then if thrust, `v += heading * THRUST * dt`. Then `v *= max(0, 1 - DRAG * dt)`. Then if `|v| > MAX_SPEED`, scale `v` to length `MAX_SPEED`. Then `pos += v * dt` and wrap.
  4. Fire: if alive, `input.fire`, cooldown is 0 and bullets alive < `MAX_BULLETS`, spawn a bullet with velocity `heading * 260.0` (it does not inherit ship velocity) and set cooldown to 0.2.
  5. Move bullets by `v * dt` and wrap. Remove bullets whose age is at least the lifetime.
  6. Move shards by `v * dt` and wrap.
  7. Bullet versus shard collisions in bullet list order. Apply score and splits.
  8. Ship versus shard collision. If hit, destroy the ship (section 4).
  9. Respawn: if the ship is destroyed, lives > 0 and the respawn timer reached 0, place the ship at its start state with invulnerability 3.0.
  10. Wave check: if no shards remain and no wave break is running, start the wave break timer. When the wave break timer reaches 0, increment the wave number and spawn the next wave.
- Wave `n` (starting at 1) has `min(3 + n, 10)` large shards. Spawn order and random draws per shard, in this order: `side = next_range(2)` (0 puts `x = 0.0`, 1 puts `x = FIELD_W`), `y = next_range(240) as f32`, direction `next_range(360)` degrees converted to radians, speed `min + (next_range(1001) as f32 / 1000.0) * (max - min)` using the large shard range. Spawning on the vertical edges keeps new shards at least 160 units from the ship start.
- Split children: for each of the two children, draw direction `next_range(360)` degrees, then speed from the child size range with the same formula. Children start at the parent position. The first child is drawn before the second.
- Numeric bounds: all positions stay inside the field after wrap, ship speed never exceeds `MAX_SPEED`, score uses `u32` with saturating addition.

## 4. Win and Loss States

| State | Condition | Result |
| --- | --- | --- |
| Playing | initial state | ticks advance |
| Win | none, the game has no win state | not applicable |
| Loss (`GameOver`) | the ship is destroyed and `lives` is 0 after the decrement | ticks are ignored, score and wave stay readable |

Ship destroyed: `lives -= 1`, the ship becomes not alive, velocity is cleared, and the respawn timer is set to 1.5. If `lives` is 0, phase becomes `GameOver` immediately and no respawn happens. Existing bullets and shards keep moving until game over.

Shard destroyed: a large shard splits into 2 medium shards, a medium shard into 2 small shards, a small shard into nothing.

Scoring: large 20, medium 50, small 100. Each time the score crosses a multiple of 5000, `lives = min(lives + 1, MAX_LIVES)`.

Restart: the shell builds a new `Game::new(seed)` with a fresh seed. Nothing carries over, including the score.

## 5. Acceptance Criteria

1. WHEN a game is created with `Game::new(seed)`, THE game SHALL have phase `Playing`, 3 lives, score 0, wave 1, and exactly 4 large shards, each on the left or right edge.
2. WHEN `Left` is held for 30 frames at `dt = 1/60`, THE ship angle SHALL decrease by `TURN_SPEED * 0.5` radians (1.75), wrapped into `[0, 2*PI)`.
3. WHEN `Thrust` is held with no other input, THE ship SHALL accelerate along its heading and its speed SHALL never exceed `MAX_SPEED`.
4. WHEN `Fire` is held, THE game SHALL spawn at most one bullet per 0.2 seconds and at most 4 bullets alive at once.
5. WHEN a bullet lives for 1.0 second, THE game SHALL remove it.
6. WHEN a bullet touches a large shard, THE game SHALL remove the bullet, remove the shard, add 20 to the score and add 2 medium shards at the shard position.
7. WHEN a bullet touches a small shard, THE game SHALL add 100 to the score and add no shards.
8. WHEN the ship touches a shard while alive and not invulnerable, THE game SHALL decrease lives by 1 and mark the ship destroyed.
9. WHEN the ship is destroyed and lives remain, THE game SHALL respawn the ship at the start state after 1.5 seconds and keep it invulnerable for 3.0 seconds.
10. WHEN the ship is destroyed and lives reach 0, THE game SHALL set phase to `GameOver` and ignore all later ticks.
11. WHEN the last shard is destroyed, THE game SHALL wait 1.0 second, then start wave `n + 1` with `min(3 + n + 1, 10)` large shards.
12. WHEN the score crosses a multiple of 5000, THE game SHALL add one life, capped at `MAX_LIVES`.
13. WHEN the game is created with seed `S` and replays the same inputs twice, THE game SHALL end in identical states.
14. WHEN `tick` receives a `dt` larger than `MAX_DT`, THE game SHALL advance by `MAX_DT`.
15. WHEN `tick` receives a non-finite `dt`, THE game SHALL return `GameError::NonFiniteDt` and leave the state unchanged.
16. WHEN an object crosses a field edge, THE game SHALL wrap it to the opposite edge.

Replay scenarios in `scenarios.md` name the criterion they prove in the `Proves` column.

## 6. Pre-Code Invariants

| ID | Invariant | Check by |
| --- | --- | --- |
| INV-1 | Ship, bullet and shard centers lie in `[0, FIELD_W) x [0, FIELD_H)` after every tick | proptest |
| INV-2 | Score never decreases | proptest |
| INV-3 | `lives` is within `0..=MAX_LIVES`, and `phase == GameOver` if and only if `lives == 0` | proptest and Kani |
| INV-4 | Ship speed is at most `MAX_SPEED` | proptest |
| INV-5 | Bullets alive is at most `MAX_BULLETS`, and each bullet age is below the lifetime | proptest |
| INV-6 | Shards alive is at most 40 in games built with `Game::new` | proptest |
| INV-7 | A game in `GameOver` never changes on later ticks | proptest |
| INV-8 | Ticking with `dt > MAX_DT` gives the same state as ticking with `MAX_DT` | proptest |
| INV-9 | The extra-life function keeps `lives` in `0..=MAX_LIVES` for any score step | Kani |

Input generators for proptest: seed `any::<u64>()`, `dt` in `0.0..=0.2` (including values above `MAX_DT`), input sequences of up to 900 frames with each of the four booleans random per frame.
Kani scope: the pure function that applies a score gain and returns the new score and lives (`score` below 100000, gain in `{20, 50, 100}`, `lives` in `0..=MAX_LIVES`), plus the lives and phase transition on ship destruction (`lives` in `0..=MAX_LIVES`). `#[kani::unwind(4)]`. No float physics is modelled.

## 7. Out of Scope

- Saucers, hyperspace, power-ups and a high-score table.
- Sound. Shells may add it without core changes.
- Ship velocity inheritance by bullets, and shard to shard collisions.
- Networking and more than one player.
