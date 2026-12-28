//! Choice facts use the existing requirement identity. Restrictions on a
//! particular occurrence or selected value travel separately and are checked
//! against the current reference on every read.
use super::{
    AppServiceError, AppServiceResult,
    choices::{self, ChoiceProjection, ChoiceScope},
    graph, project_matched_page, record_summaries, record_title, workspace,
};
use atlas_app_model::*;
use atlas_domain::{
    BuildChoice, BuildCondition, BuildFact, CharacterRequirement as Character, DivineFont,
    DivineRequirement as Divine, RecordKey, Sanctification, SelectionRequirement as Selection,
    SpellTradition, TraditionSelector,
};
use atlas_record::progression::{
    decisions::Terms,
    facts::{INDIVIDUAL_FIELD, INDIVIDUAL_LEAF, INDIVIDUAL_OWNER, Target, consequences, supports},
};
use atlas_search::{
    BuildCatalog, BuildRoute,
    facts::{Contribution, Following, OperandFamily, Source, has_individual_requirement},
};
use serde::{Deserialize, Serialize};

mod requirements;
mod training;
mod visits;
pub(super) use requirements::access;
use requirements::{annotate, available, entries, page};
pub(super) use visits::subject;
#[cfg(test)]
mod tests;

fn invalid() -> AppServiceError {
    AppServiceError::invalid_request("This requirement or path is unavailable.")
}

#[derive(Default, Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Binding {
    individual: bool,
    member: Option<RecordKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    skill: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider: Option<RecordKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin_fact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inputs: Option<super::paths::MemberInputs>,
}

impl Binding {
    fn encode(&self) -> AppServiceResult<Option<String>> {
        if !(self.individual || self.member.is_some() || self.skill.is_some()) {
            return Ok(None);
        }
        serde_json::to_string(self)
            .map(|value| Some(format!("fact-v1:{value}")))
            .map_err(|_| invalid())
    }
    fn parse(value: Option<&str>) -> AppServiceResult<Self> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        if value.len() > 4096 {
            return Err(invalid());
        }
        let result: Self =
            serde_json::from_str(value.strip_prefix("fact-v1:").ok_or_else(invalid)?)
                .map_err(|_| invalid())?;
        if result.encode()?.as_deref() != Some(value) {
            return Err(invalid());
        }
        Ok(result)
    }
}

/// A narrower requirement identity (such as worshipping an individual)
/// already has its own related links. Only a bound member needs an exit.
pub(super) fn scoped_requirement(raw: &str) -> AppServiceResult<bool> {
    let binding = Binding::parse(Some(raw))?;
    Ok(binding.member.is_some())
}

fn follows() -> Target {
    Target::Condition(BuildCondition::Divine(Divine::FollowsADeity))
}

fn key(target: &Target) -> AppServiceResult<String> {
    Ok(target.key().map_err(graph::invalid_artifact)?)
}

