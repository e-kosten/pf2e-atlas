use super::{Changes, field, occurrence_groups};
use crate::character_sheet::{magic::focus_points, name, sentence_case, value};
use crate::pathbuilder_sheet::{CasterSource, PathbuilderSheet, indexed_values};
use crate::presentation::attribute_label;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum CasterKey<'a> {
    Ranked(&'a str),
    Focus(&'a str, &'a str),
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Casting<'a> {
    tradition: Option<&'a str>,
    mode: Option<&'a str>,
    ability: Option<&'a str>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum SpellList {
    Known,
    Prepared,
    Focus,
}

type Spell<'a> = (&'a str, (Option<i64>, SpellList));

#[derive(Default, PartialEq, Eq, PartialOrd, Ord)]
struct Caster<'a> {
    casting: Casting<'a>,
    proficiency: Option<i64>,
    ability_bonus: Option<i64>,
    item_bonus: Option<i64>,
    focus_points: Option<i64>,
    innate: Option<bool>,
    slots: Vec<(usize, i64)>,
    spells: Vec<Spell<'a>>,
}

fn casters(sheet: &PathbuilderSheet) -> impl Iterator<Item = (CasterKey<'_>, Caster<'_>)> {
    sheet.casters().filter_map(|source| {
        let (key, mut caster, show_empty) = match source {
            CasterSource::Ranked { source, .. } => {
                let caster = Caster {
                    casting: Casting {
                        tradition: field(&source.magic_tradition),
                        mode: field(&source.spellcasting_type),
                        ability: field(&source.ability),
                    },
                    proficiency: value(&source.proficiency).copied(),
                    focus_points: value(&source.focus_points).copied(),
                    innate: value(&source.innate).copied(),
                    slots: indexed_values(&source.per_day)
                        .filter_map(|(rank, count)| (*count != 0).then_some((rank, *count)))
                        .collect(),
                    ..Default::default()
                };
                let show_empty = caster.innate == Some(true)
                    || caster.focus_points.is_some_and(|points| points != 0);
                (
                    CasterKey::Ranked(name(&source.name, "Unnamed caster")),
                    caster,
                    show_empty,
                )
            }
            CasterSource::Focus {
                tradition,
                attribute,
                source,
                ..
            } => (
                CasterKey::Focus(tradition, attribute),
                Caster {
                    proficiency: value(&source.proficiency).copied(),
                    ability_bonus: value(&source.ability_bonus).copied(),
                    item_bonus: value(&source.item_bonus).copied(),
                    ..Default::default()
                },
                false,
            ),
        };
        caster.spells = source
            .spells()
            .filter(|spell| spell.focus() || !spell.label.trim().is_empty())
            .map(|spell| {
                let list = if spell.focus() {
                    SpellList::Focus
                } else if spell.prepared() {
                    SpellList::Prepared
                } else {
                    SpellList::Known
                };
                (spell.label, (spell.rank, list))
            })
            .collect();
        caster.spells.sort_unstable();
        (show_empty || !caster.spells.is_empty() || !caster.slots.is_empty())
            .then_some((key, caster))
    })
}

pub(super) fn compare(before: &PathbuilderSheet, after: &PathbuilderSheet) -> Changes {
    let mut changes = Changes::default();
    for (key, (before, after)) in occurrence_groups(casters(before), casters(after)) {
        let distinguish = before
            .iter()
            .chain(&after)
            .map(|caster| caster.casting)
            .collect::<BTreeSet<_>>()
            .len()
            > 1
            && (before.len() > 1 || after.len() > 1);
        let (before, after) = unmatched(&before, &after);
        let describe = |casting: Casting<'_>| match key {
            CasterKey::Ranked(name) if distinguish => {
                let detail = [casting.tradition, casting.mode, casting.ability]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(", ");
                if detail.is_empty() {
                    format!("{name} (unspecified casting)")
                } else {
                    format!("{name} ({detail})")
                }
            }
            CasterKey::Ranked(name) => name.to_owned(),
            CasterKey::Focus(tradition, ability) => {
                format!(
                    "{} focus · {}",
                    sentence_case(tradition),
                    attribute_label(ability)
                )
            }
        };

        let mut old_only = Vec::new();
        let mut new_only = Vec::new();
        for (casting, (before, after)) in occurrence_groups(
            before.into_iter().map(|caster| (caster.casting, caster)),
            after.into_iter().map(|caster| (caster.casting, caster)),
        ) {
            if before.is_empty() {
                new_only.extend(after);
            } else if after.is_empty() {
                old_only.extend(before);
            } else {
                compare_group(&mut changes, &describe(casting), &before, &after);
            }
        }
        if let ([left], [right]) = (old_only.as_slice(), new_only.as_slice()) {
            compare_group(&mut changes, &describe(right.casting), &[*left], &[*right]);
        } else {
            for (casting, (before, after)) in occurrence_groups(
                old_only.into_iter().map(|caster| (caster.casting, caster)),
                new_only.into_iter().map(|caster| (caster.casting, caster)),
            ) {
                compare_group(&mut changes, &describe(casting), &before, &after);
            }
        }
    }
    changes.field(focus_points(before), focus_points(after), || {
        "Focus pool · Points".to_owned()
    });
    changes
}

