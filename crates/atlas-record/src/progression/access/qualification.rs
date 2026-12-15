//! Reviewed rules for when a specific route changes a feat's usual prerequisites.
use super::DESCRIPTION;
use crate::{source_content::SourceContentLocator, source_record::SourceBackedRecord};
use atlas_domain::{RecordKey, UnsupportedGrantReason};

pub const LOREMASTER: &str = "feats-srd:lyD6eXl4wc7Pq61q";
const ENIGMA: &str = "classfeatures:4ripp6EfdVpS0d60";
#[derive(Debug, PartialEq, Eq)]
pub enum AuthoredPrerequisiteRule {
    Applies,
    Waived,
    WaiveTraining(String),
    WaiveMuse(&'static str),
}

/// The authored span can contain a qualifier omitted from the stored option label.
pub fn is_muse_requirement(
    expression: &super::super::PrerequisiteExpression,
    clause: &str,
) -> bool {
    let super::super::PrerequisiteExpression::Record {
        evidence: super::super::PrerequisiteEvidence::QualifiedTitle,
        record_key,
        text_range: Some(range),
        ..
    } = expression
    else {
        return false;
    };
    if record_key.pack().as_str() != "classfeatures" {
        return false;
    }
    let Some(fragment) = clause.get(range.start..range.end) else {
        return false;
    };
    let title = super::super::normalize_title(fragment);
    super::super::class_choice::ClassChoice::is_muse_title(&title)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvidenceScope<'a> {
    Grant,
    Rule(&'a str),
    AdditionalListing,
}

impl<'a> EvidenceScope<'a> {
    pub fn grant(field: Option<&'a str>) -> Self {
        field
            .filter(|s| s.starts_with("/system/rules/"))
            .map_or(Self::Grant, Self::Rule)
    }
    pub fn listing(provider: &RecordKey) -> Option<Self> {
        (provider.to_string() == LOREMASTER).then_some(Self::AdditionalListing)
    }
}

pub fn authored_prerequisite_rule(
    record: &SourceBackedRecord,
    target: &RecordKey,
    name: &str,
    scope: EvidenceScope<'_>,
    additional_member: bool,
) -> Option<(AuthoredPrerequisiteRule, SourceContentLocator)> {
    let locator = SourceContentLocator {
        record: record.key().clone(),
        owners: Vec::new(),
        field: DESCRIPTION.into(),
    };
    let text = record.authored_content_at(&locator).value()?;
    // A scoped exception for a journal pool, not a waiver on every grant.
    if scope==EvidenceScope::AdditionalListing && record.key().to_string()==LOREMASTER && additional_member
        && text.contains("You can take feats in the loremaster's additional feats entry even if you don't meet the @UUID[Compendium.pf2e.classfeatures.Item.Enigma]{Enigma Muse} prerequisite.") {
        return Some((AuthoredPrerequisiteRule::WaiveMuse(ENIGMA),locator));
    }
    if target.pack().as_str() != "feats-srd" || name.is_empty() {
        return None;
    }
    let EvidenceScope::Rule(declaration) = scope else {
        return None;
    };
    if !unique_declaration(record, target, name, declaration) {
        return None;
    }
    let html = scraper::Html::parse_fragment(text);
    let mut recognized = None;
    for paragraph in html.select(&scraper::Selector::parse("p").ok()?) {
        let raw = paragraph.text().collect::<String>();
        let Some(rule) = grant_clause(&raw, name) else {
            continue;
        };
        if recognized.as_ref().is_some_and(|prior| prior != &rule) {
            return None;
        }
        recognized = Some(rule);
    }
    recognized.map(|rule| (rule, locator))
}

/// Prose names are scoped to a single literal grant for this record. The
/// declaration has already resolved to the supplied target on this occurrence.
fn unique_declaration(
    record: &SourceBackedRecord,
    target: &RecordKey,
    name: &str,
    field: &str,
) -> bool {
    use crate::source_record::SourceNodeView;
    use atlas_foundry_model::{RuleSource, SourceContext};
    let SourceNodeView::Item(item) = SourceNodeView::from(record.source()) else {
        return false;
    };
    let Some(rules) = item.rules().value() else {
        return false;
    };
    let mut matching = rules.iter().enumerate().filter_map(|(index, rule)| {
        if rule.key.as_value()?.as_str() != "GrantItem" {
            return None;
        }
        let path = format!("/system/rules/{index}/uuid");
        let RuleSource::GrantItem(grant) = rule
            .interpret(SourceContext::new(record.key().to_string(), "grant", &path))
            .ok()?
        else {
            return None;
        };
        let id = grant
            .uuid
            .as_value()?
            .strip_prefix("Compendium.pf2e.feats-srd.Item.")?;
        (id == name || id == target.id().as_str()).then_some(path)
    });
    matching.next().as_deref() == Some(field) && matching.next().is_none()
}

/// Keep references atomic while splitting sentences. Match a whole member of
/// the grammatical grant list, never another mention elsewhere in the rule.
fn grant_clause(text: &str, name: &str) -> Option<AuthoredPrerequisiteRule> {
    let mut plain = String::new();
    let mut rest = text;
    while let Some((before, reference)) = rest.split_once("@UUID[") {
        let (uuid, after) = reference.split_once(']')?;
        plain.push_str(before);
        plain.push_str(
            uuid.strip_prefix("Compendium.pf2e.feats-srd.Item.")
                .unwrap_or("…"),
        );
        rest = if let Some(label) = after.strip_prefix('{') {
            label.split_once('}')?.1
        } else {
            after
        };
    }
    plain.push_str(rest);
    let normalized = plain.replace('’', "'").to_lowercase();
    let name = name.to_lowercase();
    let contains_target = |list: &str| {
        let list = list
            .trim()
            .trim_start_matches("the ")
            .trim_start_matches("skill feats ");
        let list = [
            " skill feat",
            " general feat",
            " general feats",
            " skill feats",
            " feat",
            " feats",
        ]
        .into_iter()
        .find_map(|suffix| list.strip_suffix(suffix))
        .unwrap_or(list);
        list.split([','])
            .flat_map(|group| group.split(" and "))
            .any(|member| member.trim().trim_start_matches("and ") == name)
    };
    let mut result = None;
    for sentence in normalized.split(". ") {
        let sentence = sentence.trim().trim_end_matches('.');
        if let Some(clause) = sentence.strip_prefix("as soon as you meet the prerequisites for ")
            && let Some((targets, then)) = clause.split_once(", ")
            && matches!(
                then,
                "you gain these feats" | "you gain those feats" | "you gain the feat"
            )
            && contains_target(targets)
        {
            return Some(AuthoredPrerequisiteRule::Applies);
        }
        if sentence == "you must meet the prerequisites for these feats as normal"
            && result == Some(true)
        {
            return Some(AuthoredPrerequisiteRule::Applies);
        }
        result = None;
        let sentence = sentence.strip_prefix("additionally, ").unwrap_or(sentence);
        let Some(grant) = sentence
            .strip_prefix("you gain ")
            .or_else(|| sentence.strip_prefix("you also gain "))
        else {
            continue;
        };
        if let Some(targets) = grant.strip_suffix(" without needing to meet its prerequisites")
            && contains_target(targets)
        {
            return Some(AuthoredPrerequisiteRule::Waived);
        }
        if let Some((targets, clause)) = grant
            .split_once(" even if you")
            .map(|(targets, clause)| (targets, clause.trim_start()))
        {
            let targets = targets
                .trim_end_matches(',')
                .trim_end_matches(" as bonus feats")
                .trim_end_matches(" as a bonus feat");
            if !contains_target(targets) {
                continue;
            }
            let clause = clause.split(',').next()?;
            if clause == "would not normally qualify" {
                return Some(AuthoredPrerequisiteRule::Waived);
            }
            if let Some(skill) = clause
                .strip_prefix("aren't trained in ")
                .or_else(|| clause.strip_prefix("'re not trained in "))
                && let Some(super::super::ProficiencySubject::Skill { name }) =
                    super::super::subjects::named_skill(skill)
            {
                return Some(AuthoredPrerequisiteRule::WaiveTraining(name));
            }
            let Some(waiver) = clause
                .strip_prefix("don't meet ")
                .or_else(|| clause.strip_prefix("do not meet "))
            else {
                continue;
            };
            if matches!(
                waiver,
                "the prerequisites"
                    | "its prerequisites"
                    | "the prerequisites for it"
                    | "that feat's prerequisites"
                    | "the skill feat's requirements"
            ) {
                return Some(AuthoredPrerequisiteRule::Waived);
            }
        }
        result = Some(contains_target(grant));
    }
    None
}

pub enum AuthoredBranch {
    Evolution,
    Enhancement,
}

/// Verify that a grant is inside the authored branch, before resolving its
/// reference to an exact passage in the selected generation.
pub fn authored_branch(
    record: &SourceBackedRecord,
    reason: &UnsupportedGrantReason,
    target: &str,
) -> Option<AuthoredBranch> {
    let (heading, branch) = match reason {
        UnsupportedGrantReason::EvolutionBranch => ("Evolution", AuthoredBranch::Evolution),
        UnsupportedGrantReason::EnhancementBranch => ("Enhancement", AuthoredBranch::Enhancement),
        _ => return None,
    };
    let locator = SourceContentLocator {
        record: record.key().clone(),
        owners: Vec::new(),
        field: DESCRIPTION.into(),
    };
    let text = record.authored_content_at(&locator).value()?;
    let html = scraper::Html::parse_fragment(text);
    let prefix = format!("You gain the @UUID[Compendium.pf2e.actionspf2e.Item.{target}]");
    let Ok(blocks) = scraper::Selector::parse("li, p") else {
        return None;
    };
    (html
        .select(&blocks)
        .filter(|block| {
            let raw = block.text().collect::<String>();
            raw.starts_with(heading) && raw.contains(&prefix)
        })
        .count()
        == 1)
        .then_some(branch)
}

/// Intrinsic background training is part of the same background package.
/// A selected branch can also explicitly establish training before awarding
/// the feat. Never use the order of ActiveEffectLike and GrantItem rules.
pub fn training_at_grant(
    record: &SourceBackedRecord,
    field: &str,
    target: &str,
    branch: Option<&str>,
) -> Vec<super::super::FixedSkillGrant> {
    use super::super::{
        FixedSkillGrant, ProficiencyRank, fixed_skill_grants, subjects::named_skill,
    };
    use crate::source_record::{ItemSourceView, SourceNodeView};
    if !matches!(
        SourceNodeView::from(record.source()),
        SourceNodeView::Item(ItemSourceView::BackgroundSource(_))
    ) {
        return vec![];
    }
    if crate::source_record::declares_feature_at(record, field) {
        return fixed_skill_grants(record)
            .into_iter()
            .filter(|grant| grant.field.starts_with("/system/trainedSkills/"))
            .collect();
    }
    let Some(choice) = branch else { return vec![] };
    let locator = SourceContentLocator {
        record: record.key().clone(),
        owners: vec![],
        field: DESCRIPTION.into(),
    };
    let Some(text) = record.authored_content_at(&locator).value() else {
        return vec![];
    };
    let html = scraper::Html::parse_fragment(text);
    let (Ok(label), Ok(paragraphs)) = (
        scraper::Selector::parse("strong"),
        scraper::Selector::parse("p"),
    ) else {
        return vec![];
    };
    let award = format!("You gain the @UUID[Compendium.pf2e.feats-srd.Item.{target}] skill feat.");
    let mut grants = html
        .select(&paragraphs)
        .filter_map(|paragraph| {
            let title = paragraph.select(&label).next()?.text().collect::<String>();
            if !title.eq_ignore_ascii_case(choice) {
                return None;
            }
            let raw = paragraph.text().collect::<String>().replace('’', "'");
            let before = raw.strip_suffix(&award)?.trim_end().strip_suffix('.')?;
            let (preceding, training) = before.rsplit_once("You're trained in the ")?;
            if !preceding.is_empty() && !preceding.ends_with(". ") && !preceding.ends_with(".\" ") {
                return None;
            }
            let (skill, _) = training.split_once(" skill and the ")?;
            Some(FixedSkillGrant {
                field: DESCRIPTION.into(),
                subject: named_skill(skill)?,
                rank: ProficiencyRank::Trained,
            })
        })
        .collect::<Vec<_>>();
    if grants.len() != 1 {
        grants.clear();
    }
    grants
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_clause_applies_only_to_its_own_list() {
        let text = "You gain the @UUID[Compendium.pf2e.feats-srd.Item.Fleet] and @UUID[Compendium.pf2e.feats-srd.Item.Fast Recovery] general feats, even if you don't meet the prerequisites. Additionally, you gain the Fleet Foot feat.";
        assert_eq!(
            grant_clause(text, "Fast Recovery"),
            Some(AuthoredPrerequisiteRule::Waived)
        );
        assert_eq!(
            grant_clause(text, "Fleet"),
            Some(AuthoredPrerequisiteRule::Waived)
        );
        assert_eq!(grant_clause(text, "Fleet Foot"), None);
        assert_eq!(grant_clause(text, "Recovery"), None);
        assert_eq!(
            grant_clause(
                "You gain Quick Squeeze even if you're not trained in Acrobatics.",
                "Quick Squeeze"
            ),
            Some(AuthoredPrerequisiteRule::WaiveTraining("Acrobatics".into()))
        );
        assert_eq!(
            grant_clause(
                "If you are a wizard, you gain Fleet even if you don't meet its prerequisites.",
                "Fleet"
            ),
            None
        );
    }
}
