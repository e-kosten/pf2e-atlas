//! Conditions shared by spell-list selections and their incoming links.
use super::*;
pub(super) const LEARNED: &str = "Requires learning or discovery.";

pub(super) fn source_notes(offer: &PoolOffer, member: Option<&RecordKey>) -> Vec<String> {
    let mut notes = catalog::notes(offer);
    if member.is_some_and(|m| offer.conditional_members.contains(m)) {
        notes.push(LEARNED.into());
    }
    notes
}
