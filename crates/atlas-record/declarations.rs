//! The only authoring boundary for record-specific progression declarations.
use super::{STANDARD_SKILLS, is_named_lore, types as grants};
use atlas_domain::RecordKey;
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

#[path = "src/progression/outcomes/evidence/types.rs"]
mod types;
use types::{Review, Rule};
#[path = "src/progression/outcomes/evidence/validation.rs"]
mod validation;

#[derive(Default)]
pub struct Catalogs {
    pub records: BTreeMap<RecordKey, Vec<Clause>>,
    pub grants: grants::Catalog,
    pub evidence: types::Catalog,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    owner: RecordKey,
    #[serde(default)]
    prerequisite: Vec<Clause>,
    grant: Option<grants::Review>,
    evidence: Option<Review>,
    training: Option<types::Training>,
    lore: Option<types::lore::Binding>,
    paired: Option<types::admission::PairedTraining>,
    capability: Option<types::admission::Capability>,
    selection: Option<types::admission::Selection>,
    spells: Option<types::admission::Spells>,
    psychic: Option<types::admission::Psychic>,
}

fn children(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_name().as_encoded_bytes().starts_with(b".") {
            paths.push(entry.path());
        }
    }
    paths.sort();
    Ok(paths)
}

pub fn load(root: &Path) -> Result<Catalogs, Box<dyn Error>> {
    let mut result = Catalogs::default();
    let mut pools = BTreeSet::new();
    let mut schedule = false;
    for pack in children(root)? {
        for path in children(&pack)? {
            let Declaration {
                owner,
                grant,
                evidence,
                training,
                paired,
                lore,
                capability,
                selection,
                psychic,
                spells,
                prerequisite,
            } = toml_edit::de::from_str(&fs::read_to_string(&path)?)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            if path
                != root
                    .join(owner.pack().as_str())
                    .join(format!("{}.toml", owner.id()))
            {
                return Err(format!("{}: expected path for {owner}", path.display()).into());
            }
            let has_evidence = evidence.is_some()
                || training.is_some()
                || paired.is_some()
                || lore.is_some()
                || capability.is_some()
                || selection.is_some()
                || spells.is_some()
                || psychic.is_some();
            if let Some(review) = &spells
                && !review.valid(&owner)
            {
                return Err(format!("invalid written spell declaration for {owner}").into());
            }
            if let Some(entry) = &psychic
                && !entry.valid(&owner)
            {
                return Err(format!("invalid psychic declaration for {owner}").into());
            }
            if let Some(binding) = &paired
                && (owner.pack().as_str() != "backgrounds"
                    || training.is_some()
                    || grant.is_some()
                    || binding.flag.is_empty()
                    || binding.options.len() < 2
                    || binding.options.iter().enumerate().any(|(index, option)| {
                        !STANDARD_SKILLS.contains(&option.skill.as_str())
                            || !binding.clause.contains(&option.skill)
                            || !binding.clause.contains(&format!("@UUID[{}]", option.uuid))
                            || option.target.pack().as_str() != "feats-srd"
                            || !option.uuid.starts_with("Compendium.pf2e.feats-srd.Item.")
                            || option
                                .lore
                                .as_ref()
                                .is_some_and(|s| !is_named_lore(s) || !binding.clause.contains(s))
                            || binding.options[..index]
                                .iter()
                                .any(|other| other.skill == option.skill)
                    }))
            {
                return Err(format!("invalid paired training for {owner}").into());
            }
            if lore.as_ref().is_some_and(|binding| !binding.valid(&owner)) {
                return Err(format!("invalid Lore binding for {owner}").into());
            }
            if capability.as_ref().is_some_and(|c| !c.valid(&owner)) {
                return Err(format!("invalid capability for {owner}").into());
            }
            if let Some(entry) = &selection
                && (!entry.valid(&owner) || !pools.insert(entry.pool))
            {
                return Err(format!("invalid or duplicate selection pool for {owner}").into());
            }
            if !prerequisite.is_empty() {
                result.records.insert(owner.clone(), prerequisite);
            } else if !has_evidence && grant.is_none() {
                return Err(format!("empty declaration for {owner}").into());
            }
            if let Some(grant) = grant {
                if evidence.is_some()
                    || training.is_some()
                    || !matches!(
                        owner.pack().as_str(),
                        "feats-srd" | "backgrounds" | "pathfinder-society-boons"
                    )
                    || !grant.valid()
                {
                    return Err(format!("invalid or overlapping reviewed grant for {owner}").into());
                }
                result.grants.insert(owner.clone(), grant);
            }
            if let Some(review) = &evidence {
                if let Rule::LoreIncreases { title, .. } = &review.rule
                    && (lore.as_ref().is_some_and(|l| l.inherit.is_some())
                        || std::mem::replace(&mut schedule, true))
                {
                    return Err(format!("ambiguous grant reference: {title}").into());
                }
                if !review.valid(&owner) {
                    return Err(format!("invalid progression evidence for {owner}").into());
                }
            }
            if let Some(awards) = &training {
                let admitted = match owner.pack().as_str() {
                    "feats-srd" | "classfeatures" | "heritages" | "boons-and-curses" => true,
                    "backgrounds" => awards
                        .award
                        .iter()
                        .all(|a| a.written_choice() && a.coaward.is_none()),
                    _ => false,
                };
                if !admitted || !awards.valid() {
                    return Err(format!("invalid training evidence for {owner}").into());
                }
            }
            if has_evidence {
                result.evidence.insert(
                    owner,
                    types::Entry {
                        review: evidence,
                        training,
                        paired,
                        lore,
                        capability,
                        selection,
                        psychic,
                        spells,
                    },
                );
            }
        }
    }
    for (owner, entry) in &result.evidence {
        use types::admission::Psychic;
        if let Some(Psychic::Development { dedication, .. }) = &entry.psychic
            && !matches!(
                result
                    .evidence
                    .get(dedication)
                    .and_then(|r| r.psychic.as_ref()),
                Some(Psychic::Dedication { .. })
            )
        {
            return Err(format!("invalid psychic dedication for {owner}").into());
        }
    }
    Ok(result)
}
use super::{
    mappings::{Clause, Family, Operand},
    title::{clause_body, normalize_title},
};
use std::collections::BTreeMap;

