//! Smoke test: build a `Game` and tick once.

use space_attack_core::{FIELD_H, FIELD_W, Game, Input};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn builds_game_and_ticks_once() {
    let mut game = Game::new(1);
    assert!(game.tick(0.016, Input::default()).is_ok());
    let (x, y) = game.ship_pos();
    assert!((0.0..=FIELD_W).contains(&x));
    assert!((0.0..=FIELD_H).contains(&y));
}
