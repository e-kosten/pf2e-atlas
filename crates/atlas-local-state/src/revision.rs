//! Saved revisions never wrap, saturate or pass through SQLite floating-point arithmetic.
use crate::{LocalStateError, LocalStateResult};

pub(crate) fn next(current: i64) -> LocalStateResult<i64> {
    current
        .checked_add(1)
        .ok_or(LocalStateError::SavedRange("revision"))
}

// Encounter snapshots reserve i64::MAX for the revision and clock.
pub(crate) fn encounter(current: i64, delta: i64) -> LocalStateResult<i64> {
    current
        .checked_add(delta)
        .filter(|&n| n < i64::MAX)
        .ok_or(LocalStateError::SavedRange("encounter revision"))
}
