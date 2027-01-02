//! Project the requirements of a selected access occurrence without rewriting the feat's own tree.
mod normal;
mod predicate;
mod spells;
pub(super) use predicate::{choice_labels::label as choice_label, label as option_label};
pub(crate) use spells::summary as spell_summary;

pub(crate) fn outcome_guard(expr: &atlas_domain::ActivationCondition) -> Option<String> {
    predicate::text(&predicate::project(expr.clone()), Timing::OnGrant)
}
use super::{
    graph::invalid_artifact,
    occurrence,
    page::{SelectedPage, Selection, Terms},
};
use crate::AppServiceResult;
use atlas_app_model::ProgressionResidualView as Residual;
use atlas_app_model::{
    ProgressionAccessMechanismView as Mechanism, ProgressionAccessOccurrenceView as Occurrence,
    ProgressionAwardView, ProgressionGrantTriggerTiming as Timing,
    ProgressionRequirementBody as Fact, ProgressionRequirementDisposition as Disposition,
    ProgressionRequirementView as Requirement, ProgressionRouteEvidenceKind as EvidenceKind,
    ProgressionRoutePrerequisitePolicy as Policy, ProgressionRouteQualificationView,
};
use atlas_domain::{
    ActivationCondition as Expression, GrantComparison as Comparison, ProficiencySubject, RecordKey,
};
use atlas_record::{
    progression::{
        access::{AccessMechanism, qualification::AuthoredBranch},
        awards::Award,
        qualification::{self as proof, Route},
    },
    source_content::SourceContentLocator,
};
use atlas_search::AtlasRetrievalService;
use std::collections::{BTreeMap, BTreeSet};

fn choice_name(value: &str) -> String {
    let mut name = value.replace(['-', '_'], " ");
    if let Some(letter) = name.get_mut(..1) {
        letter.make_ascii_uppercase();
    }
    name
}

