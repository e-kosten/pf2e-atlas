mod checks;
mod details;
mod inventory;
mod magic;
mod normalize;
mod owned;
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
};
use atlas_domain::{RecordKey, SourceRecordSummary, normalize_record_name};
use atlas_foundry_model::generated::CharacterSource;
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
                C::Spellcasting => magic::groups(sheet, &keys, None),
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
    Ok(output)
}

pub(super) struct ProjectedImport<'a> {
    pub(super) json: &'a str,
    pub(super) parsed: PathbuilderSheet,
    pub(super) groups: SheetGroups,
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
        Ok(Self {
            json,
            parsed,
            groups,
        })
    }

    pub(super) fn into_sheet(
        self,
        reference: Option<&PcReference>,
        retrieval: Option<&AtlasRetrievalService>,
    ) -> AppServiceResult<CharacterSheetView> {
        let normalized = normalize::pathbuilder(&self.parsed, reference, retrieval)?;
        prepare_sheet(
            &normalized.actor,
            SheetEvidence::Import {
                normalized: &normalized,
                groups: self.groups,
                export: &self.parsed,
                json: self.json,
                reference,
                retrieval,
            },
        )
    }
}

enum SheetEvidence<'a> {
    Manual,
    Import {
        normalized: &'a normalize::NormalizedImport,
        groups: SheetGroups,
        export: &'a PathbuilderSheet,
        json: &'a str,
        reference: Option<&'a PcReference>,
        retrieval: Option<&'a AtlasRetrievalService>,
    },
    Published {
        record: &'a atlas_record::source_record::SourceBackedRecord,
        retrieval: &'a AtlasRetrievalService,
        fingerprint: &'a str,
        presentation: &'a atlas_app_model::ActorPresentationView,
        owned: &'a [atlas_app_model::EmbeddedRecordLinkView],
        content: &'a [atlas_app_model::PreparedContentFieldView],
    },
}

fn prepare_sheet(
    actor: &CharacterSource,
    evidence: SheetEvidence<'_>,
) -> AppServiceResult<CharacterSheetView> {
    let mut mechanics =
        pregen::prepare_mechanics(actor, matches!(&evidence, SheetEvidence::Published { .. }));
    let retrieval = match &evidence {
        SheetEvidence::Manual => None,
        SheetEvidence::Import { retrieval, .. } => *retrieval,
        SheetEvidence::Published { retrieval, .. } => Some(*retrieval),
    };
    let (mut sections, has_additional_details) = match evidence {
        SheetEvidence::Manual => (Vec::new(), false),
        SheetEvidence::Import {
            normalized,
            groups,
            export,
            json,
            reference,
            retrieval,
        } => {
            mechanics.save_ranks = normalized.save_ranks;
            let max_hp = (|| {
                preparation::maximum_hp(
                    mechanics.level?,
                    normalized.hp.ancestry?,
                    normalized.hp.class_per_level?,
                    mechanics.abilities[2]?,
                    normalized.hp.bonus_per_level?,
                    normalized.hp.bonus?,
                )
            })();
            mechanics.status.max_hp = max_hp.map(imported_total);
            mechanics.status.armor_class = normalized.armor_class.map(imported_total);
            mechanics.status.shield = imported_active_shield(normalized);
            let details = source_details::has_source_details(json)?;
            (
                imported_sections(
                    groups.sections,
                    export,
                    normalized,
                    &mechanics,
                    reference,
                    retrieval,
                )?,
                details,
            )
        }
        SheetEvidence::Published {
            record,
            fingerprint,
            presentation,
            owned,
            content,
            ..
        } => {
            let mut sections = pregen::project(
                record,
                actor,
                fingerprint,
                &mechanics,
                Some((presentation, owned)),
            );
            if let Some(biography) = biography_links(content, fingerprint) {
                merge_authored_group(&mut sections, SheetSectionKind::Profile, biography);
            }
            (sections, false)
        }
    };
    for (kind, group) in pregen::actor_facts::authored_groups(actor, retrieval)? {
        merge_authored_group(&mut sections, kind, group);
    }
    assign_occurrence_ids(&mut sections);
    Ok(CharacterSheetView {
        name: actor.name.as_value().cloned().unwrap_or_default(),
        level: mechanics.level,
        status: mechanics.status,
        has_additional_details,
        sections,
    })
}

