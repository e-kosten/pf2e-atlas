//! A scheduled pick is a visit to a decision, never a new grant or
//! a generic reverse provider on each of the feats it can contain.
use super::*;
use crate::progression::{
    paths::{
        self, Answers,
        inputs::{self, Question},
    },
    steps,
};
use ClassScheduleKind::{ClassFeat, GeneralFeat, SkillFeat};
use atlas_record::progression::{
    access::AccessMechanism,
    feat_slots::{MENTAL, Role, SkillRule},
};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

const KEY: &str = "slot:";
const EDITS: &str = "slot-v1:";
const MEMBER: &str = "slot-member:";
const GROUP: &str = "feat-group";
const ARCH: &str = "feat-archetype";
const STYLE: &str = "feat-style";
pub(super) const GENERAL_ONLY: &str = "general-only";
pub(super) const POSITIVE: &str = "leads-to";
type Keys = BTreeSet<RecordKey>;

pub(in crate::progression) fn is_key(key: &str) -> bool {
    key.starts_with(KEY)
}

pub(super) fn filter_controls(
    controls: &mut Vec<ProgressionInputView>,
    pool: &PoolKey,
    general_only: bool,
    positive: bool,
) {
    if *pool == PoolKey::General {
        controls.push(toggle_control(GENERAL_ONLY, "General only", general_only));
    }
    controls.push(toggle_control(POSITIVE, "Leads to options", positive));
}