pub(super) fn project<'a, 'r>(
    retrieval: &'r AtlasRetrievalService,
    occurrences: impl Iterator<Item = &'a mut Occurrence>,
    mut selection: Selection,
) -> AppServiceResult<SelectedPage<'r>> {
    let attach_navigation = !selection.omit_route_navigation;
    let terms = std::mem::take(&mut selection.terms);
    let mut keys = BTreeSet::new();
    let mut endpoints = Vec::new();
    let mut prompts = Default::default();
    for route in occurrences {
        let provider = RecordKey::parse(&route.provider).map_err(invalid_artifact)?;
        let target = RecordKey::parse(&route.target).map_err(invalid_artifact)?;
        keys.extend([provider.clone(), target.clone()]);
        if let Mechanism::MulticlassFeat { selector } = &route.mechanism {
            selection
                .named
                .insert(RecordKey::parse(&selector.dedication).map_err(invalid_artifact)?);
        }
        let input = terms.get(&route.id);
        let mut passage = |locator: &SourceContentLocator| {
            if attach_navigation && !selection.offers.contains(locator) {
                selection.offers.push(locator.clone());
            }
        };
        let context = match input {
            Some(Terms::Award(receipt)) => {
                super::page::include_prompts(
                    &mut prompts,
                    &provider,
                    receipt.prompts.iter().cloned(),
                );
                if receipt.receipt.spell.is_some() {
                    selection.named.insert(target.clone());
                    if let Some(guard) = &receipt.condition {
                        super::graph::prior_selection_keys(guard, &mut selection.named)?;
                    }
                    if receipt.receipt.occurrence.is_some() {
                        passage(&description(&provider));
                    }
                }
                if let Some((locator, _)) = &receipt.proof.passage {
                    passage(locator);
                }
                if let (Some(checked), Some(proof)) =
                    (&receipt.receipt.declaration, &receipt.proof.declaration)
                {
                    annotate_selections(route, checked, &proof.captions);
                }
                Route::Award(receipt)
            }
            Some(Terms::Access(mechanism)) => {
                if let AccessMechanism::ArchetypeFeat { listing, .. } = mechanism.as_ref()
                    && !listing.exceptions.is_empty()
                {
                    passage(&description(&provider));
                }
                Route::Explicit(mechanism)
            }
            None if matches!(
                &route.mechanism,
                Mechanism::ScheduledGrant {}
                    | Mechanism::FixedGrant {}
                    | Mechanism::DeclaredGrant { .. }
            ) =>
            {
                return Err(invalid_artifact("missing receipt for progression occurrence").into());
            }
            None => {
                normal::native_level(route).map_or(Route::Offer, |level| Route::Native { level })
            }
        };
        endpoints.push((route, provider, target, context));
    }
    let mut page = SelectedPage::load(retrieval, selection, &keys)?;
    occurrence::describe_ancestry_access(
        retrieval,
        endpoints
            .iter_mut()
            .map(|(route, _, target, _)| (&mut **route, &*target)),
    )?;
    let trees = keys
        .iter()
        .map(|key| {
            let clauses = page
                .projection
                .records
                .get(key)
                .map_or(&[][..], |r| r.requirements.as_slice());
            let nodes = proof::requirements(clauses);
            if page.remaining.contains_key(key) {
                page.trees.insert(
                    key.clone(),
                    super::render_requirements(&nodes, &page.projection, None),
                );
            }
            (key, nodes)
        })
        .collect::<BTreeMap<_, _>>();
    let mut needs = BTreeMap::new();
    for (_, provider, target, context) in &endpoints {
        context.collect_needs(provider, &trees[target], &mut needs);
    }
    let entry = retrieval.normal_entry(&needs)?;
    for (route, provider, target, context) in endpoints {
        if let Mechanism::MulticlassFeat { selector } = &mut route.mechanism {
            let key = RecordKey::parse(&selector.dedication).map_err(invalid_artifact)?;
            selector.dedication_title = page.summaries.get(&key).map(super::record_title);
        }
        let facts = entry.get(&provider).map_or(&[][..], Vec::as_slice);
        let result = proof::qualify(
            &provider,
            &target,
            context,
            facts,
            &trees[&provider],
            &trees[&target],
        );
        let mut view = project_result(&result, &provider, &page.projection);
        let mut cite = |locator: &SourceContentLocator, path: Option<&str>| {
            let mut evidence =
                occurrence::evidence_view(EvidenceKind::RoutePrerequisiteRule, locator, path);
            if attach_navigation && let Some(path) = path {
                let mut nav = super::navigation(&locator.record, retrieval);
                nav.field = Some(locator.field.clone());
                nav.passage = page.passage(&evidence.location, path);
                evidence.navigation = Some(Box::new(nav));
            }
            view.evidence.push(evidence);
        };
        match context {
            Route::Award(receipt) => {
                spells::describe(route, &receipt.receipt, page.summaries.get(&target));
                if receipt.receipt.spell.is_some()
                    && let Some(Expression::Test(atlas_domain::GuardTest::Capability {
                        test: atlas_domain::CapabilityGuard::Restriction { text },
                    })) = &receipt.condition
                {
                    route.notes.push(text.clone());
                } else if receipt.receipt.spell.is_some()
                    && let Some(guard) = &receipt.condition
                    && matches!(
                        guard,
                        Expression::All(_)
                            | Expression::Any(_)
                            | Expression::Not(_)
                            | Expression::Test(atlas_domain::GuardTest::PriorSelection { .. })
                    )
                    && predicate::text(guard, Timing::OnGrant).is_none()
                    && let Some(text) = super::outcomes::condition(guard, &page.summaries)
                {
                    route.notes.push(format!("Available if {text}."));
                }
                let member_tradition = receipt.proof.member_tradition;
                if let Some(tradition) = member_tradition {
                    route.notes.push(format!("{tradition:?}"));
                }
                route.award = Some(Box::new(award_view(
                    receipt,
                    member_tradition.is_some(),
                    &page.summaries,
                    &provider,
                    facts,
                )));
                let terms = &receipt.proof;
                if let Some((locator, path)) = &terms.passage {
                    cite(locator, Some(path));
                } else if let Some(locator) = terms
                    .exception
                    .as_ref()
                    .map(|(_, l)| l)
                    .or(terms.training.passage.as_ref())
                {
                    cite(locator, None);
                }
            }
            Route::Explicit(AccessMechanism::ArchetypeFeat { listing, .. })
                if result.policy == Policy::Adjusted =>
            {
                let locator = description(&provider);
                if listing.exceptions.is_empty() {
                    cite(&locator, None);
                }
                for path in &listing.exceptions {
                    cite(&locator, Some(path));
                }
            }
            _ => {}
        }
        route.qualification = Some(Box::new(view));
        if attach_navigation {
            occurrence::hydrate(route, retrieval, &page);
        }
    }
    page.prompts = prompts;
    Ok(page)
}

fn description(provider: &RecordKey) -> SourceContentLocator {
    SourceContentLocator {
        record: provider.clone(),
        owners: Vec::new(),
        field: atlas_record::progression::access::description().into(),
    }
}

