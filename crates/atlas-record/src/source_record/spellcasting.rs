use atlas_foundry_model::{
    SourcePresence,
    generated::{SpellSlotData, SpellcastingEntrySlots},
};

/// Borrow the authored slot fields by rank, retaining missing and invalid fields.
pub fn casting_slot_fields(slots: &SpellcastingEntrySlots) -> [&SourcePresence<SpellSlotData>; 11] {
    [
        &slots.slot0,
        &slots.slot1,
        &slots.slot2,
        &slots.slot3,
        &slots.slot4,
        &slots.slot5,
        &slots.slot6,
        &slots.slot7,
        &slots.slot8,
        &slots.slot9,
        &slots.slot10,
    ]
}
