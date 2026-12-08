//! Unit tests of the update (keys, follow, reconnect, Navigate) are in `tests/update.rs`;
//! these cover the private helpers.

use super::*;

#[test]
fn next_and_previous_positions() {
    let starts = vec![
        Position::lsp(1, 2),
        Position::lsp(3, 0),
        Position::lsp(3, 4),
    ];
    assert_eq!(next_after(&starts, (1, 2)), Some(Position::lsp(3, 0)));
    assert_eq!(last_before(&starts, (3, 0)), Some(Position::lsp(1, 2)));
    assert_eq!(next_after(&starts, (9, 0)), None);
    assert_eq!(last_before(&starts, (0, 0)), None);
}
