mod checks;
mod companions;
mod details;
pub(crate) use details::compare_imports;
pub(crate) mod import_report;
mod inventory;
mod magic;
mod normalize;
mod owned;
mod pregen;
mod preparation;
mod proficiencies;
mod progression;
mod skill_rules;
mod source_details;
mod stats;
mod strikes;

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

use std::collections::BTreeMap;

#[derive(Default)]
struct SheetEvidence<'a> {
    authored: bool,
    include_standard_skills: bool,
    items: Vec<owned::Occurrence<'a>>,
    defenses: Vec<SheetRowView>,
    movement: Option<SheetRowView>,
    profile: Vec<SheetRowView>,
    biography: Vec<SheetRowView>,
    actions: Vec<SheetRowView>,
    imported_features: Option<HashMap<String, progression::imported_features::ImportedFeature>>,
    strikes: Vec<SheetRowView>,
    casting: Vec<magic::Caster<'a>>,
    focus_points: Option<i64>,
    coins: Vec<SheetRowView>,
    formulas: Vec<(String, Vec<SheetRowView>)>,
    boosts: Vec<SheetRowView>,
    companions: Vec<SheetRowView>,
    proficiencies: Vec<SheetGroupView>,
    import_checks: stats::ImportChecks,
    has_additional_details: bool,
}

