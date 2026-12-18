//! Board state and rules.

use thiserror::Error;

/// A 3x3 grid indexed as `board[row][col]`.
pub type Board = [[Option<Player>; 3]; 3];

/// The eight winning lines as `(row, col)` triples.
const LINES: [[(usize, usize); 3]; 8] = [
    [(0, 0), (0, 1), (0, 2)],
    [(1, 0), (1, 1), (1, 2)],
    [(2, 0), (2, 1), (2, 2)],
    [(0, 0), (1, 0), (2, 0)],
    [(0, 1), (1, 1), (2, 1)],
    [(0, 2), (1, 2), (2, 2)],
    [(0, 0), (1, 1), (2, 2)],
    [(0, 2), (1, 1), (2, 0)],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Player {
    X,
    O,
}

impl Player {
    /// The other player.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::X => Self::O,
            Self::O => Self::X,
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::O => "O",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Playing,
    /// `line` lists the three winning cells as `(row, col)`.
    Won {
        winner: Player,
        line: [(usize, usize); 3],
    },
    Draw,
}

/// Why a move was rejected. The game state is unchanged in every case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum MoveError {
    #[error("cell ({row}, {col}) is outside the board")]
    OutOfBounds { row: usize, col: usize },
    #[error("cell ({row}, {col}) is already taken")]
    Occupied { row: usize, col: usize },
    #[error("the game is already over")]
    GameOver,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    board: Board,
    turn: Player,
    phase: Phase,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

impl Game {
    /// An empty board with X to move.
    #[must_use]
    pub fn new() -> Self {
        Self {
            board: [[None; 3]; 3],
            turn: Player::X,
            phase: Phase::Playing,
        }
    }

    /// Clears the board and gives X the first move.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    #[must_use]
    pub fn board(&self) -> &Board {
        &self.board
    }

    /// The player who moves next. After a win, the player who just moved.
    #[must_use]
    pub fn current_turn(&self) -> Player {
        self.turn
    }

    #[must_use]
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Places the current player's mark, then updates turn and phase.
    ///
    /// # Errors
    /// Returns [`MoveError`] if the game is over, the cell is off the board,
    /// or the cell is occupied.
    pub fn place_mark(&mut self, row: usize, col: usize) -> Result<(), MoveError> {
        if self.phase != Phase::Playing {
            return Err(MoveError::GameOver);
        }
        let cell = self
            .board
            .get_mut(row)
            .and_then(|r| r.get_mut(col))
            .ok_or(MoveError::OutOfBounds { row, col })?;
        if cell.is_some() {
            return Err(MoveError::Occupied { row, col });
        }
        *cell = Some(self.turn);

        if let Some(line) = self.winning_line(self.turn) {
            self.phase = Phase::Won {
                winner: self.turn,
                line,
            };
        } else if self.board.iter().flatten().all(Option::is_some) {
            self.phase = Phase::Draw;
        } else {
            self.turn = self.turn.next();
        }
        Ok(())
    }

    fn winning_line(&self, player: Player) -> Option<[(usize, usize); 3]> {
        LINES
            .iter()
            .copied()
            .find(|line| line.iter().all(|&(r, c)| self.board[r][c] == Some(player)))
    }

    /// One-line status for the HUD.
    #[must_use]
    pub fn status_text(&self) -> String {
        match self.phase {
            Phase::Playing => format!("Current Turn: {}", self.turn.label()),
            Phase::Won { winner, .. } => format!("{} wins!", winner.label()),
            Phase::Draw => "It's a draw!".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Case = (&'static [(usize, usize)], [(usize, usize); 3]);

    /// Plays `moves` in order, panicking on any rejected move.
    fn play(moves: &[(usize, usize)]) -> Game {
        let mut g = Game::new();
        for &(r, c) in moves {
            g.place_mark(r, c).expect("legal move");
        }
        g
    }

    #[test]
    fn alternates_turns_and_rejects_occupied_cells() {
        let mut g = Game::new();
        assert_eq!(g.current_turn(), Player::X);

        g.place_mark(0, 0).expect("legal move");
        assert_eq!(g.board()[0][0], Some(Player::X));
        assert_eq!(g.current_turn(), Player::O);

        assert_eq!(
            g.place_mark(0, 0),
            Err(MoveError::Occupied { row: 0, col: 0 })
        );
        assert_eq!(g.board()[0][0], Some(Player::X));
        assert_eq!(g.current_turn(), Player::O);

        g.place_mark(1, 1).expect("legal move");
        assert_eq!(g.board()[1][1], Some(Player::O));
        assert_eq!(g.current_turn(), Player::X);
    }

    #[test]
    fn rejects_out_of_bounds() {
        let mut g = Game::new();
        assert_eq!(
            g.place_mark(3, 0),
            Err(MoveError::OutOfBounds { row: 3, col: 0 })
        );
        assert_eq!(
            g.place_mark(0, 3),
            Err(MoveError::OutOfBounds { row: 0, col: 3 })
        );
        assert_eq!(g, Game::new());
    }

    #[test]
    fn detects_row_column_and_diagonal_wins() {
        // X takes the listed line while O plays elsewhere.
        let cases: [Case; 3] = [
            (
                &[(0, 0), (1, 0), (0, 1), (1, 1), (0, 2)],
                [(0, 0), (0, 1), (0, 2)],
            ),
            (
                &[(0, 1), (0, 0), (1, 1), (0, 2), (2, 1)],
                [(0, 1), (1, 1), (2, 1)],
            ),
            (
                &[(0, 0), (0, 1), (1, 1), (0, 2), (2, 2)],
                [(0, 0), (1, 1), (2, 2)],
            ),
        ];
        for (moves, line) in cases {
            let g = play(moves);
            assert_eq!(
                g.phase(),
                Phase::Won {
                    winner: Player::X,
                    line
                }
            );
        }
    }

    #[test]
    fn o_can_win_and_anti_diagonal_counts() {
        let g = play(&[(0, 0), (0, 2), (0, 1), (1, 1), (2, 2), (2, 0)]);
        assert_eq!(
            g.phase(),
            Phase::Won {
                winner: Player::O,
                line: [(0, 2), (1, 1), (2, 0)]
            }
        );
        assert_eq!(g.status_text(), "O wins!");
    }

    #[test]
    fn full_board_without_winner_is_a_draw() {
        // X O X
        // X O O
        // O X X
        let g = play(&[
            (0, 0),
            (0, 1),
            (0, 2),
            (1, 1),
            (1, 0),
            (1, 2),
            (2, 1),
            (2, 0),
            (2, 2),
        ]);
        assert_eq!(g.phase(), Phase::Draw);
        assert_eq!(g.status_text(), "It's a draw!");
    }

    #[test]
    fn win_on_last_cell_beats_draw() {
        // The ninth move fills the board and also completes a line for X.
        let g = play(&[
            (0, 0),
            (0, 1),
            (0, 2),
            (1, 0),
            (1, 1),
            (2, 0),
            (1, 2),
            (2, 1),
            (2, 2),
        ]);
        assert!(matches!(
            g.phase(),
            Phase::Won {
                winner: Player::X,
                ..
            }
        ));
    }

    #[test]
    fn no_moves_after_game_over() {
        let mut g = play(&[(0, 0), (1, 0), (0, 1), (1, 1), (0, 2)]);
        let before = g.clone();
        assert_eq!(g.place_mark(2, 2), Err(MoveError::GameOver));
        assert_eq!(g, before);
    }

    #[test]
    fn reset_restores_initial_state() {
        let mut g = play(&[(0, 0), (1, 0), (0, 1), (1, 1), (0, 2)]);
        g.reset();
        assert_eq!(g, Game::new());
        assert_eq!(g.status_text(), "Current Turn: X");
    }

    #[test]
    fn errors_have_readable_messages() {
        assert_eq!(
            MoveError::Occupied { row: 1, col: 2 }.to_string(),
            "cell (1, 2) is already taken"
        );
    }
}

/// Kani proof harnesses. Run with `cargo kani -p tic-tac-toe-core`.
///
/// Each harness plays up to nine moves chosen by the model checker, so the
/// properties hold for every possible sequence of moves, not just sampled ones.
#[cfg(kani)]
mod verification {
    use super::*;

    const MAX_MOVES: usize = 9;

    fn count(game: &Game, player: Player) -> usize {
        game.board
            .iter()
            .flatten()
            .filter(|cell| **cell == Some(player))
            .count()
    }

    /// Plays `MAX_MOVES` in-bounds symbolic moves, ignoring rejected ones.
    fn symbolic_game() -> Game {
        let mut game = Game::new();
        for _ in 0..MAX_MOVES {
            let row: usize = kani::any();
            let col: usize = kani::any();
            kani::assume(row < 3 && col < 3);
            let _ = game.place_mark(row, col);
        }
        game
    }

    /// `place_mark` accepts any `(row, col)` without panicking, and its result
    /// matches the board: `Ok` fills one empty cell with the mover's mark, and
    /// every `Err` leaves the game untouched for the stated reason.
    #[kani::proof]
    #[kani::unwind(11)]
    fn place_mark_is_total_and_consistent() {
        let mut game = Game::new();
        for _ in 0..MAX_MOVES {
            let row: usize = kani::any();
            let col: usize = kani::any();
            let before = game.clone();

            match game.place_mark(row, col) {
                Ok(()) => {
                    assert!(row < 3 && col < 3);
                    assert!(before.phase == Phase::Playing);
                    assert!(before.board[row][col].is_none());
                    assert!(game.board[row][col] == Some(before.turn));
                }
                Err(MoveError::GameOver) => {
                    assert!(before.phase != Phase::Playing);
                    assert!(game == before);
                }
                Err(MoveError::OutOfBounds { row: r, col: c }) => {
                    assert!(r == row && c == col);
                    assert!(row >= 3 || col >= 3);
                    assert!(game == before);
                }
                Err(MoveError::Occupied { row: r, col: c }) => {
                    assert!(r == row && c == col);
                    assert!(row < 3 && col < 3);
                    assert!(before.board[row][col].is_some());
                    assert!(game == before);
                }
            }
        }
    }

    /// X moves first and players alternate, so X never trails O and never
    /// leads by more than one mark.
    #[kani::proof]
    #[kani::unwind(11)]
    fn mark_counts_stay_balanced() {
        let game = symbolic_game();
        let x = count(&game, Player::X);
        let o = count(&game, Player::O);
        assert!(x == o || x == o + 1);
    }

    /// The phase always agrees with the board.
    #[kani::proof]
    #[kani::unwind(11)]
    fn phase_matches_board() {
        let game = symbolic_game();
        match game.phase {
            Phase::Won { winner, line } => {
                for (r, c) in line {
                    assert!(r < 3 && c < 3);
                    assert!(game.board[r][c] == Some(winner));
                }
            }
            Phase::Draw => {
                assert!(game.board.iter().flatten().all(Option::is_some));
                assert!(game.winning_line(Player::X).is_none());
                assert!(game.winning_line(Player::O).is_none());
            }
            Phase::Playing => {
                assert!(game.winning_line(Player::X).is_none());
                assert!(game.winning_line(Player::O).is_none());
            }
        }
    }
}