fn project_result(
    result: &proof::Qualification<'_>,
    provider: &RecordKey,
    projection: &super::RequirementProjection<'_>,
) -> ProgressionRouteQualificationView {
    let policy = result.policy;
    let render = |nodes: &[proof::Requirement<'_>]| {
        super::RequirementViews::new(projection).nodes(nodes, Some(&|_| false), Some(provider))
    };
    let residual_view = |nodes: &[proof::Requirement<'_>]| {
        residual(policy, super::group_requirements(render(nodes)))
    };
    let evidence = result
        .training_fields()
        .into_iter()
        .map(|field| {
            occurrence::evidence_view(
                EvidenceKind::Training,
                &SourceContentLocator {
                    record: provider.clone(),
                    owners: vec![],
                    field,
                },
                None,
            )
        })
        .collect();
    ProgressionRouteQualificationView {
        prerequisite_policy: policy,
        route_requirements: residual_view(&result.residual),
        normal_entry: result.normal_entry.as_deref().map(residual_view),
        waived_requirements: render(&result.waived),
        entry_evidence: result
            .entry_evidence
            .iter()
            .map(|item| normal::evidence(item, projection))
            .collect(),
        evidence,
    }
}

fn annotate_selections(
    route: &mut Occurrence,
    checked: &atlas_domain::AwardDeclaration,
    captions: &[bool],
) {
    use atlas_domain::GrantChoice;
    for (choice, show) in checked.choices.iter().zip(captions) {
        if !show {
            continue;
        }
        match choice {
            GrantChoice::Literal { value, .. } => route
                .notes
                .push(format!("{} (preselected)", choice_name(value))),
            GrantChoice::FromChoice { values, .. } if values.len() > 5 => route
                .notes
                .push("Uses your selection from the granting rule".into()),
            GrantChoice::FromChoice { values, .. } => route.notes.push(format!(
                "Uses your choice of {}",
                values
                    .iter()
                    .map(|v| choice_name(v))
                    .collect::<Vec<_>>()
                    .join(" or ")
            )),
            GrantChoice::ChosenLore { .. } => route.notes.push("Uses your chosen Lore".into()),
            GrantChoice::KineticElement { .. } => {
                route.notes.push("Uses one of your kinetic elements".into())
            }
            GrantChoice::Unresolved { .. } => {}
        }
    }
}

pub(super) fn spell_heading(
    provider: &RecordKey,
    selector: Option<&atlas_record::progression::SpellSelector>,
) -> Option<String> {
    use atlas_domain::SpellChange::*;
    if let Some(class) = spell_class(provider, selector.and_then(|s| s.class_name.as_deref())) {
        return Some(format!("{class} class spells"));
    }
    let change = selector?.benefit?;
    Some(
        match change {
            Innate => "Innate spells",
            Focus => "Focus spells",
            Repertoire => "Repertoire spells",
            List => "Spell list additions",
            Casting | Substitution => "Casting options",
            _ => "Spells",
        }
        .into(),
    )
}

fn spell_class<'a>(provider: &RecordKey, prepared: Option<&'a str>) -> Option<&'a str> {
    atlas_record::progression::is_psychic_mind(provider)
        .then_some("Psychic")
        .or(prepared)
}

