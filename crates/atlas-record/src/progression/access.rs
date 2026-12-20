//! Exact evidence for selectable progression routes.
mod class_archetype;
mod preparation;
pub mod qualification;
pub mod selectable;
pub use preparation::AccessPreparation;

use super::normalize_title;
use crate::source_content::{
    ContentReferenceKind, ContentReferenceOccurrence, ContentReferenceResolution,
    ContentReferenceTarget, PreparedSourceContent, SourceContentLocator,
};
use crate::source_record::{ItemSourceView, SourceBackedRecord, SourceNodeView};
use atlas_domain::RecordKey;
use atlas_foundry_model::{
    RuleSource, SourcePresence,
    generated::{
        ChoiceSetPackQueryItemType, PredicateStatement,
        SourceFromSchemaChoiceSetSchemaChoices::ChoiceSetPackQuery, StringOrNumber,
    },
};
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const ARCHETYPES_JOURNAL: &str = "journals:vx5FGEG34AxI2dow";
const DESCRIPTION: &str = "/system/description/value";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrerequisiteLevel {
    HalfCharacterLevel { authored_text: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatAccess {
    pub source: SourceContentLocator,
    pub target: RecordKey,
    pub mechanism: AccessMechanism,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AccessMechanism {
    Selectable {
        level: u8,
        pool: selectable::Pool,
        terms: selectable::SelectionTerms,
    },
    ArchetypeFeat {
        level: u8,
        skill: bool,
        evidence: JournalEvidence,
        listing: ListingTerms,
        notes: Vec<String>,
    },
    ClassOption {
        level: u8,
    },
    ClassArchetypeEntry {
        level: u8,
        evidence: JournalEvidence,
        notes: Vec<String>,
    },
    ClassArchetypeDedication {
        level: u8,
        evidence: JournalEvidence,
        notes: Vec<String>,
    },
    MulticlassPool {
        dedication: RecordKey,
        selector_level: u8,
        maximum_feat_level: Option<u8>,
        excluded_traits: Vec<String>,
        effective_level: Option<PrerequisiteLevel>,
        repeatable: bool,
        option_tag: Option<atlas_domain::SelectedClassOption>,
        notes: Vec<String>,
    },
}

impl AccessMechanism {
    pub fn level(&self) -> u8 {
        match self {
            Self::Selectable { level, .. }
            | Self::ArchetypeFeat { level, .. }
            | Self::ClassOption { level }
            | Self::ClassArchetypeEntry { level, .. }
            | Self::ClassArchetypeDedication { level, .. } => *level,
            Self::MulticlassPool { selector_level, .. } => *selector_level,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEvidence {
    pub field: SourceContentLocator,
    pub path: String,
    pub authored_target: String,
}

/// The membership and matching exception are checked together, before grouping citations.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListingTerms {
    pub additional: bool,
    pub exception: Option<qualification::AuthoredPrerequisiteRule>,
    pub uncertain: bool,
    pub exceptions: Vec<String>,
    pub supporting: Vec<JournalEvidence>,
}

pub struct JournalMember {
    pub target: RecordKey,
    pub level: Option<u8>,
    pub evidence: JournalEvidence,
    pub notes: Vec<String>,
    pub additional: bool,
}

pub struct JournalOffers {
    pub field: SourceContentLocator,
    pub members: Vec<JournalMember>,
    pub unavailable: usize,
}

impl JournalOffers {
    /// Accept exact heading/listed embeds and structured Additional Feats rows.
    pub fn read(content: &PreparedSourceContent) -> Result<Self, String> {
        Self::read_field(&content.locator, &content.html, &content.references)
    }

    /// Recognize journal offers using a prepared field and its checked references.
    pub fn read_field(
        locator: &SourceContentLocator,
        html: &str,
        occurrences: &[ContentReferenceOccurrence],
    ) -> Result<Self, String> {
        let html = Html::parse_fragment(html);
        let blocks = Selector::parse("h2, h3, h4, p").map_err(|error| error.to_string())?;
        let references =
            Selector::parse("[data-atlas-reference]").map_err(|error| error.to_string())?;
        let mut result = Self {
            field: locator.clone(),
            members: Vec::new(),
            unavailable: 0,
        };
        for block in html.select(&blocks) {
            let markers = block.select(&references).collect::<Vec<_>>();
            if block.value().name() == "p"
                && let Some((level, condition)) = additional_header(block)
            {
                result.additional(occurrences, block, level, condition);
            } else if let [marker] = markers.as_slice()
                && let Some(reference) = reference(occurrences, *marker)
                && match block.value().name() {
                    "p" => {
                        matches!(reference.kind, ContentReferenceKind::Embed { .. })
                            && block.children().all(|node| {
                                node.id() == marker.id()
                                    || node
                                        .value()
                                        .as_text()
                                        .is_some_and(|text| text.trim().is_empty())
                            })
                    }
                    _ => block.text().collect::<String>().contains("Feat "),
                }
            {
                let level = (block.value().name() != "p")
                    .then(|| block.text().collect::<String>())
                    .and_then(|heading| {
                        heading
                            .rsplit_once("Feat ")
                            .and_then(|(_, level)| level.trim().parse::<u8>().ok())
                    })
                    .filter(|level| (1..=20).contains(level));
                let follows_heading = block.value().name() == "p"
                    && matches!(&reference.resolution, ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key })
                        if result.members.last().is_some_and(|member| !member.additional && member.level.is_some() && &member.target == key));
                let level = if follows_heading {
                    result.members.last().and_then(|member| member.level)
                } else {
                    level
                };
                result.add(reference, level, Vec::new(), false);
            }
        }
        Ok(result)
    }

    fn add(
        &mut self,
        reference: &ContentReferenceOccurrence,
        level: Option<u8>,
        notes: Vec<String>,
        additional: bool,
    ) {
        if let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) =
            &reference.resolution
            && reference.label.item_family.as_deref() == Some("feat")
        {
            self.members.push(JournalMember {
                target: key.clone(),
                level,
                evidence: JournalEvidence {
                    field: self.field.clone(),
                    path: reference.path.clone(),
                    authored_target: reference.authored_target.clone(),
                },
                notes,
                additional,
            });
        } else {
            self.unavailable += 1;
        }
    }

    fn additional(
        &mut self,
        occurrences: &[ContentReferenceOccurrence],
        paragraph: ElementRef<'_>,
        mut level: Option<u8>,
        condition: Option<String>,
    ) {
        let mut member: Option<&ContentReferenceOccurrence> = None;
        let mut suffix = String::new();
        let mut depth = 0usize;
        let mut prefix = String::new();
        let mut submit =
            |member: Option<&ContentReferenceOccurrence>, level, suffix: &mut String| {
                if let Some(member) = member {
                    let note = suffix.trim().trim_end_matches('.').trim();
                    if note.is_empty() || (note.starts_with('(') && note.ends_with(')')) {
                        self.add(
                            member,
                            level,
                            condition
                                .iter()
                                .cloned()
                                .chain((!note.is_empty()).then(|| note.to_owned()))
                                .collect(),
                            true,
                        );
                    } else {
                        self.unavailable += 1;
                    }
                }
                suffix.clear();
            };
        let header = paragraph
            .child_elements()
            .next()
            .map(|element| element.id());
        for node in paragraph.children() {
            if Some(node.id()) == header {
                continue;
            }
            if let Some(element) = ElementRef::wrap(node) {
                let text = element.text().collect::<String>();
                if element.value().name() == "strong" {
                    if depth != 0 {
                        suffix.push_str(&text);
                        continue;
                    }
                    if let Some(next) = ordinal_level(text.trim()) {
                        submit(member.take(), level, &mut suffix);
                        level = Some(next);
                        prefix.clear();
                        continue;
                    }
                }
                if let Some(target) = reference(occurrences, element) {
                    if depth > 0 {
                        suffix.push_str(&text);
                    } else if level.is_some()
                        && prefix.trim().trim_matches(':').is_empty()
                        && member.is_none()
                    {
                        member = Some(target);
                    } else {
                        // Unexpected prose/layout. Do not infer a target or extend a prior level.
                        member = None;
                        prefix.push_str(&text);
                        suffix.clear();
                    }
                    continue;
                }
                if member.is_some() {
                    suffix.push_str(&text);
                } else {
                    prefix.push_str(&text);
                }
            } else if let Some(text) = node.value().as_text() {
                for ch in text.chars() {
                    match ch {
                        '(' => depth += 1,
                        ')' => depth = depth.saturating_sub(1),
                        ',' | ';' if depth == 0 => {
                            submit(member.take(), level, &mut suffix);
                            prefix.clear();
                            continue;
                        }
                        _ => {}
                    }
                    if member.is_some() {
                        suffix.push(ch);
                    } else {
                        prefix.push(ch);
                    }
                }
            }
        }
        if depth == 0 {
            submit(member, level, &mut suffix);
        }
    }
}

fn additional_header(paragraph: ElementRef<'_>) -> Option<(Option<u8>, Option<String>)> {
    let first = paragraph.child_elements().next()?;
    if first.value().name() != "strong" {
        return None;
    }
    let text = first.text().collect::<String>();
    let (label, level) = text.split_once(':')?;
    let label = label.trim();
    let condition = if label.eq_ignore_ascii_case("Additional Feats") {
        None
    } else {
        Some(
            label
                .strip_prefix("Additional Feats (")?
                .strip_suffix(')')?
                .to_owned(),
        )
    };
    let level = level.trim();
    let first_level = if level.is_empty() {
        None
    } else {
        Some(ordinal_level(level)?)
    };
    Some((first_level, condition))
}

fn reference<'a>(
    occurrences: &'a [ContentReferenceOccurrence],
    element: ElementRef<'_>,
) -> Option<&'a ContentReferenceOccurrence> {
    let ordinal = element
        .value()
        .attr("data-atlas-reference")?
        .parse::<usize>()
        .ok()?;
    occurrences
        .iter()
        .find(|reference| reference.visible && reference.ordinal == ordinal)
}

