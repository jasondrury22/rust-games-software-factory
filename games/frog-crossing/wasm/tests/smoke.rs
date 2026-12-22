//! Smoke test: build a `Game` and tick once.

use frog_crossing_core::{Game, Input, Phase};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn builds_game_and_ticks_once() {
    let mut game = Game::new(1);
    assert!(game.tick(0.016, Input::default()).is_ok());
    assert_eq!(game.phase(), Phase::Playing);
    assert_eq!(game.lives(), 3);
}
