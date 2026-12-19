//! Project the requirements of a selected access occurrence without rewriting the feat's own tree.
mod normal;
mod predicate;
pub(super) use predicate::{choice_labels::label as choice_label, label as option_label};

pub(super) fn outcome_guard(expr: &atlas_domain::GrantExpression) -> Option<String> {
    predicate::text(&predicate::project(expr.clone()), Timing::OnGrant)
}
use super::{
    graph::invalid_artifact,
    occurrence,
    page::{SelectedPage, Selection},
};
use crate::AppServiceResult;
use atlas_app_model::ProgressionResidualView as Residual;
use atlas_app_model::{
    ProgressionAccessMechanismView as Mechanism, ProgressionAccessOccurrenceView as Occurrence,
    ProgressionConditionView, ProgressionGrantDeclarationView as Declaration,
    ProgressionGrantTriggerTiming as Timing, ProgressionProjectedCondition,
    ProgressionRequirementBody as Fact, ProgressionRequirementDisposition as Disposition,
    ProgressionRequirementView as Requirement, ProgressionRouteEvidenceKind as EvidenceKind,
    ProgressionRoutePrerequisitePolicy as Policy, ProgressionRouteQualificationView,
};
use atlas_domain::{
    GrantComparison as Comparison, GrantExpression as Expression, ProficiencyRank,
    ProficiencySubject, RecordKey,
};
use atlas_record::{
    progression::{
        AwardSkills, CheckedDeclaredGrant,
        access::qualification::{
            AuthoredBranch, AuthoredPrerequisiteRule as Authored, Clause, ListingRule, grant_rule,
        },
        declared_grant_condition, skill_grants_at_award,
    },
    source_content::SourceContentLocator,
    source_record::SourceBackedRecord,
};
use atlas_search::AtlasRetrievalService;
use std::collections::{BTreeMap, BTreeSet};

/// One selected page owns the checked inputs for both resolution and qualification.
#[derive(Default)]
pub(super) struct Grants {
    pub(super) substitutions: BTreeMap<String, atlas_record::progression::CheckedSubstitution>,
    sources: BTreeMap<RecordKey, std::sync::Arc<SourceBackedRecord>>,
    checked: BTreeMap<(RecordKey, String), CheckedDeclaredGrant>,
}

impl Grants {
    pub(super) fn load<'a>(
        &mut self,
        retrieval: &AtlasRetrievalService,
        declarations: impl Iterator<Item = (&'a RecordKey, &'a RecordKey, &'a str)>,
    ) -> AppServiceResult<()> {
        let declarations = declarations
            .filter(|(provider, _, field)| {
                !self
                    .checked
                    .contains_key(&((*provider).clone(), (*field).to_owned()))
            })
            .collect::<Vec<_>>();
        if declarations.is_empty() {
            return Ok(());
        }
        let keys = declarations
            .iter()
            .filter(|(provider, _, _)| !self.sources.contains_key(*provider))
            .map(|(provider, _, _)| (*provider).clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        self.sources
            .extend(retrieval.progression_grant_sources(&keys)?);
        let mut selections = Vec::new();
        for (provider, target, field) in declarations {
            let Some(grant) = self
                .sources
                .get(provider)
                .and_then(|src| declared_grant_condition(src, field))
            else {
                continue;
            };
            let key = (provider.clone(), field.to_owned());
            if !grant.choices.is_empty() {
                selections.push((key.clone(), target));
            }
            self.checked.insert(key, grant);
        }
        if !selections.is_empty() {
            let targets = selections
                .iter()
                .map(|(_, target)| (*target).clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            let choices = retrieval.progression_grant_sources(&targets)?;
            for (key, target) in selections {
                if let Some(grant) = self.checked.get_mut(&key)
                    && let Some(receiver) = choices.get(target)
                {
                    grant.check_receiver(receiver);
                }
            }
        }
        Ok(())
    }

    pub(super) fn corroborates(&self, provider: &RecordKey, rule: &str, item: &str) -> bool {
        self.sources
            .get(provider)
            .zip(self.checked.get(&(provider.clone(), rule.to_owned())))
            .is_some_and(|(source, grant)| grant.corroborates(source, item))
    }
}

fn choice_name(value: &str) -> String {
    let mut name = value.replace(['-', '_'], " ");
    if let Some(letter) = name.get_mut(..1) {
        letter.make_ascii_uppercase();
    }
    name
}

fn grant_field<'a>(route: &'a Occurrence, provider: &RecordKey) -> Option<&'a str> {
    route
        .evidence
        .iter()
        .find(|e| {
            e.kind == EvidenceKind::Grant
                && e.location.record == *provider
                && e.location.owners.is_empty()
        })
        .map(|e| e.location.field.as_str())
}