fn ordinal_level(value: &str) -> Option<u8> {
    let value = value.trim_end_matches(':');
    let length = value.bytes().take_while(u8::is_ascii_digit).count();
    let level = value.get(..length)?.parse::<u8>().ok()?;
    ((1..=20).contains(&level) && matches!(value.get(length..)?, "st" | "nd" | "rd" | "th"))
        .then_some(level)
}

struct ClassSelector {
    pub level: u8,
    pub maximum: Option<u8>,
    pub excluded_traits: Vec<String>,
    pub effective: Option<String>,
    pub repeatable: bool,
    pub notes: Vec<String>,
}

// Only a checked trait in the selector's own class can narrow this pool.
// Unknown restrictions must never turn into unrestricted class access.
fn selector_exclusions(notes: &mut Vec<String>, class: &str) -> Option<Vec<String>> {
    let mut excluded = BTreeSet::new();
    for sentence in std::mem::take(notes) {
        let text = normalize_title(sentence.trim_end_matches('.'));
        if let Some(rest) = text
            .strip_prefix("you can't use this feat to gain ")
            .or_else(|| text.strip_prefix("you cannot use this feat to gain "))
        {
            let slug = rest
                .strip_prefix(class)?
                .strip_prefix(" feats with the ")?
                .strip_suffix(" trait")?;
            let definition = atlas_foundry_model::generated::trait_definition(slug)?;
            if !definition.catalogs.contains(&"featTraits") {
                return None;
            }
            excluded.insert(slug.to_owned());
        } else {
            notes.push(sentence);
        }
    }
    Some(excluded.into_iter().collect())
}

