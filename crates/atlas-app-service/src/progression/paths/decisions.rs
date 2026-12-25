//! Carry only earlier answers read by the current decision. A provider may
//! offer both a new deity and a cause conditional on an existing deity.
use super::*;
use atlas_search::{BuildCatalog, BuildRoute};
use inputs::FAITH;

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
    scope: &ChoiceScope,
    link: &mut ProgressionLinkView,
) -> AppServiceResult<()> {
    let answers = forward::decision(route, &reader.answers);
    if !answers.is_empty() {
        let mut path = Path::parse(&link.subject, link.visit_scope.as_deref())?;
        path.answers = answers;
        link.visit_scope = path.encode()?;
    } else if scope.choice == BuildChoice::Cause
        && let Some(deity) = reader.answers.get(FAITH).and_then(|v| v.first())
        && deity != "none"
    {
        let mut selected = scope.clone();
        selected.prior = Some(RecordKey::parse(deity).map_err(|_| invalid())?);
        link.visit_scope = Some(selected.encode()?);
    } else if let Some((key, _, _)) = inputs::previous(scope.choice, route.decision.mode)
        && let Some(values) = reader.answers.get(key)
    {
        let mut path = Path::parse(&link.subject, link.visit_scope.as_deref())?;
        path.answers.insert(key.into(), values.clone());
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
        counts: bool,
    ) -> AppServiceResult<ProgressionLinkView> {
        let mut link = choices::link(&self.scope, None, counts.then_some(self.count))?;
        link.qualifications =
            vec!["Your sanctification determines which causes you can choose.".into()];
        Ok(link)
    }
}

pub(in crate::progression) fn continuation(
    catalog: &BuildCatalog,
    source: &BuildRoute,
    member: &RecordKey,
) -> Option<Continuation> {
    if !matches!(
        (source.decision.choice, source.decision.mode),
        (Some(BuildChoice::Deity), Terms::Champion)
    ) {
        return None;
    }
    let scope = ChoiceScope {
        route: None,
        provider: Some(source.provider.clone()),
        member: None,
        prior: Some(member.clone()),
        choice: BuildChoice::Cause,
        fact: None,
    };
    let active = scope.active(catalog).ok()?;
    let count = scope.candidates(catalog, active).len();
    Some(Continuation { scope, count })
}

pub(super) fn cause_input(
    reader: &ChoiceProjection<'_>,
    owner: &RecordKey,
    path: &mut Path,
    edit: Option<&ProgressionInputEdit>,
    query: Option<(&str, &str, usize)>,
) -> AppServiceResult<Resolution> {
    if !path.answers.is_empty() || path.origin.is_some() {
        return Err(invalid());
    }
    let mut scope = ChoiceScope::parse(path.base.as_deref().ok_or_else(invalid)?)?;
    let mut result = Resolution::default();
    let prior = reader
        .catalog
        .from_provider(owner)
        .find(|r| r.decision.mode == Terms::Champion);
    if scope.fact.is_some() || prior.is_none() {
        if edit.is_some() {
            return Err(invalid());
        }
        return Ok(result);
    }
    let mut question = inputs::Question::new(FAITH, "Deity", "Unknown", 1);
    question.records(reader, &prior.ok_or_else(invalid)?.candidates)?;
    let mut answers = Answers::new();
    if let Some(earlier) = &scope.prior {
        answers.insert(FAITH.into(), BTreeSet::from([earlier.to_string()]));
    }
    let questions = std::slice::from_ref(&question);
    inputs::validate(questions, &answers)?;
    if let Some(edit) = edit {
        inputs::apply(edit, questions, &mut answers)?;
        scope.prior = answers
            .get(FAITH)
            .and_then(|v| v.first())
            .map(|s| RecordKey::parse(s).map_err(|_| invalid()))
            .transpose()?;
        path.base = Some(scope.encode()?);
    }
    let (_, search, offset) = query.unwrap_or((FAITH, "", 0));
    let mut view = question.view(&answers, search, offset)?;
    if scope.prior.is_some() {
        let titles = record_summaries(reader, [owner])?;
        view.origin = Some(format!(
            "Through {}",
            record_title(titles.get(owner).ok_or_else(invalid)?)
        ));
    }
    result.controls.push(view);
    Ok(result)
}
