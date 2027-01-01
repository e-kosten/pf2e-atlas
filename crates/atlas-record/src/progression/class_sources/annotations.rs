//! Pinned chapter and class-option evidence is resolved during publication.
use super::{ClassFeatureRole, ClassSchedule, ClassSource};
use crate::progression::{access, capabilities, timing};
use crate::source_content::{ContentReferenceResolution, ContentReferenceTarget};
use crate::source_record::SourceBackedRecord;
use crate::source_record::{
    SourceContentOutcome, SourceContentStatus, SourceNodeView, class_option_key_attributes,
};
pub use atlas_domain::ClassTraditionSource as TraditionSource;
use atlas_domain::{
    Advancement, Capability, CapabilityChange, CapabilityGuard, ChangeOperation, Grant,
    GrantLifetime, SpellTradition,
};
use atlas_domain::{OwnedContentIdentity, OwnedContentLocator, RecordKey};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const JOURNAL_KEY: &str = "journals:kzxu2dI7tFxv6Ix6";
pub const JOURNAL_SHA256: &str = "a42ff196847084a9ff29cb994363146e8c873e5b9dbb2d73efcde233dfced337";

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassChoiceKind {
    DeitySkill,
    WarfareLore,
    OrderSkill,
    WaySkills,
    MethodologySkills,
    MysterySkills,
    RacketSkills,
    BloodlineSkills,
    EidolonSkills,
    StyleSkill,
    PatronSkill,
    PatronTradition,
    Doctrine,
    SubconsciousMind,
    Racket,
}

