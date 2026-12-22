# <Game Name> Replay Scenarios

> Copy to `specs/<game-slug>/scenarios.md`. Each row is one deterministic headless replay: create the game with `seed`, feed the input sequence at a fixed `dt`, run exactly `frames` ticks, then compare the final state to `expected outcome`. Each row becomes one replay test in `core`.

## Conventions

- **Seed:** unsigned 64-bit integer passed to `Game::new(seed)`.
- **dt:** fixed step per frame in seconds. Default `0.016666668` (1/60). Must not exceed `MAX_DT`.
- **Input sequence:** comma-separated segments of `<input>@<start>-<end>`, using zero-based frame numbers and an inclusive range. A single frame is `<input>@<n>`. Use `none` for no input. Inputs not covered by a segment are released.
  - Example: `Left@0-29, Fire@30, Right@40-79`
- **Frames:** total number of ticks to run.
- **Expected outcome:** concrete, checkable values: phase (`Playing`, `Won`, `Lost`), score, positions, counts. Use a tolerance for floats, written `±0.001`.
- **Proves:** the acceptance criterion number from `spec.md`, or an invariant ID.

## Scenario Table

| ID | Seed | Input sequence | Frames | Expected outcome | Proves |
| --- | --- | --- | --- | --- | --- |
| SC-1 | `1` | `none` | `60` | <phase `Playing`, score `0`, player at start position> | <AC 3> |
| SC-2 | `42` | `Left@0-29` | `30` | <player x = `<value>` ±0.001> | <AC 1> |
| SC-3 | `42` | `Fire@0, Fire@20` | `120` | <score `<n>`, projectiles alive `<n>`> | <AC 2> |
| SC-4 | `7` | `<sequence reaching the win>` | `<n>` | <phase `Won`, score `<n>`> | <AC 2> |
| SC-5 | `7` | `none` | `<n>` | <phase `Lost` on frame `<n>`> | <AC 2> |

## Determinism Pair (required)

Every game keeps at least this pair. It proves the same seed and inputs always give the same result.

| ID | Seed | Input sequence | Frames | Expected outcome | Proves |
| --- | --- | --- | --- | --- | --- |
| DET-1 | `12345` | `<any non-trivial sequence>` | `600` | Two independent runs end in equal state, and the state differs from a run with seed `12346` | AC 3 |

## Boundary Cases (add as needed)

| ID | Seed | Input sequence | Frames | Expected outcome | Proves |
| --- | --- | --- | --- | --- | --- |
| BND-1 | `1` | `<hold into wall>` | `<n>` | <entity stays inside field, position = limit> | INV-1 |
| BND-2 | `1` | `none` | `1` with `dt = 10.0` | <state advanced by `MAX_DT` only> | AC 4 |