impl ClassSelector {
    /// The standard multiclass source templates, scoped by a verified journal owner.
    fn read(
        source: &SourceBackedRecord,
        content: &PreparedSourceContent,
        class: &str,
        level: u8,
        unbound: &mut BTreeSet<RecordKey>,
    ) -> Option<Self> {
        if content.locator.field != DESCRIPTION || !content.locator.owners.is_empty() {
            return None;
        }
        let sentences = content
            .text
            .split_inclusive('.')
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>();
        let (first, rest) = sentences.split_first()?;
        let shape = normalize_title(first.trim_end_matches('.'));
        let basic = format!("you gain a 1st- or 2nd-level {class} feat");
        let advanced = ["one", "a", "an"].map(|article| format!("you gain {article} {class} feat"));
        let (maximum, effective) = if shape == basic || shape == format!("{basic} of your choice") {
            (Some(2), None)
        } else if advanced.contains(&shape) {
            let phrase = rest.first()?;
            let normalized = normalize_title(phrase);
            if !(normalized.contains("prerequisites")
                && normalized.contains(&format!("your {class} level"))
                && (normalized.contains("half your character level")
                    || normalized.contains("half your level")
                    || normalized.contains("half your total level")))
            {
                return None;
            }
            (None, Some((*phrase).to_owned()))
        } else {
            return None;
        };
        let SourceNodeView::Item(item) = SourceNodeView::from(source.source()) else {
            return None;
        };
        let mut notes = rest
            .iter()
            .filter(|text| effective.as_deref() != Some(**text))
            .map(|text| (*text).to_owned())
            .collect::<Vec<_>>();
        let repeatable = notes
            .iter()
            .any(|note| note.to_ascii_lowercase().contains("more than once"));
        use crate::source_record::class_choices::{pending_choice, rules, selected_grant};
        let rules = rules(item)?;
        for choice in rules.iter().filter_map(|rule| match rule {
            RuleSource::ChoiceSet(choice) => Some(choice),
            _ => None,
        }) {
            if !pending_choice(choice) || !selected_grant(&rules, choice.flag.as_value()?) {
                return None;
            }
            let Some(ChoiceSetPackQuery(query)) = choice.choices.as_value() else {
                return None;
            };
            if !matches!(
                &query.item_type,
                SourcePresence::Missing | SourcePresence::Value(ChoiceSetPackQueryItemType::Feat)
            ) || !matches!(&query.pack, SourcePresence::Missing)
                || matches!(&query.slugs_as_values, SourcePresence::Value(true))
            {
                return None;
            }
            let terms = query.filter.as_value()?;
            let tags = terms
                .iter()
                .filter_map(|term| match term {
                    PredicateStatement::String(value) => Some(value.as_str()),
                    _ => None,
                })
                .collect::<BTreeSet<_>>();
            if !tags.contains("item:category:class")
                || !tags.contains(format!("item:trait:{class}").as_str())
            {
                return None;
            }
            let mut checked_maximum = None;
            for term in terms {
                if matches!(term, PredicateStatement::String(value) if value == "item:category:class" || value == &format!("item:trait:{class}"))
                {
                    continue;
                }
                if let PredicateStatement::LessThanEqualTo(bound) = term
                    && let Some((key, StringOrNumber::Number(value))) = bound.lte.as_value()
                    && key == "item:level"
                    && value.as_u64() == Some(2)
                {
                    checked_maximum = Some(2);
                    continue;
                }
                return None;
            }
            if checked_maximum != maximum {
                return None;
            }
        }
        // More conditions in a basic selector (such as Through the Gate) may restrict its pool.
        if notes
            .iter()
            .any(|note| note.starts_with("Your options ") || note.starts_with("You must "))
        {
            return None;
        }
        notes.retain(|note| !note.starts_with("Special ") || !note.contains("more than once"));
        Some(Self {
            level,
            maximum,
            excluded_traits: selector_exclusions(&mut notes, class).or_else(|| {
                unbound.insert(source.key().clone());
                None
            })?,
            effective,
            repeatable,
            notes,
        })
    }
}

