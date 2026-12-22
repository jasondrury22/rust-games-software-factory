# Assumptions

## Stage A (core)

- Spec section 2 (`from_layout`): the furthest row reached starts at the layout's frog row, so a frog placed at row 1 scores 10 for hopping to row 0. The spec does not say. For the default layout this is row 12, as in section 3.
- Spec section 1 (`wrap`): in f32, `rem_euclid` of a tiny negative number can round to exactly 272.0, which would put an object at 240.0 and break the half-open range. `wrap` returns -32.0 in that case.
- Spec section 2 (`GameError`): variants are unit variants (`NonFiniteDt`, `InvalidLayout`), as listed in the API, so `NonFiniteDt` carries no value.
- Spec section 2 (`from_layout`): a NaN object `x` is treated as outside `[-32.0, 240.0)` and rejected. Objects are kept in the order given.
- Spec section 3 (checks): once a check kills the frog in a tick, later checks in that tick are skipped, since each check applies only to a live frog. Ring distance is not used for collisions or log support (plain `|dx|`).
- Spec section 3 (timer death): the life timer check uses `<= 0.0`, because the timer is clamped at 0.
- Spec section 4 (home row): the bay-fill score uses the life timer after this tick's decrement, as in SC-12 (29.98 gives 290). The frog's row stays 0 after a home-row death, and invariants on the frog row apply to live frogs only.
- Spec section 6 (Kani): the pure functions are `hop_target`, `fill_bay` and `lose_life`. `hop_target` keeps the frog on the edge when a move would leave the grid, including Up from row 0.
- `desktop` and `wasm` still use the template `Game` API and do not build against the new core. They are outside this stage.

Spec values found to be wrong: None.

## Stage B (desktop, wasm)

- Spec section 2 (controls): the spec lists desktop bindings only. The wasm shell uses the same keys (arrows or W/A/S/D, Enter to restart). Escape is desktop only, since a browser tab cannot quit.
- Spec section 4 (restart): a restart happens only when the phase is `GameOver`. A fresh seed comes from the clock (`miniquad::date` on desktop, `Date.now` in the browser).
- Spec silent on rendering: colors, HUD text and the layout are the shell author's choice. Objects are clipped to the field when drawn. The wasm canvas scales by a non-integer factor, desktop by an integer factor.
- Shells pass the raw frame time to `tick`. Clamping stays in core. The wasm shell converts a negative timestamp difference to 0 before the call.

Spec values found to be wrong: None.