fn language_name(language: &str) -> String {
    language
        .split('-')
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |c| {
                format!("{}{}", c.to_uppercase(), chars.as_str())
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn tradition_names(any_of: &[SpellTradition]) -> String {
    any_of
        .iter()
        .map(|t| match t {
            SpellTradition::Arcane => "arcane",
            SpellTradition::Divine => "divine",
            SpellTradition::Occult => "occult",
            SpellTradition::Primal => "primal",
        })
        .collect::<Vec<_>>()
        .join(" or ")
}

/// Only after the typed matcher has verified this member. A bloodline
/// without a fixed tradition can match through its exemplar choice.
fn exemplar_note(
    catalog: &BuildCatalog,
    target: &Target,
    member: Option<&RecordKey>,
) -> Option<String> {
    let Target::Condition(BuildCondition::Selection(Selection::Tradition {
        selector: TraditionSelector::SorcererBloodline,
        any_of,
    })) = target
    else {
        return None;
    };
    catalog.members.get(member?)?.tradition.is_none().then(|| {
        format!(
            "Only if you choose an exemplar with the {} tradition.",
            tradition_names(any_of)
        )
    })
}

fn title(target: &Target, member: Option<&str>) -> AppServiceResult<String> {
    use BuildCondition::{Character as Actor, Divine as Faith, Selection as Selected};
    Ok(match target {
        Target::Condition(Faith(test)) => match test {
            Divine::Worships { .. } => format!("Worship {}", member.ok_or_else(invalid)?),
            Divine::SelectedDeity { .. } => {
                format!("{} as your deity", member.ok_or_else(invalid)?)
            }
            Divine::FollowsADeity => "Follow a deity".into(),
            Divine::DeityOffersFont {
                font: DivineFont::Heal,
            } => "Deity offers a healing font".into(),
            Divine::DeityOffersFont {
                font: DivineFont::Harm,
            } => "Deity offers a harmful font".into(),
            Divine::DeityOffersBothFonts => "Deity offers both fonts".into(),
            Divine::DeityListsSanctification => "Deity lists sanctification".into(),
            Divine::IsSanctified {
                sanctification: Sanctification::Holy,
            } => "Holy sanctification".into(),
            Divine::IsSanctified {
                sanctification: Sanctification::Unholy,
            } => "Unholy sanctification".into(),
            Divine::HasFont {
                font: DivineFont::Heal,
            } => "Healing font".into(),
            Divine::HasFont {
                font: DivineFont::Harm,
            } => "Harmful font".into(),
            _ => return Err(invalid()),
        },
        Target::Condition(Selected(test)) => match test {
            Selection::ClassOption { .. } | Selection::NecromancerOption { .. } => {
                format!("{} selected", member.ok_or_else(invalid)?)
            }
            Selection::AnyOracleMystery => "An oracle mystery".into(),
            Selection::Tradition { selector, any_of } => {
                let source = match selector {
                    TraditionSelector::SorcererBloodline => "bloodline",
                    TraditionSelector::WitchPatron => "patron",
                };
                let names = tradition_names(any_of);
                format!("A {source} with the {names} tradition")
            }
            _ => return Err(invalid()),
        },
        Target::Condition(Actor(Character::Language { language })) => {
            format!("Speak {}", language_name(language))
        }
        Target::Condition(Actor(Character::LanguageCount { minimum })) => {
            format!("Speak at least {minimum} languages")
        }
        Target::Condition(BuildCondition::Fact(BuildFact::AssuranceInRecallKnowledgeSkill {
            minimum,
            ..
        })) => format!(
            "Assurance and {} proficiency in the same Recall Knowledge skill",
            super::proficiency_rank_label(*minimum)
        ),
        Target::Individual => "Worship an individual deity".into(),
        Target::Trained(name) => format!("Trained in {name}"),
        _ => return Err(invalid()),
    })
}

fn requirement_link(
    target: &Target,
    member: Option<&RecordKey>,
    name: Option<&str>,
) -> AppServiceResult<ProgressionLinkView> {
    let individual = *target == Target::Individual;
    let subject = if individual {
        key(&follows())?
    } else {
        key(target)?
    };
    Ok(ProgressionLinkView {
        proposition: Some(format!(
            "{}:{}",
            key(target)?,
            member.map(ToString::to_string).unwrap_or_default()
        )),
        step: None,
        offer_maximum: None,
        witness: format!("fact:{}", key(target)?),
        role: ProgressionLinkRole::Fact,
        subject: ProgressionSubject::Requirement { key: subject },
        visit_scope: Binding {
            individual,
            member: member.cloned(),
            ..Default::default()
        }
        .encode()?,
        title: title(target, name)?,
        qualifications: vec![],
        option_count: None,
    })
}

fn member_title(retrieval: &ChoiceProjection<'_>, member: &RecordKey) -> AppServiceResult<String> {
    Ok(record_title(
        record_summaries(retrieval, [member])?
            .get(member)
            .ok_or_else(invalid)?,
    ))
}

fn additional_targets(
    retrieval: &ChoiceProjection<'_>,
    route: &BuildRoute,
) -> AppServiceResult<Vec<Target>> {
    if route.decision.mode == Terms::Devotion
        && route.provider.pack().as_str() == "classes"
        && retrieval.verified_divine_font(&route.provider)?
    {
        return Ok([DivineFont::Heal, DivineFont::Harm]
            .map(|font| Target::Condition(BuildCondition::Divine(Divine::HasFont { font })))
            .into());
    }
    let Some(choice) = route.decision.choice else {
        return Ok(vec![]);
    };
    if !matches!(choice, BuildChoice::Bloodline | BuildChoice::Patron) {
        return Ok(vec![]);
    }
    Ok(retrieval
        .fact_operands(OperandFamily::Tradition)?
        .iter()
        .filter_map(|v| Target::from_key(v))
        .collect())
}

enum MemberView<'a> {
    Candidate(Option<&'a str>),
    Detail,
}

fn member_facts(
    catalog: &BuildCatalog,
    route: &BuildRoute,
    member: &RecordKey,
    name: &str,
    alternatives: &[Target],
    view: MemberView<'_>,
) -> AppServiceResult<Vec<ProgressionLinkView>> {
    let mut links = vec![];
    if !route.candidates.contains(member) {
        return Ok(links);
    }
    let Some(data) = catalog.members.get(member) else {
        return Ok(links);
    };
    for target in consequences(
        &route.provider,
        &route.decision,
        member,
        data,
        alternatives,
        catalog.member_training(member),
    ) {
        if matches!(view, MemberView::Candidate(_))
            && (target == follows()
                || matches!(
                    target,
                    Target::Condition(BuildCondition::Selection(Selection::AnyOracleMystery))
                ))
        {
            continue;
        }
        let binding = target.member().is_none().then_some(member);
        let mut link = requirement_link(&target, binding, Some(name))?;
        link.qualifications
            .extend(exemplar_note(catalog, &target, binding));
        if matches!(
            route.decision.mode,
            Terms::AdditionalOrder | Terms::AdditionalMuse | Terms::Borrowed | Terms::Reduced
        ) {
            link.qualifications
                .push("For feat prerequisites, subject to this option’s restrictions.".into());
        }
        if matches!(target, Target::Trained(_)) {
            if data.faith.as_ref().is_some_and(|f| f.skills.len() > 1) {
                link.qualifications
                    .push("If you choose this divine skill.".into());
            }
            if matches!(route.decision.mode, Terms::Champion | Terms::Patron)
                || route.provider.pack().as_str() == "feats-srd"
            {
                link.qualifications
                    .push("If already trained, choose another skill instead.".into());
            }
        }
        if let Some(faith) = &data.faith {
            match target {
                Target::Condition(BuildCondition::Divine(Divine::HasFont { .. }))
                    if faith.heal && faith.harm =>
                {
                    link.qualifications
                        .push("Choose one font with the Divine Font class feature.".into())
                }
                Target::Condition(BuildCondition::Divine(Divine::IsSanctified { .. }))
                    if !faith.mandatory || (faith.holy && faith.unholy) =>
                {
                    link.qualifications
                        .push("Only if you choose this sanctification.".into())
                }
                _ => {}
            }
        }
        links.push(link);
    }
    match view {
        _ if route.decision.mode != Terms::Standard => {
            links.extend(training::links(catalog, route, member, None)?)
        }
        MemberView::Candidate(filter) => {
            links.extend(training::links(catalog, route, member, filter)?)
        }
        MemberView::Detail => {}
    }
    Ok(links)
}

pub(super) fn candidates(
    retrieval: &ChoiceProjection<'_>,
    route: &BuildRoute,
    scope: &ChoiceScope,
    page: &mut ProgressionAccessPageView,
) -> AppServiceResult<()> {
    let catalog = &retrieval.catalog;
    let alternatives = additional_targets(retrieval, route)?;
    let filter = scope.fact.as_deref().and_then(Target::from_key);
    for entry in &mut page.entries {
        let member = entry
            .navigation
            .record_key
            .parse()
            .map_err(graph::invalid_artifact)?;
        entry.facts = member_facts(
            catalog,
            route,
            &member,
            &entry.title,
            &alternatives,
            MemberView::Candidate(scope.fact.as_deref()),
        )?;
        if let Some(target) = &filter {
            entry
                .qualifications
                .extend(exemplar_note(catalog, target, Some(&member)));
        }
    }
    Ok(())
}

pub(super) fn choice(
    retrieval: &ChoiceProjection<'_>,
    scope: &ChoiceScope,
    active: Option<&BuildRoute>,
    node: &mut ProgressionSubjectView,
) -> AppServiceResult<()> {
    if let Some(fact) = scope.fact.as_deref() {
        let target = Target::from_key(fact).ok_or_else(invalid)?;
        let name = target
            .member()
            .map(|k| member_title(retrieval, k))
            .transpose()?;
        node.qualifications.push(format!(
            "Showing choices for “{}”.",
            title(&target, name.as_deref())?
        ));
        node.qualifications.extend(exemplar_note(
            &retrieval.catalog,
            &target,
            scope.member.as_ref(),
        ));
    }
    if let Some(route) = active {
        let catalog = &retrieval.catalog;
        let target = match scope.choice {
            BuildChoice::Deity => {
                if scope.fact.as_deref() == Some(atlas_search::facts::INDIVIDUAL) {
                    Target::Individual
                } else {
                    follows()
                }
            }
            BuildChoice::Mystery => {
                Target::Condition(BuildCondition::Selection(Selection::AnyOracleMystery))
            }
            _ => return Ok(()),
        };
        if route.candidates.iter().any(|k| {
            supports(
                &target,
                &route.provider,
                &route.decision,
                k,
                catalog.members.get(k),
                catalog.member_training(k),
            )
        }) {
            node.facts
                .push(requirement_link(&target, scope.member.as_ref(), None)?);
        }
    }
    Ok(())
}

fn note(source: &Source, target: &Target, skill: Option<&str>) -> String {
    let named = matches!(
        target,
        Target::Condition(BuildCondition::Character(Character::Language { .. }))
    );
    let eligible = "Choose this language if it’s common, uncommon or you have access to it.";
    match source {
        Source::OpenLanguages if named => eligible.into(),
        Source::OpenLanguages => {
            "Contributes two new languages, plus one each at master and legendary in Society. Count only distinct languages.".into()
        }
        Source::CommonLanguage => {
            "Contributes one common language you don’t already know. You can take this feat twice.".into()
        }
        Source::MultilingualAward { conditional, awards } => {
            let award = if *conditional {
                "If you qualify for Multilingual here, follow the source’s restrictions."
            } else if *awards == 2 {
                "This path can grant Multilingual twice."
            } else {
                "If you gain Multilingual here, follow the source’s restrictions."
            };
            if named {
                format!("{award} This language must also be common, uncommon or accessible to you.")
            } else {
                format!("{award} Each selection contributes two distinct languages, with additional languages at master and legendary in Society.")
            }
        }
        Source::Language { language } => format!(
            "Contributes toward this total if you learn {}. Count it only once.",
            language_name(language)
        ),
        Source::Assurance { skills, conditional } => {
            let prefix = if *conditional { "Can contribute" } else { "Contributes" };
            let choices = skill.map_or_else(|| skills.join(" or "), str::to_owned);
            format!("{prefix} Assurance in {choices}. You also need expert proficiency in the same skill.")
        }
    }
}

fn contributions(
    retrieval: &ChoiceProjection<'_>,
    links: Vec<Contribution>,
    reverse: Option<&Binding>,
) -> AppServiceResult<Vec<ProgressionLinkView>> {
    let records = if reverse.is_some() {
        record_summaries(retrieval, links.iter().map(|c| &c.record))?
    } else {
        Default::default()
    };
    let mut result = vec![];
    for link in links {
        let target = Target::from_key(&link.subject).ok_or_else(invalid)?;
        let witness = match &link.source {
            Source::OpenLanguages => "open_languages".into(),
            Source::CommonLanguage => "common_language".into(),
            Source::Language { language } => format!("language:{language}"),
            Source::MultilingualAward {
                conditional,
                awards,
            } => format!("multilingual:{conditional}:{awards}"),
            Source::Assurance {
                skills,
                conditional,
            } => format!("assurance:{conditional}:{}", skills.join(",")),
        };
        if reverse.is_none()
            && let Source::Assurance {
                skills,
                conditional,
            } = &link.source
        {
            for skill in skills {
                let mut pick = requirement_link(&target, None, None)?;
                pick.witness.clone_from(&witness);
                pick.role = ProgressionLinkRole::Contribution;
                pick.title = format!("Assurance in {skill}");
                pick.visit_scope = Binding {
                    skill: Some(skill.clone()),
                    ..Default::default()
                }
                .encode()?;
                let note = if *conditional {
                    "If granted, this contributes toward the requirement."
                } else {
                    "Contributes toward the requirement."
                };
                pick.qualifications.push(format!(
                    "{note} You also need expert proficiency in {skill}."
                ));
                if !result.contains(&pick) {
                    result.push(pick)
                }
            }
            continue;
        }
        let mut view = if reverse.is_some() {
            ProgressionLinkView {
                proposition: None,
                step: None,
                offer_maximum: None,
                witness: witness.clone(),
                role: ProgressionLinkRole::Contribution,
                subject: ProgressionSubject::Record {
                    record_key: link.record.to_string(),
                },
                title: record_title(records.get(&link.record).ok_or_else(invalid)?),
                qualifications: vec![],
                option_count: None,
                visit_scope: None,
            }
        } else {
            requirement_link(&target, None, None)?
        };
        view.witness = witness;
        view.role = ProgressionLinkRole::Contribution;
        view.qualifications.push(note(
            &link.source,
            &target,
            reverse.and_then(|b| b.skill.as_deref()),
        ));
        if !result.contains(&view) {
            result.push(view)
        }
    }
    Ok(result)
}

pub(super) fn outcomes(
    retrieval: &ChoiceProjection<'_>,
    key: &RecordKey,
    selected: Option<&BuildRoute>,
) -> AppServiceResult<Vec<ProgressionLinkView>> {
    let catalog = &retrieval.catalog;
    let mut facts = Vec::new();
    if let Some(route) = selected {
        let name = member_title(retrieval, key)?;
        facts.extend(member_facts(
            catalog,
            route,
            key,
            &name,
            &additional_targets(retrieval, route)?,
            MemberView::Detail,
        )?);
    } else if catalog.members.contains_key(key) {
        let name = member_title(retrieval, key)?;
        let mut offered = std::collections::BTreeSet::new();
        for route in catalog.routes.iter().filter(|r| r.candidates.contains(key)) {
            let Some(choice) = route.decision.choice else {
                continue;
            };
            if !matches!(
                route.decision.mode,
                Terms::Standard | Terms::Patron | Terms::Devotion | Terms::Champion
            ) || !offered.insert(choice)
            {
                continue;
            }
            for mut link in member_facts(
                catalog,
                route,
                key,
                &name,
                &additional_targets(retrieval, route)?,
                MemberView::Detail,
            )? {
                let ProgressionSubject::Requirement { key: fact } = &link.subject else {
                    continue;
                };
                if matches!(
                    Target::from_key(fact),
                    Some(
                        Target::Trained(_)
                            | Target::Condition(BuildCondition::Divine(
                                Divine::IsSanctified { .. } | Divine::HasFont { .. }
                            ))
                    )
                ) {
                    continue;
                }
                link.qualifications.push("When chosen.".into());
                facts.push(link);
            }
        }
    }
    if !choices::restricted(catalog, key, selected.map(|r| r.decision.mode)) {
        facts.extend(contributions(
            retrieval,
            retrieval.local_facts(&retrieval.catalog, key)?,
            None,
        )?);
    }
    Ok(facts)
}

pub(super) fn record(
    retrieval: &ChoiceProjection<'_>,
    key: &RecordKey,
    selected: Option<(&BuildRoute, &ChoiceScope)>,
    result: &mut ProgressionResult,
) -> AppServiceResult<()> {
    let catalog = &retrieval.catalog;
    match result {
        ProgressionResult::Overview(view) => {
            annotate(catalog, &key.to_string(), &mut view.prerequisites, None)?;
            entries(catalog, &mut view.required_by.entries, None)?;
            available(catalog, &mut view.available_through)?;
            if let (Some((route, scope)), Some(outgoing)) = (selected, &mut view.outgoing) {
                training::bind_grants(retrieval, route, key, scope.fact.as_deref(), outgoing)?;
            }
            for p in view.incoming.iter_mut().chain(&mut view.outgoing) {
                page(catalog, p, None)?
            }
            if let Some(pool) = &mut view.pool_preview {
                access(catalog, &mut pool.page.entries)?
            }
        }
        ProgressionResult::GraphRoot { prerequisites, .. }
        | ProgressionResult::Prerequisites { prerequisites } => {
            annotate(catalog, &key.to_string(), prerequisites, None)?;
        }
        ProgressionResult::RequiredBy { page } => entries(catalog, &mut page.entries, None)?,
        ProgressionResult::AvailableThrough(view) => available(catalog, view)?,
        ProgressionResult::Pool(pool) => access(catalog, &mut pool.page.entries)?,
        ProgressionResult::AccessProviders { page }
        | ProgressionResult::AncestryRoutes { page } => access(catalog, &mut page.entries)?,
        ProgressionResult::FeatGroups { page, .. } => {
            for group in &mut page.groups {
                access(catalog, &mut group.entries)?
            }
        }
        ProgressionResult::Graph {
            page: p, direction, ..
        } => {
            if *direction == ProgressionPathDirection::Outgoing
                && let Some((route, scope)) = selected
            {
                training::bind_grants(retrieval, route, key, scope.fact.as_deref(), p)?;
            }
            page(catalog, p, None)?;
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn validate_choice(
    retrieval: &ChoiceProjection<'_>,
    scope: &ChoiceScope,
) -> AppServiceResult<()> {
    let Some(fact) = scope.fact.as_deref() else {
        return Ok(());
    };
    let target = Target::from_key(fact).ok_or_else(invalid)?;
    if matches!(
        target,
        Target::Condition(BuildCondition::Divine(Divine::HasFont { .. }))
    ) && !font_available(retrieval, scope)?
    {
        return Err(invalid());
    }
    if !target.permits(scope.choice)
        || matches!(&target,Target::Condition(BuildCondition::Selection(Selection::Tradition{any_of,..})) if any_of.len()!=1)
            && !retrieval.has_progression_subject(fact)?
    {
        return Err(invalid());
    }
    Ok(())
}

fn font_available(retrieval: &ChoiceProjection<'_>, scope: &ChoiceScope) -> AppServiceResult<bool> {
    let providers = choices::providers(retrieval, scope)?;
    for key in &providers {
        if !retrieval.verified_divine_font(key)? {
            return Ok(false);
        }
    }
    Ok(!providers.is_empty())
}

pub(super) fn branches(
    catalog: &BuildCatalog,
    branches: &mut [ProgressionPrerequisiteBranchView],
) -> AppServiceResult<()> {
    for branch in branches {
        annotate(catalog, &branch.record_key, &mut branch.prerequisites, None)?;
    }
    Ok(())
}