pub(super) fn project<'a, 'r>(
    retrieval: &'r AtlasRetrievalService,
    occurrences: impl Iterator<Item = &'a mut Occurrence>,
    mut selection: Selection,
) -> AppServiceResult<SelectedPage<'r>> {
    let attach_navigation = !selection.omit_route_navigation;

    let mut keys = BTreeSet::new();
    let mut grant_targets = BTreeSet::new();
    let mut dedications = BTreeSet::new();
    let mut journal_fields = Vec::new();
    let mut listings = BTreeSet::new();
    let endpoints = occurrences
        .map(|route| {
            let provider = RecordKey::parse(&route.provider).map_err(invalid_artifact)?;
            let target = RecordKey::parse(&route.target).map_err(invalid_artifact)?;
            keys.extend([provider.clone(), target.clone()]);
            if let Mechanism::MulticlassFeat { selector } = &route.mechanism {
                dedications
                    .insert(RecordKey::parse(&selector.dedication).map_err(invalid_artifact)?);
            }
            if matches!(
                route.mechanism,
                Mechanism::DeclaredGrant { .. }
                    | Mechanism::FixedGrant { .. }
                    | Mechanism::ScheduledGrant { .. }
            ) && matches!(target.pack().as_str(), "feats-srd" | "actionspf2e")
            {
                grant_targets.insert(target.clone());
            }
            if let Some((locator, _)) = listing(route) {
                listings.insert(provider.clone());
                if !journal_fields.contains(&locator) {
                    journal_fields.push(locator);
                }
            }
            Ok((route, provider, target))
        })
        .collect::<AppServiceResult<Vec<_>>>()?;
    let mut grants = std::mem::take(&mut selection.grants);
    grants.load(
        retrieval,
        endpoints.iter().filter_map(|(route, provider, target)| {
            Some((provider, target, grant_field(route, provider)?))
        }),
    )?;
    for award in grants.substitutions.values() {
        grant_targets.insert(award.pair.original.clone());
    }
    let page = SelectedPage::load(
        retrieval,
        selection,
        keys,
        grant_targets.union(&dedications).cloned().collect(),
        &journal_fields,
        &listings,
    )?;
    if endpoints.is_empty() {
        return Ok(page);
    }
    let names = grant_targets
        .into_iter()
        .filter_map(|key| {
            let name = super::record_title(page.summaries.get(&key)?);
            Some((key, name))
        })
        .collect::<BTreeMap<_, _>>();
    let mut projection = RouteProjection {
        entry: normal::Entry::load(retrieval, &page, &endpoints)?,
        page: &page,
        retrieval,
        grants,
        names,
        attach_navigation,
        training: BTreeMap::new(),
    };
    let mut passages = Vec::new();
    let mut passage_routes = Vec::new();
    for (route, provider, target) in endpoints {
        if let Mechanism::MulticlassFeat { selector } = &mut route.mechanism {
            let key = RecordKey::parse(&selector.dedication).map_err(invalid_artifact)?;
            selector.dedication_title = page.summaries.get(&key).map(super::record_title);
        }
        if let Some(locator) = projection.resolve(route, provider, target) {
            if !passages.contains(&locator) {
                passages.push(locator);
            }
            passage_routes.push(route);
        }
    }
    if !passages.is_empty() {
        attach_passages(retrieval, &passages, passage_routes)?;
    }
    Ok(page)
}

struct RouteProjection<'a, 'r> {
    page: &'a SelectedPage<'r>,
    retrieval: &'r AtlasRetrievalService,
    attach_navigation: bool,
    grants: Grants,
    entry: normal::Entry,
    names: BTreeMap<RecordKey, String>,
    training: BTreeMap<(RecordKey, String), AwardSkills>,
}