fn award_view(
    award: &Award,
    member_tradition: bool,
    records: &BTreeMap<RecordKey, atlas_domain::SourceRecordSummary>,
    provider: &RecordKey,
    facts: &[proof::normal::Support],
) -> ProgressionAwardView {
    let receipt = &award.receipt;
    let evaluation = receipt
        .declaration
        .as_ref()
        .map_or(Timing::OnGrant, |d| d.evaluation);
    let condition = award.condition.clone().map(predicate::project);
    let description = if proof::normal::prior_familiar(award, provider, facts) {
        Some("If you already have a familiar".into())
    } else if let Some(pair) = &receipt.substitution {
        let condition = &pair.condition;
        Some(if receipt.target == pair.replacement {
            let name = records
                .get(&pair.original)
                .map(super::record_title)
                .unwrap_or_else(|| "the original feat".into());
            format!("If {condition}, you gain this feat instead of {name}.")
        } else {
            format!("You gain this feat unless {condition}.")
        })
    } else if let Some(branch) = &award.proof.branch {
        Some(
            match branch {
                AuthoredBranch::Evolution => "Granted through this evolution",
                AuthoredBranch::Enhancement => "Granted through this enhancement",
            }
            .into(),
        )
    } else {
        condition
            .as_ref()
            .and_then(|expr| predicate::description(expr, evaluation))
    };
    let spell_selection = award.proof.spell_selection.clone();
    let spell_budget = spell_selection.as_ref().and_then(|s| {
        let (part, option, ..) = award.proof.spell_option?;
        match s.pool {
            // In the checked school roster each rank is exactly one decision,
            // including ranks whose entire roster comes from an extension.
            atlas_domain::SpellPool::CurriculumAndBranch
            | atlas_domain::SpellPool::CurriculumAndSin => {
                super::steps::key((&s.owner, s.rank)).ok()
            }
            _ => super::steps::key((provider, part, option)).ok(),
        }
    });
    let spell_group = spells::group(receipt, award.timing, member_tradition);
    ProgressionAwardView {
        spell_amount: award.proof.spell_option.map(|(_, _, picks, distinct)| {
            atlas_domain::SpellAmount::Choose {
                minimum: picks,
                maximum: picks,
                distinct,
            }
        }),
        spell_picker_heading: spells::picker_heading(receipt).map(str::to_owned),
        spell_display_group: receipt.spell.as_ref().and_then(|rule| {
            if spell_group.is_none() && !award.proof.alongside_choice {
                return None;
            }
            if matches!(rule, atlas_domain::SpellBenefit::FontPreparation { .. }) {
                return super::steps::key((provider, &receipt.field, award.timing)).ok();
            }
            super::steps::key((
                provider,
                &condition,
                &receipt.field,
                rule,
                award.timing,
                member_tradition,
            ))
            .ok()
        }),
        spell_group,
        spell_group_note: spell_selection
            .as_ref()
            .and_then(|s| match s.pool {
                atlas_domain::SpellPool::CurriculumAndBranch => {
                    Some("Each allowance covers the trunk and your chosen branch together.".into())
                }
                atlas_domain::SpellPool::CurriculumAndSin => {
                    Some("Each allowance covers the school and your chosen sin together.".into())
                }
                _ => award.proof.shared_terms.clone(),
            })
            .or_else(|| spells::series_note(receipt)),
        spell_selection,
        spell_budget,
        spell_class: receipt
            .spell
            .as_ref()
            .and_then(|_| spell_class(provider, award.proof.spell_class.as_deref()))
            .map(str::to_owned),
        receipt: receipt.clone(),
        timing: award.timing,
        condition,
        description,
    }
}

pub(super) fn show_alternative(
    node: &mut Requirement,
    terms: &proof::Alternative,
    provider: &RecordKey,
) {
    let locator = description(provider);
    let Fact::Proficiency {
        minimum,
        rank_label,
        ..
    } = &node.body
    else {
        return;
    };
    let (minimum, rank_label) = (*minimum, rank_label.clone());
    let alternative = &terms.skill;
    let class = terms.class.as_str();
    let new = |suffix: &str, label: String, body| Requirement {
        option_count: None,
        destination: None,
        identity: None,
        label_is_summary: matches!(body, Fact::AnyOf { .. } | Fact::AllOf { .. }),
        path: format!("{}/alternative/{suffix}", node.path),
        label,
        body,
        source_location: Some(crate::projection::content_location(locator.clone())),
        subject_key: None,
        navigation: None,
        link_suffix: None,
        has_prerequisites: false,
        shareable: false,
    };
    let skill = new(
        "skill",
        format!("{rank_label} in {alternative}"),
        Fact::Proficiency {
            subject: ProficiencySubject::Skill {
                name: alternative.into(),
            },
            minimum,
            rank_label: rank_label.clone(),
        },
    );
    let article = if class.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    let guard = new(
        "class",
        format!("You’re {article} {class}"),
        Fact::ClassIs {
            class: class.into(),
        },
    );
    let label = format!("{rank_label} in {alternative} if you’re {article} {class}");
    let branch = new(
        "guarded",
        label,
        Fact::AllOf {
            children: vec![skill, guard],
        },
    );
    *node = new(
        "either",
        format!(
            "{}, or {} in {alternative} if you’re {article} {class}",
            node.label,
            rank_label.to_lowercase()
        ),
        Fact::AnyOf {
            children: vec![node.clone(), branch],
        },
    );
}

fn residual(policy: Policy, requirements: Vec<Requirement>) -> Residual {
    if policy == Policy::Waived {
        return Residual::Waived;
    }
    if requirements.is_empty() {
        return Residual::Covered;
    }
    if requirements.iter().any(missing_representation) {
        return Residual::Incomplete {
            requirements,
            disposition: if policy == Policy::Unresolved {
                Disposition::Conditional
            } else {
                Disposition::Applicable
            },
        };
    }
    if policy == Policy::Unresolved {
        return Residual::Conditional { requirements };
    }
    Residual::Required { requirements }
}

fn missing_representation(node: &Requirement) -> bool {
    node.has_unavailable_text() || node.children().iter().any(missing_representation)
}

#[cfg(test)]
mod tests;
