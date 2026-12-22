//! Browser front end for `frog_crossing` (wasm-bindgen). Thin shell over the core crate.

use std::cell::RefCell;
use std::rc::Rc;

use frog_crossing_core::{BAY_COLS, CELL, FIELD_H, FIELD_W, FROG_HALF_W, Game, Input, Phase};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, KeyboardEvent};

struct State {
    game: Game,
    last_ts: Option<f64>,
    input: Input,
    restart: bool,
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

/// Maps a key to a held-state update on the input. Returns true if the key was bound.
fn set_key(input: &mut Input, key: &str, down: bool) -> bool {
    match key {
        "ArrowUp" | "w" | "W" => input.up = down,
        "ArrowDown" | "s" | "S" => input.down = down,
        "ArrowLeft" | "a" | "A" => input.left = down,
        "ArrowRight" | "d" | "D" => input.right = down,
        _ => return false,
    }
    true
}

fn row_color(row: u8) -> &'static str {
    match row {
        0 => "rgb(25,90,25)",
        1..=5 => "rgb(13,51,153)",
        6 => "rgb(76,128,51)",
        7..=11 => "rgb(38,38,38)",
        _ => "rgb(89,76,51)",
    }
}

fn draw(ctx: &CanvasRenderingContext2d, game: &Game, k: f64) {
    let cell = CELL as f64;
    for row in 0..13u8 {
        ctx.set_fill_style_str(row_color(row));
        ctx.fill_rect(0.0, row as f64 * cell * k, FIELD_W as f64 * k, cell * k);
    }
    let bays = game.bays();
    for (i, col) in BAY_COLS.iter().enumerate() {
        ctx.set_fill_style_str(if bays[i] {
            "rgb(102,230,102)"
        } else {
            "rgb(5,25,76)"
        });
        ctx.fill_rect(*col as f64 * cell * k, 0.0, cell * k, cell * k);
    }
    for o in game.objects() {
        ctx.set_fill_style_str(if (1..=5).contains(&o.row) {
            "rgb(128,76,25)"
        } else {
            "rgb(217,51,51)"
        });
        let left = (o.x - o.length / 2.0).max(0.0) as f64;
        let right = (o.x + o.length / 2.0).min(FIELD_W) as f64;
        if right > left {
            ctx.fill_rect(
                left * k,
                (o.row as f64 * cell + 1.0) * k,
                (right - left) * k,
                (cell - 2.0) * k,
            );
        }
    }
    let frog = game.frog();
    if frog.alive {
        ctx.set_fill_style_str("rgb(77,255,77)");
        ctx.fill_rect(
            (frog.x - FROG_HALF_W) as f64 * k,
            (frog.row as f64 * cell + 2.0) * k,
            FROG_HALF_W as f64 * 2.0 * k,
            (cell - 4.0) * k,
        );
    }
    ctx.set_fill_style_str("rgb(255,255,255)");
    ctx.set_font("14px monospace");
    let hud = format!(
        "Score {}  Lives {}  Level {}  Time {:.0}",
        game.score(),
        game.lives(),
        game.level(),
        game.timer()
    );
    let _ = ctx.fill_text(&hud, 4.0, 14.0);
    if game.phase() == Phase::GameOver {
        let _ = ctx.fill_text(
            "GAME OVER - Enter to restart",
            8.0 * k,
            FIELD_H as f64 / 2.0 * k,
        );
    }
}

/// Entry point: finds the canvas and starts the frame loop.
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

    let seed = js_sys::Date::now() as u64;
    let state = Rc::new(RefCell::new(State {
        game: Game::new(seed),
        last_ts: None,
        input: Input::default(),
        restart: false,
    }));

    for (name, down) in [("keydown", true), ("keyup", false)] {
        let st = state.clone();
        let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |e: KeyboardEvent| {
            let mut s = st.borrow_mut();
            let key = e.key();
            if set_key(&mut s.input, &key, down) {
                e.prevent_default();
            } else if down && key == "Enter" {
                s.restart = true;
            }
        });
        window.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    let f: FrameCallback = Rc::new(RefCell::new(None));
    let g = f.clone();
    *g.borrow_mut() = Some(Closure::<dyn FnMut(f64)>::new(move |ts: f64| {
        {
            let mut s = state.borrow_mut();
            let dt = match s.last_ts {
                Some(prev) => ((ts - prev) / 1000.0).max(0.0) as f32,
                None => 0.0,
            };
            s.last_ts = Some(ts);
            if s.restart && s.game.phase() == Phase::GameOver {
                s.game = Game::new(js_sys::Date::now() as u64);
            }
            s.restart = false;
            let input = s.input;
            // dt is finite here, so tick cannot fail; ignore the Ok result.
            let _ = s.game.tick(dt, input);

            let k = (canvas.width() as f64 / FIELD_W as f64)
                .min(canvas.height() as f64 / FIELD_H as f64);
            ctx.clear_rect(0.0, 0.0, canvas.width() as f64, canvas.height() as f64);
            draw(&ctx, &s.game, k);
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
