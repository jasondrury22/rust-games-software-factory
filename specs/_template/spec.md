# <Game Name> Specification

> Copy this directory to `specs/<game-slug>/` and fill in every section. Replace each `<...>` and delete guidance lines. Use concrete numbers and units. The Builder_Agent implements only what this file states, so an unstated behavior is undefined.

- **Game slug:** `<kebab-case>`
- **One-line pitch:** <what the player does>
- **Players:** <1 or 2, human or computer>

## 1. World Geometry

Coordinate system, field size and every entity's shape and size. State units (world units, not pixels).

| Item | Value |
| --- | --- |
| Origin and axes | <e.g. top-left, +x right, +y down> |
| Field width (`FIELD_W`) | <number> |
| Field height (`FIELD_H`) | <number> |
| Boundary behavior | <wall, wrap, or kill> |

| Entity | Shape | Size | Start position | Count or limit |
| --- | --- | --- | --- | --- |
| <player> | <rect or circle> | <w x h or radius> | <x, y> | <n> |
| <entity> | <shape> | <size> | <x, y or spawn rule> | <max alive> |

Collision rules: <which pairs collide, which shape test, what happens on contact>.

## 2. Controls

List every input the core accepts. Inputs reach the core as plain data (no device types).

| Input | Core field or event | Effect | Held or pressed |
| --- | --- | --- | --- |
| <e.g. Left> | <`input.left`> | <move left at speed S> | <held> |
| <e.g. Fire> | <`input.fire`> | <spawn projectile, cooldown C> | <pressed> |

Desktop bindings: <keys, mouse, touch>.
Conflicting inputs (for example Left and Right together): <resolution>.

## 3. Physics and Timing Bounds

| Quantity | Value | Unit |
| --- | --- | --- |
| Maximum step (`MAX_DT`) | <e.g. 0.05> | seconds |
| Player speed | <number> | units/s |
| <entity> speed (min, max) | <min, max> | units/s |
| Gravity or acceleration | <number or none> | units/s² |
| Cooldowns and timers | <number> | seconds |
| Spawn rate | <number or formula> | per second |

Rules the core must follow:

- `tick(dt)` clamps `dt` to `[0, MAX_DT]`. Non-finite `dt` is rejected without changing state.
- All randomness comes from the seeded `Rng`. The same seed and inputs always produce the same state.
- Integration order per tick: <input, move, collide, spawn, score, end check>.
- Numeric bounds: <entity positions stay inside the field, speeds never exceed the max, score never overflows `<type>`>.

## 4. Win and Loss States

| State | Condition | Result |
| --- | --- | --- |
| Playing | <initial state> | <ticks advance> |
| Win | <exact condition> | <ticks are ignored, outcome reported> |
| Loss | <exact condition> | <ticks are ignored, outcome reported> |
| Draw (optional) | <exact condition> | <outcome> |

Restart: <how a new round begins, which values reset, what carries over>.
Scoring: <points per event, display rules>.

## 5. Acceptance Criteria

Number each criterion. Each one must be checkable by a test. Use the form "WHEN <event>, THE game SHALL <result>".

1. WHEN <event>, THE game SHALL <observable result>.
2. WHEN <event>, THE game SHALL <observable result>.
3. WHEN the game is created with seed `S` and replays the same inputs twice, THE game SHALL end in identical states.
4. WHEN `tick` receives a `dt` larger than `MAX_DT`, THE game SHALL advance by `MAX_DT`.

Link each replay scenario in `scenarios.md` to the criterion it proves (column `Proves`).

## 6. Pre-Code Invariants

Properties that hold after every tick, in every reachable state. They become `proptest` properties and, for small bounded state machines, `#[cfg(kani)]` harnesses. Write them before any code exists.

| ID | Invariant | Check by |
| --- | --- | --- |
| INV-1 | <e.g. every entity lies inside the field> | proptest |
| INV-2 | <e.g. score never decreases> | proptest |
| INV-3 | <e.g. at most one winner, and a finished game never changes> | proptest or Kani |
| INV-4 | <e.g. lives are within 0..=MAX_LIVES> | Kani |

Input generators for proptest: <ranges for seeds, dt values and input sequences, for example `dt` in `0.0..=0.1`, up to 600 frames>.

Kani scope (only for bounded discrete state): <state variables, bounds, `#[kani::unwind(N)]`>, or `none`.

## Consistency Checklist

Check every item before running the factory. The Builder_Agent stops or guesses when the spec contradicts itself.

- [ ] Ranges are written as half-open or closed explicitly, for example `[0, FIELD_W)`, and every rule uses the same form.
- [ ] Every spawn position, start position and respawn position satisfies the bounds invariants (INV-*) at the moment it is created, not only after the first tick.
- [ ] Every constant used in a rule appears in a table with a value and a unit.
- [ ] Each expected value in `scenarios.md` follows from the rules and the integration order in section 3. Use a range when a value is hard to compute by hand.
- [ ] Every random draw states its order and its range, so the same seed gives the same game on every implementation.
- [ ] Tests can build any state a scenario needs. Add a test constructor (for example `Game::from_layout`) when seeded spawns cannot give an exact outcome.
- [ ] The public API names that shells and tests depend on are listed.

## 7. Out of Scope

<Anything a reader might assume but that is not part of this game.>
