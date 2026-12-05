use super::value;
use crate::pathbuilder_sheet::PathbuilderSheet;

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

pub(super) fn check_components(
    level: Option<i64>,
    rank: Option<i64>,
    ability: Option<i64>,
    standard_untrained: bool,
) -> (Option<i64>, Option<i64>) {
    let proficiency = level
        .zip(rank)
        .and_then(|(level, rank)| proficiency_bonus(level, rank, standard_untrained));
    let base = ability
        .zip(proficiency)
        .and_then(|(ability, proficiency)| ability.checked_add(proficiency));
    (proficiency, base)
}
