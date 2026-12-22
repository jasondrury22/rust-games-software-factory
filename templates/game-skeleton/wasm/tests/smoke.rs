//! Smoke test: build a `Game` and tick once.

use __GAME_CRATE___core::{FIELD_W, Game};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn builds_game_and_ticks_once() {
    let mut game = Game::new(1);
    assert!(game.tick(0.016).is_ok());
    assert_eq!(game.ticks(), 1);
    assert!((0.0..=FIELD_W).contains(&game.x()));
}