pub(crate) fn prepare_import(
    parsed: &PathbuilderSheet,
    json: &str,
    reference: Option<&PcReference>,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<CharacterSheetView> {
    let model = normalize::pathbuilder(parsed, reference, retrieval)?;
    prepare_normalized_import(parsed, &model, json, reference, retrieval)
}

fn prepare_normalized_import(
    parsed: &PathbuilderSheet,
    model: &normalize::NormalizedImport,
    json: &str,
    reference: Option<&PcReference>,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<CharacterSheetView> {
    let import_checks = stats::import_checks(parsed, model);
    let actions = match (reference, retrieval) {
        (Some(reference), Some(retrieval)) => {
            progression::imported_actions(reference, retrieval, model)?
        }
        _ => Vec::new(),
    };
    prepare_sheet(
        &model.actor,
        SheetEvidence {
            include_standard_skills: true,
            items: normalize::occurrences(model),
            defenses: stats::import_defenses(parsed),
            movement: stats::import_movement(parsed),
            profile: stats::import_profile_extras(parsed, &model.actor, retrieval)?,
            actions,
            imported_features: Some(progression::imported_features::placements(
                parsed, model, reference, retrieval,
            )?),
            casting: magic::imported(parsed, model),
            focus_points: magic::focus_points(parsed),
            coins: inventory::coin_rows(parsed),
            formulas: model.formulas.clone(),
            boosts: progression::boost_rows(&model.actor, Some(parsed)),
            companions: companions::rows(parsed, companions::Layout::Sheet),
            proficiencies: proficiencies::groups(&model.actor, Some(parsed)),
            import_checks,
            has_additional_details: source_details::has_source_details(json)?,
            ..Default::default()
        },
        retrieval,
    )
}

fn prepare_sheet(
    actor: &CharacterSource,
    evidence: SheetEvidence<'_>,
    retrieval: Option<&AtlasRetrievalService>,
) -> AppServiceResult<CharacterSheetView> {
    let mut mechanics = pregen::prepare_mechanics(actor, evidence.authored);
    let imported_max_hp = (|| {
        let hp = evidence.import_checks.hp?;
        preparation::maximum_hp(
            mechanics.level?,
            hp.ancestry?,
            hp.class_per_level?,
            mechanics.abilities[2]?,
            hp.bonus_per_level?,
            hp.bonus?,
        )
    })();
    if let Some(hp) = imported_max_hp {
        mechanics.status.max_hp = Some(imported_total(hp));
    }
    if let Some(ac) = evidence.import_checks.armor_class {
        mechanics.status.armor_class = Some(imported_total(ac));
    }
    mechanics.status.shield = owned::active_shield(&evidence.items);
    mechanics.status.movement = evidence
        .movement
        .map(|mut row| {
            row.occurrence_id = Some("movement-0".to_owned());
            row
        })
        .into_iter()
        .collect();
    let skill_rules = skill_rules::collect(
        &evidence.items,
        mechanics.level,
        evidence.authored,
        retrieval,
    )?;
    let mut owned = owned::assemble(
        evidence.items,
        retrieval.map(AtlasRetrievalService::source_fingerprint),
    );

    let mut actions = owned.actions(evidence.actions);
    let imported = evidence.imported_features.is_some();
    let class_choices = evidence.imported_features.zip(retrieval).map_or_else(
        Vec::new,
        |(placements, retrieval)| {
            owned.place_features(placements, &mut actions, retrieval.source_fingerprint())
        },
    );

    let system = actor.system.as_value();
    let mut profile = std::mem::take(&mut owned.profile);
    if let Some(key) = system.and_then(|system| {
        system
            .details
            .as_value()?
            .keyability
            .as_value()?
            .value
            .as_value()
    }) {
        profile.extend(stats::key_ability(
            crate::presentation::source_token(key).as_deref(),
            retrieval,
        )?);
    }
    profile.extend(pregen::actor_facts::profile(system));
    profile.extend(evidence.profile);
    let mut defenses = evidence.defenses;
    if let Some(hp) = evidence.import_checks.hp {
        let index = defenses
            .iter()
            .take_while(|row| row.kind == Some(SheetRowKind::ArmorClass))
            .count();
        defenses.insert(
            index,
            stats::hp_row(hp, imported_max_hp, mechanics.abilities[2]),
        );
    }
    let mut prepared_checks = checks::prepare(
        &mechanics,
        evidence.import_checks,
        std::mem::take(&mut owned.lore),
        evidence.authored,
        &skill_rules,
    );
    prepared_checks.defenses = defenses;
    let has_checks = evidence.include_standard_skills
        || evidence.authored
        || prepared_checks
            .attributes
            .iter()
            .any(|ability| ability.modifier.is_some() || ability.score.is_some())
        || !prepared_checks.defenses.is_empty()
        || !prepared_checks.saves.is_empty()
        || prepared_checks.skills.iter().any(Option::is_some)
        || !prepared_checks.lores.is_empty()
        || !prepared_checks.bonuses.is_empty();
    let [stats, mut profile] = prepared_checks.sheet(profile);
    if !class_choices.is_empty()
        && let Some(details) = profile.groups.first_mut()
        && let Some(index) = details.rows.iter().position(|row| row.label == "Class")
    {
        details.rows.splice(index + 1..index + 1, class_choices);
    }
    if !evidence.biography.is_empty() {
        profile.groups.push(group("Biography", evidence.biography));
    }

    let mut inventory = owned.inventory();
    inventory.push(typed_group(SheetGroupKind::Coins, "Coins", evidence.coins));
    inventory.extend(
        evidence
            .formulas
            .into_iter()
            .map(|(label, rows)| typed_group(SheetGroupKind::Formulas, label, rows)),
    );
    let mut progression = owned.progression(imported);
    progression.push(typed_group(
        SheetGroupKind::AbilityBoosts,
        "Ability boosts",
        if evidence.authored {
            progression::boost_rows(actor, None)
        } else {
            evidence.boosts
        },
    ));
    let mut sections = vec![
        profile,
        section(SheetSectionKind::Inventory, inventory),
        section(SheetSectionKind::Progression, progression),
        section(
            SheetSectionKind::Companions,
            vec![group("Companions", evidence.companions)],
        ),
        section(
            SheetSectionKind::Proficiencies,
            if evidence.authored {
                proficiencies::groups(actor, None)
            } else {
                evidence.proficiencies
            },
        ),
    ];
    if has_checks {
        sections.insert(0, stats);
    }
    let mut strikes = evidence.strikes;
    strikes.append(&mut owned.strikes);
    let mut action = vec![group("Strikes", strikes)];
    action.extend(action_groups(actions));
    sections.push(section(SheetSectionKind::Actions, action));

    let mut casting = Vec::new();
    if let Some(points) = evidence.focus_points {
        casting.push(typed_group(
            SheetGroupKind::FocusPool,
            "Focus pool",
            vec![compact_row("Points", Some(points.to_string()), Vec::new())],
        ));
    }
    magic::assemble(&mut casting, evidence.casting, Some(&mechanics));
    sections.push(section(SheetSectionKind::Magic, casting));
    for (kind, group) in pregen::actor_facts::authored_groups(actor, retrieval)? {
        if let Some(section) = sections.iter_mut().find(|section| section.kind == kind) {
            section.groups.push(group);
        } else {
            sections.push(section(kind, vec![group]));
        }
    }
    sections.retain(|section| !section.groups.is_empty());
    assign_occurrence_ids(&mut sections);
    magic::finish_sheet(&mut sections, evidence.authored);
    Ok(CharacterSheetView {
        name: actor.name.as_value().cloned().unwrap_or_default(),
        level: mechanics.level,
        status: mechanics.status,
        has_additional_details: evidence.has_additional_details,
        sections,
    })
}

fn imported_total(value: i64) -> atlas_app_model::SheetTotalView {
    atlas_app_model::SheetTotalView {
        value,
        basis: atlas_app_model::SheetTotalBasis::Imported,
    }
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
            &crate::ReadExecutionContext::uncancellable(),
            atlas_runtime::AtlasRuntime::reference_read,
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
                        let parsed = read_sheet(source.json())?;
                        prepare_import(
                            &parsed,
                            source.json(),
                            character.reference.as_ref(),
                            retrieval,
                        )
                    })
                    .transpose()?;
                let sheet = match sheet {
                    Some(sheet) => sheet,
                    None => prepare_sheet(
                        &normalize::manual(&character.name, character.level)?,
                        SheetEvidence::default(),
                        None,
                    )?,
                };
                Ok(CharacterSheetResponse {
                    character_key: character.character_key,
                    character_revision: character.revision,
                    sheet,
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
        casting_mode: None,
        casting_statistics: None,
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
        strike: None,
        equipment_summary: None,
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
        note: None,
        role: None,
        navigation: None,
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
        pregen::load(
            source,
            actor,
            &view.presentation.content,
            retrieval.source_fingerprint(),
        ),
        Some(retrieval),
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
