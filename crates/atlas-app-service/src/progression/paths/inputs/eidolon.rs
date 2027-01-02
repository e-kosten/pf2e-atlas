//! The selected eidolon and its nested answer travel with the spell offer.
//! A pool bookmark rechecks them against the same source as a fresh edit.
use super::learning::{TRADITION, answer, tradition_question};
use super::*;
use atlas_domain::{Advancement, SpellListFilter, SpellTradition};
use atlas_record::progression::SpellDependency;

const EIDOLON: &str = "eidolon";

pub(in crate::progression::paths) struct Binding {
    tradition: Option<SpellTradition>,
    fey: bool,
}

impl Binding {
    pub(in crate::progression::paths) fn permits(&self, stage: &Advancement) -> bool {
        let Advancement::Spell(s) = stage else {
            use atlas_domain::Capability;
            return match stage.target() {
                Capability::SpellList { tradition } | Capability::Spellcasting { tradition } => {
                    self.tradition.is_none_or(|selected| selected == tradition)
                }
                _ => true,
            };
        };
        if self
            .tradition
            .zip(s.tradition)
            .is_some_and(|(chosen, actual)| chosen != actual)
        {
            return false;
        }
        if s.tradition == Some(SpellTradition::Primal)
            && let Some(rule) = s.effect.pick()
        {
            // The dedication omits the initial eidolon ability. A fey
            // archetype can always use ordinary primal picks and may add
            // fey options if Initial Eidolon Ability supplies the benefit.
            return if rule.filter == SpellListFilter::FeyGift {
                self.fey
            } else {
                !self.fey || s.archetype.is_some()
            };
        }
        true
    }
}
fn choices<'a>(
    reader: &'a ChoiceProjection<'_>,
    source: &RecordKey,
) -> Option<&'a [SpellTradition]> {
    if let Some(SpellDependency::TraditionChoice(options)) =
        reader.catalog.spell_dependencies(source).find(|d| {
            matches!(
                d,
                atlas_record::progression::SpellDependency::TraditionChoice(_)
            )
        })
    {
        Some(options)
    } else {
        None
    }
}
pub(super) fn questions(
    reader: &ChoiceProjection<'_>,
    answers: &Answers,
    out: &mut Vec<Question>,
) -> AppServiceResult<()> {
    let sources = reader
        .catalog
        .members
        .iter()
        .filter(|(_, m)| m.families.contains(&BuildChoice::Eidolon))
        .map(|(k, _)| k.clone())
        .collect::<BTreeSet<_>>();
    if sources.is_empty() {
        return Ok(());
    }
    let mut source = Question::new(EIDOLON, "Eidolon", 1);
    source.records(reader, &sources)?;
    out.push(source);
    if let Some(key) = answer(answers, EIDOLON).and_then(|s| RecordKey::parse(s).ok())
        && sources.contains(&key)
        && let Some(options) = choices(reader, &key)
    {
        let mut nested = tradition_question(TRADITION, "Your eidolon’s tradition", options, None);
        nested.bound_to = Some(key.to_string());
        out.push(nested);
    }
    Ok(())
}
pub(in crate::progression::paths) fn binding(
    reader: &ChoiceProjection<'_>,
    answers: &Answers,
) -> Option<Binding> {
    let source = RecordKey::parse(answer(answers, EIDOLON)?).ok()?;
    let candidate = reader.catalog.members.get(&source)?;
    if !candidate.families.contains(&BuildChoice::Eidolon) {
        return None;
    }
    let tradition = if let Some(options) = choices(reader, &source) {
        match answer(answers, TRADITION) {
            Some(value) => Some(*options.iter().find(|t| t.as_str() == value)?),
            None => None,
        }
    } else {
        if answers.contains_key(TRADITION) {
            return None;
        }
        use SpellTradition::*;
        [Arcane, Divine, Occult, Primal]
            .into_iter()
            .find(|t| candidate.tradition.as_deref() == Some(t.as_str()))
    };
    Some(Binding {
        tradition,
        fey: reader.catalog.spells.get(&source).is_some_and(|s| s.fey),
    })
}

pub(in crate::progression::paths) fn consumed(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
    answers: &Answers,
) -> Answers {
    if !reader
        .catalog
        .spell_dependencies(owner)
        .any(|d| matches!(d, SpellDependency::Eidolon))
    {
        return Answers::new();
    }
    answers
        .iter()
        .filter(|(k, _)| matches!(k.as_str(), EIDOLON | TRADITION))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// A selected tradition can be followed from the eidolon to the acquisition
/// schedule that consumes it. This is a reference, never an additional grant.
pub(in crate::progression) fn casting_link(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
) -> AppServiceResult<Option<ProgressionLinkView>> {
    if !reader
        .catalog
        .members
        .get(owner)
        .is_some_and(|m| m.families.contains(&BuildChoice::Eidolon))
    {
        return Ok(None);
    }
    let Some(key) = reader.catalog.spells.iter().find_map(|(key, s)| {
        (s.casting == Some(atlas_domain::ClassTraditionSource::Eidolon)).then_some(key)
    }) else {
        return Ok(None);
    };
    let Some(record) = record_summaries(reader, [key])?.remove(key) else {
        return Ok(None);
    };
    let mut answers = Answers::from([(EIDOLON.into(), BTreeSet::from([owner.to_string()]))]);
    if let Some(selected) = reader.answers.get(TRADITION) {
        answers.insert(TRADITION.into(), selected.clone());
    }
    let path = Path {
        target: ProgressionSubject::Record {
            record_key: key.to_string(),
        },
        base: None,
        origin: None,
        trace: Answers::new(),
        answers,
    };
    Ok(Some(ProgressionLinkView {
        visit_scope: path.encode()?,
        subject: path.target,
        role: ProgressionLinkRole::Reference,
        title: record_title(&record),
        witness: format!("casting:{owner}:{key}"),
        proposition: None,
        step: None,
        offer_maximum: None,
        option_count: None,
        qualifications: vec![],
    }))
}
