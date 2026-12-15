//! Reviewed rules for when a specific route changes a feat's usual prerequisites.
use super::DESCRIPTION;
use crate::{source_content::SourceContentLocator, source_record::SourceBackedRecord};
use atlas_domain::{RecordKey, UnsupportedGrantReason};

use super::super::{FixedSkillGrant, ProficiencyRank, ProficiencySubject, subjects::named_skill};
use crate::source_content::{
    ContentReferenceOccurrence, ContentReferenceResolution, ContentReferenceTarget,
};

#[derive(Debug, PartialEq, Eq)]
pub enum AuthoredPrerequisiteRule {
    Applies,
    Waived,
    Waive(Clause),
    CountsAs(RecordKey),
    AlternativeSkill {
        original: String,
        alternative: String,
        class: &'static str,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Clause {
    Trained(String),
    Muse(RecordKey),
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

/// An archetype modifies its own listings, optionally limited to a single target
/// or its verified additional-feats section. The marker labels are never keys.
pub struct ListingRule {
    pub rule: AuthoredPrerequisiteRule,
    scope: ListingScope,
    pub occurrence: Option<String>,
}

enum ListingScope {
    Additional(SourceContentLocator),
    Exact(RecordKey),
    Archetype,
}

impl ListingRule {
    pub fn matches(
        &self,
        target: &RecordKey,
        journal: &SourceContentLocator,
        additional: bool,
    ) -> bool {
        match &self.scope {
            ListingScope::Additional(field) => additional && field == journal,
            ListingScope::Exact(key) => key == target,
            ListingScope::Archetype => true,
        }
    }

    pub fn required_journal(&self) -> Option<&SourceContentLocator> {
        match &self.scope {
            ListingScope::Additional(field) => Some(field),
            ListingScope::Exact(_) | ListingScope::Archetype => None,
        }
    }
}

pub fn listing_rules(html: &str, references: &[ContentReferenceOccurrence]) -> Vec<ListingRule> {
    let document = scraper::Html::parse_fragment(html);
    let Ok(selector) = scraper::Selector::parse("p") else {
        return vec![];
    };
    let mut rules = Vec::new();
    for paragraph in document.select(&selector) {
        // Preserve the position of each checked reference through sentence splitting.
        let mut text = String::new();
        let mut links = Vec::new();
        for node in paragraph.children() {
            if let Some(value) = node.value().as_text() {
                text.push_str(value);
            } else if let Some(element) = scraper::ElementRef::wrap(node) {
                if element.value().attr("data-atlas-reference").is_some() {
                    links.push(super::reference(references, element));
                    text.push('\u{fffc}');
                } else {
                    text.push_str(&element.text().collect::<String>());
                }
            }
        }
        if text.matches('\u{fffc}').count() != links.len() {
            continue;
        }
        let mut offset = 0;
        for sentence in text.replace('’', "'").split(". ") {
            let sentence = sentence.trim().trim_end_matches('.');
            let count = sentence.matches('\u{fffc}').count();
            let current = links.get(offset..offset + count);
            offset += count;
            if let Some(rule) =
                current.and_then(|slice| listing_sentence(sentence, slice, references))
            {
                rules.push(rule);
            }
        }
    }
    rules
}

fn listing_sentence(
    text: &str,
    links: &[Option<&ContentReferenceOccurrence>],
    references: &[ContentReferenceOccurrence],
) -> Option<ListingRule> {
    use AuthoredPrerequisiteRule as Rule;
    let resolved = |i: usize, pack: &str| {
        let link = links.get(i).copied().flatten()?;
        let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) =
            &link.resolution
        else {
            return None;
        };
        (key.pack().as_str() == pack).then_some((key.clone(), link.path.clone()))
    };
    if text == "This feat counts as \u{fffc} for the prerequisites of \u{fffc}" {
        let (premise, _) = resolved(0, "feats-srd")?;
        let (target, path) = resolved(1, "feats-srd")?;
        return (premise != target).then_some(ListingRule {
            scope: ListingScope::Exact(target),
            rule: Rule::CountsAs(premise),
            occurrence: Some(path),
        });
    }
    if let Some(name) = text
        .strip_prefix("You can take feats in the ")
        .and_then(|rest| {
            rest.strip_suffix(
                "'s additional feats entry even if you don't meet the \u{fffc} prerequisite",
            )
        })
        && !name.is_empty()
        && !name.contains('\u{fffc}')
    {
        let (muse, path) = resolved(0, "classfeatures")?;
        let mut pages = references.iter().filter_map(|r| {
            if !r.visible || !r.label.target_name.as_deref()?.eq_ignore_ascii_case(name) {
                return None;
            }
            let ContentReferenceResolution::Resolved(ContentReferenceTarget::OwnedNode {
                key,
                owners,
            }) = &r.resolution
            else {
                return None;
            };
            (key.to_string() == super::ARCHETYPES_JOURNAL && owners.len() == 1).then(|| {
                SourceContentLocator {
                    record: key.clone(),
                    owners: owners.clone(),
                    field: "/text/content".into(),
                }
            })
        });
        let page = pages.next()?;
        if pages.any(|other| other != page) {
            return None;
        }
        return Some(ListingRule {
            scope: ListingScope::Additional(page),
            rule: Rule::Waive(Clause::Muse(muse)),
            occurrence: Some(path),
        });
    }
    let (guard, skills) = text
        .strip_prefix("If you are a ")
        .or_else(|| text.strip_prefix("If you are an "))?
        .split_once(", you can use ")?;
    let class = super::super::class_sources::CLASSES
        .iter()
        .find(|class| class.slug == guard)?
        .slug;
    let (alternative, original) = skills
        .strip_suffix(" for all prerequisites and functions of feats from this archetype")?
        .split_once(" instead of ")?;
    let (
        ProficiencySubject::Skill { name: original },
        ProficiencySubject::Skill { name: alternative },
    ) = (named_skill(original)?, named_skill(alternative)?)
    else {
        return None;
    };
    (original != alternative).then_some(ListingRule {
        scope: ListingScope::Archetype,
        rule: Rule::AlternativeSkill {
            class,
            original,
            alternative,
        },
        occurrence: None,
    })
}

pub fn grant_rule(
    record: &SourceBackedRecord,
    target: &RecordKey,
    name: &str,
    declaration: &str,
    condition: Option<&atlas_domain::GrantExpression>,
) -> Option<(AuthoredPrerequisiteRule, SourceContentLocator)> {
    if target.pack().as_str() != "feats-srd"
        || name.is_empty()
        || !unique_declaration(record, Some(target), name, declaration)
    {
        return None;
    }
    let locator = SourceContentLocator {
        record: record.key().clone(),
        owners: Vec::new(),
        field: DESCRIPTION.into(),
    };
    let text = record.authored_content_at(&locator).value()?;
    let html = scraper::Html::parse_fragment(text);
    let mut recognized = None;
    for paragraph in html.select(&scraper::Selector::parse("p").ok()?) {
        let raw = paragraph.text().collect::<String>();
        let Some(rule) = grant_clause(at_grant_level(&raw, condition), name) else {
            continue;
        };
        if recognized.as_ref().is_some_and(|prior| prior != &rule) {
            return None;
        }
        recognized = Some(rule);
    }
    recognized.map(|rule| (rule, locator))
}

fn at_grant_level<'a>(text: &'a str, condition: Option<&atlas_domain::GrantExpression>) -> &'a str {
    use atlas_domain::{GrantComparison, GrantExpression};
    let Some(GrantExpression::Level {
        level,
        comparison: GrantComparison::AtLeast | GrantComparison::Exact,
    }) = condition
    else {
        return text;
    };
    let suffix = match level % 100 {
        11..=13 => "th",
        _ => match level % 10 {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        },
    };
    text.strip_prefix(&format!("At {level}{suffix} level, "))
        .unwrap_or(text)
}