/// Cancel whole bundles before comparing ranks, capacities or individual spells.
/// The exported caster positions are meaningful within one build only.
fn unmatched<'a, T: Ord>(before: &'a [T], after: &'a [T]) -> (Vec<&'a T>, Vec<&'a T>) {
    let mut counts = BTreeMap::<&T, (usize, usize)>::new();
    for caster in before {
        counts.entry(caster).or_default().0 += 1;
    }
    for caster in after {
        counts.entry(caster).or_default().1 += 1;
    }
    let mut old = Vec::new();
    let mut new = Vec::new();
    for (caster, (left, right)) in counts {
        old.extend(std::iter::repeat_n(caster, left.saturating_sub(right)));
        new.extend(std::iter::repeat_n(caster, right.saturating_sub(left)));
    }
    (old, new)
}

fn compare_group(
    changes: &mut Changes,
    label: &str,
    before: &[&Caster<'_>],
    after: &[&Caster<'_>],
) {
    fn numerics<'a>(casters: &'a [&Caster<'_>]) -> impl Iterator<Item = (&'static str, i64)> + 'a {
        casters.iter().flat_map(|caster| {
            [
                ("Ability bonus", caster.ability_bonus),
                ("Focus points", caster.focus_points),
                ("Item bonus", caster.item_bonus),
                ("Proficiency", caster.proficiency),
            ]
            .into_iter()
            .filter_map(|(key, value)| Some((key, value?)))
        })
    }
    fn text<'a>(casters: &'a [&Caster<'a>]) -> impl Iterator<Item = (&'static str, &'a str)> + 'a {
        casters.iter().flat_map(|caster| {
            [
                ("Casting type", caster.casting.mode),
                ("Key ability", caster.casting.ability),
                ("Tradition", caster.casting.tradition),
            ]
            .into_iter()
            .filter_map(|(key, value)| Some((key, value?)))
        })
    }
    let before_count = changes.len();
    changes.occurrences(numerics(before), numerics(after), |key, _| {
        format!("{label} · {key}")
    });
    changes.occurrences(text(before), text(after), |key, _| {
        format!("{label} · {key}")
    });
    changes.occurrences(
        before
            .iter()
            .filter_map(|caster| Some(((), caster.innate?))),
        after.iter().filter_map(|caster| Some(((), caster.innate?))),
        |_, _| format!("{label} · Innate"),
    );
    changes.occurrences(
        before
            .iter()
            .flat_map(|caster| caster.slots.iter().copied()),
        after.iter().flat_map(|caster| caster.slots.iter().copied()),
        |rank, _| {
            if *rank == 0 {
                format!("{label} · Cantrips")
            } else {
                format!("{label} · Rank {rank}")
            }
        },
    );
    changes.occurrences(
        before
            .iter()
            .flat_map(|caster| caster.spells.iter().copied()),
        after
            .iter()
            .flat_map(|caster| caster.spells.iter().copied()),
        |name, _| format!("{label} · {name}"),
    );
    if changes.len() == before_count && before.len() + after.len() > 1 {
        // The known facts changed distribution across indistinguishable casting entries.
        changes.0.changed.push(format!("{label} · Casting entries"));
    }
}