pub fn option_permission(
    item: ItemSourceView<'_>,
    content: &PreparedSourceContent,
) -> Option<atlas_domain::SelectedClassOption> {
    use crate::source_record::class_choices::{pending_choice, rules, selected_grant};
    // This prose and the matching named rule explicitly grant access to a muse's feats.
    let text = normalize_title(&content.text);
    if !text.contains("choose a muse as you would if you were a bard. you can take that muse's feats, but you don't gain the starting feat, spell or any other abilities the choice of muse grants.") {
        return None;
    }
    let rules = rules(item)?;
    let mut permissions = rules.iter().filter_map(|rule| {
        let RuleSource::ChoiceSet(choice) = rule else { return None; };
        if !pending_choice(choice) || selected_grant(&rules, choice.flag.as_value()?) {
            return None;
        }
        let ChoiceSetPackQuery(query) = choice.choices.as_value()? else { return None; };
        let [PredicateStatement::String(tag), PredicateStatement::Negation(denied)] = query.filter.as_value()?.as_slice() else {
            return None;
        };
        if tag == "item:tag:bard-muse"
            && matches!(denied.not.as_value(), Some(PredicateStatement::String(value)) if value == "item:tag:class-archetype")
            && query.slugs_as_values.as_value() == Some(&true)
        {
            Some(atlas_domain::SelectedClassOption::BardMuse)
        } else {
            None
        }
    });
    let permission = permissions.next()?;
    permissions.next().is_none().then_some(permission)
}

