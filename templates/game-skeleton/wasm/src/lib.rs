//! Browser front end for `__GAME_CRATE__` (wasm-bindgen). Thin shell over the core crate.

use std::cell::RefCell;
use std::rc::Rc;

use __GAME_CRATE___core::{FIELD_H, FIELD_W, Game};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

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
    }));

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
            // dt is finite here, so tick cannot fail; ignore the Ok result.
            let _ = s.game.tick(dt);

            let k = (canvas.width() as f64 / FIELD_W as f64)
                .min(canvas.height() as f64 / FIELD_H as f64);
            ctx.clear_rect(0.0, 0.0, canvas.width() as f64, canvas.height() as f64);
            ctx.set_fill_style_str("rgb(255,255,255)");
            ctx.fill_rect(
                (s.game.x() as f64 - 4.0) * k,
                (FIELD_H as f64 / 2.0 - 4.0) * k,
                8.0 * k,
                8.0 * k,
            );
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
