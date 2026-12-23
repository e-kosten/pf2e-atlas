//! Resolve Psi Development against the checked mind selected through Psychic
//! Dedication. The pool belongs to the mind. Neither its first selector nor a
//! spell's traits supply an extra selection on the feat.
use super::{Award, single};
use crate::{
    progression::{
        RuleInputs, access,
        outcomes::{
            CATALOG,
            admission::{PsiRoster, Psychic, SpellReference},
        },
    },
    source_content::ContentReferenceTarget,
    source_record::{
        ItemSourceView, SourceBackedRecord, SourceNodeView, SourceReferenceIndex, class_choices,
        foundry_slug,
    },
};
use atlas_domain::{
    ActivationCondition, ContributionMember, Contributor, DeferredGrantScope, GuardTest,
    OutcomeTiming, OutcomeTrigger, PriorPrompt, Receipt, ReceiptLane, ReceiptRole, RecordKey,
};
use atlas_foundry_model::{
    RuleSource, SourcePresence, SourceValue,
    generated::{
        ChoiceSetPackQueryItemType as ItemType, FeatSystemSourceCategory as Category, JSONValue,
        PredicateStatement as Statement, SourceFromSchemaAELikeSchemaMode as Mode,
        SourceFromSchemaChoiceSetSchemaChoices as Choices,
        SourceFromSchemaItemAlterationSchemaProperty as Property,
    },
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const POOL: &str = "flags.system.psychic.dedication.psiCantrips";
const FLAG: &str = "dedicationCantrip";
const ARCHETYPE: &str = "feat:psychic-dedication";
const SELECTED: &str = "selected-psi-cantrip";
const SELECTED_SPELL: &str = "item:slug:{item|flags.system.rulesSelections.dedicationCantrip}";

#[derive(Default)]
pub(super) struct Preparation {
    // Even a rejected duplicate makes that owner's evidence ambiguous.
    inputs: BTreeMap<RecordKey, Option<Input>>,
    spells: SourceReferenceIndex,
    cantrips: BTreeMap<RecordKey, String>,
}

enum Input {
    Dedication,
    Development {
        dedication: &'static RecordKey,
        selector: usize,
    },
    Mind {
        prompt: usize,
        entries: Vec<Member>,
    },
}

struct Member {
    source: &'static SpellReference,
    field: String,
    kind: ContributionMember,
    slug: String,
}

fn declaration(key: &RecordKey) -> Option<&'static Psychic> {
    CATALOG.as_ref().ok()?.get(key)?.psychic.as_ref()
}

impl Preparation {
    pub(super) fn observe(&mut self, rules: &RuleInputs<'_>) {
        let record = rules.record();
        let key = record.key();
        if key.pack().as_str() == "spells-srd" {
            self.spells.insert_source(key, record.source());
            if let Some(slug) = cantrip(record) {
                self.cantrips.insert(key.clone(), slug);
            }
            return;
        }
        let Some(review) = declaration(key) else {
            return;
        };
        self.inputs
            .entry(key.clone())
            .and_modify(|input| *input = None)
            .or_insert_with(|| checked_input(rules, review));
    }

    pub(super) fn finish(&self, result: &mut BTreeMap<RecordKey, Vec<Award>>) {
        for (provider, input) in &self.inputs {
            let Some(Input::Development {
                dedication,
                selector,
            }) = input
            else {
                continue;
            };
            if !matches!(self.inputs.get(*dedication), Some(Some(Input::Dedication))) {
                continue;
            }
            for (mind, input) in &self.inputs {
                let Some(Input::Mind { prompt, entries }) = input else {
                    continue;
                };
                for entry in entries {
                    let Some(link) = self.spells.resolve_global_reference(&entry.source.uuid())
                    else {
                        continue;
                    };
                    let ContentReferenceTarget::Record { key } = link.target else {
                        continue;
                    };
                    if key != entry.source.target || self.cantrips.get(&key) != Some(&entry.slug) {
                        continue;
                    }
                    result
                        .entry(provider.clone())
                        .or_default()
                        .push(entry.offer(mind, *prompt, *selector));
                }
            }
        }
    }
}

