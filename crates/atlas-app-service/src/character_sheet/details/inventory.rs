use super::{Changes, field, unordered_strings};
use crate::character_sheet::{
    inventory::{
        container_display_names, container_name, damage_type, equipment_report_name,
        formula_entries, formula_label, imported_gear,
    },
    value, values,
};
use crate::pathbuilder_sheet::{ImportedContainer, PathbuilderSheet};
use std::collections::BTreeMap;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Weapon<'a> {
    base: Option<&'a str>,
    quantity: Option<i64>,
    proficiency: Option<&'a str>,
    attack: Option<i64>,
    die: Option<&'a str>,
    damage_type: Option<&'a str>,
    damage_bonus: Option<i64>,
    potency: Option<i64>,
    striking: Option<&'a str>,
    material: Option<&'a str>,
    grade: Option<&'a str>,
    runes: Option<Vec<&'a str>>,
    increased_dice: Option<bool>,
    is_inventor: Option<bool>,
}

fn weapons(sheet: &PathbuilderSheet) -> impl Iterator<Item = (&str, Weapon<'_>)> {
    values(&sheet.weapons).map(|weapon| {
        (
            equipment_report_name(&weapon.name, &weapon.display, "Unnamed weapon"),
            Weapon {
                base: field(&weapon.name),
                quantity: value(&weapon.quantity).copied(),
                proficiency: field(&weapon.proficiency),
                attack: value(&weapon.attack).copied(),
                die: field(&weapon.die),
                damage_type: field(&weapon.damage_type).map(damage_type),
                damage_bonus: value(&weapon.damage_bonus).copied(),
                potency: value(&weapon.potency).copied(),
                striking: field(&weapon.striking),
                material: field(&weapon.material),
                grade: field(&weapon.grade),
                runes: unordered_strings(&weapon.runes),
                increased_dice: value(&weapon.increased_dice).copied(),
                is_inventor: value(&weapon.is_inventor).copied(),
            },
        )
    })
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Armor<'a> {
    base: Option<&'a str>,
    quantity: Option<i64>,
    proficiency: Option<&'a str>,
    potency: Option<i64>,
    resilient: Option<&'a str>,
    material: Option<&'a str>,
    grade: Option<&'a str>,
    runes: Option<Vec<&'a str>>,
    worn: Option<bool>,
}

fn armor(sheet: &PathbuilderSheet) -> impl Iterator<Item = (&str, Armor<'_>)> {
    values(&sheet.armor).map(|armor| {
        (
            equipment_report_name(&armor.name, &armor.display, "Unnamed armor"),
            Armor {
                base: field(&armor.name),
                quantity: value(&armor.quantity).copied(),
                proficiency: field(&armor.proficiency),
                potency: value(&armor.potency).copied(),
                resilient: field(&armor.resilient),
                material: field(&armor.material),
                grade: field(&armor.grade),
                runes: unordered_strings(&armor.runes),
                worn: value(&armor.worn).copied(),
            },
        )
    })
}

fn formulas(sheet: &PathbuilderSheet) -> impl Iterator<Item = ((Option<&str>, &str), ())> {
    formula_entries(sheet)
        .flat_map(|(category, known)| known.map(move |name| ((category, name.as_str()), ())))
}

fn coins(sheet: &PathbuilderSheet) -> impl Iterator<Item = (&'static str, i64)> {
    value(&sheet.money).into_iter().flat_map(|money| {
        [
            ("cp", &money.cp),
            ("gp", &money.gp),
            ("pp", &money.pp),
            ("sp", &money.sp),
        ]
        .into_iter()
        .filter_map(|(currency, amount)| Some((currency, *value(amount)?)))
    })
}

type Gear<'a> = ((Option<&'a str>, &'a str), (i64, &'a str));

fn gear(sheet: &PathbuilderSheet) -> impl Iterator<Item = Gear<'_>> {
    values(&sheet.equipment).map(|entry| {
        let (name, amount, parent, state) = imported_gear(entry);
        ((parent, name), (amount, state))
    })
}

struct Containers<'a> {
    facts: BTreeMap<&'a str, &'a ImportedContainer>,
    labels: BTreeMap<&'a str, String>,
}

impl<'a> Containers<'a> {
    fn new(sheet: &'a PathbuilderSheet) -> Self {
        let facts: BTreeMap<_, _> = value(&sheet.equipment_containers)
            .into_iter()
            .flatten()
            .filter_map(|(id, container)| Some((id.as_str(), value(container)?)))
            .collect();
        let names =
            container_display_names(facts.values().map(|container| container_name(container)));
        let labels = facts.keys().copied().zip(names).collect();
        Self { facts, labels }
    }

    fn label(&self, parent: Option<&str>) -> std::borrow::Cow<'_, str> {
        match parent {
            None => "Loose gear".into(),
            Some(id) => self.labels.get(id).map_or_else(
                || format!("Unresolved container ({id})").into(),
                |label| label.as_str().into(),
            ),
        }
    }
}

pub(super) fn compare(before: &PathbuilderSheet, after: &PathbuilderSheet) -> Changes {
    let mut changes = Changes::default();
    changes.occurrences(armor(before), armor(after), |key, _| {
        format!("Armor & shields · {key}")
    });
    changes.occurrences(coins(before), coins(after), |key, _| {
        format!("Coins · {key}")
    });
    changes.occurrences(formulas(before), formulas(after), |(category, name), _| {
        format!("{} · {name}", formula_label(*category))
    });
    changes.occurrences(weapons(before), weapons(after), |key, _| {
        format!("Weapons · {key}")
    });
    let old = Containers::new(before);
    let new = Containers::new(after);
    changes.occurrences(gear(before), gear(after), |(parent, name), incoming| {
        let group = if incoming { &new } else { &old };
        format!("{} · {name}", group.label(*parent))
    });
    let flags = |container: &&ImportedContainer| {
        [
            &container.bag_of_holding,
            &container.backpack,
            &container.augmentations,
        ]
        .map(|flag| value(flag).copied())
    };
    for (id, before) in &old.facts {
        match new.facts.get(id) {
            Some(after) if flags(before) != flags(after) => {
                changes
                    .0
                    .changed
                    .push(format!("{} · Container", new.label(Some(id))));
            }
            Some(_) => {}
            None => changes
                .0
                .removed
                .push(format!("{} · Container", old.label(Some(id)))),
        }
    }
    for (id, after) in &new.facts {
        let Some(before) = old.facts.get(id) else {
            changes
                .0
                .added
                .push(format!("{} · Container", new.label(Some(id))));
            continue;
        };
        let before = container_name(before);
        let after = container_name(after);
        if before != after {
            changes
                .0
                .changed
                .push(format!("Container · {before} → {after}"));
        }
    }
    changes
}
