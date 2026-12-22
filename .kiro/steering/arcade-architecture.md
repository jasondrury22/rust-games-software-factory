---
inclusion: always
---

# Arcade architecture

These rules apply to every game under `games/<slug>/`. They add to `workspace.md` (workspace layout, naming, verification gate) and `game-core.md` (core crate rules). Do not edit those two files. If rules conflict, the stricter rule wins.

## Core purity

- `games/<slug>/core` performs no I/O. It does not read files, the network, environment variables or stdin.
- `core` never reads a system clock (`std::time::Instant`, `SystemTime`, `miniquad::date`). Time enters only through `dt`.
- `core` has no UI, windowing, audio or WASM dependencies (`macroquad`, `miniquad`, `wasm-bindgen`, `web-sys`, `js-sys`).
- `core` uses no unseeded randomness (`rand::thread_rng`, OS entropy, `getrandom`). Every random value comes from a seeded `Rng` stored in the game state. The seed is passed to `Game::new(seed)`.

## Time step

- Every `core` update function takes an explicit `dt: f32`.
- `dt` is clamped to a `MAX_DT` constant before use. Non-finite and negative values are rejected or treated as zero. Clamp at the top of the update, so no code path sees an unclamped `dt`.
- Physics and timers advance only by the clamped `dt`.

## Thin shells

- `desktop` and `wasm` are thin shells over the public API of `core`. They own windowing, input polling, drawing calls, the frame loop and the clock seed.
- Shells contain no game rules, collision logic, scoring or state transitions. If a shell needs new behavior, add it to the `core` public API first.
- Shells depend on `core` only through its public items. Do not reach into private modules or duplicate core types.

## Test layers

Each game includes all of the following:

1. **Unit tests** in `core` for individual rules and edge cases.
2. **Deterministic headless replay tests** in `core`. Construct a `Game` with a fixed seed, feed a scripted input sequence for many frames with a fixed `dt`, and assert the final state or outcome. No window, no clock.
3. **`proptest` invariants** in `core`. Assert properties that hold for arbitrary seeds, inputs and `dt` values, such as entities staying inside world bounds and `dt` clamping holding.
4. **A `#[wasm_bindgen_test]` smoke test** in `wasm/` (for example `wasm/tests/smoke.rs`). It builds a `Game` and ticks once.
5. **Scoped `#[cfg(kani)]` harnesses** in `core` for bounded, discrete state machines. Keep each harness small with bounded inputs. Do not model-check floating-point physics.

## Guardrails

- Never weaken, delete, comment out or `#[ignore]` an assertion or test to make CI pass. Never loosen a tolerance, shrink a `proptest` range or remove a Kani harness for that purpose. Fix the code under test. If a spec requirement looks wrong, stop and report it.
- Never modify Protected_Paths during a game feature build: `specs/`, `.kiro/`, `.github/`, `scripts/` and `templates/`. Write only under `games/<slug>/`, plus the root `Cargo.toml` and `Cargo.lock` when the Runner requires it. Treat `specs/<slug>/` as read-only input.
- Do not change files under other games' directories.
