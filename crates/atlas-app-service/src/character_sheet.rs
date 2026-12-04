mod checks;
mod details;
mod inventory;
mod magic;
mod pregen;
mod preparation;
mod progression;
mod source_details;
mod stats;

use crate::{
    AppServiceResult, AtlasAppService,
    pathbuilder_sheet::{ImportedField, PathbuilderSheet, read_sheet},
};
use atlas_app_model::{
    CharacterSheetResponse, CharacterSheetView, SheetFactRole, SheetFactView, SheetGroupKind,
    SheetGroupView, SheetRowKind, SheetRowView, SheetSectionKind, SheetSectionView,
    SheetStatusView,
};
use atlas_domain::{RecordKey, SourceRecordSummary, normalize_record_name};
use atlas_local_state::{PcAbilityKind, PcReference};
use atlas_search::{AtlasRetrievalService, ResolveRecordRequest};
use std::{collections::HashMap, fmt::Display};

pub(super) use details::compare_imports;

use atlas_app_model::CharacterSection;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub(super) enum SheetLayout<'a> {
    Browser,
    Context(&'a [CharacterSection]),
    Refresh(&'a [CharacterSection]),
}

impl SheetLayout<'_> {
    fn includes_sheet(self) -> bool {
        !matches!(self, Self::Context(_))
    }
    fn selected(self, section: CharacterSection) -> bool {
        match self {
            Self::Browser => false,
            Self::Context(selected) | Self::Refresh(selected) => selected.contains(&section),
        }
    }
    fn links(self, section: CharacterSection) -> bool {
        matches!(self, Self::Browser) || self.selected(section)
    }
}

#[derive(Default)]
pub(super) struct SheetGroups {
    pub(super) context: BTreeMap<CharacterSection, Vec<SheetGroupView>>,
    pub(super) sections: Vec<SheetSectionView>,
    shield: Option<atlas_app_model::SheetShieldView>,
}

pub(super) fn project_groups(
    sheet: &PathbuilderSheet,
    reference: Option<&PcReference>,
    retrieval: Option<&AtlasRetrievalService>,
    layout: SheetLayout<'_>,
) -> AppServiceResult<SheetGroups> {
    use CharacterSection as C;
    use SheetSectionKind as S;
    let mut output = SheetGroups::default();
    stats::project(
        sheet,
        retrieval.filter(|_| layout.links(C::Identity)),
        layout,
        &mut output,
    )?;
    let keys = std::cell::LazyCell::new(|| ability_keys(reference));
    let mut linked_items = inventory::ItemLinks::new(retrieval);
    let mut plain_items = inventory::ItemLinks::new(None);
    for (kind, parts) in [
        (S::Progression, &[C::CharacterOptions][..]),
        (S::Magic, &[C::Spellcasting]),
        (S::Inventory, &[C::Equipment, C::Money, C::Crafting]),
        (S::Companions, &[C::Companions]),
        (S::Proficiencies, &[C::Proficiencies]),
    ] {
        let mut combined = Vec::new();
        for &part in parts {
            let selected = layout.selected(part);
            if !layout.includes_sheet() && !selected {
                continue;
            }
            let items = if layout.links(part) {
                &mut linked_items
            } else {
                &mut plain_items
            };
            let groups = match part {
                C::Equipment => inventory::equipment(sheet, items)?,
                C::Money => inventory::coins(sheet).into_iter().collect(),
                C::Crafting => inventory::formulas(sheet, items)?,
                C::Proficiencies => stats::proficiencies(sheet),
                C::CharacterOptions => progression::groups(sheet, &keys),
                C::Spellcasting => magic::groups(sheet, &keys),
                C::Companions => companions(sheet),
                C::Identity | C::Statistics | C::Abilities | C::Source => continue,
            };
            if layout.includes_sheet() {
                if selected {
                    output.context.insert(part, groups.clone());
                }
                combined.extend(groups);
            } else {
                output.context.insert(part, groups);
            }
        }
        if layout.includes_sheet() {
            output.sections.push(section(kind, combined));
        }
    }
    output.shield = linked_items.active_shield();
    Ok(output)
}

pub(super) struct ProjectedImport<'a> {
    pub(super) json: &'a str,
    pub(super) parsed: PathbuilderSheet,
    pub(super) groups: SheetGroups,
    imported_actions: Vec<SheetRowView>,
}

