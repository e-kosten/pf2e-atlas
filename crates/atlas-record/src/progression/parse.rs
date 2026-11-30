mod build_conditions;
mod casting;
mod qualified_companions;
mod qualified_proficiency;
mod skill_groups;

use super::{
    Attribute, ClassChoice, PrerequisiteEvidence, PrerequisiteExpression as Expression,
    ProficiencyRank, ProficiencySubject, ProgressionIndex, Qualification, TextRange,
    is_prerequisite_family, is_standalone_casting_operand, normalize_title,
};
use crate::source_content::{
    ContentReferenceKind, ContentReferenceOccurrence, ContentReferenceResolution,
    ContentReferenceTarget,
};
use crate::source_record::{ActorSave, ClassProficiency};
use atlas_domain::{CompanionCapability, RecordKey};
use std::collections::BTreeSet;

pub(super) struct ClauseParser<'a> {
    pub source: &'a str,
    pub visible: &'a str,
    pub references: &'a [ContentReferenceOccurrence],
    pub owner: &'a RecordKey,
    pub owner_archetype: Option<&'a str>,
    pub owner_class_traits: &'a [String],
    pub index: &'a ProgressionIndex,
}

#[derive(Clone, Copy)]
struct Fragment<'a> {
    text: &'a str,
    start: usize,
}

impl<'a> Fragment<'a> {
    fn sub(self, start: usize, end: usize) -> Self {
        let untrimmed = &self.text[start..end];
        Self {
            text: untrimmed.trim(),
            start: self.start + start + untrimmed.len() - untrimmed.trim_start().len(),
        }
    }

    fn range(self) -> TextRange {
        TextRange {
            start: self.start,
            end: self.start + self.text.len(),
        }
    }