fn description_locator(record: &SourceBackedRecord) -> SourceContentLocator {
    SourceContentLocator {
        record: record.key().clone(),
        owners: vec![],
        field: DESCRIPTION.into(),
    }
}

pub(super) fn description_text(record: &SourceBackedRecord) -> Option<&str> {
    record
        .authored_content_at(&description_locator(record))
        .value()
}

pub fn description() -> &'static str {
    DESCRIPTION
}

pub(super) fn feat_level(system: &atlas_foundry_model::generated::FeatSystemSource) -> Option<u8> {
    system
        .level
        .as_value()?
        .value
        .as_value()?
        .as_u64()
        .and_then(|value| u8::try_from(value).ok())
}

fn feat_source(source: &SourceBackedRecord) -> Option<&atlas_foundry_model::generated::FeatSource> {
    match SourceNodeView::from(source.source()) {
        SourceNodeView::Item(ItemSourceView::FeatSource(feat)) => Some(feat),
        _ => None,
    }
}

pub fn feat_facts(source: &SourceBackedRecord) -> Option<(u8, bool, bool, bool)> {
    let system = feat_source(source)?.system.as_value()?;
    let level = feat_level(system)?;
    let traits = system.traits.as_value()?.value.as_value()?;
    Some((
        level,
        traits.iter().any(|value| value == "skill"),
        traits.iter().any(|value| value == "dedication"),
        traits.iter().any(|value| value == "multiclass"),
    ))
}

pub fn native_option(source: &SourceBackedRecord) -> Option<(Vec<String>, Vec<String>)> {
    use atlas_foundry_model::generated::FeatSystemSourceCategory::Classfeature;
    let system = feat_source(source)?.system.as_value()?;
    if system.category.as_value() != Some(&Classfeature) {
        return None;
    }
    let traits = system.traits.as_value()?;
    let tags = traits.other_tags.as_value()?;
    if tags.is_empty() || tags.iter().any(|tag| tag == "class-archetype") {
        return None;
    }
    Some((tags.clone(), traits.value.as_value()?.clone()))
}

