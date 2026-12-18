//! Screen geometry shared by all front ends, in logical pixels.

pub const WINDOW_W: f32 = 360.0;
pub const WINDOW_H: f32 = 480.0;
pub const CELL: f32 = 100.0;
pub const GAP: f32 = 8.0;
/// Left edge of the board: centers a 3-cell grid in the window.
pub const BOARD_X: f32 = (WINDOW_W - (3.0 * CELL + 2.0 * GAP)) / 2.0;
pub const BOARD_Y: f32 = 110.0;

/// Axis-aligned rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    #[must_use]
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

pub const RESET_BUTTON: Rect = Rect {
    x: (WINDOW_W - 140.0) / 2.0,
    y: 430.0,
    w: 140.0,
    h: 36.0,
};

const _: () = assert!(BOARD_X > 0.0);
const _: () = assert!(RESET_BUTTON.y + RESET_BUTTON.h <= WINDOW_H);

/// What a click or tap landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Cell { row: usize, col: usize },
    Reset,
    Nothing,
}

/// Rectangle of the cell at `(row, col)`.
#[must_use]
pub fn cell_rect(row: usize, col: usize) -> Rect {
    Rect {
        x: BOARD_X + col as f32 * (CELL + GAP),
        y: BOARD_Y + row as f32 * (CELL + GAP),
        w: CELL,
        h: CELL,
    }
}

/// The board cell under `(x, y)`, if any. The gaps between cells hit nothing.
#[must_use]
pub fn cell_at(x: f32, y: f32) -> Option<(usize, usize)> {
    (0..3)
        .flat_map(|row| (0..3).map(move |col| (row, col)))
        .find(|&(row, col)| cell_rect(row, col).contains(x, y))
}

/// Classifies a click at `(x, y)`.
#[must_use]
pub fn hit_test(x: f32, y: f32) -> Hit {
    if RESET_BUTTON.contains(x, y) {
        Hit::Reset
    } else if let Some((row, col)) = cell_at(x, y) {
        Hit::Cell { row, col }
    } else {
        Hit::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_fits_inside_window() {
        let last = cell_rect(2, 2);
        assert!(last.x + last.w <= WINDOW_W - BOARD_X + 1e-3);
        assert!(last.y + last.h < RESET_BUTTON.y);
    }

    #[test]
    fn cell_centers_hit_their_cells() {
        for row in 0..3 {
            for col in 0..3 {
                let r = cell_rect(row, col);
                assert_eq!(
                    hit_test(r.x + r.w / 2.0, r.y + r.h / 2.0),
                    Hit::Cell { row, col }
                );
            }
        }
    }

    #[test]
    fn gaps_and_margins_hit_nothing() {
        let first = cell_rect(0, 0);
        assert_eq!(
            hit_test(first.x + CELL + GAP / 2.0, first.y + 10.0),
            Hit::Nothing
        );
        assert_eq!(hit_test(1.0, 1.0), Hit::Nothing);
        assert_eq!(cell_at(-5.0, 200.0), None);
    }

    #[test]
    fn reset_button_is_detected() {
        let b = RESET_BUTTON;
        assert_eq!(hit_test(b.x + 1.0, b.y + 1.0), Hit::Reset);
    }
}

/// Kani proof harnesses. Run with `cargo kani -p tic-tac-toe-core`.
#[cfg(kani)]
mod verification {
    use super::*;

    /// For any point, including NaN and infinities, `hit_test` returns
    /// without panicking and never names a cell outside the 3x3 board.
    #[kani::proof]
    fn hit_test_only_names_board_cells() {
        let x: f32 = kani::any();
        let y: f32 = kani::any();
        if let Hit::Cell { row, col } = hit_test(x, y) {
            assert!(row < 3 && col < 3);
        }
    }

    /// The centre of every cell hits that cell.
    #[kani::proof]
    fn cell_centers_hit_their_cells() {
        let row: usize = kani::any();
        let col: usize = kani::any();
        kani::assume(row < 3 && col < 3);
        let r = cell_rect(row, col);
        assert!(hit_test(r.x + r.w / 2.0, r.y + r.h / 2.0) == Hit::Cell { row, col });
    }
}
