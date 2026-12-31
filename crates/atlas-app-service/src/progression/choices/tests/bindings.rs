//! Round-trip every distinct binding through the paged source/option reads.
//! Base route membership is checked against the declarations in inventory.rs.
use super::*;
use crate::progression::{facts, qualification_audit};
use ProgressionPathDirection::{Incoming, Outgoing};
use atlas_record::progression::facts::{Target, consequences};
use atlas_search::facts::{OperandFamily, training_for};

#[derive(Default)]
struct Walk {
    scopes: BTreeSet<String>,
    filters: BTreeSet<(usize, Option<String>, Option<RecordKey>)>,
    visited: BTreeSet<(String, Option<String>)>,
    evidence: usize,
}

fn request(
    key: &str,
    scope: Option<String>,
    read: ProgressionSubjectRead,
) -> ProgressionSubjectRequest {
    ProgressionSubjectRequest {
        key: key.to_owned(),
        visit_scope: scope,
        artifact_generation: "audit".into(),
        read,
    }
}

// Work from checked facts and deity attributes. The member restricts the
// available sources. It does not collapse their catalog to one option.
pub(super) fn qualified(
    catalog: &BuildCatalog,
    route: &BuildRoute,
    scope: &ChoiceScope,
    member: &RecordKey,
) -> bool {
    if route.decision.mode == Terms::SpellSource {
        if scope.fact.is_some() {
            return false;
        }
        return match (scope.choice, &scope.prior) {
            (BuildChoice::Mystery, None) => true,
            (BuildChoice::Deity, Some(mystery)) => {
                if !catalog.from_provider(&route.provider).any(|parent| {
                    parent.decision.choice == Some(BuildChoice::Mystery)
                        && parent.candidates.contains(mystery)
                }) {
                    return false;
                }
                let parent = &catalog.members[mystery].spell_domains;
                let candidate = &catalog.members[member];
                candidate.faith.is_some()
                    && candidate
                        .spell_domains
                        .iter()
                        .chain(&candidate.alternate_spell_domains)
                        .any(|v| parent.contains(v))
            }
            _ => false,
        };
    }
    if let Some(prior) = &scope.prior {
        let Some(faith) = catalog.members[prior].faith.as_ref() else {
            return false;
        };
        if !catalog
            .from_provider(&route.provider)
            .any(|r| r.decision.mode == Terms::Champion && r.candidates.contains(prior))
        {
            return false;
        }
        return match catalog.members[member].sanctity.as_deref() {
            Some("holy") => faith.holy,
            Some("unholy") => faith.unholy,
            _ => true,
        };
    }
    scope.fact.as_deref().is_none_or(|fact| {
        atlas_search::facts::matches(fact, &route.provider, &route.decision, member, catalog)
    })
}

// Compare ordered, paged views to the original prerequisite addresses.
// The individual worship test can be entered through a narrower path than
// the general "follows a deity" requirement with the same key.
fn dependents(
    p: &ChoiceProjection<'_>,
    link: &ProgressionLinkView,
    subject: &str,
) -> BTreeSet<(String, String)> {
    use atlas_domain::{BuildCondition, DivineRequirement};
    use atlas_record::progression::facts::{INDIVIDUAL, INDIVIDUAL_LEAF, INDIVIDUAL_OWNER};
    let binding: serde_json::Value = link
        .visit_scope
        .as_deref()
        .map(|s| serde_json::from_str(s.strip_prefix("fact-v1:").unwrap()).unwrap())
        .unwrap_or_default();
    let follows = matches!(
        Target::from_key(subject),
        Some(Target::Condition(BuildCondition::Divine(
            DivineRequirement::FollowsADeity
        )))
    );
    let individual_only = binding["individual"] == true;
    let permits = binding["member"].as_str().is_none_or(|k| {
        let member = key(k);
        p.catalog.routes.iter().any(|r| {
            r.candidates.contains(&member)
                && atlas_search::facts::matches(
                    INDIVIDUAL,
                    &r.provider,
                    &r.decision,
                    &member,
                    &p.catalog,
                )
        })
    });
    let mut found = BTreeSet::new();
    let mut offset = 0;
    loop {
        let page = p.read_subject_dependents(subject, offset, 100).unwrap();
        assert!(
            !page.has_more || !page.entries.is_empty(),
            "no progress for {subject}"
        );
        offset += page.entries.len();
        for entry in page.entries {
            let record = entry.record_key.to_string();
            for path in entry.leaf_paths {
                if follows
                    && if record == INDIVIDUAL_OWNER {
                        !permits || path != INDIVIDUAL_LEAF
                    } else {
                        individual_only
                    }
                {
                    continue;
                }
                found.insert((record.clone(), path));
            }
        }
        if !page.has_more {
            break;
        }
    }
    found
}

