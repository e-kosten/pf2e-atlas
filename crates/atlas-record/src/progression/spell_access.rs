use atlas_domain::RecordKey;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

use crate::{
    source_content::{
        ContentReferenceResolution, ContentReferenceTarget, ResolvedContentReference,
        SourceContentLocator,
    },
    source_record::{
        ItemSourceView, SourceBackedRecord, SourceContentOutcome, SourceContentStatus,
        SourceFieldView, SourceNodeView, SourceReferenceIndex,
    },
};

mod casting;
pub use casting::{SPELLCASTING, SpellcastingList, SpellcastingSource};

const DESCRIPTION: &str = "/system/description/value";
const CATALOG: &str = include_str!(concat!(env!("OUT_DIR"), "/spell_access.json"));

pub fn catalog_input() -> &'static str {
    CATALOG
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellAccess {
    pub provider: RecordKey,
    pub evidence: SourceContentLocator,
    pub mechanism: SpellAccessMechanism,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpellAccessMechanism {
    Spell {
        spell: RecordKey,
        effect: SpellAccessEffect,
        level: Option<u8>,
        rank: Option<u8>,
        choice: Option<String>,
        condition: Option<SpellAccessCondition>,
        supporting_rule: Option<SourceContentLocator>,
        notes: Vec<String>,
    },
    Choice {
        subject: String,
        label: String,
        level: Option<u8>,
        pool: Option<SpellPool>,
        notes: Vec<String>,
    },
    Casting {
        subject: String,
        class: Option<RecordKey>,
        label: String,
        mode: CastingMode,
        traditions: Vec<String>,
        tradition_choice: Option<String>,
        schedule: Option<SlotSchedule>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellAccessEffect {
    Devotion,
    Innate,
    Ritual,
    ClericList,
    PsiCantrip,
    PsychicRepertoire,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpellAccessCondition {
    DivineFont {
        spell: String,
    },
    PsychicClass {
        mind: RecordKey,
        name: String,
        role: String,
    },
    SelectedMind {
        mind: RecordKey,
        name: String,
        unselected_standard: bool,
    },
    OtherMind {
        mind: RecordKey,
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellPool {
    pub tradition: String,
    pub common: bool,
    pub cantrip: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastingMode {
    Prepared,
    Spontaneous,
    PreparedAndApparition,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotSchedule {
    pub witnesses: Vec<SlotScheduleWitness>,
    pub notes: Vec<String>,
    pub rows: Vec<SlotScheduleRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotScheduleWitness {
    pub label: String,
    pub evidence: SourceContentLocator,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotScheduleRow {
    pub level: u8,
    pub cells: Vec<SlotScheduleCell>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotScheduleCell {
    pub rank: u8,
    pub slots: Option<u8>,
    pub apparition: Option<u8>,
    pub qualification: Option<String>,
}

impl SpellAccessMechanism {
    pub fn target(&self) -> (Option<&RecordKey>, Option<&str>) {
        match self {
            Self::Spell { spell, .. } => (Some(spell), None),
            Self::Choice { subject, .. } | Self::Casting { subject, .. } => (None, Some(subject)),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RuleKind {
    Devotion,
    ChampionDevotion,
    Innate,
    Ritual,
    ArcaneCantrip,
    PsychicDedication,
    PsiDevelopment,
    ParallelBreakthrough,
    CantripExpansion,
    WizardDedication,
    WizardBasic,
    WizardExpert,
    WizardMaster,
    InfiniteMind,
    MindOverMatter,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    key: RecordKey,
    kind: RuleKind,
    body: String,
    record: Option<String>,
    declaration: Option<String>,
    level: u8,
    #[serde(default)]
    targets: Vec<RecordKey>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mind {
    key: RecordKey,
    name: String,
    body: String,
    record: String,
    standard: [RecordKey; 2],
    surface: RecordKey,
    deeper: RecordKey,
    deepest: RecordKey,
    repertoire: [RecordKey; 9],
}

impl Mind {
    fn spells(&self) -> impl Iterator<Item = &RecordKey> {
        self.standard
            .iter()
            .chain([&self.surface, &self.deeper, &self.deepest])
            .chain(&self.repertoire)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    rule: Vec<Rule>,
    mind: Vec<Mind>,
    slot_rule: Vec<casting::SlotRule>,
    archetype_tiers: casting::ArchetypeTiers,
}

static ENTRIES: LazyLock<Result<Catalog, String>> = LazyLock::new(|| {
    let entries: Catalog = serde_json::from_str(CATALOG).map_err(|e| e.to_string())?;
    let mut owners = BTreeSet::new();
    for key in entries
        .rule
        .iter()
        .map(|rule| &rule.key)
        .chain(entries.mind.iter().map(|mind| &mind.key))
    {
        if !owners.insert(key) {
            return Err(format!("duplicate spell access provider {key}"));
        }
    }
    for mind in &entries.mind {
        if mind.spells().collect::<BTreeSet<_>>().len() != 14 {
            return Err(format!("duplicate spell in {}", mind.key));
        }
    }
    Ok(entries)
});

fn catalog() -> Result<&'static Catalog, String> {
    ENTRIES.as_ref().map_err(Clone::clone)
}

fn field(record: &RecordKey, field: &str) -> SourceContentLocator {
    SourceContentLocator {
        record: record.clone(),
        owners: vec![],
        field: field.into(),
    }
}

fn description(record: &RecordKey) -> SourceContentLocator {
    field(record, DESCRIPTION)
}

fn route(provider: &RecordKey, mechanism: SpellAccessMechanism) -> SpellAccess {
    SpellAccess {
        provider: provider.clone(),
        evidence: description(provider),
        mechanism,
    }
}

fn spell_option(
    spell: &RecordKey,
    effect: SpellAccessEffect,
    level: Option<u8>,
    rank: Option<u8>,
    condition: Option<SpellAccessCondition>,
) -> SpellAccessMechanism {
    SpellAccessMechanism::Spell {
        spell: spell.clone(),
        effect,
        level,
        rank,
        choice: None,
        condition,
        supporting_rule: None,
        notes: Vec::new(),
    }
}

fn choice_subject(provider: &RecordKey) -> String {
    format!("spell-choice:{provider}")
}

fn choose(rule: &Rule, label: &str, pool: Option<SpellPool>, notes: Vec<String>) -> SpellAccess {
    route(
        &rule.key,
        SpellAccessMechanism::Choice {
            subject: choice_subject(&rule.key),
            label: label.into(),
            level: Some(rule.level),
            pool,
            notes,
        },
    )
}

fn curated_spell(
    rule: &Rule,
    spell: &RecordKey,
    effect: SpellAccessEffect,
    rank: Option<u8>,
    condition: Option<SpellAccessCondition>,
    choice: bool,
    notes: Vec<String>,
) -> SpellAccess {
    route(
        &rule.key,
        SpellAccessMechanism::Spell {
            spell: spell.clone(),
            effect,
            level: Some(rule.level),
            rank,
            choice: choice.then(|| choice_subject(&rule.key)),
            condition,
            supporting_rule: None,
            notes,
        },
    )
}

pub fn spell_target(resolved: &ResolvedContentReference) -> Option<&RecordKey> {
    match &resolved.target {
        ContentReferenceTarget::Record { key }
            if resolved.item_family.as_deref() == Some("spell") =>
        {
            Some(key)
        }
        _ => None,
    }
}

pub fn deity_spell_entries(
    source: &atlas_foundry_model::generated::DeitySource,
) -> SourceFieldView<'_, &atlas_foundry_model::generated::RecordNumberItemUUID> {
    SourceFieldView::from(&source.system).and_then(|system| (&system.spells).into())
}

/// Observes only reviewed source owners and structured spell lists after admission.
#[derive(Default)]
pub struct SpellAccessPreparation {
    verified: BTreeSet<RecordKey>,
    targets: BTreeMap<RecordKey, SpellFacts>,
    results: Vec<SpellAccess>,
    classes: casting::ClassCastingPreparation,
}

struct SpellFacts {
    cantrip: bool,
    focus: bool,
    ritual: bool,
    rank: Option<u8>,
}

fn valid_spell(
    targets: &BTreeMap<RecordKey, SpellFacts>,
    key: &RecordKey,
    expect: impl FnOnce(&SpellFacts) -> bool,
) -> bool {
    targets.get(key).is_some_and(expect)
}

impl SpellAccessPreparation {
    pub fn observe(
        &mut self,
        record: &SourceBackedRecord,
        hash: &str,
        content: &[SourceContentOutcome],
        resolver: &SourceReferenceIndex,
    ) -> Result<(), String> {
        let catalog = catalog()?;
        let key = record.key();
        self.classes.observe(record, hash, resolver, catalog);

        let node = SourceNodeView::from(record.source());
        if let SourceNodeView::Item(item @ ItemSourceView::SpellSource(_)) = node
            && (catalog.rule.iter().any(|entry| entry.targets.contains(key))
                || catalog
                    .mind
                    .iter()
                    .any(|mind| mind.spells().any(|target| target == key)))
        {
            self.targets.insert(
                key.clone(),
                SpellFacts {
                    cantrip: item.spell_cantrip().value() == Some(true),
                    focus: item.spell_focus().value() == Some(true),
                    ritual: item.spell_ritual().value() == Some(true),
                    rank: item
                        .spell_rank()
                        .value()
                        .and_then(|rank| rank.as_u64())
                        .and_then(|rank| u8::try_from(rank).ok()),
                },
            );
        }

        if let SourceNodeView::Item(ItemSourceView::DeitySource(source)) =
            SourceNodeView::from(record.source())
            && let Some(spells) = deity_spell_entries(source).value()
        {
            for (rank, target) in &spells.indexed_fields.entries {
                let resolved = resolver.resolve_global_reference(target);
                let (Ok(rank), Some(spell)) =
                    (rank.parse::<u8>(), resolved.as_ref().and_then(spell_target))
                else {
                    continue;
                };
                if !(1..=10).contains(&rank) {
                    continue;
                }
                self.results.push(SpellAccess {
                    provider: key.clone(),
                    evidence: field(key, &format!("/system/spells/{rank}")),
                    mechanism: spell_option(
                        spell,
                        SpellAccessEffect::ClericList,
                        None,
                        Some(rank),
                        None,
                    ),
                });
            }
        }
        let rule = catalog.rule.iter().find(|entry| &entry.key == key);
        let mind = catalog.mind.iter().find(|entry| &entry.key == key);
        let (expected_body, expected_record) = match (rule, mind) {
            (Some(rule), _) => (&rule.body, rule.record.as_deref()),
            (_, Some(mind)) => (&mind.body, Some(mind.record.as_str())),
            _ => return Ok(()),
        };
        if rule.is_some_and(|rule| {
            super::access::feat_facts(record).map(|facts| facts.0) != Some(rule.level)
        }) || expected_record.is_some_and(|expected| expected != hash)
        {
            return Ok(());
        }
        let locator = description(key);
        let Some(body) = record.authored_content_at(&locator).value() else {
            return Ok(());
        };
        if format!("{:x}", Sha256::digest(body.as_bytes())) != *expected_body {
            return Ok(());
        }
        let targets = rule
            .into_iter()
            .flat_map(|rule| &rule.targets)
            .chain(mind.into_iter().flat_map(Mind::spells));
        let linked = content.iter().find_map(|outcome| match &outcome.status {
            SourceContentStatus::Prepared(content) if content.locator == locator => Some(content),
            _ => None,
        });
        for target in targets {
            if !linked.is_some_and(|prepared| prepared.references.iter().any(|reference| {
                reference.visible && matches!(&reference.resolution,
                    ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) if key == target)
            })) {
                return Ok(());
            }
        }
        self.verified.insert(key.clone());
        Ok(())
    }

    pub fn routes(self, strict: bool) -> Result<Vec<SpellAccess>, String> {
        let catalog = catalog()?;
        if strict {
            for key in catalog
                .rule
                .iter()
                .map(|entry| &entry.key)
                .chain(catalog.mind.iter().map(|mind| &mind.key))
            {
                if !self.verified.contains(key) {
                    return Err(format!(
                        "missing reviewed spell access evidence for {key} at {DESCRIPTION}"
                    ));
                }
            }
        }
        let valid_mind = |mind: &&Mind| {
            self.verified.contains(&mind.key)
                && mind
                    .standard
                    .iter()
                    .chain([&mind.surface, &mind.deeper, &mind.deepest])
                    .all(|spell| {
                        valid_spell(&self.targets, spell, |facts| facts.cantrip && !facts.ritual)
                    })
                && mind.repertoire.iter().all(|spell| {
                    valid_spell(&self.targets, spell, |facts| {
                        !facts.cantrip && !facts.focus && !facts.ritual && facts.rank.is_some()
                    })
                })
        };
        let minds = catalog.mind.iter().filter(valid_mind).collect::<Vec<_>>();
        if strict && minds.len() != catalog.mind.len() {
            return Err("a reviewed Psychic roster has an unexpected spell kind".into());
        }
        let mut routes = self.results;
        let verified = &self.verified;
        for mind in &minds {
            for (spell, role, level) in mind
                .standard
                .iter()
                .map(|spell| (spell, "standard", 1))
                .chain([
                    (&mind.surface, "surface", 1),
                    (&mind.deeper, "deeper", 6),
                    (&mind.deepest, "deepest", 10),
                ])
            {
                routes.push(route(
                    &mind.key,
                    spell_option(
                        spell,
                        SpellAccessEffect::PsiCantrip,
                        Some(level),
                        None,
                        Some(SpellAccessCondition::PsychicClass {
                            mind: mind.key.clone(),
                            name: mind.name.clone(),
                            role: role.into(),
                        }),
                    ),
                ));
            }
            for (index, spell) in mind.repertoire.iter().enumerate() {
                let rank = 1 + index as u8;
                routes.push(route(
                    &mind.key,
                    spell_option(
                        spell,
                        SpellAccessEffect::PsychicRepertoire,
                        Some(rank * 2 - 1),
                        Some(rank),
                        Some(SpellAccessCondition::PsychicClass {
                            mind: mind.key.clone(),
                            name: mind.name.clone(),
                            role: "repertoire".into(),
                        }),
                    ),
                ));
            }
        }
        for rule in catalog
            .rule
            .iter()
            .filter(|entry| verified.contains(&entry.key))
        {
            let valid = rule.targets.iter().all(|spell| {
                valid_spell(&self.targets, spell, |fact| match rule.kind {
                    RuleKind::Devotion | RuleKind::ChampionDevotion => fact.focus && !fact.ritual,
                    RuleKind::Innate => fact.cantrip && fact.rank == Some(1),
                    RuleKind::Ritual => fact.ritual,
                    _ => false,
                })
            });
            if !valid {
                if strict {
                    return Err(format!(
                        "unexpected spell kind for reviewed grant {}",
                        rule.key
                    ));
                }
                continue;
            }
            match rule.kind {
                RuleKind::WizardDedication => routes.push(casting::wizard_dedication(rule)),
                RuleKind::WizardBasic | RuleKind::WizardExpert | RuleKind::WizardMaster => {
                    if let Some(evidence) = &self.classes.archetype_evidence {
                        routes.push(casting::wizard_tier(
                            rule,
                            &catalog.archetype_tiers,
                            evidence,
                        ));
                    } else if strict {
                        return Err(format!(
                            "missing Spellcasting Archetypes journal evidence for {}",
                            rule.key
                        ));
                    }
                }
                _ => append_rule(rule, &minds, &mut routes),
            }
        }
        let mind_over_matter = catalog
            .rule
            .iter()
            .find(|entry| entry.kind == RuleKind::MindOverMatter && verified.contains(&entry.key));
        routes.extend(self.classes.routes(strict, mind_over_matter, catalog)?);
        Ok(routes)
    }
}

fn append_rule(rule: &Rule, minds: &[&Mind], routes: &mut Vec<SpellAccess>) {
    match rule.kind {
        RuleKind::Devotion => {
            for spell in &rule.targets {
                routes.push(curated_spell(
                    rule,
                    spell,
                    SpellAccessEffect::Devotion,
                    None,
                    None,
                    false,
                    vec!["Divine devotion spell".into()],
                ));
            }
        }
        RuleKind::ChampionDevotion => {
            routes.push(choose(rule, "Choose a devotion spell", None, vec![]));
            for (spell, font) in rule.targets.iter().zip([None, Some("Heal"), Some("Harm")]) {
                routes.push(curated_spell(
                    rule,
                    spell,
                    SpellAccessEffect::Devotion,
                    None,
                    font.map(|spell| SpellAccessCondition::DivineFont {
                        spell: spell.into(),
                    }),
                    true,
                    vec!["Divine devotion spell".into()],
                ));
            }
        }
        RuleKind::Innate => {
            for spell in &rule.targets {
                routes.push(curated_spell(
                    rule,
                    spell,
                    SpellAccessEffect::Innate,
                    Some(1),
                    None,
                    false,
                    vec![
                        "Arcane innate spell at will".into(),
                        "Rank 3 at Master in Arcana, rank 4 at Legendary".into(),
                    ],
                ));
            }
        }
        RuleKind::Ritual => {
            for spell in &rule.targets {
                let mut grant = curated_spell(
                    rule,
                    spell,
                    SpellAccessEffect::Ritual,
                    None,
                    None,
                    false,
                    vec![],
                );
                if let SpellAccessMechanism::Spell {
                    supporting_rule, ..
                } = &mut grant.mechanism
                {
                    *supporting_rule = rule
                        .declaration
                        .as_deref()
                        .map(|path| field(&rule.key, path));
                }
                routes.push(grant);
            }
        }
        RuleKind::ArcaneCantrip => routes.push(choose(
            rule,
            "Choose one arcane cantrip",
            Some(SpellPool {
                tradition: "arcane".into(),
                common: false,
                cantrip: true,
            }),
            vec![
                "Arcane innate spell at will".into(),
                "Heightens to half your level rounded up".into(),
            ],
        )),
        RuleKind::CantripExpansion => routes.push(choose(
            rule,
            "Choose two occult cantrips",
            Some(SpellPool {
                tradition: "occult".into(),
                common: false,
                cantrip: true,
            }),
            vec!["For a Psychic repertoire".into()],
        )),
        RuleKind::PsychicDedication | RuleKind::PsiDevelopment | RuleKind::ParallelBreakthrough => {
            append_psychic_choice(rule, minds, routes)
        }
        RuleKind::WizardDedication
        | RuleKind::WizardBasic
        | RuleKind::WizardExpert
        | RuleKind::WizardMaster
        | RuleKind::InfiniteMind
        | RuleKind::MindOverMatter => {}
    }
}

fn append_psychic_choice(rule: &Rule, minds: &[&Mind], routes: &mut Vec<SpellAccess>) {
    let (label, notes) = match rule.kind {
        RuleKind::PsychicDedication => (
            "Choose a standard psi cantrip",
            "Choose a conscious mind for this dedication",
        ),
        RuleKind::PsiDevelopment => (
            "Choose a second psi cantrip",
            "Use the mind selected at dedication",
        ),
        _ => (
            "Choose a psi cantrip from another mind",
            "Choose a standard or surface cantrip",
        ),
    };
    if minds.is_empty() {
        return;
    }
    routes.push(choose(rule, label, None, vec![notes.into()]));
    for mind in minds {
        let surface = (rule.kind != RuleKind::PsychicDedication).then_some(&mind.surface);
        for spell in mind.standard.iter().chain(surface) {
            let condition = if rule.kind == RuleKind::ParallelBreakthrough {
                SpellAccessCondition::OtherMind {
                    mind: mind.key.clone(),
                    name: mind.name.clone(),
                }
            } else {
                SpellAccessCondition::SelectedMind {
                    mind: mind.key.clone(),
                    name: mind.name.clone(),
                    unselected_standard: rule.kind == RuleKind::PsiDevelopment
                        && spell != &mind.surface,
                }
            };
            let mut option = curated_spell(
                rule,
                spell,
                SpellAccessEffect::PsiCantrip,
                None,
                Some(condition),
                true,
                vec![if spell == &mind.surface {
                    "Surface psi cantrip".into()
                } else {
                    "Standard psi cantrip".into()
                }],
            );
            if let SpellAccessMechanism::Spell {
                supporting_rule, ..
            } = &mut option.mechanism
            {
                *supporting_rule = Some(description(&mind.key));
            }
            routes.push(option);
        }
    }
}

#[cfg(test)]
mod tests;
