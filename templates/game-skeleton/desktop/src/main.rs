use macroquad::prelude::*;

use __GAME_CRATE___core::{FIELD_H, FIELD_W, Game};

/// Solid color for the window border area.
const BORDER_COLOR: Color = Color::new(0.05, 0.05, 0.08, 1.0);
const FIELD_COLOR: Color = BLACK;
/// Size of the marker drawn at `Game::x()`, in logical units.
const MARKER_SIZE: f32 = 8.0;

fn window_conf() -> Conf {
    Conf {
        window_title: "__GAME_SLUG__".to_owned(),
        window_width: (FIELD_W as i32) * 3,
        window_height: (FIELD_H as i32) * 3,
        ..Default::default()
    }
}

/// Largest integer factor (at least 1) such that the playfield fits in the window.
fn integer_scale(screen_w: f32, screen_h: f32) -> f32 {
    let s = (screen_w / FIELD_W).min(screen_h / FIELD_H).floor();
    if s.is_finite() && s >= 1.0 { s } else { 1.0 }
}

/// Seed from the wall clock. Lives here, not in core, so core stays deterministic.
fn clock_seed() -> u64 {
    (miniquad::date::now() * 1000.0) as u64
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut game = Game::new(clock_seed());

    loop {
        if is_key_pressed(KeyCode::Escape) {
            break;
        }

        // A non-finite frame time is rejected by the core and leaves state unchanged.
        let _ = game.tick(get_frame_time());

        clear_background(BORDER_COLOR);
        let sw = screen_width();
        let sh = screen_height();
        let scale = integer_scale(sw, sh);
        let ox = ((sw - FIELD_W * scale) / 2.0).floor();
        let oy = ((sh - FIELD_H * scale) / 2.0).floor();
        draw_rectangle(ox, oy, FIELD_W * scale, FIELD_H * scale, FIELD_COLOR);

        draw_rectangle(
            ox + game.x() * scale - MARKER_SIZE * scale / 2.0,
            oy + (FIELD_H - MARKER_SIZE) * scale / 2.0,
            MARKER_SIZE * scale,
            MARKER_SIZE * scale,
            WHITE,
        );

        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_default_window_is_three() {
        assert_eq!(integer_scale(672.0, 768.0), 3.0);
    }

    #[test]
    fn scale_limited_by_smaller_axis_and_min_one() {
        assert_eq!(integer_scale(2000.0, 520.0), 2.0);
        assert_eq!(integer_scale(100.0, 100.0), 1.0);
    }
}