fn toggle_control(id: &str, label: &str, active: bool) -> ProgressionInputView {
    let option = ProgressionInputOptionView {
        key: "yes".into(),
        title: label.into(),
    };
    ProgressionInputView {
        key: id.into(),
        toggle: true,
        groups: false,
        label: option.title.clone(),
        placeholder: String::new(),
        multiple: false,
        total: 1,
        max_selections: None,
        selected: if active { vec![option.clone()] } else { vec![] },
        options: vec![option],
        origin: None,
        next_offset: None,
    }
}
pub(super) fn toggle(change: &ProgressionInputEdit) -> AppServiceResult<bool> {
    match (change.operation, change.value.as_deref()) {
        (ProgressionInputOperation::Set, Some("yes")) => Ok(true),
        (ProgressionInputOperation::Clear, None) => Ok(false),
        _ => Err(invalid()),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Slot {
    class: RecordKey,
    kind: ClassScheduleKind,
    level: u8,
    position: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    via: Option<RecordKey>,
}
impl Slot {
    fn key(&self) -> AppServiceResult<String> {
        encode(KEY, self)
    }
    fn link(&self) -> AppServiceResult<ProgressionLinkView> {
        let key = self.key()?;
        Ok(ProgressionLinkView {
            title: format!("{} · Level {}", self.kind.label(), self.level),
            witness: key.clone(),
            subject: ProgressionSubject::Choice { key },
            role: ProgressionLinkRole::Decision,
            visit_scope: None,
            step: None,
            offer_maximum: Some(self.level),
            option_count: None,
            qualifications: vec![],
            proposition: None,
        })
    }
}

pub(crate) fn scheduled_link(
    class: &RecordKey,
    kind: ClassScheduleKind,
    level: u8,
    position: usize,
) -> AppServiceResult<Option<ProgressionLinkView>> {
    if !matches!(kind, ClassFeat | GeneralFeat | SkillFeat) || !(1..=20).contains(&level) {
        return Ok(None);
    }
    Slot {
        class: class.clone(),
        kind,
        level,
        position,
        via: None,
    }
    .link()
    .map(Some)
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Browse {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    answers: Answers,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    level: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    positive: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    general_only: bool,
}
impl Browse {
    fn matches_level(&self, n: u8) -> bool {
        self.level.as_ref().is_none_or(|s| {
            s.strip_prefix("exact:").map_or_else(
                || s.parse::<u8>().is_ok_and(|max| n <= max),
                |level| level == n.to_string(),
            )
        })
    }
    fn answer(&self, id: &str) -> Option<&str> {
        self.answers.get(id)?.first().map(String::as_str)
    }
    fn scope(&self, key: &str) -> AppServiceResult<Option<String>> {
        if self.answers.is_empty() && self.level.is_none() && !self.positive && !self.general_only {
            return Ok(None);
        }
        encode(EDITS, &(key, self)).map(Some)
    }
    fn parse(key: &str, scope: Option<&str>) -> AppServiceResult<Self> {
        let Some(raw) = scope else {
            return Ok(Self::default());
        };
        if raw.len() > MAX_BYTES {
            return Err(invalid());
        }
        let (bound, browse): (String, Self) =
            serde_json::from_str(raw.strip_prefix(EDITS).ok_or_else(invalid)?)
                .map_err(|_| invalid())?;
        if bound != key || browse.scope(key)?.as_deref() != scope {
            return Err(invalid());
        }
        Ok(browse)
    }
}

struct Selection {
    slot: Slot,
    base: PoolKey,
    pools: PoolCatalog,
    owner: ProgressionSubjectView,
    via: Option<ProgressionSubjectView>,
    rule: Option<SkillRule>,
    domains: BTreeMap<PoolKey, Keys>,
    allowed: BTreeMap<RecordKey, BTreeSet<String>>,
    conditions: BTreeMap<RecordKey, Vec<String>>,
    instructions: Vec<String>,
}

mod access;
pub(in crate::progression) use access::SkillChoice;
mod filters;
use access::node;
pub(in crate::progression) use filters::context;

struct State {
    pool: PoolKey,
    domain: Keys,
    keys: Keys,
    total: usize,
    structural: usize,
    questions: Vec<Question>,
    empty: Option<String>,
}

impl Selection {
    fn source(
        &self,
        browse: &Browse,
        state: &State,
    ) -> AppServiceResult<ProgressionChoiceSourceView> {
        let mut link = self.slot.link()?;
        link.title = format!("{} · {}", self.owner.label, link.title);
        let key = self.slot.key()?;
        link.visit_scope = browse.scope(&key)?;
        let style = browse
            .answer(STYLE)
            .map(RecordKey::parse)
            .transpose()
            .map_err(|_| invalid())?;
        let group = encode(
            "",
            &(&state.pool, browse.answer(GROUP).unwrap_or("ordinary")),
        )?;
        let mut step = steps::scheduled(
            self.slot.via.as_ref().unwrap_or(&self.slot.class),
            &key,
            &group,
            style.as_ref(),
            &state.domain,
        )?;
        step.scheduled = Some(ProgressionScheduledPickView {
            archetype: match &state.pool {
                PoolKey::Archetype(provider) => Some(provider.to_string()),
                _ => None,
            },
        });
        let (provider, via) = match (&self.slot.via, &self.via) {
            (Some(_), Some(entry)) => (entry.clone(), None),
            _ => (self.owner.clone(), self.via.clone()),
        };
        if let Some(via) = &via {
            step.via = Some(ProgressionRecordView {
                title: via.label.clone(),
                level: via.level,
                navigation: via.navigation.clone().ok_or_else(invalid)?,
                identity: via.identity.clone(),
            });
        }
        link.witness = step.offer.clone();
        link.step = Some(step);
        link.option_count = (state.structural > 0).then_some(state.structural);
        Ok(ProgressionChoiceSourceView {
            provider,
            member: None,
            choice: link,
            through: None,
            via,
        })
    }

    fn page(
        &self,
        reader: &ChoiceProjection<'_>,
        browse: &Browse,
        state: &State,
        offset: usize,
        counts: bool,
    ) -> AppServiceResult<ProgressionAccessPageView> {
        let mut visit = Visit::bind(reader, &state.pool, &self.pools, None)?;
        visit.filtered = Some(state.keys.clone());
        if let Some(text) = browse.level.as_deref() {
            if let Some(exact) = text.strip_prefix("exact:") {
                visit.exact = Some(levels::Exact::At(exact.parse().map_err(|_| invalid())?));
            } else {
                visit.maximum = Some(text.parse().map_err(|_| invalid())?);
            }
        }
        let mut page = visit.options(reader, offset, counts)?;
        let link = self.source(browse, state)?.choice;
        page.step = link.step;
        if offset == 0 {
            page.instructions = self.instructions.clone();
            if self.slot.via.is_none() && state.pool == PoolKey::Dedication {
                page.instructions.push("Check the dedication’s prerequisites and any commitment to your current archetype.".into());
            }
            if let PoolKey::Archetype(provider) = &state.pool {
                page.instructions.push(format!(
                    "Through {}. Check its access requirements.",
                    node(reader, provider)?.label
                ));
                if let Some(notes) = self.conditions.get(provider) {
                    page.instructions.extend(notes.iter().cloned());
                }
            }
        }
        for entry in &mut page.entries {
            let key = RecordKey::parse(&entry.navigation.record_key).map_err(|_| invalid())?;
            if let Some(notes) = self.conditions.get(&key) {
                entry.qualifications.extend(notes.iter().cloned());
            }
            if let Some(note) = self
                .match_skill(&key, browse.answer(STYLE))
                .filter(|s| !s.is_empty())
            {
                entry.qualifications.push(note);
            }
            let scope = encode(
                MEMBER,
                &(&link.witness, self.slot.key()?, &link.visit_scope, &key),
            )?;
            entry.member_offer = Some(link.witness.clone());
            entry.actions = vec![ProgressionLinkView {
                role: ProgressionLinkRole::Decision,
                witness: entry.id.clone(),
                proposition: None,
                step: None,
                offer_maximum: None,
                subject: ProgressionSubject::Record {
                    record_key: key.to_string(),
                },
                visit_scope: Some(scope),
                title: entry.title.clone(),
                option_count: entry.option_count,
                qualifications: vec![],
            }];
        }
        Ok(page)
    }
}

// This cache lives for one admitted read. The canonical slot binds the
// schedule, class, kind and position. The browse key binds its filters.
type OriginKey = (String, Option<String>, Option<RecordKey>);
struct PreparedOrigin {
    selection: Selection,
    browse: Browse,
    state: State,
    source: ProgressionChoiceSourceView,
}
#[derive(Default)]
pub(in crate::progression) struct Origins {
    entries: BTreeMap<OriginKey, PreparedOrigin>,
}

impl Origins {
    pub(in crate::progression) fn resolve(
        &mut self,
        reader: &mut ChoiceProjection<'_>,
        owner: &RecordKey,
        raw: &str,
    ) -> AppServiceResult<Option<Box<ProgressionChoiceSourceView>>> {
        let Some(text) = raw.strip_prefix(MEMBER) else {
            return Ok(None);
        };
        if raw.len() > MAX_BYTES {
            return Err(invalid());
        }
        let (witness, key, scope, member): (String, String, Option<String>, RecordKey) =
            serde_json::from_str(text).map_err(|_| invalid())?;
        if &member != owner || encode(MEMBER, &(&witness, &key, &scope, &member))? != raw {
            return Err(invalid());
        }
        let browse = Browse::parse(&key, scope.as_deref())?;
        // Positive-only filtering uses the focused reader's candidate domain.
        let restricted = browse.positive.then(|| owner.clone());
        let entry = self.entries.entry((key, scope, restricted));
        let PreparedOrigin {
            selection,
            browse,
            state,
            source,
        } = match entry {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let selection = Selection::load(reader, &e.key().0)?;
                let state = selection.choices(reader, &browse)?;
                let source = selection.source(&browse, &state)?;
                e.insert(PreparedOrigin {
                    selection,
                    browse,
                    state,
                    source,
                })
            }
        };
        let mut source = source.clone();
        if !state.keys.contains(owner) || source.choice.witness != witness {
            return Err(invalid());
        }
        if let PoolKey::Archetype(provider) = &state.pool {
            let title = node(reader, provider)?.label;
            let levels = selection.pools.pools[&state.pool]
                .offers
                .iter()
                .filter_map(|offer| offer.witnesses.get(owner))
                .flatten()
                .map(|a| a.fact.mechanism.level())
                .filter(|level| browse.matches_level(*level))
                .collect::<BTreeSet<_>>();
            let label = levels
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join(" or ");
            source
                .choice
                .title
                .push_str(&format!(" · {title} · Offered at level {label}"));
            source
                .choice
                .qualifications
                .push(format!("Through {title} at level {label}"));
        }
        reader.skill_choice = selection.skill_choice(owner, browse.answer(STYLE));
        Ok(Some(Box::new(source)))
    }
}

pub(in crate::progression) fn read(
    reader: &ChoiceProjection<'_>,
    request: &ProgressionSubjectRequest,
) -> AppServiceResult<ProgressionSubjectResult> {
    use ProgressionSubjectResult as Result;
    let selection = Selection::load(reader, &request.key)?;
    let mut browse = Browse::parse(&request.key, request.visit_scope.as_deref())?;
    let mut state = selection.choices(reader, &browse)?;
    let source = selection.source(&browse, &state)?;
    let sources = |offset| ProgressionChoiceSourcesView {
        entries: if offset == 0 {
            vec![source.clone()]
        } else {
            vec![]
        },
        next_offset: None,
    };
    Ok(match &request.read {
        ProgressionSubjectRead::ChoiceOverview { .. } => {
            let choice = &source.choice;
            Result::ChoiceOverview {
                node: Box::new(ProgressionSubjectView {
                    related: vec![],
                    subject: choice.subject.clone(),
                    visit_scope: choice.visit_scope.clone(),
                    label: choice.title.clone(),
                    level: None,
                    navigation: None,
                    identity: None,
                    fact: None,
                    facts: vec![],
                    qualifications: vec![],
                    spell_search: None,
                    option_count: Some(state.total).filter(|n| *n > 0),
                }),
                active: Some(Box::new(source.clone())),
                sources: sources(0),
                options: Some(selection.page(reader, &browse, &state, 0, true)?),
            }
        }
        ProgressionSubjectRead::ChoiceOptions { offset } if choices::valid_offset(*offset) => {
            Result::ChoiceOptions {
                offset: *offset,
                page: selection.page(reader, &browse, &state, *offset, true)?,
            }
        }
        ProgressionSubjectRead::ChoiceSources { offset } if choices::valid_offset(*offset) => {
            Result::ChoiceSources {
                offset: *offset,
                page: sources(*offset),
            }
        }
        ProgressionSubjectRead::ChoiceMembers { members } => {
            let keys = choices::selected_members(members, &state.domain)?;
            if !keys.is_subset(&state.keys) {
                browse.level = None;
                browse.positive = false;
                browse.general_only = false;
            }
            state.keys = keys;
            Result::ChoiceMembers {
                members: members.clone(),
                page: selection.page(reader, &browse, &state, 0, true)?,
            }
        }
        _ => return Err(invalid()),
    })
}

/// Class-level navigation does not contribute another offer to the catalog.
pub(in crate::progression) fn schedule(
    reader: &ChoiceProjection<'_>,
    class: &RecordKey,
) -> AppServiceResult<BTreeMap<String, Vec<ProgressionLinkView>>> {
    let mut groups = BTreeMap::new();
    let Some(schedule) = reader.class_schedule(class)?.filter(|s| s.slug.is_some()) else {
        return Ok(groups);
    };
    for (kind, field) in [
        (ClassFeat, schedule.feat_levels),
        (GeneralFeat, schedule.general_levels),
        (SkillFeat, schedule.skill_levels),
    ] {
        let mut links = vec![];
        for (position, level) in field.value.into_iter().flatten().enumerate() {
            if let Some(link) = scheduled_link(class, kind, level, position)? {
                links.push(link);
            }
        }
        if !links.is_empty() {
            groups.insert(format!("{} slots", kind.label()), links);
        }
    }
    Ok(groups)
}

/// The class-archetype entry itself is the evidence for the required pick.
/// Never infer this route from another node on the canvas.
pub(in crate::progression) fn required(
    reader: &ChoiceProjection<'_>,
    entry: &RecordKey,
) -> AppServiceResult<Vec<ProgressionLinkView>> {
    let mut result = vec![];
    if entry.pack().as_str() != "classfeatures" {
        return Ok(result);
    }
    for a in reader.feat_access_from(entry)? {
        let AccessMechanism::ClassArchetypeDedication { level, .. } = a.fact.mechanism else {
            continue;
        };
        for source in reader.feat_access_to(std::slice::from_ref(entry))? {
            if !matches!(
                source.fact.mechanism,
                AccessMechanism::ClassArchetypeEntry { .. }
            ) {
                continue;
            }
            let class = source.fact.source.record;
            let Some(schedule) = reader.class_schedule(&class)?.filter(|s| s.slug.is_some()) else {
                continue;
            };
            for (position, n) in schedule.feat_levels.value.into_iter().flatten().enumerate() {
                if n == level {
                    let mut link = Slot {
                        class: class.clone(),
                        kind: ClassFeat,
                        level,
                        position,
                        via: Some(entry.clone()),
                    }
                    .link()?;
                    // The mandatory pick has exactly one member. Its upstream
                    // link can carry the full step without expanding the catalog.
                    let domain = Keys::from([a.fact.target.clone()]);
                    let group = encode("", &(&PoolKey::Dedication, "ordinary"))?;
                    let mut step = steps::scheduled(entry, &link.witness, &group, None, &domain)?;
                    step.scheduled = Some(ProgressionScheduledPickView { archetype: None });
                    link.witness = step.offer.clone();
                    link.step = Some(step);
                    link.title = format!("Required level {level} class feat");
                    result.push(link);
                }
            }
        }
    }
    Ok(result)
}