pub(crate) enum WrittenSelection {
    Literal(String),
    ChosenLore,
}

/// Require the qualifier on the unique linked grant itself. A nearby
/// mention of a skill or terrain is insufficient.
pub(crate) fn written_selection(
    record: &SourceBackedRecord,
    uuid: &str,
    field: &str,
) -> Option<WrittenSelection> {
    let name = uuid.strip_prefix("Compendium.pf2e.feats-srd.Item.")?;
    if !unique_declaration(record, None, name, field) {
        return None;
    }
    let locator = SourceContentLocator {
        record: record.key().clone(),
        owners: Vec::new(),
        field: DESCRIPTION.into(),
    };
    let html = scraper::Html::parse_fragment(record.authored_content_at(&locator).value()?);
    let link = format!("@UUID[Compendium.pf2e.feats-srd.Item.{name}]");
    let selector = scraper::Selector::parse("p, li").ok()?;
    let mut lines = html
        .select(&selector)
        .map(|block| block.text().collect::<String>())
        .filter(|line| line.contains(&link));
    let line = lines.next()?;
    if lines.next().is_some() {
        return None;
    }
    let (before, after) = line.split_once(&link)?;
    if after.contains(&link) || !before.rsplit(". ").next()?.contains("You gain ") {
        return None;
    }
    if after.starts_with(" feat for the chosen Lore.") {
        return Some(WrittenSelection::ChosenLore);
    }
    let value = if let Some(tail) = after.strip_prefix(&format!("{{{name} (")) {
        tail.split_once(")}")?.0
    } else if let Some(tail) = after.strip_prefix(" general feat and must select ") {
        tail.split_once(" as the feat's chosen ")?.0
    } else {
        let (scope, rest) = after.split_once(", and you must choose ")?;
        if !scope.starts_with(" feat") || scope.contains(['.', ';', '@', '!', '?']) {
            return None;
        }
        rest.split_once(" as your chosen ")?.0
    };
    Some(WrittenSelection::Literal(value.to_owned()))
}