impl<'a> ProjectedImport<'a> {
    pub(super) fn read(
        json: &'a str,
        reference: Option<&PcReference>,
        retrieval: Option<&AtlasRetrievalService>,
        layout: SheetLayout<'_>,
    ) -> AppServiceResult<Self> {
        let parsed = read_sheet(json)?;
        let groups = project_groups(&parsed, reference, retrieval, layout)?;
        let imported_actions = match (reference, retrieval) {
            (Some(reference), Some(retrieval)) if layout.includes_sheet() => {
                progression::imported_actions(reference, retrieval)?
            }
            _ => Vec::new(),
        };
        Ok(Self {
            json,
            parsed,
            groups,
            imported_actions,
        })
    }

    pub(super) fn into_sheet(mut self) -> AppServiceResult<CharacterSheetView> {
        let attacks = inventory::weapon_actions(&mut self.groups.sections);
        if !self.imported_actions.is_empty() {
            let moved: std::collections::HashSet<_> = self
                .imported_actions
                .iter()
                .filter_map(|row| row.ability_key.as_deref())
                .collect();
            for group in self
                .groups
                .sections
                .iter_mut()
                .filter(|section| section.kind == SheetSectionKind::Progression)
                .flat_map(|section| &mut section.groups)
                .filter(|group| group.kind == Some(SheetGroupKind::SpecialAbilities))
            {
                group.rows.retain(|row| {
                    row.ability_key
                        .as_deref()
                        .is_none_or(|key| !moved.contains(key))
                });
            }
            for section in &mut self.groups.sections {
                section
                    .groups
                    .retain(|group| !group.rows.is_empty() || !group.spell_ranks.is_empty());
            }
        }
        let mut groups = vec![attacks];
        groups.extend(action_groups(self.imported_actions));
        let actions = section(SheetSectionKind::Actions, groups);
        if !actions.groups.is_empty() {
            self.groups.sections.push(actions);
        }
        assign_occurrence_ids(&mut self.groups.sections);
        let mut status = preparation::imported_status(&self.parsed);
        status.shield = self.groups.shield;
        Ok(CharacterSheetView {
            name: self.parsed.name.trim().to_owned(),
            level: Some(self.parsed.level),
            status,
            has_additional_details: source_details::has_source_details(self.json)?,
            sections: self.groups.sections,
        })
    }
}

impl AtlasAppService {
    pub fn character_sheet(&self, key: &str) -> AppServiceResult<CharacterSheetResponse> {
        let key = key.to_owned();
        self.with_saved_detail(
            |runtime, state| runtime.reference_read(state, None),
            move |state| {
                let characters = state.local_state()?.characters();
                let character = characters.get(&key)?;
                let source = characters.pathbuilder_source(&key)?;
                let needs_catalog = source.is_some();
                Ok(((character, source), needs_catalog))
            },
            |(character, source), reference| {
                let retrieval = crate::character_context::optional_retrieval(reference)?;
                let sheet = source
                    .map(|source| {
                        ProjectedImport::read(
                            source.json(),
                            character.reference.as_ref(),
                            retrieval,
                            SheetLayout::Browser,
                        )?
                        .into_sheet()
                    })
                    .transpose()?;
                let sheet = sheet.unwrap_or_else(|| CharacterSheetView {
                    name: character.name,
                    level: character.level,
                    status: SheetStatusView::default(),
                    has_additional_details: false,
                    sections: Vec::new(),
                });
                Ok(CharacterSheetResponse {
                    character_key: character.character_key,
                    character_revision: character.revision,
                    sheet: Some(sheet),
                })
            },
        )
    }
}

fn unique_pf2e_record(
    retrieval: &AtlasRetrievalService,
    query: &str,
    eligible: impl Fn(&SourceRecordSummary) -> bool,
) -> AppServiceResult<Option<RecordKey>> {
    let mut matches = retrieval
        .resolve_record(ResolveRecordRequest {
            query,
            filter: None,
        })?
        .into_iter()
        .filter(|result| retrieval.is_pf2e_record(&result.record.key) && eligible(&result.record));
    let first = matches.next();
    Ok(first
        .filter(|_| matches.next().is_none())
        .map(|result| result.record.key))
}

type AbilityKeys<'a> = HashMap<(PcAbilityKind, String, String), &'a str>;