impl Walk {
    fn sources(&mut self, projection: &ChoiceProjection<'_>, scope: ChoiceScope) {
        let token = scope.encode().unwrap();
        if !self.scopes.insert(token.clone()) {
            return;
        }
        let catalog = &projection.catalog;
        let mut expected = BTreeSet::new();
        for (i, route) in catalog
            .routes
            .iter()
            .enumerate()
            .filter(|(_, r)| r.decision.choice == Some(scope.choice))
        {
            let carried_by_class = catalog.routes.iter().any(|owner| {
                owner.decision.choice == Some(scope.choice)
                    && owner.provider.pack().as_str() == "classes"
                    && owner.decision.via.as_ref() == Some(&route.provider)
            });
            if carried_by_class && scope.provider.as_ref() != Some(&route.provider) {
                continue;
            }
            if scope.member.as_ref().map_or_else(
                || {
                    route
                        .candidates
                        .iter()
                        .any(|k| qualified(catalog, route, &scope, k))
                },
                |k| route.candidates.contains(k) && qualified(catalog, route, &scope, k),
            ) {
                expected.insert(i);
            }
        }
        assert!(!expected.is_empty(), "unwitnessed {token}");
        let mut offset = 0;
        loop {
            let req = request(
                scope.choice.id(),
                Some(token.clone()),
                ProgressionSubjectRead::ChoiceSources { offset },
            );
            let ProgressionSubjectResult::ChoiceSources { page, .. } =
                subject(projection, &req).unwrap_or_else(|e| panic!("{token} {e:?}"))
            else {
                unreachable!()
            };
            for source in page.entries {
                let selected =
                    ChoiceScope::parse(source.choice.visit_scope.as_deref().unwrap()).unwrap();
                assert_eq!(scope.member, selected.member);
                assert_eq!(scope.prior, selected.prior);
                assert_eq!(scope.fact, selected.fact);
                let active = selected.active(catalog).unwrap();
                assert_eq!(
                    source.provider.subject,
                    ProgressionSubject::Record {
                        record_key: active.provider.to_string()
                    }
                );
                let i = catalog
                    .routes
                    .iter()
                    .position(|r| std::ptr::eq(r.as_ref(), active))
                    .unwrap();
                assert!(expected.remove(&i), "extra or duplicate {i} for {token}");
                // The provider and actual filter determine the candidate set.
                // Different arrival members exercise all source permutations above.
                if self
                    .filters
                    .insert((i, scope.fact.clone(), scope.prior.clone()))
                {
                    let members = active
                        .candidates
                        .iter()
                        .filter(|k| qualified(catalog, active, &scope, k))
                        .collect::<BTreeSet<_>>();
                    assert_eq!(source.choice.option_count, Some(members.len()), "{token}");
                    if scope.fact.is_some() || scope.prior.is_some() {
                        let mut seen = BTreeSet::new();
                        loop {
                            let req = request(
                                scope.choice.id(),
                                source.choice.visit_scope.clone(),
                                ProgressionSubjectRead::ChoiceOptions { offset: seen.len() },
                            );
                            let ProgressionSubjectResult::ChoiceOptions { page, .. } =
                                subject(projection, &req)
                                    .unwrap_or_else(|e| panic!("{token} {e:?}"))
                            else {
                                unreachable!()
                            };
                            for row in page.entries {
                                let member = key(&row.navigation.record_key);
                                assert!(
                                    members.contains(&member) && seen.insert(member.clone()),
                                    "{token} {member}"
                                );
                                let bound =
                                    ChoiceScope::parse(&answer_scope(&row).unwrap()).unwrap();
                                assert_eq!(
                                    bound,
                                    ChoiceScope {
                                        member: Some(member),
                                        ..selected.clone()
                                    }
                                );
                            }
                            let Some(next) = page.next_offset else { break };
                            assert_eq!(next, seen.len());
                        }
                        assert_eq!(seen.len(), members.len(), "{token}");
                    }
                }
                offset += 1;
            }
            let Some(next) = page.next_offset else { break };
            assert_eq!(offset, next);
        }
        assert!(
            expected.is_empty(),
            "missing sources for {token}: {expected:?}"
        );
    }

