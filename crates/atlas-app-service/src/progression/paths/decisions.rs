//! Carry only earlier answers read by the current decision. A provider may
//! offer both a new deity and a cause conditional on an existing deity.
use super::*;
use atlas_search::{BuildCatalog, BuildRoute};

pub(in crate::progression) fn compatible_cause(
    catalog: &BuildCatalog,
    provider: &RecordKey,
    deity: &RecordKey,
    member: &RecordKey,
) -> bool {
    if !catalog
        .from_provider(provider)
        .any(|r| r.decision.mode == Terms::Champion && r.candidates.contains(deity))
    {
        return false;
    }
    let Some(faith) = catalog.members.get(deity).and_then(|m| m.faith.as_ref()) else {
        return false;
    };
    match catalog
        .members
        .get(member)
        .and_then(|m| m.sanctity.as_deref())
    {
        Some("holy") => faith.holy,
        Some("unholy") => faith.unholy,
        _ => true,
    }
}

pub(in crate::progression) fn forward_decision(
    reader: &ChoiceProjection<'_>,
    route: &BuildRoute,
    link: &mut ProgressionLinkView,
) -> AppServiceResult<()> {
    let answers = forward::choice_inputs(route, &reader.answers);
    if !answers.is_empty() {
        let mut path = Path::parse(&link.subject, link.visit_scope.as_deref())?;
        path.answers = answers;
        link.visit_scope = path.encode()?;
    }
    Ok(())
}

/// A dependent choice is one next destination alongside other options.
/// When it is the only decision, show its available members directly.
pub(in crate::progression) struct Continuation {
    scope: ChoiceScope,
    pub count: usize,
}
impl Continuation {
    pub(in crate::progression) fn link(
        &self,
        catalog: &BuildCatalog,
        counts: bool,
    ) -> AppServiceResult<ProgressionLinkView> {
        let mut link = choices::link(&self.scope, None, counts.then_some(self.count))?;
        link.step = Some(
            self.scope
                .step(catalog, self.scope.active(catalog)?, &Answers::new())?,
        );
        link.qualifications = vec![if self.scope.choice == BuildChoice::Deity {
            "Only the deity’s cleric spells are available. Alternate domains and non-deity sources need confirmation.".into()
        } else {
            "Your sanctification determines which causes you can choose.".into()
        }];
        Ok(link)
    }
}

pub(in crate::progression) fn continuation(
    catalog: &BuildCatalog,
    source: &BuildRoute,
    member: &RecordKey,
) -> Option<Continuation> {
    let choice = match (source.decision.choice, source.decision.mode) {
        (Some(BuildChoice::Deity), Terms::Champion) => BuildChoice::Cause,
        (Some(BuildChoice::Mystery), Terms::SpellSource) => BuildChoice::Deity,
        _ => return None,
    };
    let scope = ChoiceScope {
        route: None,
        provider: Some(source.provider.clone()),
        member: None,
        prior: Some(member.clone()),
        choice,
        fact: None,
    };
    let active = scope.active(catalog).ok()?;
    let count = scope.candidates(catalog, active).len();
    Some(Continuation { scope, count })
}