impl RouteProjection<'_, '_> {
    /// Qualify one occurrence against checked inputs. Return the provider
    /// field if its declaration also needs an attributed reading destination.
    fn resolve(
        &mut self,
        route: &mut Occurrence,
        provider: RecordKey,
        target: RecordKey,
    ) -> Option<SourceContentLocator> {
        let page = self.page;
        let source = self.grants.sources.get(&provider).map(AsRef::as_ref);
        let name = self.names.get(&target).map(String::as_str);
        let field = grant_field(route, &provider).map(str::to_owned);
        let field = field.as_deref();
        let checked = field.and_then(|field| {
            self.grants
                .checked
                .get(&(provider.clone(), field.to_owned()))
        });
        apply_declaration(route, checked);
        if let Mechanism::DeclaredGrant {
            declaration: Some(grant),
        } = &mut route.mechanism
            && matches!(grant.timing, Timing::OnGrant)
            && let Some(Expression::Option {
                family: atlas_domain::GrantOption::Familiar,
                ..
            }) = grant.expression.as_deref()
            && atlas_record::progression::companions::catalogs().is_ok_and(|catalogs| {
                catalogs[&atlas_domain::CompanionCapability::Familiar]
                    .direct_providers()
                    .any(|key| key == &provider)
            })
        {
            grant.description = Some("If you already have a familiar".into());
        }
        let rule_field = field.filter(|s| s.starts_with("/system/rules/"));
        let authored = source.zip(rule_field).and_then(|(src, path)| {
            grant_rule(
                src,
                &target,
                name.unwrap_or_default(),
                path,
                checked.and_then(|g| g.condition.as_ref()),
            )
        });
        let (listing_rule, context) = listing_policy(page, route, &provider, &target);
        let context = context.or(rule_field.map(|_| ProofContext::Rule));
        let tree = page.requirements(&target);
        let empty = AwardSkills::default();
        let mut simultaneous = AwardSkills::default();
        let skills = if let Some(award) = self.grants.substitutions.get(&route.id) {
            let replacement = target == award.pair.replacement;
            let condition = &award.pair.condition;
            let description = if replacement {
                let original = page
                    .summaries
                    .get(&award.pair.original)
                    .map(super::record_title)
                    .unwrap_or_else(|| "the original feat".into());
                format!("If {condition}, you gain this feat instead of {original}.")
            } else {
                format!("You gain this feat unless {condition}.")
            };
            if let Mechanism::DeclaredGrant { declaration } = &mut route.mechanism {
                let facts = declaration.get_or_insert_with(|| {
                    Box::new(Declaration {
                        substitution: None,
                        expression: None,
                        description: None,
                        timing: Timing::OnGrant,
                        in_memory_only: None,
                        reevaluate_on_update: None,
                    })
                });
                facts.substitution = Some(Box::new(award.pair.clone()));
                facts.description = Some(description);
            }
            if replacement && let Some(training) = &award.training {
                simultaneous.fixed.push(training.clone());
            }
            &simultaneous
        } else if !tree.is_empty()
            && target.pack().as_str() == "feats-srd"
            && matches!(
                route.mechanism,
                Mechanism::FixedGrant { .. } | Mechanism::DeclaredGrant { .. }
            )
            && let (Some(source), Some(field), Some(grant)) = (source, field, checked)
        {
            self.training
                .entry((provider.clone(), field.to_owned()))
                .or_insert_with(|| {
                    skill_grants_at_award(source, grant, field, &target, name.unwrap_or_default())
                })
        } else {
            &empty
        };
        let mut result = qualify(
            route,
            page.requirements(&provider),
            tree,
            authored
                .as_ref()
                .map(|(rule, _)| rule)
                .or_else(|| listing_rule.map(|r| &r.rule)),
            context,
            skills,
        );
        self.entry
            .apply(self.retrieval, &provider, route, &mut result);
        if let Some(locator) = authored
            .as_ref()
            .map(|(_, location)| location)
            .or(skills.passage.as_ref())
        {
            result.evidence.push(occurrence::evidence_view(
                EvidenceKind::RoutePrerequisiteRule,
                locator,
                None,
            ));
        }
        if let Some(rule) = listing_rule
            && result.prerequisite_policy == Policy::Adjusted
        {
            let locator = SourceContentLocator {
                record: provider.clone(),
                owners: vec![],
                field: "/system/description/value".into(),
            };
            let mut evidence = occurrence::evidence_view(
                EvidenceKind::RoutePrerequisiteRule,
                &locator,
                rule.occurrence.as_deref(),
            );
            if self.attach_navigation {
                let mut view = super::navigation(&provider, self.retrieval);
                view.field = Some(locator.field);
                view.passage = rule
                    .occurrence
                    .as_deref()
                    .and_then(|path| page.passage(&evidence.location, path));
                evidence.navigation = Some(Box::new(view));
            }
            result.evidence.push(evidence);
        }
        route.qualification = Some(Box::new(result));
        if self.attach_navigation {
            occurrence::hydrate(route, self.retrieval, page);
        }

        grant_passage(route, source, name, provider)
    }
}

