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

#[derive(Default)]
pub struct GrantTraining {
    pub skills: Vec<super::super::FixedSkillGrant>,
    pub passage: Option<SourceContentLocator>,
}

/// The caller supplies the checked declaration for this exact occurrence at
/// grant time. A prompt branch and the award it contains are one piece of
/// evidence. Two neighboring rules in Foundry establish no such ordering.
pub fn training_at_grant(
    record: &SourceBackedRecord,
    field: &str,
    target: &RecordKey,
    name: &str,
    condition: Option<&atlas_domain::GrantExpression>,
) -> GrantTraining {
    use super::super::{FixedSkillGrant, fixed_skill_grants};
    use crate::source_record::{ItemSourceView, SourceNodeView};
    use atlas_domain::{GrantExpression, GrantOption, ProficiencyRank};
    if crate::source_record::declares_feature_at(record, field) {
        if matches!(
            SourceNodeView::from(record.source()),
            SourceNodeView::Item(ItemSourceView::BackgroundSource(_))
        ) {
            return GrantTraining {
                skills: fixed_skill_grants(record)
                    .into_iter()
                    .filter(|grant| grant.field.starts_with("/system/trainedSkills/"))
                    .collect(),
                passage: None,
            };
        }
        return GrantTraining::default();
    }
    if target.pack().as_str() != "feats-srd"
        || name.is_empty()
        || !unique_declaration(record, target, name, field)
    {
        return GrantTraining::default();
    }
    let branch = match condition {
        Some(GrantExpression::Choice {
            value,
            parent: None,
            ..
        }) => Some(value.as_str()),
        None
        | Some(GrantExpression::Option {
            family: GrantOption::Class,
            producer: None,
            ..
        }) => None,
        _ => return GrantTraining::default(),
    };
    let locator = SourceContentLocator {
        record: record.key().clone(),
        owners: vec![],
        field: DESCRIPTION.into(),
    };
    let Some(subject) = record
        .authored_content_at(&locator)
        .value()
        .and_then(|text| linked_training(text, name, branch))
    else {
        return GrantTraining::default();
    };
    GrantTraining {
        skills: vec![FixedSkillGrant {
            field: locator.field.clone(),
            subject,
            rank: ProficiencyRank::Trained,
        }],
        passage: Some(locator),
    }
}

fn linked_training(
    text: &str,
    name: &str,
    branch: Option<&str>,
) -> Option<atlas_domain::ProficiencySubject> {
    use super::super::subjects::named_skill;
    let html = scraper::Html::parse_fragment(text);
    let paragraphs = scraper::Selector::parse("p").ok()?;
    let label = scraper::Selector::parse("strong").ok()?;
    let award = format!("@UUID[Compendium.pf2e.feats-srd.Item.{name}]");
    let mut candidates = html.select(&paragraphs).filter_map(|paragraph| {
        let raw = paragraph.text().collect::<String>().replace('’', "'");
        let (before, after) = raw.split_once(&award)?;
        if after.contains(&award)
            || ![" skill feat.", " general feat."]
                .iter()
                .any(|end| after.starts_with(end))
        {
            return None;
        }
        let skill = if let Some(choice) = branch {
            let mut headings = paragraph.select(&label);
            let title = headings.next()?.text().collect::<String>();
            if headings.next().is_some()
                || !title.eq_ignore_ascii_case(choice)
                || !raw.starts_with(&format!("{title}: "))
            {
                return None;
            }
            let before = before
                .strip_suffix("You gain the ")?
                .trim_end()
                .strip_suffix('.')?;
            let training = sentence_tail(before, "You're trained in the ")?;
            let (skill, lore) = training.split_once(" skill and the ")?;
            let lore = lore.strip_suffix(" Lore skill")?;
            if lore.is_empty() || lore.contains('.') {
                return None;
            }
            skill
        } else {
            if paragraph.select(&label).next().is_some() {
                return None;
            }
            sentence_tail(
                before.strip_suffix(" and gain the ")?,
                "You are trained in ",
            )?
        };
        named_skill(skill)
    });
    let skill = candidates.next()?;
    candidates.next().is_none().then_some(skill)
}

fn sentence_tail<'a>(text: &'a str, start: &str) -> Option<&'a str> {
    let (prefix, tail) = text.rsplit_once(start)?;
    (prefix.is_empty() || prefix.ends_with(". ") || prefix.ends_with(".\" ")).then_some(tail)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linked_training_requires_the_same_sentence_or_the_selected_branch() {
        use atlas_domain::ProficiencySubject;
        let skill = Some(ProficiencySubject::Skill {
            name: "Society".into(),
        });
        let link = "@UUID[Compendium.pf2e.feats-srd.Item.Example]";
        let direct =
            |prefix: &str| format!("<p>{prefix} and gain the {link} skill feat. Other text.</p>");
        let yes = direct("You are trained in Society");
        assert_eq!(linked_training(&yes, "Example", None), skill);
        assert_eq!(
            linked_training(&yes.replace("skill feat", "general feat"), "Example", None),
            skill
        );
        let branch = format!(
            "<p><strong>House</strong>: Your choice. You're trained in the Society skill and the Town Lore skill. You gain the {link} skill feat.(choose a terrain).</p>"
        );
        assert_eq!(linked_training(&branch, "Example", Some("house")), skill);
        assert!(linked_training(&branch, "Example", Some("other")).is_none());
        let siblings = branch.replace(
            "Your choice.",
            "Your choice.<br><strong>Other</strong>: Different branch.",
        );
        assert!(linked_training(&siblings, "Example", Some("house")).is_none());
        assert!(linked_training(&branch, "Example", None).is_none());
        assert!(linked_training(&yes, "Different", None).is_none());
        assert!(linked_training(&yes.replace(link, "Example"), "Example", None).is_none());
        assert!(linked_training(&yes.repeat(2), "Example", None).is_none());
        for prefix in [
            "If you have a feat, You are trained in Society",
            "You may be trained in Society",
            "You are trained in Society or Nature",
            "At 6th level, you are trained in Society",
            "You are trained in Society. You rest",
        ] {
            assert!(
                linked_training(&direct(prefix), "Example", None).is_none(),
                "{prefix}"
            );
        }
    }

    #[test]
    fn training_must_bind_to_one_grant_declaration() {
        use atlas_foundry_model::{SourceContext, admit_document_source};
        use serde_json::json;
        let target = RecordKey::parse("feats-srd:exampletarget001").unwrap();
        let rule = json!({"key":"GrantItem","uuid":"Compendium.pf2e.feats-srd.Item.Example"});
        for count in [1, 2] {
            let body = json!({"_id":"exampleprovider1","name":"Feature","type":"feat","system":{
                "category":"classfeature",
                "description":{"value":"<p>You are trained in Society and gain the @UUID[Compendium.pf2e.feats-srd.Item.Example] skill feat.</p>"},
                "rules": vec![rule.clone();count]
            }});
            let source = admit_document_source(
                "Item",
                SourceContext::new("classfeatures", "training", "$"),
                &serde_json::to_vec(&body).unwrap(),
            )
            .unwrap();
            let record = SourceBackedRecord::new("classfeatures", source.model.unwrap()).unwrap();
            let result =
                training_at_grant(&record, "/system/rules/0/uuid", &target, "Example", None);
            assert_eq!(result.skills.len(), usize::from(count == 1));
            assert_eq!(
                result.passage.map(|l| l.record),
                (count == 1).then(|| record.key().clone())
            );
            assert!(
                training_at_grant(&record, "/system/rules/3/uuid", &target, "Example", None)
                    .skills
                    .is_empty()
            );
        }
    }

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
