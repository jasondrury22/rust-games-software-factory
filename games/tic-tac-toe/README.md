# Tic-Tac-Toe

A two-player game on a 3x3 grid. Players take turns placing X and O. The first to get three in a row wins.

> **Status:** Playable on desktop and in the browser. Two players share one mouse.

## Crates

| Crate | Path | Purpose |
| --- | --- | --- |
| `tic-tac-toe-core` | `core/` | Pure game rules and screen layout. No UI, WASM or filesystem dependencies. |
| `tic-tac-toe-desktop` | `desktop/` | Native window built with `macroquad`. |
| `tic-tac-toe-wasm` | `wasm/` | Browser build using `wasm-bindgen` and a canvas. |

## How to play

- X moves first. Click an empty square to place your mark, then the other player takes a turn.
- Three marks in a row, column or diagonal win. The winning squares turn green.
- If all nine squares fill with no winner, the game is a draw.
- Click **Reset Board** or press `R` to start over.
- `Esc` quits the desktop build.

## Build and run

Run all commands from the repository root. See the root [README](../../README.md) for prerequisites.

### Desktop

```sh
cargo run -p tic-tac-toe-desktop
```

### Browser

```sh
rustup target add wasm32-unknown-unknown
wasm-pack build games/tic-tac-toe/wasm --target web
python -m http.server -d games/tic-tac-toe/wasm 8080
```

Then open <http://localhost:8080/>. `wasm-pack` writes its output to `wasm/pkg/`, which is git-ignored.

### Test

```sh
cargo test -p tic-tac-toe-core
cargo check -p tic-tac-toe-wasm --target wasm32-unknown-unknown
```

### Formal verification

`core/src/game.rs` has [Kani](https://model-checking.github.io/kani/) proof harnesses. Kani checks them for every possible sequence of moves, not just sampled ones. They prove that:

- `place_mark` never panics for any row and column, and every rejected move leaves the game unchanged.
- X never trails O and never leads by more than one mark.
- The game phase (playing, won, draw) always agrees with the board.
- core/src/layout.rs: hit_test never panics and only names cells on the 3x3 board, and every cell centre hits its own cell.

Kani runs on Linux and macOS only (use WSL on Windows). CI runs it on every pull request.

```sh
cargo install --locked kani-verifier
cargo kani setup
cargo kani -p tic-tac-toe-core
```