impl Member {
    fn offer(&self, mind: &RecordKey, prompt: usize, selector: usize) -> Award {
        Award {
            prompts: vec![],
            condition: eligibility(self.kind, mind, &self.slug),
            proof: Default::default(),
            timing: OutcomeTiming {
                trigger: OutcomeTrigger::Acquisition,
                earliest_level: Some(6),
            },
            receipt: Receipt {
                target: self.source.target.clone(),
                field: format!("/system/rules/{selector}/choices"),
                occurrence: None,
                declaration: None,
                substitution: None,
                lane: ReceiptLane::Outcome,
                role: ReceiptRole::Offer,
                contributor: Some(Contributor {
                    producer: mind.clone(),
                    producer_field: self.field.clone(),
                    scope: DeferredGrantScope::PsychicDedication,
                    option: POOL.into(),
                    selector: Some(selector),
                    prior: Some(PriorPrompt {
                        owner: mind.clone(),
                        field: format!("/system/rules/{prompt}/choices"),
                        flag: FLAG.into(),
                    }),
                    member: Some(self.kind),
                }),
            },
        }
    }
}

fn eligibility(
    kind: ContributionMember,
    mind: &RecordKey,
    slug: &str,
) -> Option<ActivationCondition> {
    match kind {
        ContributionMember::Surface => None,
        ContributionMember::Standard => Some(ActivationCondition::Not(Box::new(
            ActivationCondition::Test(GuardTest::PriorSelection {
                providers: vec![mind.to_string()],
                flag: FLAG.into(),
                value: slug.into(),
            }),
        ))),
    }
}

/// Check the stored binding against the reviewed roster and its own addresses.
/// Publication replay independently verifies the rules at those addresses.
pub(in crate::progression) fn valid_member(
    input: &Contributor,
    receipt: &Receipt,
    condition: Option<&ActivationCondition>,
) -> bool {
    let (Some(Psychic::Mind { roster, .. }), Some(prior), Some(kind), Some(selector)) = (
        declaration(&input.producer),
        &input.prior,
        input.member,
        input.selector,
    ) else {
        return false;
    };
    let Some(reference) = (match kind {
        ContributionMember::Standard => roster.standard.iter().find(|s| s.target == receipt.target),
        ContributionMember::Surface => {
            (roster.surface.target == receipt.target).then_some(&roster.surface)
        }
    }) else {
        return false;
    };
    input.scope == DeferredGrantScope::PsychicDedication
        && input.option == POOL
        && prior.owner == input.producer
        && prior.flag == FLAG
        && valid_addresses(
            &input.producer_field,
            &prior.field,
            roster.standard.len() + 1,
        )
        && receipt.role == ReceiptRole::Offer
        && receipt.lane == ReceiptLane::Outcome
        && receipt.field == format!("/system/rules/{selector}/choices")
        && receipt.occurrence.is_none()
        && condition == eligibility(kind, &input.producer, &foundry_slug(&reference.name)).as_ref()
}

fn valid_addresses(writer: &str, prompt: &str, count: usize) -> bool {
    let ordinal = |s: &str| s.parse::<usize>().ok().filter(|n| n.to_string() == s);
    let member = writer
        .strip_prefix("/system/rules/")
        .and_then(|s| s.strip_suffix("/value"))
        .and_then(|s| s.split_once("/value/"));
    let selector = prompt
        .strip_prefix("/system/rules/")
        .and_then(|s| s.strip_suffix("/choices"))
        .and_then(ordinal);
    let (Some((rule, entry)), Some(prompt)) = (member, selector) else {
        return false;
    };
    ordinal(rule).is_some_and(|n| n < prompt) && ordinal(entry).is_some_and(|n| n < count)
}

fn cantrip(record: &SourceBackedRecord) -> Option<String> {
    let SourceNodeView::Item(ItemSourceView::SpellSource(spell)) =
        SourceNodeView::from(record.source())
    else {
        return None;
    };
    let system = spell.system.as_value()?;
    if !system
        .traits
        .as_value()?
        .value
        .as_value()?
        .iter()
        .any(|t| t == "cantrip")
        || system.level.as_value()?.value.as_value()?.as_u64()? != 1
    {
        return None;
    }
    match &system.slug {
        SourcePresence::Value(slug) => Some(slug.clone()),
        SourcePresence::Missing | SourcePresence::Null => {
            Some(foundry_slug(spell.name.as_value()?))
        }
        SourcePresence::Invalid(_) => None,
    }
}

