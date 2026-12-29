//! Saved revisions never wrap, saturate or pass through SQLite floating-point arithmetic.
use crate::{LocalStateError, LocalStateResult};

pub(crate) fn next(current: i64) -> LocalStateResult<i64> {
    current
        .checked_add(1)
        .ok_or(LocalStateError::SavedRange("revision"))
}