pub fn class_choice(source: &SourceBackedRecord) -> Option<(String, String)> {
    let SourceNodeView::Item(item) = SourceNodeView::from(source.source()) else {
        return None;
    };
    let (index, tag) = crate::source_record::class_option_selector(item)?;
    Some((format!("/system/rules/{index}/choices/filter"), tag))
}

/// Checks the rule that supplies an exact resolved fixed feat grant.
pub fn grants_fixed_feat(source: &SourceBackedRecord, field: &str, authored_target: &str) -> bool {
    fn check(source: &SourceBackedRecord, field: &str, authored_target: &str) -> Option<bool> {
        use crate::source_record::class_choices::{rules, unconditional};
        let SourceNodeView::Item(item @ ItemSourceView::FeatSource(_)) =
            SourceNodeView::from(source.source())
        else {
            return None;
        };
        let (_, _, dedication, _) = feat_facts(source)?;
        if !dedication
            || !item
                .traits()
                .value()?
                .iter()
                .any(|name| name == "archetype")
        {
            return None;
        }
        let index = field
            .strip_prefix("/system/rules/")?
            .strip_suffix("/uuid")?
            .parse::<usize>()
            .ok()?;
        let rules = rules(item)?;
        let RuleSource::GrantItem(grant) = rules.get(index)? else {
            return None;
        };
        Some(
            grant
                .uuid
                .as_value()
                .is_some_and(|uuid| uuid == authored_target)
                && matches!(grant.alterations, SourcePresence::Missing)
                && matches!(grant.preselect_choices, SourcePresence::Missing)
                && unconditional(
                    &grant.ignored,
                    &grant.predicate,
                    &grant.requires_equipped,
                    &grant.requires_investment,
                ),
        )
    }
    check(source, field, authored_target) == Some(true)
}

pub use super::class_sources::ClassSchedule;

/// A missing level does not invalidate an otherwise verified scheduled grant.
pub fn checked_class_grant_level(
    source: &SourceBackedRecord,
    field: &str,
    authored_target: &str,
) -> Option<Option<u8>> {
    let (uuid, level) = class_schedule_slot(source, field)?;
    (uuid == Some(authored_target)).then_some(level)
}

fn class_schedule_slot<'a>(
    source: &'a SourceBackedRecord,
    field: &str,
) -> Option<(Option<&'a str>, Option<u8>)> {
    let SourceNodeView::Item(ItemSourceView::ClassSource(class)) =
        SourceNodeView::from(source.source())
    else {
        return None;
    };
    let name = field
        .strip_prefix("/system/items/")?
        .strip_suffix("/uuid")?;
    let name = name.replace("~1", "/").replace("~0", "~");
    let items = class.system.as_value()?.items.as_value()?;
    let (_, grant) = items.entries.iter().find(|(key, _)| key.as_str() == name)?;
    let level = grant
        .level
        .as_value()
        .and_then(|level| level.as_u64())
        .and_then(|level| u8::try_from(level).ok());
    Some((grant.uuid.as_value().map(String::as_str), level))
}

#[cfg(test)]
mod selector_tests {
    use super::*;
    #[test]
    fn selector_restrictions_require_a_known_feat_trait_and_the_verified_class() {
        let mut notes = vec![
            "You cannot use this feat to gain bard feats with the flourish trait.".to_owned(),
            "Other context.".to_owned(),
        ];
        assert_eq!(
            selector_exclusions(&mut notes, "bard").unwrap(),
            ["flourish"]
        );
        assert_eq!(notes, ["Other context."]);
        for clause in [
            "bard feats with the inventedtrait trait.",
            "wizard feats with the flourish trait.",
            "bard feats that require a muse.",
        ] {
            let mut notes = vec![format!("You can't use this feat to gain {clause}")];
            assert_eq!(selector_exclusions(&mut notes, "bard"), None);
        }
    }
}
