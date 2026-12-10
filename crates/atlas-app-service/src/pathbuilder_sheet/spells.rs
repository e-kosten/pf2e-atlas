//! Borrowed Pathbuilder caster and spell occurrences in their original order.
use super::{
    ImportedCaster, ImportedField, ImportedFocus, ImportedSpellRank, PathbuilderSheet, SourceList,
};

fn value<T>(field: &ImportedField<T>) -> Option<&T> {
    match field {
        ImportedField::Value(value) => Some(value),
        _ => None,
    }
}

/// Keep array positions even when the typed decoder could only read some rows.
pub(crate) fn indexed_values<T>(field: &SourceList<T>) -> impl Iterator<Item = (usize, &T)> {
    value(field)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, entry)| Some((index, value(entry)?)))
}

#[derive(Clone, Copy)]
pub(crate) enum CasterSource<'a> {
    Ranked {
        index: usize,
        source: &'a ImportedCaster,
    },
    Focus {
        tradition_index: usize,
        caster_index: usize,
        tradition: &'a str,
        attribute: &'a str,
        source: &'a ImportedFocus,
    },
}

impl PathbuilderSheet {
    pub(crate) fn casters(&self) -> impl Iterator<Item = CasterSource<'_>> {
        let ranked = indexed_values(&self.spell_casters)
            .map(|(index, source)| CasterSource::Ranked { index, source });
        let focus = value(&self.focus)
            .into_iter()
            .flatten()
            .enumerate()
            .flat_map(|(tradition_index, (tradition, casting))| {
                value(casting).into_iter().flatten().enumerate().filter_map(
                    move |(caster_index, (attribute, source))| {
                        Some(CasterSource::Focus {
                            tradition_index,
                            caster_index,
                            tradition,
                            attribute,
                            source: value(source)?,
                        })
                    },
                )
            });
        ranked.chain(focus)
    }
}

impl<'a> CasterSource<'a> {
    pub(crate) fn id(self) -> String {
        match self {
            Self::Ranked { index, .. } => format!("caster-{index}"),
            Self::Focus {
                tradition_index,
                caster_index,
                ..
            } => {
                format!("focus-caster-{tradition_index}-{caster_index}")
            }
        }
    }

    pub(crate) fn spells(self) -> impl Iterator<Item = ExportSpell<'a>> {
        let (ranked, focus) = match self {
            Self::Ranked { source, .. } => (Some(source), None),
            Self::Focus { source, .. } => (None, Some(source)),
        };
        ranked
            .into_iter()
            .flat_map(|source| {
                ranked_spells(&source.spells, false).chain(ranked_spells(&source.prepared, true))
            })
            .chain(focus.into_iter().flat_map(|source| {
                [
                    (&source.focus_cantrips, true),
                    (&source.focus_spells, false),
                ]
                .into_iter()
                .flat_map(|(field, cantrip)| {
                    indexed_values(field).map(move |(index, label)| ExportSpell {
                        index,
                        label,
                        rank: cantrip.then_some(0),
                        list: SpellList::Focus { cantrip },
                    })
                })
            }))
    }
}

fn ranked_spells(
    list: &SourceList<ImportedSpellRank>,
    prepared: bool,
) -> impl Iterator<Item = ExportSpell<'_>> {
    indexed_values(list).flat_map(move |(row, group)| {
        indexed_values(&group.list).map(move |(index, label)| ExportSpell {
            index,
            label,
            rank: value(&group.spell_level).copied(),
            list: SpellList::Ranked { prepared, row },
        })
    })
}

enum SpellList {
    Ranked { prepared: bool, row: usize },
    Focus { cantrip: bool },
}

pub(crate) struct ExportSpell<'a> {
    index: usize,
    pub(crate) label: &'a str,
    pub(crate) rank: Option<i64>,
    list: SpellList,
}

impl ExportSpell<'_> {
    pub(crate) fn id(&self, caster: &str) -> String {
        match self.list {
            SpellList::Ranked { prepared, row } => {
                let list = if prepared { "prepared" } else { "known" };
                format!("{caster}-{list}-{row}-{}", self.index)
            }
            SpellList::Focus { cantrip } => {
                let list = if cantrip { "cantrip" } else { "spell" };
                format!("{caster}-{list}-{}", self.index)
            }
        }
    }

    pub(crate) fn prepared(&self) -> bool {
        matches!(self.list, SpellList::Ranked { prepared: true, .. })
    }

    pub(crate) fn focus(&self) -> bool {
        matches!(self.list, SpellList::Focus { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::super::read_sheet;

    #[test]
    fn known_prepared_and_focus_keep_the_original_export_positions() {
        let sheet = read_sheet(r#"{"build":{"name":"Caster","level":3,
            "spellCasters":[null,{"spells":[null,{"spellLevel":1,"list":[null,"Heal"]}],
                "prepared":[{"spellLevel":3,"list":["Heal"]}]}],
            "focus":{"divine":{"cha":null,"wis":{"focusCantrips":[null,"Guidance"],"focusSpells":["Ward"]}}}
        }}"#).unwrap();
        let spells: Vec<_> = sheet
            .casters()
            .flat_map(|caster| {
                let id = caster.id();
                caster
                    .spells()
                    .map(move |spell| (spell.id(&id), spell.rank, spell.prepared()))
            })
            .collect();
        assert_eq!(
            spells,
            [
                ("caster-1-known-1-1".into(), Some(1), false),
                ("caster-1-prepared-0-0".into(), Some(3), true),
                ("focus-caster-0-1-cantrip-1".into(), Some(0), false),
                ("focus-caster-0-1-spell-0".into(), None, false),
            ]
        );
    }
}
