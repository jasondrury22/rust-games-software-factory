# Space Attack Replay Scenarios

Each row is one deterministic headless replay: create the game, feed the input sequence at a fixed `dt`, run exactly `frames` ticks, then compare the final state to the expected outcome. Each row becomes one replay test in `core`.

## Conventions

- **Seed:** unsigned 64-bit integer passed to `Game::new(seed)` or `Game::from_layout(seed, shards)`.
- **dt:** `0.016666668` (1/60) unless stated. It never exceeds `MAX_DT`.
- **Input sequence:** comma-separated `<input>@<start>-<end>` segments, zero-based inclusive frames. `none` means no input. Inputs: `Left`, `Right`, `Thrust`, `Fire`.
- **Layout:** `from_layout` shards written as `Size@(x,y) v(vx,vy)`. The ship starts at (160, 120), angle `3*PI/2`, with 3 lives.
- **Tolerance:** floats are compared with `+/-0.001` unless a range is given.

## Scenario Table

| ID | Seed | Layout | Input sequence | Frames | Expected outcome | Proves |
| --- | --- | --- | --- | --- | --- | --- |
| SC-1 | `1` | `Game::new` | `none` | `60` | phase `Playing`, score 0, lives 3, wave 1, 4 large shards alive, ship at (160, 120) | AC 1 |
| SC-2 | `42` | `Game::new` | `Left@0-29` | `30` | ship angle = `3*PI/2 - 1.75` = 2.96239 | AC 2 |
| SC-3 | `42` | `Game::new` | `Thrust@0-59` | `60` | ship x = 160, ship y between 50 and 75, ship speed between 110 and 120, speed at most 180 | AC 3 |
| SC-4 | `42` | `Game::new` | `Fire@0-5, Fire@20` | `30` | bullets alive = 2 (one at frame 0, one at frame 20, none from frames 1 to 5 because of the cooldown) | AC 4 |
| SC-5 | `42` | `Game::new` | `Fire@0` | `70` | bullets alive = 0 | AC 5 |
| SC-6 | `7` | `Large@(160,60) v(0,0)` | `Fire@0` | `20` | score 20, 2 medium shards alive, bullets alive 0, lives 3, phase `Playing` | AC 6 |
| SC-7 | `7` | `Small@(160,60) v(0,0)` | `Fire@0` | `20` | score 100, 0 shards alive, bullets alive 0, wave 1 | AC 7 |
| SC-8 | `7` | `Large@(160,120) v(0,0)` | `none` | `1` | lives 2, ship not alive, phase `Playing` | AC 8 |
| SC-9 | `7` | `Large@(160,120) v(0,0)` | `none` | `3600` | phase `GameOver`, lives 0, score 0 | AC 9, AC 10 |
| SC-10 | `7` | `Small@(160,60) v(0,0)` | `Fire@0` | `120` | score 100, wave 2, 5 large shards alive, lives 3 | AC 11 |
| SC-11 | `3` | `Medium@(100,200) v(40,0)` | `none` | `1` with `dt = 0.05` | shard at (102.0, 200.0) | AC 14 |
| SC-12 | `3` | `Medium@(100,200) v(40,0)` | `none` | `1` with `dt = 10.0` | shard at (102.0, 200.0), same state as SC-11 | AC 14, INV-8 |
| SC-13 | `3` | `Medium@(100,200) v(40,0)` | `none` | `1` with `dt = NaN` | `tick` returns `NonFiniteDt`, state equal to the state before the call | AC 15 |
| SC-14 | `3` | `Medium@(318,100) v(60,0)` | `none` | `10` | shard x = 318 + 60 * 10/60 - 320 = 8.0 (wrapped), y = 100, 1 shard alive | AC 16 |

SC-9 reasoning: the stationary large shard sits on the ship start. The ship dies on frame 0, respawns after 1.5 seconds with 3.0 seconds of invulnerability, then dies again when invulnerability ends. Three lives are used well inside 3600 frames (60 seconds).

SC-10 reasoning: the bullet reaches the small shard around frame 11, the 1.0 second wave break ends around frame 71, and wave 2 spawns `min(3 + 2, 10)` = 5 large shards on the side edges, at least 160 units from the ship.

## Determinism Pair (required)

| ID | Seed | Layout | Input sequence | Frames | Expected outcome | Proves |
| --- | --- | --- | --- | --- | --- | --- |
| DET-1 | `12345` | `Game::new` | `Left@0-39, Thrust@20-199, Fire@50-300, Right@320-399, Thrust@400-499, Fire@420-599` | `600` | Two independent runs end in equal state, and the state differs from a run with seed `12346` | AC 13 |

## Boundary Cases

| ID | Seed | Layout | Input sequence | Frames | Expected outcome | Proves |
| --- | --- | --- | --- | --- | --- | --- |
| BND-1 | `1` | `Game::new` | `Thrust@0-599` | `600` | every ship, bullet and shard center is inside the field, ship speed at most 180 | INV-1, INV-4 |
| BND-2 | `5` | `Game::new` | `Fire@0-899` | `900` | bullets alive never exceeds 4 at any frame | INV-5 |
| BND-3 | `7` | `Large@(160,120) v(0,0)` | `Fire@0-10` after frame 3600 | `3700` | after `GameOver`, state at frame 3700 equals state at frame 3600 | INV-7 |