    fn fact(&mut self, p: &ChoiceProjection<'_>, link: &ProgressionLinkView) {
        let ProgressionSubject::Requirement { key } = &link.subject else {
            return;
        };
        if !self.visited.insert((key.clone(), link.visit_scope.clone())) {
            return;
        }
        let read = |read| {
            facts::subject(p, &request(key, link.visit_scope.clone(), read))
                .unwrap_or_else(|e| panic!("{link:?}: {e:?}"))
                .unwrap_or_else(|| panic!("missing {link:?}"))
        };
        let ProgressionSubjectResult::Overview {
            incoming,
            outgoing,
            node,
            ..
        } = read(ProgressionSubjectRead::Overview {})
        else {
            unreachable!()
        };
        let mut evidence = dependents(p, link, key);
        let mut reverse = false;
        for (direction, mut page) in [(Incoming, *incoming), (Outgoing, *outgoing)] {
            loop {
                for item in page.facts {
                    if let ProgressionSubject::Choice { .. } = item.subject {
                        let scope =
                            ChoiceScope::parse(item.visit_scope.as_deref().unwrap()).unwrap();
                        self.sources(p, scope);
                        reverse = true;
                    }
                }
                for row in &page.dependents {
                    assert!(
                        !row.witnesses.is_empty(),
                        "{key} lacks witnesses at {}",
                        row.navigation.record_key
                    );
                    for witness in &row.witnesses {
                        let pair = (row.navigation.record_key.clone(), witness.path.clone());
                        assert!(evidence.remove(&pair), "unexpected {pair:?} for {link:?}");
                        self.evidence += 1;
                    }
                }
                let Some(offset) = page.next_offset else {
                    break;
                };
                let ProgressionSubjectResult::Connections { page: next, .. } =
                    read(ProgressionSubjectRead::Connections {
                        direction,
                        offset,
                        scope: None,
                    })
                else {
                    unreachable!()
                };
                assert!(next.next_offset.is_none_or(|n| n > offset));
                page = next;
            }
        }
        assert!(evidence.is_empty(), "missing {evidence:?} for {link:?}");
        assert!(reverse, "missing reverse decision {link:?}");
        for follow in &node.related {
            if follow.witness == format!("fact:{}", atlas_search::facts::INDIVIDUAL) {
                self.fact(p, follow);
            }
        }
    }
}