fn listing_policy<'a>(
    page: &'a SelectedPage<'_>,
    route: &Occurrence,
    provider: &RecordKey,
    target: &RecordKey,
) -> (Option<&'a ListingRule>, Option<ProofContext>) {
    if let Some((journal, path)) = listing(route)
        && let Some(rules) = page.listing_rules.get(provider)
    {
        let membership = page
            .journals
            .iter()
            .find(|offers| offers.field == journal)
            .and_then(|offers| {
                offers
                    .members
                    .iter()
                    .find(|offer| offer.evidence.path == path && &offer.target == target)
            })
            .map(|offer| offer.additional);
        let mut matching = rules
            .iter()
            .filter(|rule| rule.matches(target, &journal, membership == Some(true)));
        let first = matching.next();
        if matching.next().is_some()
            || (membership.is_none()
                && rules.iter().any(|r| r.required_journal() == Some(&journal)))
        {
            (None, Some(ProofContext::PossibleException))
        } else {
            (first, None)
        }
    } else {
        (None, None)
    }
}

fn apply_declaration(route: &mut Occurrence, checked: Option<&CheckedDeclaredGrant>) {
    if matches!(route.mechanism, Mechanism::DeclaredGrant { .. }) {
        route.mechanism = Mechanism::DeclaredGrant {
            declaration: checked.map(declaration).map(Box::new),
        };
    }
    if let Some(checked) = checked {
        route.allow_duplicate = checked.allow_duplicate;
        route.grant_choices = checked
            .choices
            .iter()
            .map(|selection| selection.output.clone())
            .collect();
        for choice in &checked.choices {
            use atlas_domain::GrantChoice;
            if !choice.has_caption() {
                continue;
            }
            match &choice.output {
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
}

fn grant_passage(
    route: &mut Occurrence,
    source: Option<&SourceBackedRecord>,
    name: Option<&str>,
    provider: RecordKey,
) -> Option<SourceContentLocator> {
    if let Mechanism::DeclaredGrant {
        declaration: Some(grant),
    } = &mut route.mechanism
        && let Some(expression) = grant.expression.as_deref()
        && (grant.description.is_none()
            || matches!(
                expression,
                Expression::Option {
                    family: atlas_domain::GrantOption::Evolution
                        | atlas_domain::GrantOption::Enhancement,
                    ..
                }
            ))
    {
        if let Expression::Unsupported { reason } = expression
            && let Some(source) = source
            && let Some(title) = name
            && let Some(branch) = atlas_record::progression::access::qualification::authored_branch(
                source, reason, title,
            )
        {
            grant.description = Some(
                match branch {
                    AuthoredBranch::Evolution => "Granted through this evolution",
                    AuthoredBranch::Enhancement => "Granted through this enhancement",
                }
                .into(),
            );
        }

        Some(SourceContentLocator {
            record: provider,
            owners: Vec::new(),
            field: "/system/description/value".into(),
        })
    } else {
        None
    }
}

/// Resolve only unique prepared references to the actual granted record. The
/// rule declaration and its player-facing explanation have different fields.
fn attach_passages(
    retrieval: &AtlasRetrievalService,
    fields: &[SourceContentLocator],
    routes: Vec<&mut Occurrence>,
) -> AppServiceResult<()> {
    use atlas_record::source_content::{ContentReferenceResolution, ContentReferenceTarget};
    let bundle = retrieval.read_attributed_content(fields)?;
    let mut targets = BTreeMap::new();
    for field in &bundle.content.fields {
        let Some(html) = field.html.as_deref() else {
            continue;
        };
        let Ok(addresses) =
            atlas_record::source_record::reference_section_addresses(html, field.locator.clone())
        else {
            continue;
        };
        for reference in bundle
            .relationships
            .iter()
            .filter(|r| r.locator == field.locator)
        {
            let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { key }) =
                &reference.resolution
            else {
                continue;
            };
            // Count every resolved match, including those without an address.
            let address = addresses.get(&reference.ordinal);
            let identity = (field.locator.record.to_string(), key.to_string());
            targets
                .entry(identity)
                .and_modify(|entry| *entry = None)
                .or_insert_with(|| {
                    address.map(|address| {
                        (
                            &field.locator,
                            reference.occurrence_path.as_deref(),
                            address.clone(),
                        )
                    })
                });
        }
    }
    for route in routes {
        let Some(qualification) = route.qualification.as_mut() else {
            continue;
        };
        let Some(Some((locator, path, passage))) =
            targets.get(&(route.provider.clone(), route.target.clone()))
        else {
            continue;
        };
        let mut source = super::navigation(&locator.record, retrieval);
        source.field = Some(locator.field.clone());
        source.passage = Some((*passage).clone());
        let mut evidence =
            occurrence::evidence_view(EvidenceKind::RoutePrerequisiteRule, locator, *path);
        evidence.navigation = Some(Box::new(source));
        qualification.evidence.insert(0, evidence);
    }
    Ok(())
}

fn implies_subject(given: &ProficiencySubject, required: &ProficiencySubject) -> bool {
    use atlas_domain::SkillGroup::{AnyLore, AnySkill, RecallKnowledge};
    if given == required {
        return true;
    }
    let ProficiencySubject::SkillGroup { group } = required else {
        return false;
    };
    // Player Core skill actions, also listed in the pinned GM screen.
    match given {
        ProficiencySubject::Skill { name } => {
            *group == AnySkill
                || (*group == RecallKnowledge
                    && matches!(
                        name.as_str(),
                        "Arcana"
                            | "Crafting"
                            | "Medicine"
                            | "Nature"
                            | "Occultism"
                            | "Religion"
                            | "Society"
                    ))
        }
        ProficiencySubject::Lore { .. } | ProficiencySubject::SkillGroup { group: AnyLore } => {
            matches!(group, AnyLore | AnySkill | RecallKnowledge)
        }
        _ => false,
    }
}

fn covers(node: &Requirement, skill: &ProficiencySubject, rank: ProficiencyRank) -> bool {
    match &node.body {
        Fact::AnyOf { children } => children.iter().any(|child| covers(child, skill, rank)),
        Fact::Proficiency {
            subject, minimum, ..
        } => rank >= *minimum && implies_subject(skill, subject),
        _ => false,
    }
}

/// A choice can prove a disjunction without proving any single disjunct.
/// Only an exact predicate on this producer narrows its possible outcomes.
fn choice_meets(
    node: &Requirement,
    training: &atlas_record::progression::SkillChoiceGrant,
    trigger: Option<&Expression>,
) -> bool {
    if let Some(Expression::Choice {
        producer,
        option,
        value,
        parent: None,
        ..
    }) = trigger
        && Some(*producer) == training.producer
    {
        return training.options.get(*option).is_some_and(|skill| {
            matches!(skill,ProficiencySubject::Skill{name} if name.eq_ignore_ascii_case(value))
                && covers(node, skill, training.rank)
        });
    }
    !training.options.is_empty()
        && training
            .options
            .iter()
            .all(|skill| covers(node, skill, training.rank))
}

/// Prefer the producer and its upgrade, then a named skill, before
/// incidental Lore training that also satisfies a broad requirement.
fn training_evidence<'a>(
    node: &Requirement,
    skills: &'a AwardSkills,
    trigger: Option<&Expression>,
) -> Option<(&'a str, Option<usize>)> {
    let choice = skills
        .choices
        .iter()
        .find(|choice| choice_meets(node, choice, trigger))
        .map(|training| (training.field.as_str(), training.producer));
    if matches!(choice, Some((_, Some(_)))) {
        return choice;
    }
    skills
        .fixed
        .iter()
        .filter(|grant| covers(node, &grant.subject, grant.rank))
        .min_by_key(|grant| matches!(grant.subject, ProficiencySubject::Lore { .. }))
        .map(|grant| (grant.field.as_str(), None))
        .or(choice)
}

fn listing(route: &Occurrence) -> Option<(SourceContentLocator, &str)> {
    if !matches!(route.mechanism, Mechanism::ArchetypeFeat { .. }) {
        return None;
    }
    let evidence = route
        .evidence
        .iter()
        .find(|evidence| evidence.kind == EvidenceKind::ArchetypeListing)?;
    Some((
        SourceContentLocator {
            record: evidence.location.record.clone(),
            owners: evidence.location.owners.clone(),
            field: evidence.location.field.clone(),
        },
        evidence.occurrence.as_deref()?,
    ))
}

fn declared(route: &Occurrence) -> Option<&Declaration> {
    match &route.mechanism {
        Mechanism::DeclaredGrant { declaration } => declaration.as_deref(),
        _ => None,
    }
}

fn declaration(checked: &CheckedDeclaredGrant) -> Declaration {
    let timing = match checked.rechecks() {
        Some(true) => Timing::Rechecked,
        Some(false) => Timing::OnGrant,
        None => Timing::Unresolved,
    };
    let expression = checked.condition.clone().map(predicate::project);
    Declaration {
        substitution: None,
        in_memory_only: checked.in_memory_only,
        reevaluate_on_update: checked.reevaluate_on_update,
        description: expression
            .as_ref()
            .and_then(|expr| predicate::description(expr, timing)),
        expression: expression.map(Box::new),
        timing,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProofContext {
    Rule,
    PossibleException,
}

fn qualify(
    route: &Occurrence,
    provider_tree: &[Requirement],
    target_tree: &[Requirement],
    authored: Option<&Authored>,
    context: Option<ProofContext>,
    skills: &AwardSkills,
) -> ProgressionRouteQualificationView {
    let grant = declared(route);
    let timing = grant.map(|grant| grant.timing);
    let provider_checked_at_grant = matches!(route.mechanism, Mechanism::FixedGrant { .. })
        || (timing == Some(Timing::OnGrant) && context == Some(ProofContext::Rule));
    let mut policy = match authored {
        Some(Authored::Applies) => Policy::Applies,
        Some(Authored::Waived) => Policy::Waived,
        Some(Authored::Waive(_) | Authored::CountsAs(_) | Authored::AlternativeSkill { .. }) => {
            Policy::Adjusted
        }
        None => match route.mechanism {
            // Neither the provider nor the target establishes an aiuvarin
            // heritage. Keep the conditional attribute requirements visible.
            Mechanism::Selectable {
                selection: atlas_app_model::ProgressionSelectionView::MulticlassDedication { .. },
            } => Policy::Adjusted,
            Mechanism::ArchetypeFeat { .. } if context == Some(ProofContext::PossibleException) => {
                Policy::Unresolved
            }
            Mechanism::FixedGrant { .. }
            | Mechanism::ScheduledGrant { .. }
            | Mechanism::DeclaredGrant { .. }
                if !target_tree.is_empty() =>
            {
                Policy::Unresolved
            }
            _ => Policy::Applies,
        },
    };
    let mut waived_requirements = Vec::new();
    let mut established_premise = false;
    let mut waived = |leaf: &Requirement| {
        if let Some(Authored::CountsAs(premise)) = authored
            && is_record(leaf, &premise.to_string())
        {
            established_premise = true;
            return true;
        }

        let applies = match (authored, &leaf.body) {
            (
                Some(Authored::Waive(Clause::Trained(skill))),
                Fact::Proficiency {
                    subject: ProficiencySubject::Skill { name },
                    minimum: ProficiencyRank::Trained,
                    ..
                },
            ) => skill == name,
            (
                Some(Authored::Waive(Clause::Muse(muse))),
                Fact::Condition {
                    condition:
                        ProgressionConditionView::Projected(
                            ProgressionProjectedCondition::ClassOption {
                                record_key,
                                selector: atlas_domain::SelectedClassOption::BardMuse,
                            },
                        ),
                },
            ) => *record_key == muse.to_string(),
            _ => false,
        };
        if applies {
            waived_requirements.push(leaf.clone());
        }
        applies
    };
    let mut applicable = match policy {
        Policy::Waived => std::borrow::Cow::Borrowed(&[][..]),
        Policy::Adjusted => std::borrow::Cow::Owned(
            target_tree
                .iter()
                .filter_map(|node| remaining(node, &mut waived))
                .collect::<Vec<_>>(),
        ),
        _ => std::borrow::Cow::Borrowed(target_tree),
    };
    if let Some(Authored::AlternativeSkill {
        original,
        alternative,
        class,
    }) = authored
        && let Ok(provider) = RecordKey::parse(&route.provider)
    {
        let locator = SourceContentLocator {
            record: provider,
            owners: Vec::new(),
            field: "/system/description/value".into(),
        };
        let mut changed = false;
        for node in applicable.to_mut() {
            changed |= substitute(node, original, alternative, class, &locator);
        }
        if !changed {
            policy = Policy::Applies;
        }
    }
    match authored {
        Some(Authored::CountsAs(_)) if !established_premise => policy = Policy::Applies,
        Some(Authored::Waive(clause)) if waived_requirements.is_empty() => {
            policy = match clause {
                Clause::Muse(_) => Policy::Applies,
                Clause::Trained(_) => Policy::Unresolved,
            };
        }
        _ => {}
    }
    let expression = grant.and_then(|grant| grant.expression.as_deref());
    let check = expression
        .filter(|_| !applicable.is_empty())
        .filter(|expr| predicate::consistent(expr));
    let viable = !matches!(route.mechanism, Mechanism::DeclaredGrant { .. })
        || (grant.is_some()
            && timing != Some(Timing::Unresolved)
            && (expression.is_none() || check.is_some()));
    let mut fields = BTreeSet::new();
    let mut established = |needed: &Requirement| {
        if !viable || route.provider == route.target {
            return false;
        }
        is_record(needed, &route.provider)
            || check.is_some_and(|expr| stated_trigger(needed, expr))
            || training_evidence(needed, skills, check).is_some_and(|(field, producer)| {
                fields.insert(field.to_owned());
                if let Some(index) = producer {
                    fields.insert(format!("/system/rules/{index}"));
                }
                true
            })
    };
    let independent = applicable
        .iter()
        .filter_map(|node| remaining(node, &mut established))
        .collect::<Vec<_>>();
    let normal_entry = if !independent.is_empty()
        && viable
        && provider_checked_at_grant
        && route.provider != route.target
        && !provider_tree.is_empty()
        && check.is_none_or(|expr| predicate::permits_entry(expr, provider_tree))
    {
        let normal: Vec<_> = independent
            .iter()
            .filter_map(|node| {
                remaining(node, &mut |needed| {
                    provider_tree.iter().any(|premise| proves(premise, needed))
                })
            })
            .collect();
        (normal != independent).then(|| residual(policy, normal))
    } else {
        None
    };
    ProgressionRouteQualificationView {
        route_requirements: residual(policy, independent),
        entry_evidence: Vec::new(),
        normal_entry,
        prerequisite_policy: policy,
        waived_requirements,
        evidence: fields
            .into_iter()
            // A separate passage already cites written co-awards. A choice
            // in the description can also be the only training evidence.
            .filter(|field| skills.passage.is_none() || field != "/system/description/value")
            .filter_map(|field| {
                let locator = SourceContentLocator {
                    record: RecordKey::parse(&route.provider).ok()?,
                    owners: vec![],
                    field,
                };
                Some(occurrence::evidence_view(
                    EvidenceKind::Training,
                    &locator,
                    None,
                ))
            })
            .collect(),
    }
}

/// Only this residual gets the guarded alternative. The original leaf keeps
/// its authored source, identity and path. Synthetic nodes are local to the
/// route and do not imply any new global Graph edges.
fn substitute(
    node: &mut Requirement,
    original: &str,
    alternative: &str,
    class: &str,
    locator: &SourceContentLocator,
) -> bool {
    let (minimum, rank_label) = match &mut node.body {
        Fact::AllOf { children } | Fact::AnyOf { children } => {
            let mut changed = false;
            for child in children {
                changed |= substitute(child, original, alternative, class, locator);
            }
            return changed;
        }
        Fact::Proficiency {
            subject: ProficiencySubject::Skill { name },
            minimum,
            rank_label,
        } if name == original => (*minimum, rank_label.clone()),
        _ => return false,
    };
    let new = |suffix: &str, label: String, body| Requirement {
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
        Fact::Condition {
            condition: ProgressionConditionView::Projected(
                ProgressionProjectedCondition::ClassIs {
                    class: class.into(),
                },
            ),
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
    true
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

fn is_record(node: &Requirement, record: &str) -> bool {
    matches!(&node.body, Fact::Record { record_key, qualification } if qualification.is_identity() && record_key == record)
}

fn proves(premise: &Requirement, needed: &Requirement) -> bool {
    match (&premise.body, &needed.body) {
        (Fact::AnyOf { children }, _) => {
            !children.is_empty() && children.iter().all(|child| proves(child, needed))
        }
        (Fact::AllOf { children }, _) if children.iter().any(|child| proves(child, needed)) => true,
        (_, Fact::AnyOf { children }) => children.iter().any(|child| proves(premise, child)),
        (_, Fact::AllOf { children }) => {
            !children.is_empty() && children.iter().all(|child| proves(premise, child))
        }

        (
            Fact::AttributeMinimum { attribute, minimum },
            Fact::AttributeMinimum {
                attribute: required,
                minimum: threshold,
            },
        ) => attribute == required && minimum >= threshold,
        (
            Fact::Proficiency {
                subject, minimum, ..
            },
            _,
        ) => covers(needed, subject, *minimum),
        (Fact::Record { record_key, .. }, Fact::Record { .. }) => {
            is_record(premise, record_key) && is_record(needed, record_key)
        }
        _ => false,
    }
}

fn guaranteed_rank(
    rank: atlas_domain::ProficiencyState,
    comparison: Comparison,
) -> Option<ProficiencyRank> {
    match comparison {
        Comparison::Exact | Comparison::AtLeast => rank.earned(),
        Comparison::Above => {
            atlas_domain::ProficiencyState::from_value(u64::from(rank.value()) + 1)?.earned()
        }
        Comparison::Below | Comparison::AtMost => None,
    }
}

fn stated_trigger(needed: &Requirement, expr: &Expression) -> bool {
    match expr {
        Expression::Any { children } => {
            !children.is_empty() && children.iter().all(|child| stated_trigger(needed, child))
        }
        Expression::All { children } => children.iter().any(|child| stated_trigger(needed, child)),
        _ if matches!(&needed.body, Fact::AnyOf { .. }) => needed
            .children()
            .iter()
            .any(|child| stated_trigger(child, expr)),
        Expression::Option {
            family: atlas_domain::GrantOption::Familiar,
            ..
        } => matches!(
            needed.body,
            Fact::Companion {
                capability: atlas_domain::CompanionCapability::Familiar
            }
        ),
        Expression::SkillRank {
            skill,
            rank,
            comparison,
        } => guaranteed_rank(*rank, *comparison).is_some_and(|floor| {
            covers(
                needed,
                &ProficiencySubject::Skill {
                    name: skill.clone(),
                },
                floor,
            )
        }),
        _ => false,
    }
}

/// None represents a clause already true. A satisfied alternative satisfies its whole group.
fn remaining(
    node: &Requirement,
    covered: &mut impl FnMut(&Requirement) -> bool,
) -> Option<Requirement> {
    let children = node.children();
    if children.is_empty() && matches!(node.body, Fact::AllOf { .. } | Fact::AnyOf { .. }) {
        return Some(node.clone());
    }
    if covered(node) {
        return None;
    }
    let mut kept = match &node.body {
        Fact::AllOf { .. } => children
            .iter()
            .filter_map(|child| remaining(child, covered))
            .collect::<Vec<_>>(),
        Fact::AnyOf { .. } => {
            // Visit every branch so that exceptions retain every waived path.
            let mut satisfied = false;
            let kept = children
                .iter()
                .filter_map(|child| {
                    let rest = remaining(child, covered);
                    satisfied |= rest.is_none();
                    rest
                })
                .collect();
            if satisfied {
                return None;
            }
            kept
        }
        _ => return Some(node.clone()),
    };
    match kept.len() {
        0 => None,
        1 => kept.pop(),
        _ => Some(Requirement {
            identity: node.identity.clone(),
            body: match node.body {
                Fact::AllOf { .. } => Fact::AllOf { children: kept },
                _ => Fact::AnyOf { children: kept },
            },
            label: node.label.clone(),
            label_is_summary: node.label_is_summary,
            link_suffix: node.link_suffix.clone(),
            path: node.path.clone(),
            subject_key: node.subject_key.clone(),
            navigation: node.navigation.clone(),
            source_location: node.source_location.clone(),
            has_prerequisites: node.has_prerequisites,
        }),
    }
}

#[cfg(test)]
mod tests;
