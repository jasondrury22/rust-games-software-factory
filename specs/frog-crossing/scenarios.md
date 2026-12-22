# Frog Crossing Replay Scenarios

Each row is one deterministic headless replay: create the game, feed the input sequence at a fixed `dt`, run exactly `frames` ticks, then compare the final state to the expected outcome. Each row becomes one replay test in `core`.

## Conventions

- **Seed:** unsigned 64-bit integer passed to `Game::new(seed)` or `Game::from_layout(seed, &layout)`.
- **dt:** `0.016666668` (1/60) unless stated. It never exceeds `MAX_DT`.
- **Input sequence:** comma-separated `<input>@<frames>` segments, with zero-based frame numbers. `Up@0` holds Up for frame 0 only. `Up@0,10,20` holds it on frames 0, 10 and 20. `Left@0-29` holds it for frames 0 to 29 inclusive. `none` means no input. Inputs not listed are released, so every listed single frame is a rising edge.
- **Layout:** `new` means `Game::new(seed)`. Otherwise the layout is written as `frog (col,row)`, then the objects as `row r x=X`, then filled bays as `bays [..]`. Omitted parts use `Layout::default()`: frog (6,12), no objects, no filled bays. `empty` means `Layout::default()`.
- **Tolerance:** floats are compared with `+/-0.01` unless a range is given.
- **Proves:** the acceptance criterion from `spec.md`, or an invariant ID.

## Scenario Table

| ID | Seed | Layout | Input sequence | Frames | Expected outcome | Proves |
| --- | --- | --- | --- | --- | --- | --- |
| SC-1 | `1` | `new` | `none` | `60` | phase `Playing`, lives 3, score 0, level 1, no bays filled, frog alive at x 104.0, row 12, timer 29.0, object counts per row 3,3,4,2,2,3,4,2,3,3 for rows 11,10,9,8,7,5,4,3,2,1 | AC 1 |
| SC-2 | `1` | `empty` | `Up@0` | `1` | frog alive at row 11, x 104.0, score 10 | AC 2 |
| SC-3 | `1` | `empty` | `Up@0,10,20,30,40,50` | `60` | frog alive at row 6, score 60 | AC 2 |
| SC-4 | `1` | `empty` | `Up@0,10,20,30,40,50,60` | `61` | the 7th hop lands on river row 5 with no logs: lives 2, frog not alive, score 70 | AC 6 |
| SC-5 | `1` | `row 11 x=104` | `Up@0` | `1` | the vehicle moves to 103.6, overlaps the frog at 104.0 (distance 0.4 < 14): lives 2, frog not alive, score 10 | AC 5 |
| SC-6 | `1` | `row 11 x=74` | `Up@0` | `1` | the vehicle moves to 73.6 (distance 30.4, not below 14): frog alive at row 11, lives 3, score 10 | AC 5 |
| SC-7 | `1` | `row 5 x=104` | `Up@0,10,20,30,40,50,60` | `121` | at frame 60 the log is at 124.33 and supports the frog at 104.0 (distance 20.33, at most 24). After 60 more ticks of drift: frog alive at row 5, x 124.0, score 70 | AC 7 |
| SC-8 | `1` | `row 5 x=104` | `Up@0,10,20,30,40,50,60` | `400` | the log carries the frog to x 208.0 or more at about frame 372: lives 2, frog not alive (respawn is due at about frame 432) | AC 7 |
| SC-9 | `1` | `empty` | `none` | `1830` | the life timer runs out at about frame 1800: lives 2, frog not alive | AC 11 |
| SC-10 | `1` | `empty` | `none` | `1900` | the frog respawned at about frame 1860: frog alive at x 104.0, row 12, lives 2, timer between 28.0 and 30.0 | AC 12 |
| SC-11 | `1` | `empty` | `none` | `5600` | three timer deaths at about frames 1800, 3660 and 5520: phase `GameOver`, lives 0, score 0 | AC 13 |
| SC-12 | `1` | `frog (6,1), row 1 x=104` | `Up@0` | `1` | log at 104.53, the frog drifts to 104.53, then the Up hop snaps it to column 6 and lands in empty bay 2. Score 10 + 50 + 10 * 29 = 350. Bay 2 filled, frog alive at x 104.0, row 12, timer 30.0, lives 3 | AC 8 |
| SC-13 | `1` | `frog (5,1), row 1 x=88` | `Up@0` | `1` | the frog lands on hedge column 5: lives 2, frog not alive, score 10, no bays filled | AC 9 |
| SC-14 | `1` | `frog (9,1), row 1 x=152, bays [T,T,T,F,T]` | `Up@0` | `1` | the frog fills bay 3, the last empty bay. Score 10 + 50 + 290 + 1000 = 1350, level 2, no bays filled, frog alive at x 104.0, row 12, lives 3 | AC 10 |

## Determinism Pair (required)

| ID | Seed | Layout | Input sequence | Frames | Expected outcome | Proves |
| --- | --- | --- | --- | --- | --- | --- |
| DET-1 | `12345` | `new` | `Up@0,10,20, Left@30, Up@40,50, Right@60, Up@70,80,90,100, Down@110, Up@120,130,140,150,160,170,180` | `600` | Two independent runs end in equal state, and the state differs from a run with seed `12346` | AC 14 |

## Boundary Cases

| ID | Seed | Layout | Input sequence | Frames | Expected outcome | Proves |
| --- | --- | --- | --- | --- | --- | --- |
| BND-1 | `1` | `empty` | `Left@0,10,20,30,40,50,60,70` | `80` | frog alive at x 8.0 (column 0), row 12 | AC 4, INV-1 |
| BND-2 | `1` | `empty` | `Right@0,10,20,30,40,50,60,70` | `80` | frog alive at x 200.0 (column 12), row 12 | AC 4, INV-1 |
| BND-3 | `1` | `empty` | `Down@0` | `1` | frog alive at row 12, score 0 | INV-1 |
| BND-4 | `1` | `row 11 x=104` | `none` | `1` with `dt = 10.0` | vehicle at x 102.8 (moved by `MAX_DT` only), same state as one tick with `dt = 0.05` | AC 15, INV-8 |
| BND-5 | `1` | `row 11 x=104` | `none` | `1` with `dt = NaN` | `tick` returns `NonFiniteDt`, state equal to the state before the call | AC 16 |
| BND-6 | `1` | `empty` | `none` for 5600 frames, then `Up@5600,5610` | `5700` | the state at frame 5700 equals the state at frame 5600 (`GameOver`) | INV-7 |
| BND-7 | `1` | `row 0 x=104` | not run | not run | `from_layout` returns `InvalidLayout` (row 0 is not a lane row) | AC 17 |
