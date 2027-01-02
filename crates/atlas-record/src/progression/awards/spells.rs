//! Only a checked source declaration, a verified mind roster, or a deity's
//! structured list supplies a named spell. No general reference is an award.
use super::{Award, ReceiptEvidence};
use crate::{
    progression::{
        ProficiencyLink, access,
        outcomes::{
            CATALOG,
            admission::{SpellRule, Spells},
        },
    },
    source_content::ContentReferenceTarget,
    source_record::{
        ItemSourceView, SourceBackedRecord, SourceFieldView, SourceNodeView, SourceReferenceIndex,
        foundry_slug,
    },
};
use atlas_domain::{
    ActivationCondition, Grant, GrantOption, GuardTest, OutcomeTiming, OutcomeTrigger,
    PsiCantripRole, Receipt, ReceiptLane, ReceiptRole, RecordKey, SpellBenefit, Step,
};
use atlas_foundry_model::SourcePresence;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// A resolved UUID establishes identity, not the kind of spell the rule can grant.
pub(in crate::progression) struct SpellTarget {
    pub(in crate::progression) rank: u8,
    pub(in crate::progression) slug: String,
    ritual: bool,
    focus: bool,
    cantrip: bool,
    psychic: bool,
    hex: bool,
    common_familiar_target: bool,
}

impl SpellTarget {
    pub(in crate::progression) fn printed_rank(&self) -> u8 {
        if self.cantrip { 0 } else { self.rank }
    }
    pub(in crate::progression) fn read(record: &SourceBackedRecord) -> Option<Self> {
        if record.key().pack().as_str() != "spells-srd" {
            return None;
        }
        let SourceNodeView::Item(item @ ItemSourceView::SpellSource(spell)) =
            SourceNodeView::from(record.source())
        else {
            return None;
        };
        let system = spell.system.as_value()?;
        let rank = system
            .level
            .as_value()?
            .value
            .as_value()?
            .as_u64()?
            .try_into()
            .ok()?;
        if !(1..=10).contains(&rank) {
            return None;
        }
        Some(Self {
            rank,
            ritual: match item.spell_ritual() {
                SourceFieldView::Missing => false,
                SourceFieldView::Value(value) => value,
                _ => return None,
            },
            focus: item.spell_focus().value()?,
            cantrip: item.spell_cantrip().value()?,
            hex: item.traits().value()?.iter().any(|t| t == "hex"),
            psychic: item.traits().value()?.iter().any(|t| t == "psychic"),
            common_familiar_target: matches!(
                item.rarity().value(),
                Some(atlas_foundry_model::generated::ItemTraitsItemTraitRarity::Common)
            ) && item.spell_target().value().is_some_and(|target| {
                target
                    .split(|c: char| !c.is_alphabetic())
                    .any(|s| s.eq_ignore_ascii_case("familiar"))
            }),
            slug: match &system.slug {
                SourcePresence::Value(slug) => slug.clone(),
                SourcePresence::Missing | SourcePresence::Null => {
                    foundry_slug(spell.name.as_value()?)
                }
                SourcePresence::Invalid(_) => return None,
            },
        })
    }