/// Prose names are scoped to a single literal grant for this record. The
/// declaration has already resolved to the supplied target on this occurrence.
fn unique_declaration(
    record: &SourceBackedRecord,
    target: Option<&RecordKey>,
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
        (id == name || target.is_some_and(|key| id == key.id().as_str())).then_some(path)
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
                return Some(AuthoredPrerequisiteRule::Waive(Clause::Trained(name)));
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
    pub skills: Vec<FixedSkillGrant>,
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
    use atlas_domain::{GrantExpression, GrantOption};
    if target.pack().as_str() != "feats-srd"
        || name.is_empty()
        || !unique_declaration(record, Some(target), name, field)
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
    fn level_waiver_requires_a_matching_declaration() {
        let text = "At 11th level, you gain the Example general feat, even if you don't meet the prerequisites.";
        let read = |level| {
            grant_clause(
                at_grant_level(
                    text,
                    Some(&atlas_domain::GrantExpression::Level {
                        level,
                        comparison: atlas_domain::GrantComparison::AtLeast,
                    }),
                ),
                "Example",
            )
        };
        assert_eq!(read(11), Some(AuthoredPrerequisiteRule::Waived));
        assert_eq!(read(1), None);
    }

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
            Some(AuthoredPrerequisiteRule::Waive(Clause::Trained(
                "Acrobatics".into()
            )))
        );
        assert_eq!(
            grant_clause(
                "If you are a wizard, you gain Fleet even if you don't meet its prerequisites.",
                "Fleet"
            ),
            None
        );
    }

    #[test]
    fn listing_scope_requires_exact_resolved_references() {
        use crate::source_content::{ContentReferenceKind, ContentReferenceLabel};
        let premise = RecordKey::parse("feats-srd:examplepremise01").unwrap();
        let target = RecordKey::parse("feats-srd:exampletarget001").unwrap();
        let reference = |ordinal, key| ContentReferenceOccurrence {
            ordinal,
            path: format!("/{ordinal}"),
            kind: ContentReferenceKind::Uuid,
            authored_target: "ignored".into(),
            resolution: ContentReferenceResolution::Resolved(ContentReferenceTarget::Record {
                key,
            }),
            visible: true,
            audiences: vec![],
            label: ContentReferenceLabel {
                explicit: true,
                block: String::new(),
                target_name: None,
                item_family: None,
            },
        };
        let mut links = [reference(0, premise.clone()), reference(1, target.clone())];
        let html = r#"<p>This feat counts as <span data-atlas-reference="0">Renamed</span> for the prerequisites of <span data-atlas-reference="1">Another name</span>.</p>"#;
        let journal = SourceContentLocator {
            record: RecordKey::parse(super::super::ARCHETYPES_JOURNAL).unwrap(),
            owners: vec![atlas_domain::OwnedContentLocator {
                collection: "pages".into(),
                identity: atlas_domain::OwnedContentIdentity::Stable("test".into()),
            }],
            field: "/text/content".into(),
        };
        let rules = listing_rules(html, &links);
        assert_eq!(rules.len(), 1);
        assert_eq!(
            rules[0].rule,
            AuthoredPrerequisiteRule::CountsAs(premise.clone())
        );
        assert!(rules[0].matches(&target, &journal, false));
        assert!(!rules[0].matches(&premise, &journal, true));
        links[1].resolution = ContentReferenceResolution::Unresolved;
        assert!(listing_rules(html, &links).is_empty());
        let extra = r#"<p>You can take feats in the example's additional feats entry even if you don't meet the <span data-atlas-reference="0">Other caption</span> prerequisite.</p>"#;
        links[0] = reference(
            0,
            RecordKey::parse("classfeatures:examplemuse00001").unwrap(),
        );
        links[1].resolution =
            ContentReferenceResolution::Resolved(ContentReferenceTarget::OwnedNode {
                key: journal.record.clone(),
                owners: journal.owners.clone(),
            });
        links[1].label.target_name = Some("Example".into());
        let rules = listing_rules(extra, &links);
        assert!(rules[0].matches(&target, &journal, true));
        assert!(!rules[0].matches(&target, &journal, false));
        let mut other = journal;
        other.owners.clear();
        assert!(!rules[0].matches(&target, &other, true));
        assert!(listing_rules(&extra.replace("example's", "another's"), &links).is_empty());
    }

    #[test]
    fn guard_has_to_identify_a_class_and_two_distinct_skills() {
        let text = "<p>Another sentence. If you are a ranger, you can use Survival instead of Crafting for all prerequisites and functions of feats from this archetype.</p>";
        let rules = listing_rules(text, &[]);
        assert_eq!(
            rules[0].rule,
            AuthoredPrerequisiteRule::AlternativeSkill {
                original: "Crafting".into(),
                alternative: "Survival".into(),
                class: "ranger"
            }
        );
        for invalid in [
            text.replace("ranger", "hero"),
            text.replace("Survival", "Crafting"),
            text.replace("Crafting", "unknown"),
            text.replace("this archetype", "another archetype"),
        ] {
            assert!(listing_rules(&invalid, &[]).is_empty());
        }
    }
}
