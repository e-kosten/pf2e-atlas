use super::{Changes, field, unordered_strings};
use crate::character_sheet::{
    checks::{ATTRIBUTE_LABELS, SAVES, SKILLS},
    normalize, preparation,
    stats::{
        exported_attributes, exported_checks, lore_label, other_proficiency_ranks,
        proficiency_label,
    },
    value, values,
};
use crate::pathbuilder_sheet::PathbuilderSheet;
use crate::presentation::attribute_label;

pub(super) fn compare(before: &PathbuilderSheet, after: &PathbuilderSheet) -> Changes {
    let mut changes = Changes::default();
    let previous_attributes = exported_attributes(before);
    let incoming_attributes = exported_attributes(after);
    let before_modifiers = previous_attributes.map(|ability| ability.modifier);
    let after_modifiers = incoming_attributes.map(|ability| ability.modifier);
    for (index, label) in ATTRIBUTE_LABELS.into_iter().enumerate() {
        changes.field(
            previous_attributes[index].score,
            incoming_attributes[index].score,
            || format!("Ability scores · {label}"),
        );
    }
    let (old, new) = (profile(before), profile(after));
    changes.field(old.key_ability, new.key_ability, || {
        "Ability scores · Key ability".to_owned()
    });
    for ((label, old), (_, new)) in old.text.into_iter().zip(new.text) {
        changes.field(old, new, || format!("Character details · {label}"));
    }
    changes.field(old.languages, new.languages, || {
        "Character details · Languages".to_owned()
    });
    changes.field(old.size, new.size, || "Character details · Size".to_owned());

    let hp = |sheet: &PathbuilderSheet, constitution| {
        normalize::hit_point_inputs(sheet).map(|parts| {
            (
                [
                    parts.ancestry,
                    parts.class_per_level,
                    parts.bonus,
                    parts.bonus_per_level,
                ],
                constitution,
                preparation::imported_max_hp(sheet),
            )
        })
    };
    let armor_class = |sheet: &PathbuilderSheet| {
        value(&sheet.ac_total).map(|ac| {
            [
                &ac.ac_total,
                &ac.ac_prof_bonus,
                &ac.ac_ability_bonus,
                &ac.ac_item_bonus,
                &ac.shield_bonus,
            ]
            .map(|part| value(part).copied())
        })
    };
    let speed = |sheet: &PathbuilderSheet| {
        let attributes = value(&sheet.attributes)?;
        let base = value(&attributes.speed).copied();
        let bonus = value(&attributes.speed_bonus).copied();
        (base.is_some() || bonus.is_some()).then_some((base, bonus))
    };
    changes.field(armor_class(before), armor_class(after), || {
        "Defenses · AC".to_owned()
    });
    changes.field(
        hp(before, before_modifiers[2]),
        hp(after, after_modifiers[2]),
        || "Defenses · Max HP".to_owned(),
    );
    changes.field(
        unordered_strings(&before.resistances),
        unordered_strings(&after.resistances),
        || "Defenses · Resistances".to_owned(),
    );
    changes.field(speed(before), speed(after), || {
        "Defenses · Speed".to_owned()
    });

    let old_checks = exported_checks(before, before_modifiers);
    let new_checks = exported_checks(after, after_modifiers);
    for (((_, label, _), old), new) in SAVES
        .into_iter()
        .zip(old_checks.saves)
        .zip(new_checks.saves)
    {
        changes.field(old, new, || format!("Perception & saves · {label}"));
    }
    changes.occurrences(old_checks.lores, new_checks.lores, |name, _| {
        format!("Lore · {}", lore_label(name))
    });
    for (((_, label, _), old), new) in SKILLS
        .into_iter()
        .zip(old_checks.skills)
        .zip(new_checks.skills)
    {
        // The Skills group retains the label when the export omits its facts.
        changes.field(Some(old), Some(new), || format!("Skills · {label}"));
    }
    changes.occurrences(old_checks.bonuses, new_checks.bonuses, |label, _| {
        format!("Other exported bonuses · {label}")
    });
    changes.field(Some(before.name.trim()), Some(after.name.trim()), || {
        "Imported name".to_owned()
    });
    changes.field(Some(before.level), Some(after.level), || {
        "Imported level".to_owned()
    });
    changes
}

#[derive(PartialEq, Eq)]
enum Size<'a> {
    Number(i64),
    Text(&'a str),
}

struct Profile<'a> {
    key_ability: Option<&'a str>,
    languages: Option<Vec<&'a str>>,
    size: Option<Size<'a>>,
    text: [(&'static str, Option<&'a str>); 7],
}

fn profile(sheet: &PathbuilderSheet) -> Profile<'_> {
    let identity = |field_value| {
        field(field_value)
            .map(str::trim)
            .filter(|name| !name.is_empty())
    };
    let biography = |field_value| {
        field(field_value).filter(|value| !value.trim().eq_ignore_ascii_case("Not set"))
    };
    let mut languages: Vec<_> = values(&sheet.languages)
        .map(String::as_str)
        .filter(|language| !language.trim().eq_ignore_ascii_case("None selected"))
        .collect();
    languages.sort_unstable();
    Profile {
        key_ability: identity(&sheet.key_ability).map(attribute_label),
        languages: (!languages.is_empty()).then_some(languages),
        size: match value(&sheet.size_name) {
            Some(text) => (!text.is_empty()).then_some(Size::Text(text)),
            None => value(&sheet.size).copied().map(Size::Number),
        },
        text: [
            ("Age", biography(&sheet.age)),
            ("Ancestry", identity(&sheet.ancestry)),
            ("Background", identity(&sheet.background)),
            ("Class", identity(&sheet.class)),
            ("Deity", biography(&sheet.deity)),
            ("Gender", biography(&sheet.gender)),
            ("Heritage", identity(&sheet.heritage)),
        ],
    }
}

pub(super) fn compare_proficiencies(
    before: &PathbuilderSheet,
    after: &PathbuilderSheet,
) -> Changes {
    fn specific(sheet: &PathbuilderSheet) -> impl Iterator<Item = (&str, Vec<&str>)> {
        value(&sheet.specific_proficiencies)
            .into_iter()
            .flatten()
            .filter_map(|(key, entries)| Some((key.as_str(), unordered_strings(entries)?)))
    }
    let mut changes = Changes::default();
    let label = |key: &&str, _| format!("Other proficiencies · {}", proficiency_label(key));
    changes.occurrences(
        other_proficiency_ranks(before),
        other_proficiency_ranks(after),
        label,
    );
    changes.occurrences(specific(before), specific(after), label);
    changes
}