    pub(in crate::progression) fn permits(&self, benefit: SpellBenefit) -> bool {
        if self.ritual {
            return benefit == SpellBenefit::Ritual
                || matches!(benefit, SpellBenefit::Rule { rule } if
                matches!(rule.limit, atlas_domain::SpellLimit::NewRituals)
                && rule.change == atlas_domain::SpellChange::Learned
                && rule.listed_rank == (atlas_domain::SpellRank::Exact { rank:self.rank }));
        }
        match benefit {
            SpellBenefit::FontPreparation { font } => {
                !self.focus && !self.cantrip && self.rank == 1 && self.slug == font.as_str()
            }
            SpellBenefit::Innate {
                listed_rank: atlas_domain::SpellRank::Cantrip,
                cast_rank: atlas_domain::SpellRank::Arcana { base, .. },
                ..
            } => self.cantrip && !self.focus && base == self.rank,
            SpellBenefit::Innate {
                listed_rank: rank, ..
            }
            | SpellBenefit::Curriculum { rank, .. } => {
                !self.focus
                    && match rank {
                        atlas_domain::SpellRank::Cantrip => self.cantrip,
                        atlas_domain::SpellRank::Exact { rank } => {
                            !self.cantrip && self.rank == rank
                        }
                        _ => false,
                    }
            }
            SpellBenefit::SacrificePreparation {
                minimum_prepared_rank,
                ..
            } => !self.focus && !self.cantrip && self.rank <= minimum_prepared_rank,
            SpellBenefit::Rule { rule } => match rule.change {
                atlas_domain::SpellChange::List
                    if rule.limit == atlas_domain::SpellLimit::FocusAccess =>
                {
                    self.focus
                        && rule.listed_rank
                            == if self.cantrip {
                                atlas_domain::SpellRank::Cantrip
                            } else {
                                atlas_domain::SpellRank::Exact { rank: self.rank }
                            }
                }
                atlas_domain::SpellChange::Focus => {
                    (rule.limit != atlas_domain::SpellLimit::Hex || self.hex)
                        && (self.focus
                            || self.cantrip
                                && matches!(
                                    rule.limit,
                                    atlas_domain::SpellLimit::ProtectedCantrip
                                        | atlas_domain::SpellLimit::Hex
                                        | atlas_domain::SpellLimit::Grave
                                        | atlas_domain::SpellLimit::Link
                                ))
                        && match rule.listed_rank {
                            atlas_domain::SpellRank::Cantrip => self.cantrip,
                            atlas_domain::SpellRank::Exact { rank } => {
                                !self.cantrip && self.rank == rank
                            }
                            _ => false,
                        }
                }
                atlas_domain::SpellChange::Book
                | atlas_domain::SpellChange::Dirge
                | atlas_domain::SpellChange::Familiar => {
                    !self.focus
                        && match rule.listed_rank {
                            atlas_domain::SpellRank::Cantrip => self.cantrip,
                            atlas_domain::SpellRank::Exact { rank } => {
                                !self.cantrip && self.rank == rank
                            }
                            _ => false,
                        }
                }
                atlas_domain::SpellChange::Repertoire => {
                    !self.focus
                        && match if rule.listed_rank == atlas_domain::SpellRank::Unspecified {
                            rule.learned_rank
                        } else {
                            rule.listed_rank
                        } {
                            atlas_domain::SpellRank::Cantrip => self.cantrip,
                            atlas_domain::SpellRank::Exact { rank } => {
                                !self.cantrip && self.rank == rank
                            }
                            _ => false,
                        }
                }
                atlas_domain::SpellChange::Innate
                    if rule.limit == atlas_domain::SpellLimit::ConvertedFocus =>
                {
                    self.focus
                        && !self.cantrip
                        && rule.listed_rank == (atlas_domain::SpellRank::Exact { rank: self.rank })
                }
                atlas_domain::SpellChange::Innate
                    if rule.limit == atlas_domain::SpellLimit::ConvertedFocusCantrip =>
                {
                    self.focus
                        && self.cantrip
                        && rule.listed_rank == atlas_domain::SpellRank::Cantrip
                }
                atlas_domain::SpellChange::Innate
                    if matches!(rule.limit, atlas_domain::SpellLimit::PetSpell { .. }) =>
                {
                    !self.cantrip
                        && rule.listed_rank == (atlas_domain::SpellRank::Exact { rank: self.rank })
                        && match rule.limit {
                            atlas_domain::SpellLimit::PetSpell { hourly: true } => {
                                self.focus && self.slug == "phase-familiar"
                            }
                            _ => !self.focus && self.common_familiar_target && self.rank <= 2,
                        }
                }
                atlas_domain::SpellChange::Innate
                | atlas_domain::SpellChange::Casting
                | atlas_domain::SpellChange::Preparation
                | atlas_domain::SpellChange::Substitution
                | atlas_domain::SpellChange::Heighten
                | atlas_domain::SpellChange::Signature
                | atlas_domain::SpellChange::LearnPermission
                | atlas_domain::SpellChange::List => {
                    !self.focus
                        && match rule.listed_rank {
                            atlas_domain::SpellRank::Cantrip => self.cantrip,
                            atlas_domain::SpellRank::Exact { rank } => {
                                !self.cantrip && self.rank == rank
                            }
                            _ => false,
                        }
                }
                _ => false,
            },
            SpellBenefit::Ritual => false,
            SpellBenefit::Devotion { .. } => self.focus && !self.cantrip && self.rank == 1,
            // List and repertoire ranks can differ from the base spell rank.
            SpellBenefit::ClericList { .. } | SpellBenefit::Repertoire { .. } => {
                !self.focus && !self.cantrip
            }
            SpellBenefit::PsiCantrip { role } => {
                use PsiCantripRole::*;
                let rank = match role {
                    Standard | Surface => 1,
                    Deeper => 3,
                    Deepest => 5,
                };
                self.cantrip && self.psychic == (role != Standard) && self.rank == rank
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::progression) struct SpellProof {
    pub owner: RecordKey,
    target: RecordKey,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    psychic: Option<SpellBenefit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prior_slug: Option<String>,
}

pub(in crate::progression) fn reviewed(record: &SourceBackedRecord) -> Option<&'static Spells> {
    let review = CATALOG.as_ref().ok()?.get(record.key())?.spells.as_ref()?;
    let text = access::description_text(record)?;
    (access::feat_facts(record)?.0 == review.level
        && format!("{:x}", Sha256::digest(text)) == review.description)
        .then_some(review)
}

pub(in crate::progression) fn psychic_class() -> ActivationCondition {
    ActivationCondition::Test(GuardTest::Option {
        family: GrantOption::Class,
        value: "psychic".into(),
        producer: None,
        label_token: None,
    })
}

pub(in crate::progression) fn spell_award(
    owner: &RecordKey,
    target: &RecordKey,
    benefit: SpellBenefit,
    level: u8,
) -> Award {
    let psychic = matches!(
        benefit,
        SpellBenefit::PsiCantrip { .. } | SpellBenefit::Repertoire { .. }
    );
    Award {
        prompts: vec![],
        receipt: Receipt {
            target: target.clone(),
            field: access::description().into(),
            occurrence: None,
            lane: ReceiptLane::Fixed,
            role: ReceiptRole::Automatic,
            spell: Some(benefit.clone()),
            contributor: None,
            declaration: None,
            substitution: None,
        },
        timing: OutcomeTiming {
            trigger: if psychic && level > 1 {
                OutcomeTrigger::Level
            } else {
                OutcomeTrigger::Acquisition
            },
            earliest_level: Some(level),
        },
        condition: psychic.then(psychic_class),
        proof: ReceiptEvidence {
            spell: Some(SpellProof {
                owner: owner.clone(),
                target: target.clone(),
                psychic: psychic.then_some(benefit),
                prior_slug: None,
            }),
            ..Default::default()
        },
    }
}

fn benefit(review: &Spells, target: &RecordKey) -> Option<SpellBenefit> {
    Some(match review.kind {
        SpellRule::Devotion | SpellRule::DevotionChoice => SpellBenefit::Devotion {
            requires_font: review.requires_font.get(target).copied(),
        },
        SpellRule::LearnRitual => SpellBenefit::Ritual,
    })
}

fn restriction(review: &Spells) -> Option<ActivationCondition> {
    review.restriction.as_ref().map(|text| {
        ActivationCondition::Test(GuardTest::Capability {
            test: atlas_domain::CapabilityGuard::Restriction { text: text.clone() },
        })
    })
}

pub(super) fn written(
    record: &SourceBackedRecord,
    links: &[ProficiencyLink],
    awards: &mut Vec<Award>,
    admitted: impl Fn(&RecordKey, SpellBenefit) -> bool,
) {
    let Some(review) = reviewed(record) else {
        return;
    };
    let mut verified = Vec::new();
    for target in &review.targets {
        let mut mentions = links.iter().filter(|l| {
            l.field == access::description()
                && l.occurrence.is_some()
                && l.target.as_ref() == Some(target)
        });
        let (Some(link), None, Some(benefit)) =
            (mentions.next(), mentions.next(), benefit(review, target))
        else {
            return;
        };
        if !admitted(target, benefit.clone()) {
            return;
        }
        let mut award = spell_award(record.key(), target, benefit, review.level);
        award.receipt.occurrence.clone_from(&link.occurrence);
        award.condition = restriction(review);
        if let Some(index) = review.ritual_rule {
            // A literal and the checked clause teach one ritual. Preserve
            // the actual GrantItem, and both witnesses, on that occurrence.
            let mut literals = awards.iter_mut().filter(|a| a.receipt.target == *target);
            let Some(existing) = literals.next() else {
                return;
            };
            if literals.next().is_some()
                || existing.receipt.field != format!("/system/rules/{index}/uuid")
                || existing.timing != award.timing
                || existing.condition.is_some()
                || !existing
                    .receipt
                    .declaration
                    .as_ref()
                    .is_some_and(|d| d.choices.is_empty())
                || !existing
                    .proof
                    .declaration
                    .as_ref()
                    .is_some_and(|p| p.verified && p.rule_index == Some(index))
            {
                return;
            }
            existing.receipt.role = ReceiptRole::Automatic;
            existing.receipt.lane = ReceiptLane::Fixed;
            existing.receipt.spell = award.receipt.spell;
            existing.condition = award.condition;
            existing.receipt.occurrence = award.receipt.occurrence;
            existing.proof.supporting.push(award.receipt.field);
            existing.proof.spell = award.proof.spell;
            return;
        }
        if review.kind == SpellRule::LearnRitual
            && awards.iter().any(|a| a.receipt.target == *target)
        {
            return;
        }
        if review.kind == SpellRule::DevotionChoice {
            award.receipt.lane = ReceiptLane::Declared;
            award.receipt.role = ReceiptRole::Offer;
        }
        verified.push(award);
    }
    awards.extend(verified);
}

/// The resolved targets are known only once the complete source has been observed.
#[derive(Default)]
pub(in crate::progression) struct DeityLists(Vec<(RecordKey, u8, String)>);

impl DeityLists {
    pub(in crate::progression) fn observe(&mut self, record: &SourceBackedRecord) {
        let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
            return;
        };
        if let Some(list) = item.deity_spells().value() {
            for (key, uuid) in &list.indexed_fields.entries {
                if let Ok(rank @ 1..=10) = key.parse::<u8>()
                    && rank.to_string() == *key
                {
                    self.0.push((record.key().clone(), rank, uuid.clone()));
                }
            }
        }
    }

    pub(in crate::progression) fn finish(
        &self,
        index: &SourceReferenceIndex,
        spells: &BTreeMap<RecordKey, SpellTarget>,
        result: &mut BTreeMap<RecordKey, Vec<Award>>,
    ) {
        for (owner, rank, uuid) in &self.0 {
            let Some(link) = index.resolve_global_reference(uuid) else {
                continue;
            };
            let ContentReferenceTarget::Record { key } = link.target else {
                continue;
            };
            let benefit = SpellBenefit::ClericList { rank: *rank };
            if !spells
                .get(&key)
                .is_some_and(|spell| spell.permits(benefit.clone()))
            {
                continue;
            }
            let mut entry = spell_award(owner, &key, benefit, 1);
            entry.timing.earliest_level = None;
            entry.receipt.field = format!("/system/spells/{rank}");
            entry.receipt.role = ReceiptRole::Offer;
            entry.receipt.lane = ReceiptLane::Declared;
            result.entry(owner.clone()).or_default().push(entry);
        }
    }
}

impl SpellProof {
    pub(in crate::progression) fn contributed(
        mind: &RecordKey,
        target: &RecordKey,
        benefit: SpellBenefit,
        slug: String,
    ) -> Self {
        Self {
            owner: mind.clone(),
            target: target.clone(),
            psychic: Some(benefit),
            prior_slug: Some(slug),
        }
    }
    pub(in crate::progression) fn member_slug(
        &self,
        mind: &RecordKey,
        target: &RecordKey,
        benefit: SpellBenefit,
    ) -> Option<&str> {
        if self.owner != *mind
            || self.target != *target
            || self.psychic != Some(benefit)
            || mind.pack().as_str() != "classfeatures"
            || target.pack().as_str() != "spells-srd"
        {
            return None;
        }
        self.prior_slug.as_deref().filter(|slug| !slug.is_empty())
    }