    fn unresolved(self) -> Expression {
        Expression::Unresolved {
            text: self.text.to_owned(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operator {
    And,
    Or,
}

impl Operator {
    fn group(self, children: Vec<Expression>) -> Expression {
        match self {
            Self::And => Expression::AllOf { children },
            Self::Or => Expression::AnyOf { children },
        }
    }
}

impl ClauseParser<'_> {
    pub(super) fn parse(&self) -> Expression {
        let source = Fragment {
            text: self.source.trim_start(),
            start: self.source.len() - self.source.trim_start().len(),
        };
        let fragment = source.sub(0, source.text.trim_end_matches(['.', ' ']).len());
        // Complete written conditions reserve their meaning ahead of bare-title
        // lookup. Explicit references and reviewed mappings keep priority.
        if !looks_like_reference(fragment.text)
            && !self.has_reviewed_mapping(fragment)
            && !self.source.contains('<')
            && self.source.len() <= 1024
            && let Some(expression) = self
                .build_condition(fragment)
                .or_else(|| self.qualified_casting(fragment))
                .or_else(|| self.qualified_proficiency(fragment))
                .or_else(|| self.qualified_companion(fragment))
        {
            return expression;
        }
        if let Some(atom) = self.atom(fragment) {
            return atom;
        }

        // Markup other than a supported Foundry reference is presented through
        // the audience-filtered content path, without making links from markup.
        if self.source.contains('<') || self.source.len() > 1024 {
            return self.unresolved();
        }

        let group = split_group(fragment);
        if let Some(expression) = self.grouped_skill_clause(fragment, group.as_ref()) {
            return expression;
        }
        if let Some((operator, parts)) = &group
            && let Some(expression) = self.group(*operator, parts)
        {
            if matches!(&expression, Expression::AnyOf { children } if standalone_casting_alternative(children))
                && let Some(casting) = self.casting(fragment, group.as_ref())
            {
                return casting;
            }
            return expression;
        }
        if fragment
            .text
            .contains(['>', '@', '[', ']', '{', '}', '(', ')', ';'])
        {
            return self.unresolved();
        }
        self.class_choice(fragment, group.as_ref())
            .or_else(|| self.extended_rank(fragment, group.as_ref()))
            .or_else(|| self.casting(fragment, group.as_ref()))
            .unwrap_or_else(|| self.unresolved())
    }

    fn group(&self, operator: Operator, parts: &[Fragment<'_>]) -> Option<Expression> {
        if let Some(children) = shared_rank(operator, parts).or_else(|| shared_attribute(parts)) {
            return Some(operator.group(children));
        }
        if operator == Operator::Or
            && self.owner_archetype == Some("shared-archetype-feats")
            && parts.last().is_some_and(|part| dedication_title(part.text))
            && parts.iter().any(|part| !dedication_title(part.text))
        {
            return Some(
                parts
                    .iter()
                    .map(|part| self.shared_dedication(*part))
                    .collect::<Option<Vec<_>>>()
                    .map(|children| operator.group(children))
                    .unwrap_or_else(|| self.unresolved()),
            );
        }
        let children: Vec<_> = parts
            .iter()
            .map(|part| self.atom(*part).unwrap_or_else(|| part.unresolved()))
            .collect();
        let known_count = children
            .iter()
            .filter(|child| !matches!(child, Expression::Unresolved { .. }))
            .count();
        // An unmatched operand can carry a shared qualifier, as in
        // "Medium or Small size". Only preserve partial parsing for a known
        // boundary between a complete threshold and an independent predicate.
        if known_count == children.len()
            || (operator == Operator::Or && standalone_casting_alternative(&children))
        {
            Some(operator.group(children))
        } else {
            None
        }
    }

    fn class_choice(
        &self,
        fragment: Fragment<'_>,
        group: Option<&(Operator, Vec<Fragment<'_>>)>,
    ) -> Option<Expression> {
        if self.owner_class_traits.is_empty() {
            return None;
        }
        let title = normalize_title(fragment.text);
        let choice = ClassChoice::for_requirement(&title, self.owner_class_traits)?;
        if self.index.mappings.contains_key(&title) {
            return None;
        }
        let mut seen = BTreeSet::new();
        let mut resolve = |part: Fragment<'_>, has_qualifier| {
            let (bare, qualified) = choice.required_names(part.text, has_qualifier)?;
            if self.index.mappings.contains_key(&qualified)
                || (!has_qualifier && self.index.mappings.contains_key(&bare))
            {
                return None;
            }
            let candidate = self.index.resolve_class_choice(&bare, &qualified, choice)?;
            if &candidate.key == self.owner || !seen.insert(&candidate.key) {
                return None;
            }
            if let Some(selector) = choice.necromancer_selector() {
                return Some(Expression::BuildCondition {
                    condition: super::BuildCondition::Selection(
                        super::SelectionRequirement::NecromancerOption {
                            selector,
                            option: super::ConditionReference {
                                record_key: candidate.key.clone(),
                                name_range: build_conditions::name_fragment(part, &bare)?.range(),
                            },
                        },
                    ),
                    label: part.text.to_owned(),
                });
            }
            Some(Expression::Record {
                record_key: candidate.key.clone(),
                label: if group.is_some() {
                    candidate.name.clone()
                } else {
                    part.text.to_owned()
                },
                evidence: PrerequisiteEvidence::QualifiedTitle,
                text_range: Some(part.range()),
            })
        };
        match group {
            Some((Operator::Or, parts)) if choice.shared_alternatives => parts
                .iter()
                .enumerate()
                .map(|(index, part)| resolve(*part, index + 1 == parts.len()))
                .collect::<Option<Vec<_>>>()
                .map(|children| Operator::Or.group(children)),
            None if !fragment.text.contains(',')
                && !title
                    .split_whitespace()
                    .any(|word| matches!(word, "and" | "or")) =>
            {
                resolve(fragment, true)
            }
            _ => None,
        }
    }

    fn extended_rank(
        &self,
        fragment: Fragment<'_>,
        group: Option<&(Operator, Vec<Fragment<'_>>)>,
    ) -> Option<Expression> {
        // A reviewed phrase reserves its exact meaning even if its target cannot be admitted.
        if self.has_reviewed_mapping(fragment) {
            return None;
        }
        let Some((operator, parts)) = group else {
            return extended_rank_atom(fragment.text).or_else(|| {
                let (rank, skill) = rank_prefix(fragment.text)?;
                let skill = normalize_title(skill);
                let skill = skill.strip_prefix("at ").unwrap_or(&skill);
                Some(rank_requirement(rank, core_skill_subject(skill)?))
            });
        };
        if parts.iter().any(|part| self.has_reviewed_mapping(*part)) {
            return None;
        }
        extended_shared_rank(*operator, parts)
            .or_else(|| {
                let mut added_rank = false;
                let children = parts
                    .iter()
                    .map(|part| {
                        self.atom(*part).or_else(|| {
                            let rank = extended_rank_atom(part.text)?;
                            added_rank = true;
                            Some(rank)
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                added_rank.then_some(children)
            })
            .map(|children| operator.group(children))
    }

    fn has_reviewed_mapping(&self, fragment: Fragment<'_>) -> bool {
        self.index
            .mappings
            .contains_key(&normalize_title(fragment.text))
    }

    fn unresolved(&self) -> Expression {
        // The canonical visible text is retained for unsupported markup too.
        Expression::Unresolved {
            text: self.visible.trim().to_owned(),
        }
    }

    fn atom(&self, fragment: Fragment<'_>) -> Option<Expression> {
        if looks_like_reference(fragment.text) {
            return self.authored_reference(fragment.text);
        }
        if fragment.text.is_empty()
            || fragment
                .text
                .contains(['<', '>', '@', '[', ']', '{', '}', ';'])
        {
            return None;
        }

        if let Some((rank, subject)) = proficiency_parts(fragment.text)
            && let Some(subject) = proficiency_subject(subject)
        {
            return Some(Expression::Proficiency {
                subject,
                minimum: rank,
            });
        }
        if let Some(attribute) = attribute_minimum(fragment.text) {
            return Some(attribute);
        }
        if !self.has_reviewed_mapping(fragment) {
            if let Some((minimum, subject)) = proficiency_parts(fragment.text)
                && let Some(group) = skill_groups::skill_group(subject)
            {
                return Some(rank_requirement(
                    minimum,
                    ProficiencySubject::SkillGroup { group },
                ));
            }
            if let Some(capability) = companion_capability(fragment.text, self.owner) {
                return Some(Expression::Companion {
                    capability,
                    label: fragment.text.to_owned(),
                });
            }
            if let Some((target, target_id)) = self.companion_chain(fragment) {
                let candidate = self
                    .index
                    .candidates
                    .get(&normalize_title(target))?
                    .iter()
                    .find(|candidate| {
                        candidate.family == "feat"
                            && candidate.key.pack().as_str() == "feats-srd"
                            && candidate.key.id().as_str() == target_id
                    })?;
                return Some(Expression::Record {
                    record_key: candidate.key.clone(),
                    label: fragment.text.to_owned(),
                    evidence: PrerequisiteEvidence::QualifiedTitle,
                    text_range: Some(fragment.range()),
                });
            }
        }
        self.named_reference(fragment)
    }

    fn companion_chain(&self, fragment: Fragment<'_>) -> Option<(&'static str, &'static str)> {
        if self.owner.pack().as_str() != "feats-srd" {
            return None;
        }
        // The same three titles also appear as capabilities and in other archetype chains.
        let (authored, target, target_id) = match self.owner.id().as_str() {
            "3r5rg0BCqSh5RBNS" => (
                "Incredible Companion",
                "Incredible Companion (Druid)",
                "qgW8uHJXJGl3DKBS",
            ),
            "Fai5VMyrtOrYC5JL" => (
                "Incredible Companion",
                "Incredible Companion (Ranger)",
                "U52NMdeSNbjSSRHE",
            ),
            "U52NMdeSNbjSSRHE" => (
                "Mature Animal Companion",
                "Mature Animal Companion (Ranger)",
                "tpkJXDpSuGznfzGJ",
            ),
            "qgW8uHJXJGl3DKBS" => (
                "Mature Animal Companion",
                "Mature Animal Companion (Druid)",
                "yozSCfdLFHVBbTxj",
            ),
            "tpkJXDpSuGznfzGJ" => (
                "Animal Companion",
                "Animal Companion (Ranger)",
                "1JnERVwnPtX620f2",
            ),
            "yozSCfdLFHVBbTxj" => ("Animal Companion", "Animal Companion", "f2Pl5dWEL9ZvEyI1"),
            "lGB1C4r2EtqDY9oy" => (
                "Spirit Familiar",
                "Spirit Familiar (Animist)",
                "8VvRnIQI2x9bmlmQ",
            ),
            _ => return None,
        };
        (normalize_title(fragment.text) == normalize_title(authored)).then_some((target, target_id))
    }

    fn authored_reference(&self, text: &str) -> Option<Expression> {
        let (target, label) = reference_token(text)?;
        let mut matching = self.references.iter().filter(|reference| {
            reference.visible
                && matches!(
                    reference.kind,
                    ContentReferenceKind::Uuid | ContentReferenceKind::Compendium
                )
                && reference.authored_target == target
        });
        let reference = matching.next()?;
        if matching.next().is_some()
            || !reference
                .label
                .item_family
                .as_deref()
                .is_some_and(is_prerequisite_family)
        {
            return None;
        }
        let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) =
            &reference.resolution
        else {
            return None;
        };
        if key == self.owner {
            return None;
        }
        Some(Expression::Record {
            record_key: key.clone(),
            label: label
                .or(reference.label.target_name.as_deref())
                .unwrap_or(self.visible)
                .to_owned(),
            evidence: PrerequisiteEvidence::AuthoredReference,
            text_range: None,
        })
    }

    fn named_reference(&self, fragment: Fragment<'_>) -> Option<Expression> {
        let normalized = normalize_title(fragment.text);
        if let Some(key) = self.index.mappings.get(&normalized) {
            // The reviewed key resolves only while the admitted target still has
            // this title and is a valid prerequisite record.
            let candidate = self
                .index
                .candidates
                .get(&normalized)?
                .iter()
                .find(|candidate| {
                    &candidate.key == key
                        && if key.pack().as_str() == "actionspf2e" {
                            candidate.family == "action"
                        } else {
                            is_prerequisite_family(candidate.family)
                        }
                })?;
            return (&candidate.key != self.owner).then(|| Expression::Record {
                record_key: candidate.key.clone(),
                label: fragment.text.to_owned(),
                evidence: PrerequisiteEvidence::ReviewedMapping,
                text_range: Some(fragment.range()),
            });
        }
        if ambiguous_record_title(&normalized) {
            return None;
        }
        if let Some(candidate) = self
            .index
            .resolve(fragment.text, Qualification::Unqualified)
            && &candidate.key != self.owner
        {
            return Some(Expression::Record {
                record_key: candidate.key.clone(),
                label: fragment.text.to_owned(),
                evidence: if candidate.dedication
                    && self.owner_archetype.is_some()
                    && self.owner_archetype == candidate.archetype.as_deref()
                {
                    PrerequisiteEvidence::SameArchetypeDedication
                } else {
                    PrerequisiteEvidence::ExactTitle
                },
                text_range: Some(fragment.range()),
            });
        }

        for (suffix, qualification) in [
            (" class feature", Qualification::ClassFeature),
            (" heritage", Qualification::Family("heritage")),
            (" feat", Qualification::Family("feat")),
        ] {
            let Some(title) = normalized.strip_suffix(suffix) else {
                continue;
            };
            if ambiguous_record_title(title) {
                return None;
            }
            let candidate = self.index.resolve(title, qualification)?;
            if &candidate.key == self.owner {
                return None;
            }
            return Some(Expression::Record {
                record_key: candidate.key.clone(),
                label: fragment.text.to_owned(),
                evidence: PrerequisiteEvidence::QualifiedTitle,
                text_range: Some(fragment.range()),
            });
        }
        None
    }

    fn shared_dedication(&self, fragment: Fragment<'_>) -> Option<Expression> {
        let title = normalize_title(fragment.text);
        let written = title.ends_with(" dedication");
        let title = if written {
            title
        } else {
            title + " dedication"
        };
        let candidate = self.index.resolve(&title, Qualification::Family("feat"))?;
        (candidate.dedication && &candidate.key != self.owner).then(|| Expression::Record {
            record_key: candidate.key.clone(),
            label: fragment.text.to_owned(),
            evidence: if written {
                PrerequisiteEvidence::ExactTitle
            } else {
                PrerequisiteEvidence::QualifiedTitle
            },
            text_range: Some(fragment.range()),
        })
    }
}

fn dedication_title(text: &str) -> bool {
    normalize_title(text).ends_with(" dedication")
}

fn companion_capability(text: &str, owner: &RecordKey) -> Option<CompanionCapability> {
    use CompanionCapability::*;
    match normalize_title(text).as_str() {
        "a familiar" | "you have a familiar" => Some(Familiar),
        "an animal companion" => Some(AnimalCompanion),
        "a construct companion" => Some(ConstructCompanion),
        bare if owner.pack().as_str() == "feats-srd" => match (bare, owner.id().as_str()) {
            ("familiar", "GkPbsX5RZWyI0qFj" | "espST21gwaZQFxpw" | "rAbfuZ1mc3lUYH41") => {
                Some(Familiar)
            }
            ("animal companion", "mXNwdRSM9kZrT2Um" | "rAbfuZ1mc3lUYH41") => Some(AnimalCompanion),
            ("construct companion", "XHy9inDi3oGZNd43" | "cTR67ZKDD1EKntXw") => {
                Some(ConstructCompanion)
            }
            _ => None,
        },
        _ => None,
    }
}

fn ambiguous_record_title(normalized: &str) -> bool {
    // A family suffix still leaves these capability or variant references ambiguous.
    matches!(normalized, "animal companion" | "familiar" | "scurry!")
}

fn looks_like_reference(text: &str) -> bool {
    text.starts_with("@UUID[") || text.starts_with("@Compendium[")
}

fn reference_token(text: &str) -> Option<(&str, Option<&str>)> {
    let after = text
        .strip_prefix("@UUID[")
        .or_else(|| text.strip_prefix("@Compendium["))?;
    let (target, label) = after.split_once(']')?;
    let label = if label.is_empty() {
        None
    } else {
        Some(label.strip_prefix('{')?.strip_suffix('}')?)
    };
    if target.is_empty() || label.is_some_and(|value| value.contains(['{', '}', '<', '>'])) {
        return None;
    }
    Some((target, label))
}

fn strip_either(text: &str) -> &str {
    if text
        .get(..7)
        .is_some_and(|word| word.eq_ignore_ascii_case("either "))
    {
        text[7..].trim_start()
    } else {
        text
    }
}

fn standalone_casting_alternative(children: &[Expression]) -> bool {
    let ([
        Expression::AttributeMinimum { .. },
        Expression::Unresolved { text },
    ]
    | [
        Expression::Unresolved { text },
        Expression::AttributeMinimum { .. },
    ]) = children
    else {
        return false;
    };
    is_standalone_casting_operand(text)
}

fn split_group(fragment: Fragment<'_>) -> Option<(Operator, Vec<Fragment<'_>>)> {
    let text = fragment.text;
    let mut operator = None;
    let mut parts = Vec::new();
    let mut offset = 0;
    let mut chars = text.char_indices().peekable();
    let mut inside = None;
    let mut previous_comma = false;
    while let Some((index, character)) = chars.next() {
        if let Some(close) = inside {
            if character == close {
                inside = None;
            }
            continue;
        }
        match character {
            '[' => inside = Some(']'),
            '{' => inside = Some('}'),
            '(' | ')' | ';' => return None,
            ',' => {
                parts.push(fragment.sub(offset, index));
                offset = index + character.len_utf8();
                previous_comma = true;
            }
            _ if character.is_whitespace() => {
                let after = &text[index + character.len_utf8()..];
                let word = after.split_whitespace().next()?;
                let current = if word.eq_ignore_ascii_case("and") {
                    Operator::And
                } else if word.eq_ignore_ascii_case("or") {
                    Operator::Or
                } else {
                    continue;
                };
                if operator.is_some_and(|previous| previous != current) {
                    return None;
                }
                operator = Some(current);
                let word_start = text.len() - after.trim_start().len();
                if !previous_comma || !text[offset..index].trim().is_empty() {
                    parts.push(fragment.sub(offset, index));
                }
                offset = word_start + word.len();
                while chars.peek().is_some_and(|(position, _)| *position < offset) {
                    chars.next();
                }
                previous_comma = false;
            }
            _ => {}
        }
    }
    if inside.is_some() {
        return None;
    }
    parts.push(fragment.sub(offset, text.len()));
    let operator = operator?;
    let first = parts.first_mut()?;
    if operator == Operator::Or && strip_either(first.text) != first.text {
        *first = first.sub(7, first.text.len());
    }
    let valid = (2..=12).contains(&parts.len()) && parts.iter().all(|part| !part.text.is_empty());
    valid.then_some((operator, parts))
}

fn shared_rank(operator: Operator, parts: &[Fragment<'_>]) -> Option<Vec<Expression>> {
    let (rank, subject) = proficiency_parts(parts.first()?.text)?;
    let subject = if operator == Operator::Or {
        strip_either(subject)
    } else {
        subject
    };
    std::iter::once(subject)
        .chain(parts.iter().skip(1).map(|part| part.text))
        .map(proficiency_subject)
        .map(|subject| {
            Some(Expression::Proficiency {
                subject: subject?,
                minimum: rank,
            })
        })
        .collect()
}

fn proficiency_parts(text: &str) -> Option<(ProficiencyRank, &str)> {
    let (rank, tail) = rank_prefix(text)?;
    let (qualifier, subject) = tail.split_once(char::is_whitespace)?;
    if !qualifier.eq_ignore_ascii_case("in") {
        return None;
    }
    Some((rank, subject.trim()))
}

fn rank_prefix(text: &str) -> Option<(ProficiencyRank, &str)> {
    let (rank, tail) = text.split_once(char::is_whitespace)?;
    let rank = match rank.to_ascii_lowercase().as_str() {
        "trained" => ProficiencyRank::Trained,
        "expert" => ProficiencyRank::Expert,
        "master" => ProficiencyRank::Master,
        "legendary" => ProficiencyRank::Legendary,
        _ => return None,
    };
    Some((rank, tail.trim_start()))
}

fn core_skill_subject(value: &str) -> Option<ProficiencySubject> {
    const SKILLS: &[&str] = &[
        "Acrobatics",
        "Arcana",
        "Athletics",
        "Crafting",
        "Deception",
        "Diplomacy",
        "Intimidation",
        "Medicine",
        "Nature",
        "Occultism",
        "Performance",
        "Religion",
        "Society",
        "Stealth",
        "Survival",
        "Thievery",
    ];
    let name = SKILLS
        .iter()
        .find(|name| name.eq_ignore_ascii_case(value))?;
    Some(ProficiencySubject::Skill {
        name: (*name).to_owned(),
    })
}

fn proficiency_subject(value: &str) -> Option<ProficiencySubject> {
    if let Some(subject) = core_skill_subject(value) {
        return Some(subject);
    }
    if value.eq_ignore_ascii_case("perception") {
        return Some(ProficiencySubject::Perception);
    }
    // A specific Lore subject uses a named qualifier, as opposed to a choice of
    // Lore or a proficiency requirement qualified by further prose.
    let subject = value.strip_suffix(" Lore")?;
    if !subject.is_empty()
        && subject.split_whitespace().count() <= 4
        && subject.split_whitespace().all(|word| {
            word.chars().next().is_some_and(char::is_uppercase)
                && word
                    .chars()
                    .all(|c| c.is_alphabetic() || matches!(c, '\'' | '’' | '-'))
        })
        && !matches!(subject, "Any" | "Specific" | "One" | "Your" | "A")
    {
        return Some(ProficiencySubject::Lore {
            name: value.to_owned(),
        });
    }
    None
}

fn rank_requirement(minimum: ProficiencyRank, subject: ProficiencySubject) -> Expression {
    Expression::Proficiency { subject, minimum }
}

fn extended_rank_atom(text: &str) -> Option<Expression> {
    let (rank, subject) = proficiency_parts(text)?;
    Some(rank_requirement(
        rank,
        category_subject(&normalize_title(subject))?,
    ))
}

fn extended_shared_rank(operator: Operator, parts: &[Fragment<'_>]) -> Option<Vec<Expression>> {
    let (rank, first) = proficiency_parts(parts.first()?.text)?;
    let first = if operator == Operator::Or {
        strip_either(first)
    } else {
        first
    };
    let remaining = || parts.iter().skip(1).map(|part| part.text);
    let normalized_first = normalize_title(first);
    if let Some(first) = normalized_first.strip_prefix("one of ") {
        if operator != Operator::Or {
            return None;
        }
        return std::iter::once(first)
            .chain(remaining())
            .map(|name| Some(rank_requirement(rank, core_skill_subject(name)?)))
            .collect();
    }

    let last = normalize_title(parts.last()?.text);
    // A written armor suffix can qualify bare armor grades in this same list.
    if operator == Operator::Or && last.ends_with(" armor") {
        let armor = std::iter::once(first)
            .chain(remaining())
            .map(|subject| armor_category(&normalize_title(subject)))
            .map(|category| {
                Some(rank_requirement(
                    rank,
                    ProficiencySubject::ClassCategory {
                        category: category?,
                    },
                ))
            })
            .collect::<Option<Vec<_>>>();
        if armor.is_some() {
            return armor;
        }
    }
    std::iter::once(first)
        .chain(remaining())
        .map(|subject| {
            Some(rank_requirement(
                rank,
                category_subject(&normalize_title(subject))
                    .or_else(|| proficiency_subject(subject))?,
            ))
        })
        .collect()
}

fn armor_category(text: &str) -> Option<ClassProficiency> {
    Some(match text.strip_suffix(" armor").unwrap_or(text) {
        "light" => ClassProficiency::Light,
        "medium" => ClassProficiency::Medium,
        "heavy" => ClassProficiency::Heavy,
        _ => return None,
    })
}

fn category_subject(subject: &str) -> Option<ProficiencySubject> {
    let save = subject
        .strip_suffix(" saves")
        .or_else(|| subject.strip_suffix(" save"))
        .unwrap_or(subject);
    match save {
        "fortitude" => {
            return Some(ProficiencySubject::SavingThrow {
                save: ActorSave::Fortitude,
            });
        }
        "reflex" => {
            return Some(ProficiencySubject::SavingThrow {
                save: ActorSave::Reflex,
            });
        }
        "will" => {
            return Some(ProficiencySubject::SavingThrow {
                save: ActorSave::Will,
            });
        }
        _ => {}
    }
    let category = match subject {
        "simple weapons" => ClassProficiency::Simple,
        "martial weapons" | "all martial weapons" => ClassProficiency::Martial,
        "unarmed attacks" => ClassProficiency::Unarmed,
        "unarmored defense" => ClassProficiency::Unarmored,
        "martial firearms" => return Some(ProficiencySubject::MartialFirearms),
        "light armor" | "medium armor" | "heavy armor" => armor_category(subject)?,
        _ => return None,
    };
    Some(ProficiencySubject::ClassCategory { category })
}

fn shared_attribute(parts: &[Fragment<'_>]) -> Option<Vec<Expression>> {
    let (last, leading) = parts.split_last()?;
    let last = attribute_minimum(last.text)?;
    let Expression::AttributeMinimum { minimum, .. } = last else {
        return None;
    };
    let mut requirements = leading
        .iter()
        .map(|part| {
            Some(Expression::AttributeMinimum {
                attribute: attribute_name(part.text)?,
                minimum,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    requirements.push(last);
    Some(requirements)
}

fn attribute_minimum(text: &str) -> Option<Expression> {
    let (name, raw) = text.split_once(char::is_whitespace)?;
    let modifier = raw.trim().strip_prefix('+')?;
    if modifier.is_empty() || !modifier.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(Expression::AttributeMinimum {
        attribute: attribute_name(name)?,
        minimum: modifier.parse().ok()?,
    })
}

fn attribute_name(name: &str) -> Option<Attribute> {
    Some(match name.to_ascii_lowercase().as_str() {
        "strength" | "str" => Attribute::Strength,
        "dexterity" | "dex" => Attribute::Dexterity,
        "constitution" | "con" => Attribute::Constitution,
        "intelligence" | "int" => Attribute::Intelligence,
        "wisdom" | "wis" => Attribute::Wisdom,
        "charisma" | "cha" => Attribute::Charisma,
        _ => return None,
    })
}