#[derive(Serialize, Deserialize)]
pub struct ClassChoice {
    pub kind: ClassChoiceKind,
    pub target: Option<RecordKey>,
    pub options: Vec<String>,
}
#[derive(Serialize, Deserialize)]
pub struct Chapter {
    pub journal: RecordKey,
    pub page: OwnedContentLocator,
    pub ordinal: usize,
    pub verified: bool,
    pub headings: Vec<(String, Option<RecordKey>)>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum Tradition {
    Arcane,
    Divine,
    Occult,
    Primal,
}
use Tradition::*;

impl From<Tradition> for SpellTradition {
    fn from(list: Tradition) -> Self {
        match list {
            Arcane => Self::Arcane,
            Divine => Self::Divine,
            Occult => Self::Occult,
            Primal => Self::Primal,
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum SpellLists {
    Fixed(Tradition),
    Choice(TraditionSource),
}

impl SpellLists {
    /// The possible base lists, paired with the prior choice that determines
    /// which single list applies. Class browsing and Grants use the same set.
    pub fn alternatives(&self) -> impl Iterator<Item = (SpellTradition, Option<TraditionSource>)> {
        let (lists, source): (&[Tradition], _) = match self {
            Self::Fixed(list) => (std::slice::from_ref(list), None),
            Self::Choice(choice) => (&[Arcane, Divine, Occult, Primal], Some(*choice)),
        };
        lists.iter().map(move |&list| (list.into(), source))
    }
}

#[derive(Default)]
pub struct ClassPreparation {
    pub(super) feat_rules: crate::progression::feat_slots::Proof,
    pub(super) slots: BTreeMap<RecordKey, Vec<super::reading::ClassSlot>>,
    journal: bool,
    casting: super::casting::CastingPreparation,
    casters: BTreeSet<String>,
    choosers: BTreeSet<String>,
    options: BTreeMap<String, Vec<String>>,
}
impl ClassPreparation {
    pub fn spell_table(&self, feature: &RecordKey) -> Option<&super::ClassCasting> {
        let owner = casting_class(feature)?;
        let class = super::CLASSES
            .iter()
            .find(|c| c.id == owner.id().as_str())?;
        self.verified_casting(class, self.slots.get(&owner)?)?;
        self.casting
            .table(class.slug)
            .filter(|t| &t.feature == feature)
    }
    pub fn observe(&mut self, rules: &crate::progression::RuleInputs<'_>, hash: &str) {
        let record = rules.record;
        self.feat_rules.observe(record.key(), hash);
        let key = record.key().to_string();
        if key == JOURNAL_KEY {
            self.journal = hash == JOURNAL_SHA256;
            if self.journal {
                self.casting.observe_journal(record);
            }
        }
        if matches!(record.key().pack().as_str(), "classfeatures" | "feats-srd") {
            self.casting.observe_rule(&key, hash);
        }
        if record.key().pack().as_str() != "classfeatures" {
            return;
        }
        if SPELLCASTING
            .iter()
            .any(|s| s.feature == key && s.sha256 == hash)
        {
            self.casters.insert(key.clone());
        }
        let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
            return;
        };
        for choice in ["psychic", "rogue"].into_iter().filter_map(key_choice) {
            if choice.feature == key
                && rules
                    .class_option()
                    .is_some_and(|(_, tag)| tag == choice.tag)
            {
                self.choosers.insert(key.clone());
            }
            if choice.options.contains(&key.as_str())
                && let Some(values) = class_option_key_attributes(item, choice.tag)
                && !values.is_empty()
                && let Some(options) = values
                    .iter()
                    .map(|v| serde_json::to_value(v).ok()?.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>()
            {
                self.options.insert(key.clone(), options);
            }
        }
    }

    fn verified_casting(
        &self,
        class: &ClassSource,
        slots: &[super::reading::ClassSlot],
    ) -> Option<&'static Spellcasting> {
        let caster = SPELLCASTING
            .iter()
            .find(|caster| caster.class == class.slug)?;
        if !self.casters.contains(caster.feature) {
            return None;
        }
        let mut matches = slots
            .iter()
            .filter(|slot| slot.target.to_string() == caster.feature);
        let slot = matches.next()?;
        (slot.level == Some(1) && matches.next().is_none()).then_some(caster)
    }

    /// The feature grants access at acquisition. The class roster and the
    /// checked feature supply that fact independently of slots per day.
    pub fn spell_list_grant(&self, feature: &SourceBackedRecord) -> Option<Grant> {
        if feature.key().pack().as_str() != "classfeatures" {
            return None;
        }
        let owner = casting_class(feature.key())?;
        let class = super::CLASSES
            .iter()
            .find(|c| c.id == owner.id().as_str())?;
        let caster = self.verified_casting(class, self.slots.get(&owner)?)?;
        let level = timing::provider_level(feature)?;
        if level != 1 || caster.feature != feature.key().to_string() {
            return None;
        }
        let step = |tradition, source: Option<TraditionSource>| {
            let change = CapabilityChange {
                target: Capability::SpellList { tradition },
                operation: ChangeOperation::Grant,
                field: access::description().to_owned(),
                level: None,
                lifetime: GrantLifetime::Permanent,
                imprecise_range_feet: None,
                written: None,
            };
            (
                Advancement::Capability(change),
                source.map(|source| CapabilityGuard::ClassTradition { source, tradition }),
            )
        };
        let entries = caster
            .lists
            .alternatives()
            .map(|(list, source)| step(list, source))
            .collect();
        Some(capabilities::schedule(Some(level), entries))
    }

    pub(super) fn annotate(
        &self,
        schedule: &mut ClassSchedule,
        origin: &ClassSource,
        content: &[SourceContentOutcome],
    ) {
        let slug = origin.slug;
        let verified = schedule.slug.is_some();
        let mut chapters = content
            .iter()
            .filter_map(|outcome| match &outcome.status {
                SourceContentStatus::Prepared(body)
                    if body.locator.owners.is_empty()
                        && body.locator.field == "/system/description/value" =>
                {
                    Some(&body.references)
                }
                _ => None,
            })
            .flatten()
            .filter_map(|link| {
                let ContentReferenceResolution::Resolved(ContentReferenceTarget::OwnedNode {
                    key,
                    owners,
                }) = &link.resolution
                else {
                    return None;
                };
                let [
                    page @ OwnedContentLocator {
                        collection,
                        identity: OwnedContentIdentity::Stable(id),
                    },
                ] = owners.as_slice()
                else {
                    return None;
                };
                (key.to_string() == JOURNAL_KEY && collection == "/pages" && id == origin.page)
                    .then(|| Chapter {
                        journal: key.clone(),
                        page: page.clone(),
                        ordinal: link.ordinal,
                        verified: verified && self.journal,
                        headings: vec![],
                    })
            });
        schedule.chapter = chapters.next().filter(|_| chapters.next().is_none());
        if !verified {
            return;
        }
        schedule.spell_lists = self
            .verified_casting(origin, &schedule.slots)
            .map(|caster| caster.lists);
        schedule.casting = self.casting.evidence(origin, schedule);
        if let Some(choice) = key_choice(slug)
            && self.choosers.contains(choice.feature)
            && let Some(sets) = choice
                .options
                .iter()
                .map(|key| self.options.get(*key))
                .collect::<Option<Vec<_>>>()
            && let Some(feature) = schedule.features.value.iter_mut().flatten().find(|f| {
                f.target
                    .as_ref()
                    .is_some_and(|key| key.to_string() == choice.feature)
            })
        {
            let options = if choice.summarize_options {
                sets.into_iter()
                    .flatten()
                    .cloned()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .rev()
                    .collect()
            } else {
                vec![]
            };
            feature.role = ClassFeatureRole::Choice;
            schedule.key_choice = Some(ClassChoice {
                kind: choice.kind,
                target: feature.target.clone(),
                options,
            });
        }
        let Some(chapter) = schedule.chapter.as_mut().filter(|c| c.verified) else {
            return;
        };
        // A reviewed heading belongs only to the exact, hash-checked class roster.
        let target = |name: &str| {
            let mut matches = schedule
                .features
                .value
                .iter()
                .flatten()
                .filter(|f| f.name.value.as_deref() == Some(name));
            matches
                .next()
                .filter(|_| matches.next().is_none())
                .and_then(|f| f.target.clone())
        };
        let headings = match slug {
            "wizard" => &["Arcane Schools", "Arcane Thesis"][..],
            "psychic" => &["Subconscious Mind"][..],
            "rogue" => &["Rogue's Racket"][..],
            "cleric" => &["Doctrine"][..],
            "witch" => &["Patron"][..],
            "kineticist" => &["Kinetic Gate", "Gate Junctions"][..],
            _ => &[],
        };
        chapter.headings = headings
            .iter()
            .map(|&label| {
                (
                    label.to_owned(),
                    target(match label {
                        "Arcane Schools" => "Arcane School",
                        "Gate Junctions" => "Gate's Threshold",
                        _ => label,
                    }),
                )
            })
            .collect();
        let from_feature = |kind, name: &str| ClassChoice {
            kind,
            target: target(name),
            options: vec![],
        };
        let starting_skill = match slug {
            "champion" => Some((ClassChoiceKind::DeitySkill, "Deity (Champion)")),
            "cleric" => Some((ClassChoiceKind::DeitySkill, "Deity")),
            "commander" => Some((ClassChoiceKind::WarfareLore, "")),
            "druid" => Some((ClassChoiceKind::OrderSkill, "Druidic Order")),
            "gunslinger" => Some((ClassChoiceKind::WaySkills, "Gunslinger's Way")),
            "investigator" => Some((ClassChoiceKind::MethodologySkills, "Methodology")),
            "oracle" => Some((ClassChoiceKind::MysterySkills, "Mystery")),
            "rogue" => Some((ClassChoiceKind::RacketSkills, "Rogue's Racket")),
            "sorcerer" => Some((ClassChoiceKind::BloodlineSkills, "Bloodline")),
            "summoner" => Some((ClassChoiceKind::EidolonSkills, "Eidolon")),
            "swashbuckler" => Some((ClassChoiceKind::StyleSkill, "Swashbuckler's Style")),
            "witch" => Some((ClassChoiceKind::PatronSkill, "Patron")),
            _ => None,
        };
        if schedule.skill_choices.is_none()
            && let Some((label, feature)) = starting_skill
        {
            schedule.starting_skill = Some(from_feature(label, feature));
        }
        if slug == "witch" {
            schedule.casting_choice =
                Some(from_feature(ClassChoiceKind::PatronTradition, "Patron"));
        }
        if slug == "kineticist" {
            schedule.class_dc = Some(1);
        }

        schedule.doctrine =
            (slug == "cleric").then(|| from_feature(ClassChoiceKind::Doctrine, "Doctrine"));
        for feature in schedule.features.value.iter_mut().flatten() {
            let name = feature.name.value.as_deref().unwrap_or_default();
            feature.role = match (slug, name) {
                ("cleric", "Doctrine" | "Deity")
                | ("wizard", "Arcane School" | "Arcane Thesis")
                | (
                    "kineticist",
                    "Kinetic Gate"
                    | "Gate's Threshold"
                    | "Second Gate's Threshold"
                    | "Third Gate's Threshold"
                    | "Fourth Gate's Threshold",
                )
                | ("witch", "Patron")
                | ("gunslinger", "Gunslinger's Way") => ClassFeatureRole::Choice,
                (
                    "cleric",
                    "First Doctrine" | "Second Doctrine" | "Third Doctrine" | "Fourth Doctrine"
                    | "Fifth Doctrine" | "Final Doctrine",
                ) => ClassFeatureRole::DoctrineBenefit,
                _ => feature.role,
            };
        }
    }
}
struct KeyChoice {
    feature: &'static str,
    kind: ClassChoiceKind,
    tag: &'static str,
    summarize_options: bool,
    // Exact published option inventory, with values read from the current checked records.
    options: &'static [&'static str],
}

fn key_choice(slug: &str) -> Option<KeyChoice> {
    Some(match slug {
        "psychic" => KeyChoice {
            feature: "classfeatures:79ZetrRF6S01P4Vf",
            kind: ClassChoiceKind::SubconsciousMind,
            tag: "psychic-subconscious-mind",
            summarize_options: true,
            options: &[
                "classfeatures:PNihL10QAB1sYSRn",
                "classfeatures:EMErBnhrgUHEKAsZ",
                "classfeatures:0UKDEtZ7ffTEsqCK",
                "classfeatures:Qrhw4SILfT8YNQgB",
            ],
        },
        "rogue" => KeyChoice {
            feature: "classfeatures:uGuCGQvUmioFV2Bd",
            kind: ClassChoiceKind::Racket,
            tag: "rogue-racket",
            summarize_options: false,
            options: &["classfeatures:3KPZ7svIO6kmmEKH"],
        },
        _ => return None,
    })
}

pub(super) fn casting_feature(slug: &str) -> Option<&'static str> {
    SPELLCASTING
        .iter()
        .find(|entry| entry.class == slug)
        .map(|entry| entry.feature)
}

/// A lookup hint only. A feature visit still needs the matching scheduled
/// receipt and the prepared table from this exact class.
pub fn casting_class(feature: &RecordKey) -> Option<RecordKey> {
    let key = feature.to_string();
    let entry = SPELLCASTING.iter().find(|entry| entry.feature == key)?;
    let class = super::CLASSES
        .iter()
        .find(|class| class.slug == entry.class)?;
    RecordKey::parse(&format!("classes:{}", class.id)).ok()
}

pub(in crate::progression) fn casting_sources()
-> impl Iterator<Item = (&'static str, &'static str, &'static str, SpellLists)> {
    SPELLCASTING
        .iter()
        .map(|s| (s.feature, s.class, s.sha256, s.lists))
}

struct Spellcasting {
    class: &'static str,
    feature: &'static str,
    sha256: &'static str,
    lists: SpellLists,
}

// The pinned class spellcasting features specify these base lists or the
// class option that supplies them. The class itself supplies proficiency.
#[rustfmt::skip]
const SPELLCASTING: &[Spellcasting] = &[
    Spellcasting { class: "animist", feature: "classfeatures:h825m7hd9qDO3369", sha256: "e6db43b84fdfccd0dd992463300b6ab80342b9d52ac692ca3c4943168c55866d", lists: SpellLists::Fixed(Divine) },
    Spellcasting { class: "bard", feature: "classfeatures:fEOj0eOBe34qYdAa", sha256: "ccac9bcdabe605d53cd617936a12d7e7d3c0e16ee48066f507a3bf6c279dba5e", lists: SpellLists::Fixed(Occult) },
    Spellcasting { class: "cleric", feature: "classfeatures:AvNbdGSOTWNRgcxs", sha256: "556d6f2698e388b53bf33386c488b775ed44fd140b316c52e3a11e761ec9ee00", lists: SpellLists::Fixed(Divine) },
    Spellcasting { class: "druid", feature: "classfeatures:b8pnRxGuNzG0buuh", sha256: "2ab662c487632dd6889a5754a458c021fd3800edf7044087f47214a5db25d947", lists: SpellLists::Fixed(Primal) },
    Spellcasting { class: "magus", feature: "classfeatures:wXaz41gwqNtTn6tf", sha256: "25c4f68e9db7d5e17b639158741b417881e1a395b790684094ca8b95add1f4dc", lists: SpellLists::Fixed(Arcane) },
    Spellcasting { class: "necromancer", feature: "classfeatures:1qt9KS6pCqXK8NQd", sha256: "3eb2d2a094adbd780ddf618d2ef4b9ce4014ad8e5620478f7433006ebc067c46", lists: SpellLists::Fixed(Occult) },
    Spellcasting { class: "oracle", feature: "classfeatures:7AVspOB6ITNzGFZi", sha256: "3312f6a43c7a4465ef8a2ab225f9690faf2759ba7cc435c1446d5d2bea2c0701", lists: SpellLists::Fixed(Divine) },
    Spellcasting { class: "psychic", feature: "classfeatures:iXwqJyBsjJNrKJae", sha256: "55b96a494fe8d05412853ebffe009c61b9dcc3431e97a6ccbfb26dbfff7f0d40", lists: SpellLists::Fixed(Occult) },
    Spellcasting { class: "sorcerer", feature: "classfeatures:gmnx7e1g08bppbqt", sha256: "2b2eda05e54bf52922104fd27fda3b5405657d67d9a1aa16387e55b4d958504c", lists: SpellLists::Choice(TraditionSource::Bloodline) },
    Spellcasting { class: "summoner", feature: "classfeatures:gWcN75VNpSZ4FqNb", sha256: "9a9cef02dd9ad2d69a892b568bbf198fba5b4ba60335e53ffd99aaa4310326a1", lists: SpellLists::Choice(TraditionSource::Eidolon) },
    Spellcasting { class: "witch", feature: "classfeatures:zT6QiTMxxj8JYoN9", sha256: "706b2c271a14b28009a026e42cce10be6fe40d3e47b1d7b27690e46f1bdbffd6", lists: SpellLists::Choice(TraditionSource::Patron) },
    Spellcasting { class: "wizard", feature: "classfeatures:S6WW4Yyg4XonXGHD", sha256: "0ff83eab74738cf4c52cbd4e77dbbc29cf1f03bcd9dd407c67e8ccc1b443270f", lists: SpellLists::Fixed(Arcane) },
];