fn biography_links(
    content: &[atlas_app_model::PreparedContentFieldView],
    fingerprint: &str,
) -> Option<SheetGroupView> {
    use atlas_app_model::PreparedFieldBodyView;

    let rows: Vec<_> = content
        .iter()
        .filter_map(|field| {
            let label = match field
                .locator
                .field
                .strip_prefix("/system/details/biography/")?
            {
                "appearance" => "Appearance",
                "backstory" => "Backstory",
                "campaignNotes" => "Campaign notes",
                "allies" => "Allies",
                "enemies" => "Enemies",
                "organizations" => "Organizations",
                "birthPlace" => "Birthplace",
                "attitude" => "Attitude",
                "beliefs" => "Beliefs",
                "likes" => "Likes",
                "dislikes" => "Dislikes",
                "catchphrases" => "Catchphrases",
                _ => return None,
            };
            let readable = match &field.body {
                PreparedFieldBodyView::Html { html, controls, .. } => {
                    !html.trim().is_empty() || !controls.is_empty()
                }
                PreparedFieldBodyView::Plain { text } => !text.trim().is_empty(),
                _ => false,
            };
            if !readable || !field.locator.owners.is_empty() {
                return None;
            }
            let mut entry = row(label, Vec::new());
            let mut destination = crate::definitions::record_navigation(
                field.locator.record.clone(),
                field.locator.owners.clone(),
                fingerprint,
            );
            destination.field = Some(field.locator.field.clone());
            entry.navigation = Some(destination);
            Some(entry)
        })
        .collect();
    (!rows.is_empty()).then(|| group("Biography", rows))
}

fn merge_authored_group(
    sections: &mut Vec<SheetSectionView>,
    kind: SheetSectionKind,
    mut authored: SheetGroupView,
) {
    let Some(section) = sections.iter_mut().find(|section| section.kind == kind) else {
        sections.push(section(kind, vec![authored]));
        return;
    };
    let Some(group) = section
        .groups
        .iter_mut()
        .find(|group| group.kind == authored.kind && group.label == authored.label)
    else {
        section.groups.push(authored);
        return;
    };
    // Source-only rows in this group retain their visible details. A typed
    // value with the same role and label is the shared sheet's value.
    let before = group.rows.len();
    let mut replaced = std::collections::HashSet::new();
    for row in authored.rows.drain(..) {
        if let Some((index, existing)) = group.rows[..before]
            .iter_mut()
            .enumerate()
            .find(|(index, existing)| existing.label == row.label && !replaced.contains(index))
        {
            replaced.insert(index);
            *existing = row;
        } else {
            group.rows.push(row);
        }
    }
}

fn imported_total(value: i64) -> atlas_app_model::SheetTotalView {
    atlas_app_model::SheetTotalView {
        value,
        basis: atlas_app_model::SheetTotalBasis::Imported,
    }
}

fn imported_active_shield(
    model: &normalize::NormalizedImport,
) -> Option<atlas_app_model::SheetShieldView> {
    use atlas_foundry_model::generated::ItemSourcePF2e;

    let mut equipped = model.occurrences.iter().filter_map(|occurrence| {
        if occurrence.worn != Some(true) {
            return None;
        }
        let ItemSourcePF2e::ShieldSource(shield) = imported_item(model, occurrence)? else {
            return None;
        };
        Some((occurrence, shield))
    });
    let (occurrence, shield) = equipped.next()?;
    if equipped.next().is_some()
        || occurrence.record_key.is_none()
        || shield.system.as_value()?.quantity.as_value()?.as_i64() != Some(1)
    {
        return None;
    }
    Some(atlas_app_model::SheetShieldView {
        name: imported_label(model, occurrence).to_owned(),
        current_hp: None,
        max_hp: None,
        hardness: None,
        broken_threshold: None,
        raised: None,
    })
}

