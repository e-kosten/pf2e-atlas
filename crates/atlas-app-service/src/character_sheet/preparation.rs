use super::value;
use crate::pathbuilder_sheet::PathbuilderSheet;
use atlas_app_model::{SheetStatusView, SheetTotalBasis, SheetTotalView};

pub(super) fn imported_status(sheet: &PathbuilderSheet) -> SheetStatusView {
    SheetStatusView {
        max_hp: imported_max_hp(sheet).map(|value| SheetTotalView {
            value,
            basis: SheetTotalBasis::Imported,
        }),
        armor_class: value(&sheet.ac_total)
            .and_then(|ac| value(&ac.ac_total))
            .map(|&value| SheetTotalView {
                value,
                basis: SheetTotalBasis::Imported,
            }),
        ..SheetStatusView::default()
    }
}

pub(super) fn imported_max_hp(sheet: &PathbuilderSheet) -> Option<i64> {
    let ability_score = *value(&value(&sheet.abilities)?.con)?;
    let constitution = score_modifier(ability_score)?;
    let attributes = value(&sheet.attributes)?;
    maximum_hp(
        sheet.level,
        *value(&attributes.ancestry_hp)?,
        *value(&attributes.class_hp)?,
        constitution,
        *value(&attributes.bonus_hp_per_level)?,
        *value(&attributes.bonus_hp)?,
    )
}

pub(super) fn score_modifier(score: i64) -> Option<i64> {
    score.checked_sub(10).map(|score| score.div_euclid(2))
}

pub(super) fn maximum_hp(
    level: i64,
    ancestry: i64,
    class_per_level: i64,
    constitution: i64,
    bonus_per_level: i64,
    bonus: i64,
) -> Option<i64> {
    class_per_level
        .checked_add(constitution)?
        .checked_add(bonus_per_level)?
        .checked_mul(level)?
        .checked_add(ancestry)?
        .checked_add(bonus)
        .filter(|hp| *hp > 0)
}

pub(super) fn proficiency_bonus(level: i64, rank: i64, standard_untrained: bool) -> Option<i64> {
    match rank {
        0 if standard_untrained => Some(0),
        2 | 4 | 6 | 8 => level.checked_add(rank),
        _ => None,
    }
}