// Standard training is projected by the published grant. The candidate
// row and both directions of the grant must lead to the same path.
fn check_standard_grants(
    p: &ChoiceProjection<'_>,
    route: &BuildRoute,
    member: &RecordKey,
    scope: &ChoiceScope,
    links: &mut Vec<ProgressionLinkView>,
) {
    let candidate = candidate_page(
        p,
        &BTreeSet::from([member.clone()]),
        CandidateSource::Shared(route, scope, &p.answers),
        0,
        true,
    )
    .unwrap();
    let expected: Vec<_> = candidate.entries[0].facts.iter().filter(|l| {
                    matches!(&l.subject, ProgressionSubject::Requirement { key } if matches!(Target::from_key(key), Some(Target::Trained(_))))
                }).collect();
    assert!(!expected.is_empty());
    let mut offset = 0;
    let mut granted = Vec::new();
    loop {
        let mut result = ProgressionResult::Graph {
            subject: ProgressionSubject::Record {
                record_key: member.to_string(),
            },
            direction: Outgoing,
            offset,
            scope: Some(ProgressionConnectionScope::Outcomes),
            page: graph::record_paths(
                p,
                member,
                Outgoing,
                offset,
                Some(ProgressionConnectionScope::Outcomes),
                LIST_PAGE_SIZE,
                graph::Options::default(),
            )
            .unwrap(),
        };
        facts::record(p, member, Some((route, scope)), &mut result).unwrap();
        let ProgressionResult::Graph { page, .. } = result else {
            unreachable!()
        };
        granted.extend(page.links);
        let Some(next) = page.next_offset else { break };
        assert!(next > offset);
        offset = next;
    }

    let encoded = scope.encode().unwrap();
    for fact in expected {
        assert!(
            !links.iter().any(|l| l.subject == fact.subject),
            "duplicate grant {scope:?}: {fact:?}"
        );
        let ProgressionSubject::Requirement { key } = &fact.subject else {
            unreachable!()
        };
        let mut missing = granted
            .iter()
            .filter(|grant| {
                grant.neighbor.subject == fact.subject
                    && grant.neighbor.visit_scope == fact.visit_scope
            })
            .map(|grant| grant.route.id())
            .collect::<BTreeSet<_>>();
        assert!(
            !missing.is_empty(),
            "missing scoped grant {scope:?}: {fact:?}"
        );
        let mut offset = 0;
        loop {
            let read = ProgressionSubjectRead::Connections {
                direction: Incoming,
                offset,
                scope: None,
            };
            let req = request(key, fact.visit_scope.clone(), read);
            let mut result = facts::subject(p, &req).unwrap().unwrap();
            totals::subject(p, &mut result).unwrap();
            let ProgressionSubjectResult::Connections { page, .. } = result else {
                unreachable!()
            };
            if offset == 0 {
                let upstream = page
                    .facts
                    .iter()
                    .find(|link| link.role == ProgressionLinkRole::Decision)
                    .unwrap();
                let restricted =
                    ChoiceScope::parse(upstream.visit_scope.as_deref().unwrap()).unwrap();
                let count = route
                    .candidates
                    .iter()
                    .filter(|k| qualified(&p.catalog, route, &restricted, k))
                    .count();
                assert_eq!(upstream.option_count, Some(count), "{scope:?}");
            }
            for grant in page.links {
                if missing.remove(grant.route.id()) {
                    assert_eq!(
                        grant.neighbor.option_count, candidate.entries[0].option_count,
                        "{scope:?}"
                    );
                    assert_eq!(
                        grant.neighbor.visit_scope.as_ref(),
                        Some(&encoded),
                        "{fact:?}"
                    );
                }
            }
            let Some(next) = page.next_offset else { break };
            if missing.is_empty() {
                break;
            }
            assert!(next > offset);
            offset = next;
        }
        assert!(
            missing.is_empty(),
            "missing reverse grants {missing:?} for {scope:?}"
        );
        links.push(fact.clone());
    }
}

#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_restricted_bindings() {
    let reader =
        qualification_audit::audit_reader(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into());
    let p = ChoiceProjection::new(&reader).unwrap();
    let catalog = &p.catalog;
    let mut walk = Walk::default();
    let traditions = p
        .fact_operands(OperandFamily::Tradition)
        .unwrap()
        .iter()
        .filter_map(|k| Target::from_key(k))
        .collect::<Vec<_>>();
    for route in &catalog.routes {
        let Some(choice) = route.decision.choice else {
            continue;
        };
        for (base, members) in p.audit_domains(route) {
            assert_eq!(base.choice, choice);
            for member in &members {
                let scope = ChoiceScope {
                    member: Some(member.clone()),
                    ..base.clone()
                };
                walk.sources(&p, scope.clone());
                if route.decision.mode == Terms::Champion {
                    let prior = ChoiceScope {
                        choice: BuildChoice::Cause,
                        prior: Some(member.clone()),
                        member: None,
                        route: None,
                        ..scope.clone()
                    };
                    if catalog.from_provider(&route.provider).any(|r| {
                        r.decision.choice == Some(BuildChoice::Cause)
                            && r.candidates
                                .iter()
                                .any(|k| qualified(catalog, r, &prior, k))
                    }) {
                        walk.sources(&p, prior);
                    }
                }
                let Some(data) = catalog.members.get(member) else {
                    continue;
                };
                let mut links = facts::outcomes(&p, member, Some(route)).unwrap();
                if route.decision.mode == Terms::Standard
                    && !training_for(catalog, &route.decision, member).is_empty()
                {
                    check_standard_grants(&p, route, member, &scope, &mut links);
                    for term in training_for(catalog, &route.decision, member) {
                        let filtered = ChoiceScope {
                            fact: Some(Target::Trained(term.name).key().unwrap()),
                            ..scope.clone()
                        };
                        check_standard_grants(&p, route, member, &filtered, &mut Vec::new());
                    }
                }
                let mut operands = consequences(
                    &route.provider,
                    &route.decision,
                    member,
                    data,
                    &traditions,
                    catalog.member_training(member),
                );
                operands.extend(
                    training_for(catalog, &route.decision, member)
                        .into_iter()
                        .map(|term| Target::Trained(term.name)),
                );
                for target in operands {
                    let witness = format!("fact:{}", target.key().unwrap());
                    assert!(
                        links.iter().any(|l| l.witness == witness),
                        "{scope:?} lacks {witness}"
                    );
                }
                for link in &links {
                    if link.role == ProgressionLinkRole::Fact {
                        walk.fact(&p, link);
                    }
                }
            }
        }
    }
    assert!(!walk.scopes.is_empty());
    assert!(!walk.filters.is_empty());
    assert!(!walk.visited.is_empty());
    assert!(walk.evidence > 0);
    eprintln!(
        "{} bindings, {} source filters, {} fact visits, {} dependent occurrences",
        walk.scopes.len(),
        walk.filters.len(),
        walk.visited.len(),
        walk.evidence
    );
}