fn imported_sections(
    mut sections: Vec<SheetSectionView>,
    export: &PathbuilderSheet,
    normalized: &normalize::NormalizedImport,
    mechanics: &pregen::ActorMechanics,
    reference: Option<&PcReference>,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<Vec<SheetSectionView>> {
    let [stats, profile] = stats::prepared_import(export, retrieval, mechanics, normalized)?;
    let abilities = std::cell::LazyCell::new(|| ability_keys(reference));
    for existing in &mut sections {
        match existing.kind {
            SheetSectionKind::Stats => existing.groups.clone_from(&stats.groups),
            SheetSectionKind::Profile => existing.groups.clone_from(&profile.groups),
            SheetSectionKind::Magic => {
                *existing = section(
                    SheetSectionKind::Magic,
                    magic::groups(export, &abilities, Some(normalized)),
                );
            }
            _ => {}
        }
    }
    owned::project_import(&mut sections, normalized);
    let imported_actions = match (reference, retrieval) {
        (Some(reference), Some(retrieval)) => progression::imported_actions(reference, retrieval)?,
        _ => Vec::new(),
    };
    let attacks = inventory::weapon_actions(&mut sections);
    let mut groups = vec![attacks];
    groups.extend(action_groups(progression::place_imported_actions(
        &mut sections,
        imported_actions,
    )));
    let actions = section(SheetSectionKind::Actions, groups);
    if !actions.groups.is_empty() {
        sections.push(actions);
    }
    Ok(sections)
}

fn imported_item<'a>(
    model: &'a normalize::NormalizedImport,
    occurrence: &normalize::ImportOccurrence,
) -> Option<&'a atlas_foundry_model::generated::ItemSourcePF2e> {
    model.actor.items.as_value()?.get(occurrence.item_index?)
}

fn imported_label<'a>(
    model: &'a normalize::NormalizedImport,
    occurrence: &'a normalize::ImportOccurrence,
) -> &'a str {
    use atlas_record::source_record::{ItemSourceView, SourceNodeView};
    imported_item(model, occurrence)
        .and_then(|item| {
            SourceNodeView::Item(ItemSourceView::from(item))
                .name()
                .value()
        })
        .map_or(&occurrence.label, String::as_str)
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
                        .into_sheet(character.reference.as_ref(), retrieval)
                    })
                    .transpose()?;
                let sheet = match sheet {
                    Some(sheet) => sheet,
                    None => prepare_sheet(
                        &normalize::manual(&character.name, character.level)?,
                        SheetEvidence::Manual,
                    )?,
                };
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
) -> AppServiceResult<Option<CharacterSheetView>> {
    use atlas_foundry_model::{FoundryDocumentSource, generated::ActorSourcePF2e};

    let source = &detail.source;
    let key = source.key();
    if key.pack().as_str() != "paizo-pregens" || !retrieval.is_pf2e_record(key) {
        return Ok(None);
    }
    let FoundryDocumentSource::Actor(actor) = source.source() else {
        return Ok(None);
    };
    let ActorSourcePF2e::CharacterSource(character) = actor.as_ref() else {
        return Ok(None);
    };
    let atlas_app_model::RecordBodyView::Creature(actor) = &view.presentation.body else {
        return Ok(None);
    };
    prepare_sheet(
        character,
        SheetEvidence::Published {
            record: source,
            retrieval,
            fingerprint: retrieval.source_fingerprint(),
            presentation: actor,
            owned: &view.presentation.owned,
            content: &view.presentation.content,
        },
    )
    .map(Some)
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