fn normalized(s: &str) -> bool {
    !s.is_empty() && !s.ends_with('.') && normalize_title(s) == s
}
pub fn validate(catalog: &super::PrerequisiteMappings) -> Result<(), Box<dyn Error>> {
    for phrase in catalog.mappings.keys() {
        if !normalized(phrase) {
            return Err(format!("invalid global mapping {phrase:?}").into());
        }
    }
    let mut examples = BTreeSet::new();
    for (owner, rows) in &catalog.records {
        let mut clauses = BTreeSet::new();
        let mut names = BTreeSet::new();
        for row in rows {
            let s = &row.clause;
            let body = clause_body(s);
            if owner.pack().as_str() != "feats-srd"
                || s.trim() != s
                || body.is_empty()
                || s.len() > 1024
                || s.contains(['<', '@'])
                || !clauses.insert(s)
                || catalog.mappings.contains_key(&normalize_title(body))
            {
                return Err(format!("invalid or duplicate prerequisite on {owner}: {s:?}").into());
            }
            for (phrase, alias) in &row.aliases {
                if !normalized(phrase)
                    || !names.insert(phrase)
                    || catalog.mappings.contains_key(phrase)
                    || !normalize_title(body).contains(phrase)
                    || owner == &alias.target
                    || alias.title.trim().is_empty()
                    || !matches!(
                        alias.target.pack().as_str(),
                        "feats-srd" | "classfeatures" | "spells-srd"
                    )
                {
                    return Err(format!("invalid or duplicate alias on {owner}: {phrase:?}").into());
                }
            }
            // A bare alias can only name the whole reference or the one
            // operand of the shared casting prefix. Groups own their tree.
            if row.require.is_none() {
                let Some((phrase, alias)) = row.aliases.first_key_value() else {
                    return Err(format!("missing prerequisite expression on {owner}: {s:?}").into());
                };
                let normalized = normalize_title(body);
                let operand = if alias.target.pack().as_str() == "spells-srd" {
                    normalized.strip_prefix(super::title::CAST_PREFIX)
                } else {
                    Some(normalized.as_str())
                };
                if row.aliases.len() != 1 || operand != Some(phrase.as_str()) {
                    return Err(format!(
                        "compound prerequisite needs an explicit expression on {owner}: {s:?}"
                    )
                    .into());
                }
            }
            if let Some(expr) = &row.require {
                let mut used = BTreeSet::new();
                if !valid_operand(owner, row, expr, &mut used) || used.len() != row.aliases.len() {
                    return Err(format!("invalid prerequisite operand on {owner}: {s:?}").into());
                }
                if let Operand::Examples { candidates } = expr {
                    for item in candidates {
                        if !examples.insert(&item.target) {
                            return Err(format!(
                                "duplicate example evidence on {owner}: {}",
                                item.target
                            )
                            .into());
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn valid_operand(
    owner: &RecordKey,
    row: &Clause,
    op: &Operand,
    used: &mut BTreeSet<String>,
) -> bool {
    use Operand::*;
    let unique = |s: &str| {
        !s.trim().is_empty()
            && clause_body(&row.clause)
                .to_ascii_lowercase()
                .matches(&s.to_ascii_lowercase())
                .count()
                == 1
    };
    let target_ok = |key: &RecordKey, title: &str| key != owner && !title.trim().is_empty();
    match op {
        All { of } | Any { of } => {
            of.len() >= 2
                && of
                    .iter()
                    .all(|child| valid_operand(owner, row, child, used))
        }
        Skill { skill, .. } => {
            STANDARD_SKILLS.contains(&skill.as_str()) || crate::skills::is_named_lore(skill)
        }
        Text { parts } => !parts.is_empty() && parts.iter().all(|p| unique(p)),
        Record {
            target,
            title,
            family,
            implicit,
        } => {
            target_ok(target, title)
                && (*implicit || unique(title))
                && target.pack().as_str()
                    == match family {
                        Family::Class => "classes",
                        Family::Feat | Family::SkillFeat => "feats-srd",
                        Family::Heritage => "heritages",
                    }
        }
        Examples { candidates } => {
            matches!(row.require, Some(Examples { .. }))
                && !candidates.is_empty()
                && candidates.iter().all(|c| {
                    target_ok(&c.target, &c.title)
                        && c.target.pack().as_str() == "heritages"
                        && c.ancestry.pack().as_str() == "ancestries"
                        && !c.heading.trim().is_empty()
                        && !c.paragraph.trim().is_empty()
                })
        }
        Named { target, phrase } => owner != target && unique(phrase),
        Alias { phrase, .. } | Spell { phrase, .. } => {
            let key = normalize_title(phrase);
            let spell = matches!(op, Spell { .. });
            (if matches!(op, Alias { at_start: true, .. }) {
                phrase == phrase.trim() && clause_body(&row.clause).starts_with(phrase)
            } else {
                unique(phrase)
            }) && row
                .aliases
                .get(&key)
                .is_some_and(|a| (a.target.pack().as_str() == "spells-srd") == spell)
                && used.insert(key)
        }
        ClassOption {
            target,
            title,
            phrase,
            operand,
            ..
        } => {
            target_ok(target, title)
                && target.pack().as_str() == "classfeatures"
                && unique(phrase)
                && operand.as_ref().is_none_or(|o| unique(o))
        }
        ItemChoice { target, title, .. } => target_ok(target, title),
        SameSkill {
            target,
            title,
            first_clause,
            ..
        } => {
            target_ok(target, title)
                && target.pack().as_str() == "feats-srd"
                && unique(title)
                && matches!(row.require, Some(SameSkill { .. }))
                && !first_clause.trim().is_empty()
                && first_clause != &row.clause
        }
        Font { phrase, .. } | Companion { phrase, .. } => unique(phrase),
        Tradition { .. } | CompanionStage { .. } => true,
    }
}

impl types::admission::Psychic {
    fn valid(&self, owner: &RecordKey) -> bool {
        let (pack, digest) = match self {
            Self::Dedication { description }
            | Self::Development { description, .. }
            | Self::ParallelBreakthrough { description } => ("feats-srd", description),
            Self::ConsciousMind { description } => ("classfeatures", description),
            Self::Mind {
                description,
                roster,
            } => {
                let mut keys = BTreeSet::new();
                let mut names = BTreeSet::new();
                let cantrips = roster.standard.iter().chain([
                    &roster.surface,
                    &roster.deeper,
                    &roster.deepest,
                ]);
                if cantrips.clone().any(|spell| spell.base_rank.is_some())
                    || roster.repertoire.iter().enumerate().any(|(i, spell)| {
                        spell
                            .base_rank
                            .is_some_and(|rank| rank == 0 || usize::from(rank) > i)
                    })
                {
                    return false;
                }
                for spell in cantrips.chain(&roster.repertoire) {
                    if spell.target.pack().as_str() != "spells-srd"
                        || spell.name.is_empty()
                        || spell.name.trim() != spell.name
                        || !keys.insert(&spell.target)
                        || !names.insert(&spell.name)
                    {
                        return false;
                    }
                }
                ("classfeatures", description)
            }
        };
        owner.pack().as_str() == pack
            && digest.len() == 64
            && digest.bytes().all(|c| c.is_ascii_hexdigit())
    }
}

impl types::admission::Selection {
    fn valid(&self, owner: &RecordKey) -> bool {
        use types::admission::Pool::*;
        let pack = match self.pool {
            ImprovedFlexibilitySecond => return false,
            CombatFlexibility | ImprovedFlexibilityFirst => "classfeatures",
            _ => "feats-srd",
        };
        owner.pack().as_str() == pack
            && (1..=20).contains(&self.level)
            && self.description.len() == 64
            && self.description.bytes().all(|c| c.is_ascii_hexdigit())
    }
}

impl types::admission::Capability {
    fn valid(&self, owner: &RecordKey) -> bool {
        use atlas_domain::{CapabilityGuard::*, ClassProficiency::*};
        use types::admission::Capability::*;
        let text = |s: &str| !s.is_empty() && s.trim() == s;
        let pack = if matches!(self, Replacement { .. }) {
            "classfeatures"
        } else {
            "feats-srd"
        };
        if owner.pack().as_str() != pack {
            return false;
        }
        match self {
            Replacement {
                feature,
                with,
                clause,
            } => text(feature) && text(with) && text(clause),
            Weapon {
                weapon,
                category,
                clause,
            } => matches!(category, Simple | Martial) && text(weapon) && text(clause),
            Sense {
                sense,
                clause,
                condition,
            } => {
                text(sense)
                    && text(clause)
                    && match condition {
                        PriorVision { .. } => true,
                        Restriction { text: wording } => text(wording),
                        _ => false,
                    }
            }
            DailyLanguage {
                restriction,
                clause,
            } => text(restriction) && text(clause),
            Speed { floors, .. } => {
                !floors.is_empty()
                    && floors.windows(2).all(|p| p[0].feet < p[1].feet)
                    && floors.iter().all(|f| {
                        f.feet > 0
                            && text(&f.heritage)
                            && text(&f.clause)
                            && f.repeat.as_ref().is_none_or(|r| {
                                text(&r.heritage)
                                    && text(&r.clause)
                                    && r.predicate.iter().all(|s| text(s))
                            })
                    })
            }
        }
    }
}

impl types::admission::Spells {
    fn valid(&self, owner: &RecordKey) -> bool {
        use types::admission::SpellRule::*;
        let (pack, count) = match self.kind {
            DevotionChoice => ("classfeatures", 3..=3),
            PsychicExpansion => ("feats-srd", 0..=0),
            LearnRitual if self.ritual_rule.is_none() => ("feats-srd", 1..=2),
            Devotion | ArcaneSense | LearnRitual => ("feats-srd", 1..=1),
        };
        self.description.len() == 64
            && self.description.bytes().all(|b| b.is_ascii_hexdigit())
            && (1..=20).contains(&self.level)
            && owner.pack().as_str() == pack
            && count.contains(&self.targets.len())
            && (self.kind == LearnRitual
                || (self.ritual_rule.is_none() && self.restriction.is_none()))
            && self
                .restriction
                .as_ref()
                .is_none_or(|s| !s.trim().is_empty())
            && if self.kind == DevotionChoice {
                use atlas_domain::DivineFont;
                self.requires_font.len() == 2
                    && self
                        .requires_font
                        .keys()
                        .all(|key| self.targets.contains(key))
                    && [DivineFont::Heal, DivineFont::Harm]
                        .iter()
                        .all(|font| self.requires_font.values().any(|f| f == font))
            } else {
                self.requires_font.is_empty()
            }
            && self
                .targets
                .iter()
                .all(|k| k.pack().as_str() == "spells-srd")
            && self.targets.iter().collect::<BTreeSet<_>>().len() == self.targets.len()
    }
}