// The retrieval service can enumerate typed evidence independently of both
// renderers. Compare every occurrence, including multiple grants per owner.
#[test]
#[ignore = "requires a private ATLAS_AUDIT_INDEX"]
fn audit_contribution_witnesses() {
    let reader =
        qualification_audit::audit_reader(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap().into());
    let p = ChoiceProjection::new(&reader).unwrap();
    let mut seen = 0;
    let mut records = BTreeMap::new();
    for family in [
        OperandFamily::Language,
        OperandFamily::LanguageCount,
        OperandFamily::Assurance,
    ] {
        let previous = seen;
        for key in p.fact_operands(family).unwrap() {
            let verified = p.fact_contributions(&p.catalog, &key).unwrap();
            if verified.is_empty() {
                continue;
            }
            let mut expected = BTreeSet::new();
            let mut sources = BTreeMap::<String, Vec<_>>::new();
            for evidence in verified {
                let distinct = sources.entry(evidence.record.to_string()).or_default();
                if !distinct.contains(&evidence.source) {
                    distinct.push(evidence.source.clone());
                }
                let links = records
                    .entry(evidence.record.clone())
                    .or_insert_with(|| facts::outcomes(&p, &evidence.record, None).unwrap());
                let mut found = false;
                for link in links.iter().filter(|link| link.role==ProgressionLinkRole::Contribution &&
                    matches!(&link.subject,ProgressionSubject::Requirement{key:subject} if *subject==key)){
                    assert!(!link.qualifications.is_empty(),"{link:?}");
                    expected.insert((evidence.record.to_string(),link.witness.clone()));
                    found=true;
                }
                assert!(found, "missing contribution {evidence:?}");
            }
            for (owner, distinct) in sources {
                assert_eq!(
                    expected
                        .iter()
                        .filter(|(record, _)| *record == owner)
                        .count(),
                    distinct.len(),
                    "{owner} for {key}"
                );
            }
            let mut offset = 0;
            loop {
                let page = match facts::subject(
                    &p,
                    &request(
                        &key,
                        None,
                        ProgressionSubjectRead::Connections {
                            direction: Incoming,
                            offset,
                            scope: None,
                        },
                    ),
                )
                .unwrap()
                .unwrap()
                {
                    ProgressionSubjectResult::Connections { page, .. } => page,
                    _ => unreachable!(),
                };
                for link in page
                    .facts
                    .into_iter()
                    .filter(|l| l.role == ProgressionLinkRole::Contribution)
                {
                    let ProgressionSubject::Record { record_key } = link.subject else {
                        unreachable!()
                    };
                    assert!(
                        expected.remove(&(record_key.clone(), link.witness.clone())),
                        "unexpected {record_key} {} for {key}",
                        link.witness
                    );
                    assert!(!link.qualifications.is_empty());
                    seen += 1;
                }
                let Some(next) = page.next_offset else { break };
                assert!(next > offset);
                offset = next;
            }
            assert!(
                expected.is_empty(),
                "missing reverse contributions for {key}: {expected:?}"
            );
        }
        assert!(seen > previous, "missing contribution family");
    }
    eprintln!(
        "{seen} contribution witnesses across {} records",
        records.len()
    );
}