fn ability_keys(reference: Option<&PcReference>) -> AbilityKeys<'_> {
    reference
        .into_iter()
        .flat_map(|reference| &reference.abilities)
        .map(|ability| {
            (
                ability_identity(ability.kind, &ability.label, ability.choice.as_deref()),
                ability.key.as_str(),
            )
        })
        .collect()
}

fn ability_identity(
    kind: PcAbilityKind,
    name: &str,
    choice: Option<&str>,
) -> (PcAbilityKind, String, String) {
    (
        kind,
        normalize_record_name(name),
        choice.map(normalize_record_name).unwrap_or_default(),
    )
}

fn ability_row(
    abilities: &AbilityKeys<'_>,
    kind: PcAbilityKind,
    name: &str,
    choice: Option<&str>,
    facts: Vec<SheetFactView>,
) -> SheetRowView {
    let mut row = row(name, facts);
    row.ability_key = abilities
        .get(&ability_identity(kind, name, choice))
        .map(|key| (*key).to_owned());
    row
}

fn section(kind: SheetSectionKind, groups: Vec<SheetGroupView>) -> SheetSectionView {
    SheetSectionView {
        kind,
        groups: groups
            .into_iter()
            .filter(|group| !group.rows.is_empty() || !group.spell_ranks.is_empty())
            .collect(),
    }
}

fn group(label: impl Into<String>, rows: Vec<SheetRowView>) -> SheetGroupView {
    SheetGroupView {
        label: label.into(),
        kind: None,
        container_id: None,
        rows,
        spell_ranks: Vec::new(),
    }
}

fn typed_group(
    kind: SheetGroupKind,
    label: impl Into<String>,
    rows: Vec<SheetRowView>,
) -> SheetGroupView {
    let mut group = group(label, rows);
    group.kind = Some(kind);
    group
}

fn summary(label: &str, facts: Vec<SheetFactView>) -> SheetGroupView {
    let rows = facts
        .into_iter()
        .map(|fact| compact_row(fact.label, Some(fact.value), Vec::new()));
    group(label, rows.collect())
}

fn compact_row(
    label: impl Into<String>,
    summary_value: Option<String>,
    facts: Vec<SheetFactView>,
) -> SheetRowView {
    let mut row = row(label, facts);
    row.summary_value = summary_value;
    row
}

fn row(label: impl Into<String>, facts: Vec<SheetFactView>) -> SheetRowView {
    SheetRowView {
        action_cost: None,
        granted_by: None,
        occurrence_id: None,
        navigation: None,
        label: label.into(),
        kind: None,
        summary_value: None,
        summary_help: None,
        facts,
        ability_key: None,
        record_key: None,
    }
}

fn fact_value(label: impl Into<String>, value: impl Display) -> SheetFactView {
    SheetFactView {
        label: label.into(),
        value: value.to_string(),
        display_value: None,
        role: None,
    }
}

fn role_fact(role: SheetFactRole, label: impl Into<String>, value: impl Display) -> SheetFactView {
    let mut fact = fact_value(label, value);
    fact.role = Some(role);
    fact
}

fn add_role_facts<const N: usize>(
    facts: &mut Vec<SheetFactView>,
    entries: [(SheetFactRole, &str, Option<String>); N],
) {
    facts.extend(entries.into_iter().filter_map(|(role, label, value)| {
        value
            .filter(|text| !text.is_empty())
            .map(|value| role_fact(role, label, value))
    }));
}

fn value<T>(field: &ImportedField<T>) -> Option<&T> {
    match field {
        ImportedField::Value(value) => Some(value),
        _ => None,
    }
}

fn values<T>(field: &ImportedField<Vec<ImportedField<T>>>) -> impl Iterator<Item = &T> {
    value(field).into_iter().flatten().filter_map(value)
}

fn name<'a>(field: &'a ImportedField<String>, fallback: &'a str) -> &'a str {
    value(field)
        .map(String::as_str)
        .filter(|name| !name.is_empty())
        .unwrap_or(fallback)
}

fn text_list(list: &ImportedField<Vec<ImportedField<String>>>) -> Option<String> {
    let names: Vec<_> = values(list).map(String::as_str).collect();
    (!names.is_empty()).then(|| names.join(", "))
}