fn checked_input(rules: &RuleInputs<'_>, review: &'static Psychic) -> Option<Input> {
    let record = rules.record();
    let SourceNodeView::Item(ItemSourceView::FeatSource(feat)) =
        SourceNodeView::from(record.source())
    else {
        return None;
    };
    let system = feat.system.as_value()?;
    let (category, level, digest) = match review {
        Psychic::Dedication { description } => (Category::Class, 2, description),
        Psychic::Development { description, .. } => (Category::Class, 6, description),
        Psychic::Mind { description, .. } => (Category::Classfeature, 1, description),
    };
    let text = access::description_text(record)?;
    if system.category.as_value()? != &category
        || access::feat_level(system)? != level
        || format!("{:x}", Sha256::digest(text)) != *digest
    {
        return None;
    }
    let traits = system.traits.as_value()?.value.as_value()?;
    match review {
        Psychic::Dedication { .. } => {
            if !["archetype", "dedication", "multiclass"]
                .iter()
                .all(|required| traits.iter().any(|t| t == required))
            {
                return None;
            }
            dedication(rules)
        }
        Psychic::Development { dedication, .. } => {
            if !traits.iter().any(|t| t == "archetype") {
                return None;
            }
            Some(Input::Development {
                dedication,
                selector: cantrip_selector(rules, false)?,
            })
        }
        Psychic::Mind { roster, .. } => {
            let (tags, classes) = access::native_option(record)?;
            if !tags.iter().any(|t| t == "psychic-conscious-mind")
                || !classes.iter().any(|t| t == "psychic")
            {
                return None;
            }
            let prompt = cantrip_selector(rules, true)?;
            let entries = pool_members(rules, prompt, roster, text)?;
            Some(Input::Mind { prompt, entries })
        }
    }
}

fn dedication(rules: &RuleInputs<'_>) -> Option<Input> {
    let (selector, choice) = rules.granted_choice("consciousMind")?;
    let Choices::ChoiceSetPackQuery(query) = choice.choices.as_value()? else {
        return None;
    };
    let [Statement::String(tag), Statement::Negation(excluded)] =
        query.filter.as_value()?.as_slice()
    else {
        return None;
    };
    if tag != "item:tag:psychic-conscious-mind"
        || !matches!(excluded.not.as_value(), Some(Statement::String(s)) if s == "item:tag:class-archetype")
        || !excluded.additional_fields.fields().is_empty()
        || !matches!(query.pack, SourcePresence::Missing)
        || !matches!(
            query.item_type,
            SourcePresence::Missing | SourcePresence::Value(ItemType::Feat)
        )
        || query.slugs_as_values.as_value() == Some(&true)
        || !query.additional_fields.fields().is_empty()
        || !matches!(choice.allowed_drops, SourcePresence::Missing)
        || !choice.additional_fields.fields().is_empty()
    {
        return None;
    }
    let mut grants = rules.indexed().filter_map(|(i, rule)| match rule {
        RuleSource::GrantItem(g)
            if g.uuid
                .as_value()
                .is_some_and(|u| u == "{item|flags.system.rulesSelections.consciousMind}") =>
        {
            Some((i, g))
        }
        _ => None,
    });
    let (index, grant) = grants.next()?;
    (grants.next().is_none()
        && index > selector
        && class_choices::unaltered_grant(grant)
        && grant.reevaluate_on_update.as_value() != Some(&true)
        && matches!(grant.spinoff, SourcePresence::Missing))
    .then_some(Input::Dedication)
}