    /// Address, chooser and permission have to agree independently of the
    /// declaration proof. Deep index replay also checks the source and UUID.
    pub(super) fn valid(&self, r: &Receipt, grant: &Grant, step: &Step) -> bool {
        if self.target != r.target
            || self.prior_slug.is_some()
            || self.psychic.as_ref()
                != r.spell.as_ref().filter(|s| {
                    matches!(
                        s,
                        SpellBenefit::PsiCantrip { .. } | SpellBenefit::Repertoire { .. }
                    )
                })
            || r.target.pack().as_str() != "spells-srd"
            || r.contributor.is_some()
            || r.substitution.is_some()
        {
            return false;
        }
        if let Some(SpellBenefit::SacrificePreparation {
            action,
            minimum_remaining_slot,
            minimum_prepared_rank,
        }) = &r.spell
        {
            return action != &self.owner
                && action.pack().as_str() == "feats-srd"
                && (1..=10).contains(minimum_remaining_slot)
                && (1..=10).contains(minimum_prepared_rank)
                && step.timing.trigger == OutcomeTrigger::Event
                && step.condition.is_some()
                && grant.choice.is_none()
                && step.slot.is_none()
                && step.option.is_none()
                && r.field == access::description()
                && r.field == grant.key
                && r.role == ReceiptRole::Automatic
                && r.lane == ReceiptLane::Fixed;
        }
        if matches!(
            r.spell,
            Some(
                SpellBenefit::Rule { .. }
                    | SpellBenefit::Innate { .. }
                    | SpellBenefit::Curriculum { .. }
                    | SpellBenefit::FontPreparation { .. }
            )
        ) {
            return crate::progression::spell_advancement::sources::valid(
                &self.owner,
                r,
                grant,
                step,
            );
        }
        let expected_trigger = match r.spell {
            Some(SpellBenefit::PsiCantrip { .. } | SpellBenefit::Repertoire { .. })
                if step.timing.earliest_level.is_some_and(|l| l > 1) =>
            {
                OutcomeTrigger::Level
            }
            _ => OutcomeTrigger::Acquisition,
        };
        if step.timing.trigger != expected_trigger || grant.key != r.field {
            return false;
        }
        let unpicked = grant.choice.is_none() && step.slot.is_none() && step.option.is_none();
        if let Some(SpellBenefit::ClericList { rank }) = r.spell {
            return self.owner.pack().as_str() == "deities"
                && (1..=10).contains(&rank)
                && r.field == format!("/system/spells/{rank}")
                && r.occurrence.is_none()
                && r.lane == ReceiptLane::Declared
                && r.role == ReceiptRole::Offer
                && r.declaration.is_none()
                && step.condition.is_none()
                && step.timing.earliest_level.is_none()
                && unpicked;
        }
        if let Some(benefit) = &self.psychic {
            let level = match benefit {
                SpellBenefit::PsiCantrip {
                    role: PsiCantripRole::Standard | PsiCantripRole::Surface,
                } => 1,
                SpellBenefit::PsiCantrip {
                    role: PsiCantripRole::Deeper,
                } => 6,
                SpellBenefit::PsiCantrip {
                    role: PsiCantripRole::Deepest,
                } => 10,
                SpellBenefit::Repertoire { rank: rank @ 1..=9 } => rank * 2 - 1,
                _ => return false,
            };
            return self.owner.pack().as_str() == "classfeatures"
                && r.occurrence.is_none()
                && unpicked
                && step.timing.earliest_level == Some(level)
                && step.condition == Some(psychic_class())
                && r.role == ReceiptRole::Automatic
                && r.lane == ReceiptLane::Fixed
                && r.field == access::description()
                && r.declaration.is_none();
        }
        let Some(entry) = CATALOG.as_ref().ok().and_then(|c| c.get(&self.owner)) else {
            return false;
        };
        let Some(review) = &entry.spells else {
            return false;
        };
        if !review.targets.contains(&r.target) {
            return false;
        }
        if r.spell != benefit(review, &r.target)
            || r.occurrence.is_none()
            || step.timing.earliest_level != Some(review.level)
            || step.condition != restriction(review)
        {
            return false;
        }
        if let Some(index) = review.ritual_rule {
            return r.declaration.is_some()
                && r.field == format!("/system/rules/{index}/uuid")
                && r.lane == ReceiptLane::Fixed
                && r.role == ReceiptRole::Automatic
                && unpicked;
        }
        if r.declaration.is_some() || r.field != access::description() {
            return false;
        }
        if review.kind == SpellRule::DevotionChoice {
            let members = grant
                .steps
                .iter()
                .flat_map(|step| &step.effects)
                .map(|effect| match effect {
                    atlas_domain::Effect::Receive(member) => Some(&member.target),
                    _ => None,
                });
            return members.eq(review.targets.iter().map(Some))
                && r.role == ReceiptRole::Offer
                && r.lane == ReceiptLane::Declared
                && step.slot == Some(0)
                && step.option == Some(0)
                && grant.choice
                    == Some(atlas_domain::Choice::record_slot(
                        None,
                        atlas_domain::Domain::Records(review.targets.clone()),
                    ));
        }
        unpicked && r.lane == ReceiptLane::Fixed && r.role == ReceiptRole::Automatic
    }
}

#[cfg(test)]
mod tests;