fn add_facts<const N: usize>(facts: &mut Vec<SheetFactView>, entries: [(&str, Option<String>); N]) {
    facts.extend(entries.into_iter().filter_map(|(label, value)| {
        value
            .filter(|text| !text.is_empty())
            .map(|value| fact_value(label, value))
    }));
}

fn shown(field: &ImportedField<impl Display>) -> Option<String> {
    value(field).map(ToString::to_string)
}

fn source_label(field: &ImportedField<String>, label: fn(&str) -> &str) -> Option<String> {
    value(field).map(|value| label(value).to_owned())
}

fn title_case(field: &ImportedField<String>) -> Option<String> {
    value(field).map(|value| sentence_case(value))
}

fn sentence_case(value: &str) -> String {
    let mut chars = value.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

fn feat_selection(label: &str) -> &str {
    match label {
        "childChoice" => "Child choice",
        "parentChoice" => "Parent choice",
        "standardChoice" => "Standard choice",
        label => label,
    }
}

fn yes_no(field: &ImportedField<bool>) -> Option<String> {
    value(field).map(|flag| if *flag { "Yes" } else { "No" }.into())
}

fn signed(field: &ImportedField<i64>) -> Option<String> {
    value(field).map(|number| format!("{number:+}"))
}

fn rank(rank: i64) -> String {
    match rank {
        0 => "Untrained".into(),
        2 => "Trained".into(),
        4 => "Expert".into(),
        6 => "Master".into(),
        8 => "Legendary".into(),
        other => format!("Imported rank {other}"),
    }
}

fn companions(sheet: &PathbuilderSheet) -> Vec<SheetGroupView> {
    let rows = values(&sheet.pets).filter_map(|companion| {
        let mut facts = Vec::new();
        add_facts(
            &mut facts,
            [
                ("Type", shown(&companion.kind)),
                ("Animal", shown(&companion.animal)),
                ("Mature", yes_no(&companion.mature)),
                ("Incredible", yes_no(&companion.incredible)),
                ("Incredible type", shown(&companion.incredible_type)),
                ("Specializations", text_list(&companion.specializations)),
                ("Armor", shown(&companion.armor)),
            ],
        );
        facts.retain(|fact| !fact.value.trim().is_empty());
        let name = value(&companion.name).filter(|name| !name.trim().is_empty());
        if name.is_none() && facts.is_empty() {
            return None;
        }
        Some(row(
            name.map(String::as_str).unwrap_or("Unnamed companion"),
            facts,
        ))
    });
    vec![group("Companions", rows.collect())]
}

pub(super) fn published_pregen(
    detail: &atlas_search::SourceRecordDetail,
    retrieval: &AtlasRetrievalService,
    view: &atlas_app_model::RecordDetailView,
) -> Option<CharacterSheetView> {
    use atlas_foundry_model::{FoundryDocumentSource, generated::ActorSourcePF2e};

    let source = &detail.source;
    let key = source.key();
    if key.pack().as_str() != "paizo-pregens" || !retrieval.is_pf2e_record(key) {
        return None;
    }
    let FoundryDocumentSource::Actor(actor) = source.source() else {
        return None;
    };
    let ActorSourcePF2e::CharacterSource(character) = actor.as_ref() else {
        return None;
    };
    let atlas_app_model::RecordBodyView::Creature(actor) = &view.presentation.body else {
        return None;
    };
    Some(pregen::project(
        source,
        character,
        retrieval.source_fingerprint(),
        actor.activities.value.as_deref().unwrap_or_default(),
        actor.languages.value.as_deref().unwrap_or_default(),
    ))
}

fn assign_occurrence_ids(sections: &mut [SheetSectionView]) {
    for section in sections {
        for (group_index, group) in section.groups.iter_mut().enumerate() {
            for (row_index, row) in group.rows.iter_mut().enumerate() {
                row.occurrence_id
                    .get_or_insert_with(|| format!("{:?}-{group_index}-{row_index}", section.kind));
            }
        }
    }
}

fn action_groups(rows: Vec<SheetRowView>) -> [SheetGroupView; 2] {
    let (reactions, actions) = rows.into_iter().partition(|row| {
        row.action_cost.as_ref().and_then(|cost| cost.glyph)
            == Some(atlas_app_model::ActionGlyphView::Reaction)
    });
    [group("Actions", actions), group("Reactions", reactions)]
}
