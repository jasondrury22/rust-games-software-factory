use macroquad::prelude::*;

use space_attack_core::{FIELD_H, FIELD_W, Game, Input, Phase, SHIP_RADIUS};

const BORDER_COLOR: Color = Color::new(0.05, 0.05, 0.08, 1.0);
const FIELD_COLOR: Color = BLACK;

fn window_conf() -> Conf {
    Conf {
        window_title: "space-attack".to_owned(),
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

fn poll_input() -> Input {
    Input {
        left: is_key_down(KeyCode::Left) || is_key_down(KeyCode::A),
        right: is_key_down(KeyCode::Right) || is_key_down(KeyCode::D),
        thrust: is_key_down(KeyCode::Up) || is_key_down(KeyCode::W),
        fire: is_key_down(KeyCode::Space),
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut game = Game::new(clock_seed());

    loop {
        if is_key_pressed(KeyCode::Escape) {
            break;
        }
        if game.phase() == Phase::GameOver && is_key_pressed(KeyCode::Enter) {
            game = Game::new(clock_seed());
        }

        // A non-finite frame time is rejected by the core and leaves state unchanged.
        let _ = game.tick(get_frame_time(), poll_input());

        clear_background(BORDER_COLOR);
        let sw = screen_width();
        let sh = screen_height();
        let k = integer_scale(sw, sh);
        let ox = ((sw - FIELD_W * k) / 2.0).floor();
        let oy = ((sh - FIELD_H * k) / 2.0).floor();
        draw_rectangle(ox, oy, FIELD_W * k, FIELD_H * k, FIELD_COLOR);

        for s in game.shards() {
            draw_circle_lines(
                ox + s.pos.0 * k,
                oy + s.pos.1 * k,
                s.size.radius() * k,
                1.5,
                WHITE,
            );
        }
        for b in game.bullets() {
            draw_circle(ox + b.pos.0 * k, oy + b.pos.1 * k, 1.5 * k, YELLOW);
        }
        if game.ship_alive() {
            // Blink while invulnerable.
            let blink_off = game.ship_invulnerable() && (get_time() * 10.0) as i64 % 2 == 0;
            if !blink_off {
                let (x, y) = game.ship_pos();
                let a = game.ship_angle();
                let pt = |da: f32, r: f32| {
                    vec2(
                        ox + (x + (a + da).cos() * r) * k,
                        oy + (y + (a + da).sin() * r) * k,
                    )
                };
                let nose = pt(0.0, SHIP_RADIUS);
                let l = pt(2.5, SHIP_RADIUS);
                let r = pt(-2.5, SHIP_RADIUS);
                draw_triangle_lines(nose, l, r, 1.5, GREEN);
            }
        }

        draw_text(
            format!(
                "SCORE {}  LIVES {}  WAVE {}",
                game.score(),
                game.lives(),
                game.wave()
            ),
            ox + 6.0 * k,
            oy + 12.0 * k,
            16.0 * k,
            WHITE,
        );
        if game.phase() == Phase::GameOver {
            draw_text(
                "GAME OVER - press Enter",
                ox + 70.0 * k,
                oy + FIELD_H * k / 2.0,
                16.0 * k,
                RED,
            );
        }

        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_default_window_is_three() {
        assert_eq!(integer_scale(960.0, 720.0), 3.0);
    }

    #[test]
    fn scale_limited_by_smaller_axis_and_min_one() {
        assert_eq!(integer_scale(2000.0, 500.0), 2.0);
        assert_eq!(integer_scale(100.0, 100.0), 1.0);
    }
}