/// Both prompts use the same actor property and flag. Keep them separate by
/// checking the host and the local alteration that consumes the selection.
fn cantrip_selector(rules: &RuleInputs<'_>, on_mind: bool) -> Option<usize> {
    let (index, choice) = rules.prompt(FLAG)?;
    if !class_choices::pending_on_branch(choice)
        || !matches!(choice.choices.as_value()?, Choices::String(path) if path == POOL)
        || choice.roll_option.as_value()? != SELECTED
        || !matches!(choice.allowed_drops, SourcePresence::Missing)
        || !choice.additional_fields.fields().is_empty()
        || if on_mind {
            !matches!(choice.predicate.as_value()?.as_slice(), [Statement::String(s)] if s == ARCHETYPE)
        } else {
            !class_choices::pending_choice(choice) || rules.conflicting_write(index, POOL)
        }
    {
        return None;
    }
    let mut consumers = rules.indexed().filter_map(|(i, rule)| match rule {
        RuleSource::ItemAlteration(a)
            if a.predicate
                .as_value()?
                .iter()
                .any(|s| matches!(s, Statement::String(v) if v == SELECTED_SPELL)) =>
        {
            Some((i, a))
        }
        _ => None,
    });
    let (i, alteration) = consumers.next()?;
    let [
        Statement::String(feat),
        Statement::String(tradition),
        Statement::String(spell),
    ] = alteration.predicate.as_value()?.as_slice()
    else {
        return None;
    };
    (i > index
        && consumers.next().is_none()
        && feat == ARCHETYPE
        && tradition == "spellcasting:tradition:occult"
        && spell == SELECTED_SPELL
        && alteration.item_type.as_value()? == &ItemType::Spell
        && alteration.property.as_value()? == &Property::OtherTags
        && alteration.mode.as_value()? == &Mode::Add
        && alteration.priority.as_value()?.as_u64()? == 19
        && matches!(alteration.value.as_value()?, JSONValue::String(s) if s == "psi-cantrip")
        && class_choices::unconditional(
            &alteration.ignored,
            &SourcePresence::Missing,
            &alteration.requires_equipped,
            &alteration.requires_investment,
        )
        && matches!(alteration.item_id, SourcePresence::Missing)
        && matches!(alteration.spinoff, SourcePresence::Missing)
        && alteration.additional_fields.fields().is_empty())
    .then_some(index)
}

impl SpellReference {
    fn uuid(&self) -> String {
        format!("Compendium.pf2e.spells-srd.Item.{}", self.name)
    }
}

fn pool_members(
    rules: &RuleInputs<'_>,
    prompt: usize,
    roster: &'static PsiRoster,
    description: &str,
) -> Option<Vec<Member>> {
    let (index, writer) = rules.indexed().find_map(|(i, rule)| match rule {
        RuleSource::ActiveEffectLike(a) if a.path.as_value()? == POOL => Some((i, a)),
        _ => None,
    })?;
    let JSONValue::Object(SourceValue::Array(entries)) = writer.value.as_value()? else {
        return None;
    };
    if index >= prompt
        || rules.conflicting_write(index, POOL)
        || writer.mode.as_value()? != &Mode::Override
        || writer.priority.as_value()?.as_u64()? != 10
        || !matches!(writer.predicate.as_value()?.as_slice(), [Statement::String(s)] if s == ARCHETYPE)
        || !class_choices::unconditional(
            &writer.ignored,
            &SourcePresence::Missing,
            &writer.requires_equipped,
            &writer.requires_investment,
        )
        || writer.merge.as_value() == Some(&true)
        || !matches!(writer.phase, SourcePresence::Missing)
        || !matches!(writer.test_domains, SourcePresence::Missing)
        || !matches!(writer.spinoff, SourcePresence::Missing)
        || !writer.additional_fields.fields().is_empty()
        || entries.len() != roster.standard.len() + 1
    {
        return None;
    }
    let mut seen = BTreeSet::new();
    let mut members = Vec::new();
    for (i, value) in entries.iter().enumerate() {
        let SourceValue::Object(entry) = value else {
            return None;
        };
        let SourceValue::String(slug) = single(entry, "value")? else {
            return None;
        };
        let SourceValue::Array(predicate) = single(entry, "predicate")? else {
            return None;
        };
        if !seen.insert(slug)
            || entry.fields().len() != 3
            || !matches!(single(entry, "label")?, SourceValue::String(s) if !s.is_empty())
        {
            return None;
        }
        let (kind, source) = match predicate.as_slice() {
            [SourceValue::Object(negative)]
                if negative.fields().len() == 1
                    && matches!(single(negative, "not")?, SourceValue::String(v) if v == &format!("{SELECTED}:{slug}")) =>
            {
                (
                    ContributionMember::Standard,
                    roster
                        .standard
                        .iter()
                        .find(|s| foundry_slug(&s.name) == *slug)?,
                )
            }
            [SourceValue::String(feat)]
                if feat == "feat:psi-development"
                    && foundry_slug(&roster.surface.name) == *slug =>
            {
                (ContributionMember::Surface, &roster.surface)
            }
            _ => return None,
        };
        if !description.contains(&format!("@UUID[{}]", source.uuid())) {
            return None;
        }
        members.push(Member {
            source,
            field: format!("/system/rules/{index}/value/{i}/value"),
            kind,
            slug: slug.clone(),
        });
    }
    Some(members)
}

#[cfg(test)]
mod tests;
