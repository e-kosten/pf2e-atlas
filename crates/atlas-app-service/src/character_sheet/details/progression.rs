use super::{Changes, field, strings, unordered_strings};
use crate::character_sheet::{
    name,
    progression::{boost_origin_entries, exported_boosts},
    value, values,
};
use crate::pathbuilder_sheet::PathbuilderSheet;

type Choice<'a> = (
    &'a str,
    Option<i64>,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
);

fn feats(sheet: &PathbuilderSheet) -> impl Iterator<Item = ((bool, &str), Choice<'_>)> {
    values(&sheet.feats).map(|feat| {
        let source = &feat.authored;
        let level = source.acquired_level();
        (
            (level.is_none(), source.name.as_str()),
            (
                source.category.as_str(),
                level,
                source.choice.as_deref().filter(|text| !text.is_empty()),
                field(&feat.slot),
                field(&feat.selection_kind),
                field(&feat.selection_detail),
            ),
        )
    })
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Boost<'a> {
    Origin(&'static str),
    Level(&'a str),
}

fn boosts(sheet: &PathbuilderSheet) -> impl Iterator<Item = (Boost<'_>, Vec<&str>)> {
    exported_boosts(sheet).into_iter().flat_map(|boosts| {
        let origins = boost_origin_entries(boosts)
            .into_iter()
            .filter_map(|(origin, choices)| Some((Boost::Origin(origin), strings(choices)?)));
        let levels = value(&boosts.map_levelled_boosts)
            .into_iter()
            .flatten()
            .filter_map(|(level, choices)| Some((Boost::Level(level.as_str()), strings(choices)?)));
        origins.chain(levels)
    })
}

pub(super) fn compare(before: &PathbuilderSheet, after: &PathbuilderSheet) -> Changes {
    let mut changes = Changes::default();
    changes.occurrences(boosts(before), boosts(after), |key, _| match key {
        Boost::Origin(origin) => format!("Ability boosts · {origin}"),
        Boost::Level(level) => format!("Ability boosts · Level {level} boosts"),
    });
    changes.occurrences(feats(before), feats(after), |(unplaced, key), _| {
        let group = if *unplaced {
            "Feats & features"
        } else {
            "Feats"
        };
        format!("{group} · {key}")
    });
    changes.occurrences(
        values(&before.specials).map(|name| (name.as_str(), ())),
        values(&after.specials).map(|name| (name.as_str(), ())),
        |key, _| format!("Special abilities · {key}"),
    );
    changes
}

#[derive(Default, PartialEq, Eq, PartialOrd, Ord)]
struct Companion<'a> {
    kind: Option<&'a str>,
    animal: Option<&'a str>,
    mature: Option<bool>,
    incredible: Option<bool>,
    incredible_type: Option<&'a str>,
    specializations: Option<Vec<&'a str>>,
    armor: Option<&'a str>,
}

fn companions(sheet: &PathbuilderSheet) -> impl Iterator<Item = (&str, Companion<'_>)> {
    fn text(value: &crate::pathbuilder_sheet::ImportedField<String>) -> Option<&str> {
        field(value).filter(|value| !value.trim().is_empty())
    }
    values(&sheet.pets).filter_map(|companion| {
        let facts = Companion {
            kind: text(&companion.kind),
            animal: text(&companion.animal),
            mature: value(&companion.mature).copied(),
            incredible: value(&companion.incredible).copied(),
            incredible_type: text(&companion.incredible_type),
            specializations: unordered_strings(&companion.specializations),
            armor: text(&companion.armor),
        };
        let label = name(&companion.name, "");
        if !label.trim().is_empty() {
            Some((label, facts))
        } else if facts != Companion::default() {
            Some(("Unnamed companion", facts))
        } else {
            None
        }
    })
}

pub(super) fn compare_companions(before: &PathbuilderSheet, after: &PathbuilderSheet) -> Changes {
    let mut changes = Changes::default();
    changes.occurrences(companions(before), companions(after), |key, _| {
        format!("Companions · {key}")
    });
    changes
}
