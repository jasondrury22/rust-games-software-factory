//! Browser front end for `space_attack` (wasm-bindgen). Thin shell over the core crate.

use std::cell::{Cell, RefCell};
use std::f64::consts::TAU;
use std::rc::Rc;

use space_attack_core::{FIELD_H, FIELD_W, Game, Input, Phase, SHIP_RADIUS};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, KeyboardEvent};

struct State {
    game: Game,
    last_ts: Option<f64>,
}

/// Shared slot so the frame closure can re-register itself.
type FrameCallback = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

fn err(msg: &str) -> JsValue {
    JsValue::from_str(msg)
}

fn request_frame(f: &Closure<dyn FnMut(f64)>) -> Result<(), JsValue> {
    web_sys::window()
        .ok_or_else(|| err("no window"))?
        .request_animation_frame(f.as_ref().unchecked_ref())?;
    Ok(())
}

fn clock_seed() -> u64 {
    js_sys::Date::now() as u64
}

/// Returns `input` with the key identified by `code` set to `down`.
fn apply_key(mut input: Input, code: &str, down: bool) -> Input {
    match code {
        "ArrowLeft" | "KeyA" => input.left = down,
        "ArrowRight" | "KeyD" => input.right = down,
        "ArrowUp" | "KeyW" => input.thrust = down,
        "Space" => input.fire = down,
        _ => {}
    }
    input
}

fn is_game_key(code: &str) -> bool {
    matches!(
        code,
        "ArrowLeft" | "ArrowRight" | "ArrowUp" | "KeyA" | "KeyD" | "KeyW" | "Space"
    )
}

fn draw(ctx: &CanvasRenderingContext2d, canvas: &HtmlCanvasElement, game: &Game, blink_off: bool) {
    let (cw, ch) = (canvas.width() as f64, canvas.height() as f64);
    let k = (cw / FIELD_W as f64).min(ch / FIELD_H as f64);
    ctx.clear_rect(0.0, 0.0, cw, ch);
    ctx.set_fill_style_str("rgb(0,0,0)");
    ctx.fill_rect(0.0, 0.0, cw, ch);
    ctx.set_line_width(1.5 * k);

    ctx.set_stroke_style_str("rgb(255,255,255)");
    for s in game.shards() {
        ctx.begin_path();
        let _ = ctx.arc(
            s.pos.0 as f64 * k,
            s.pos.1 as f64 * k,
            s.size.radius() as f64 * k,
            0.0,
            TAU,
        );
        ctx.stroke();
    }

    ctx.set_fill_style_str("rgb(255,255,0)");
    for b in game.bullets() {
        ctx.begin_path();
        let _ = ctx.arc(b.pos.0 as f64 * k, b.pos.1 as f64 * k, 1.5 * k, 0.0, TAU);
        ctx.fill();
    }

    if game.ship_alive() && !blink_off {
        let (x, y) = (game.ship_pos().0 as f64, game.ship_pos().1 as f64);
        let a = game.ship_angle() as f64;
        let r = SHIP_RADIUS as f64;
        ctx.set_stroke_style_str("rgb(0,255,0)");
        ctx.begin_path();
        for (i, da) in [0.0, 2.5, -2.5].iter().enumerate() {
            let px = (x + (a + da).cos() * r) * k;
            let py = (y + (a + da).sin() * r) * k;
            if i == 0 {
                ctx.move_to(px, py);
            } else {
                ctx.line_to(px, py);
            }
        }
        ctx.close_path();
        ctx.stroke();
    }

    ctx.set_fill_style_str("rgb(255,255,255)");
    ctx.set_font(&format!("{}px monospace", 10.0 * k));
    let _ = ctx.fill_text(
        &format!(
            "SCORE {}  LIVES {}  WAVE {}",
            game.score(),
            game.lives(),
            game.wave()
        ),
        6.0 * k,
        12.0 * k,
    );
    if game.phase() == Phase::GameOver {
        ctx.set_fill_style_str("rgb(255,0,0)");
        let _ = ctx.fill_text(
            "GAME OVER - press Enter",
            70.0 * k,
            FIELD_H as f64 * k / 2.0,
        );
    }
}

/// Entry point: finds the canvas, binds the keyboard and starts the frame loop.
#[wasm_bindgen]
pub fn start() -> Result<(), JsValue> {
    console_error_panic_hook::set_once();

    let window = web_sys::window().ok_or_else(|| err("no window"))?;
    let document = window.document().ok_or_else(|| err("no document"))?;
    let canvas: HtmlCanvasElement = document
        .get_element_by_id("game")
        .ok_or_else(|| err("canvas #game not found"))?
        .dyn_into()?;
    let ctx: CanvasRenderingContext2d = canvas
        .get_context("2d")?
        .ok_or_else(|| err("2d context unavailable"))?
        .dyn_into()?;

    let input = Rc::new(Cell::new(Input::default()));
    let restart = Rc::new(Cell::new(false));

    for down in [true, false] {
        let input = input.clone();
        let restart = restart.clone();
        let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |e: KeyboardEvent| {
            let code = e.code();
            if is_game_key(&code) {
                e.prevent_default();
            }
            if down && code == "Enter" {
                restart.set(true);
            }
            input.set(apply_key(input.get(), &code, down));
        });
        let name = if down { "keydown" } else { "keyup" };
        window.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    let state = Rc::new(RefCell::new(State {
        game: Game::new(clock_seed()),
        last_ts: None,
    }));

    let f: FrameCallback = Rc::new(RefCell::new(None));
    let g = f.clone();
    *g.borrow_mut() = Some(Closure::<dyn FnMut(f64)>::new(move |ts: f64| {
        {
            let mut s = state.borrow_mut();
            if restart.replace(false) && s.game.phase() == Phase::GameOver {
                s.game = Game::new(clock_seed());
            }
            let dt = match s.last_ts {
                Some(prev) => ((ts - prev) / 1000.0).max(0.0) as f32,
                None => 0.0,
            };
            s.last_ts = Some(ts);
            // dt is finite here, so tick cannot fail; core clamps it to MAX_DT.
            let _ = s.game.tick(dt, input.get());
            let blink_off = s.game.ship_invulnerable() && (ts / 100.0) as i64 % 2 == 0;
            draw(&ctx, &canvas, &s.game, blink_off);
        }
        if let Some(cb) = f.borrow().as_ref() {
            let _ = request_frame(cb);
        }
    }));
    match g.borrow().as_ref() {
        Some(cb) => request_frame(cb),
        None => Err(err("frame callback missing")),
    }
}
