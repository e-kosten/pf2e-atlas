use atlas_dice::DiceError;

pub(crate) struct DamageGroup {
    pub damage_type: String,
    pub persistent: bool,
    pub raw_total: i32,
}

// Foundry groups by type and persistence before flooring each instance.
pub(crate) fn group_damage<'a>(
    parts: impl IntoIterator<Item = (&'a str, bool, i32)>,
) -> Result<Vec<DamageGroup>, DiceError> {
    let mut groups: Vec<DamageGroup> = vec![];
    for (damage_type, persistent, total) in parts {
        if let Some(group) = groups
            .iter_mut()
            .find(|group| group.damage_type == damage_type && group.persistent == persistent)
        {
            group.raw_total = group.raw_total.checked_add(total).ok_or(DiceError::Limit)?;
        } else {
            groups.push(DamageGroup {
                damage_type: damage_type.into(),
                persistent,
                raw_total: total,
            });
        }
    }
    Ok(groups)
}

pub(crate) fn damage_sum(
    groups: &[DamageGroup],
    persistent: bool,
) -> Result<(Option<i32>, i32), DiceError> {
    let mut selected = groups
        .iter()
        .filter(|group| group.persistent == persistent)
        .peekable();
    if selected.peek().is_none() {
        return Ok((None, 0));
    }
    let total = selected.try_fold(0_i32, |sum, group| {
        sum.checked_add(group.raw_total.max(0))
            .ok_or(DiceError::Limit)
    })?;
    let minimum_adjustment = i32::from(total == 0);
    Ok((Some(total + minimum_adjustment), minimum_adjustment))
}
