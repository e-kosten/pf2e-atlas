//! Two daily slots may accept the very same feat. Preserve the slot witness
//! on each action and validate that witness before continuing a selection.
use super::*;

pub(super) const FIRST: &str = "first-daily-pick";

fn pick(domain: &SelectionDomain) -> Option<u8> {
    match domain.mechanism {
        AccessMechanism::Selectable {
            selection: AccessSelection::DailyFighterFeat { pick, .. },
            ..
        } => Some(pick),
        _ => None,
    }
}
pub(super) fn first(domains: &[SelectionDomain]) -> Option<&SelectionDomain> {
    domains
        .iter()
        .any(|d| pick(d) == Some(2))
        .then(|| domains.iter().find(|d| pick(d) == Some(1)))
        .flatten()
}
pub(super) fn remaining(domains: &[SelectionDomain], answers: &Answers, result: &mut Resolution) {
    if let Some(earlier) = answers.get(FIRST) {
        let mut allowed = BTreeSet::new();
        for d in domains {
            if pick(d) == Some(1) {
                result.excluded.extend(d.members.iter().cloned());
                continue;
            }
            for k in &d.members {
                if earlier.contains(&k.to_string()) {
                    result.excluded.insert(k.clone());
                } else {
                    allowed.insert(k.clone());
                }
            }
        }
        result.excluded.retain(|k| !allowed.contains(k));
        result.allowed = Some(allowed);
        result.first = earlier.first().cloned();
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::progression) struct Arrival {
    pub(in crate::progression) provider: RecordKey,
    pub(in crate::progression) pick: u8,
    pub(super) prior: Option<String>,
}
impl Arrival {
    fn title(&self) -> &'static str {
        if self.pick == 1 {
            "First daily feat"
        } else {
            "Second daily feat"
        }
    }
    pub(in crate::progression) fn previous(&self) -> Answers {
        self.prior
            .as_ref()
            .map(|prior| Answers::from([(FIRST.into(), BTreeSet::from([prior.clone()]))]))
            .unwrap_or_default()
    }
    pub(super) fn resolve(
        &self,
        reader: &ChoiceProjection<'_>,
        member: &RecordKey,
        result: &mut Resolution,
    ) -> AppServiceResult<()> {
        let domains = reader.selection_domains(&self.provider)?;
        if !domains
            .iter()
            .any(|d| pick(d) == Some(self.pick) && d.members.contains(member))
        {
            return Err(invalid());
        }
        if let Some(previous) = &self.prior
            && (self.pick != 2
                || previous == &member.to_string()
                || !first(&domains)
                    .is_some_and(|d| d.members.iter().any(|k| k.to_string() == *previous)))
        {
            return Err(invalid());
        }
        let target = ProgressionSubject::Record {
            record_key: self.provider.to_string(),
        };
        if self.prior.is_some() {
            result.exits.push(ProgressionLinkView {
                section: None,
                role: ProgressionLinkRole::Decision,
                title: "Return to second daily feat".into(),
                witness: "slot:return".into(),
                subject: target.clone(),
                visit_scope: Path {
                    target: target.clone(),
                    origin: None,
                    trace: Answers::new(),
                    arrival: None,
                    base: None,
                    answers: self.previous(),
                }
                .encode()?,
                option_count: None,
                qualifications: vec![],
            });
        }
        let mut previous = Answers::new();
        let paired = first(&domains).is_some();
        let title = if !paired {
            "Return to daily feat choices"
        } else if self.pick == 1 {
            previous.insert(FIRST.into(), BTreeSet::from([member.to_string()]));
            "Explore the second daily feat"
        } else {
            "View both daily choices"
        };
        let label = if paired { self.title() } else { "Daily feat" };
        result.daily_label = Some(format!("{label} · Until next daily preparations"));
        result.exits.push(ProgressionLinkView {
            section: None,
            role: ProgressionLinkRole::Decision,
            title: title.into(),
            witness: format!("slot:{}", self.pick),
            subject: target.clone(),
            visit_scope: Path {
                origin: None,
                target,
                answers: previous,
                base: None,
                trace: Answers::new(),
                arrival: None,
            }
            .encode()?,
            option_count: None,
            qualifications: vec![],
        });
        Ok(())
    }
}

fn actions(
    routes: &mut Vec<ProgressionAccessOccurrenceView>,
    total: &mut Option<usize>,
    first: Option<&String>,
) -> AppServiceResult<Vec<ProgressionLinkView>> {
    let mut actions = vec![];
    if first.is_some() {
        routes.retain(|route| {
            !matches!(
                route.mechanism,
                ProgressionAccessMechanismView::Selectable {
                    selection: AccessSelection::DailyFighterFeat { pick: 1, .. }
                }
            )
        });
    }
    for row in routes {
        let ProgressionAccessMechanismView::Selectable {
            selection:
                AccessSelection::DailyFighterFeat {
                    pick,
                    maximum_level,
                    ..
                },
        } = row.mechanism
        else {
            continue;
        };
        let target = ProgressionSubject::Record {
            record_key: row.target.clone(),
        };
        let arrival = Arrival {
            provider: RecordKey::parse(&row.provider).map_err(|_| invalid())?,
            pick,
            prior: first.cloned(),
        };
        let title = format!("{} · Level {} or lower", arrival.title(), maximum_level);
        let path = Path {
            origin: None,
            target: target.clone(),
            base: None,
            answers: Answers::new(),
            trace: Answers::new(),
            arrival: Some(arrival),
        };
        actions.push(ProgressionLinkView {
            section: None,
            title,
            role: ProgressionLinkRole::Decision,
            subject: target,
            witness: row.id.clone(),
            visit_scope: path.encode()?,
            option_count: *total,
            qualifications: row.notes.clone(),
        });
    }
    if actions.len() > 1 {
        *total = None
    }
    Ok(actions)
}

pub(in crate::progression) fn access(
    page: &mut ProgressionAccessPageView,
    first: Option<&String>,
) -> AppServiceResult<()> {
    for entry in &mut page.entries {
        if entry.actions.is_empty() {
            entry.actions = actions(&mut entry.routes, &mut entry.option_count, first)?;
        }
    }
    Ok(())
}
pub(in crate::progression) fn attach(
    result: &mut ProgressionResult,
    first: Option<&String>,
) -> AppServiceResult<()> {
    let graph = |page: &mut ProgressionGraphPageView| -> AppServiceResult<()> {
        for entry in &mut page.record_routes {
            if entry.actions.is_empty() {
                entry.actions = actions(&mut entry.routes, &mut entry.option_count, first)?;
            }
        }
        Ok(())
    };
    match result {
        ProgressionResult::Overview(view) => {
            if let Some(outgoing) = &mut view.outgoing {
                graph(outgoing)?
            }
            if let Some(pool) = &mut view.pool_preview {
                access(&mut pool.page, first)?
            }
        }
        ProgressionResult::Graph {
            direction: ProgressionPathDirection::Outgoing,
            page,
            ..
        } => graph(page)?,
        ProgressionResult::Pool(pool) => access(&mut pool.page, first)?,
        _ => {}
    }
    Ok(())
}
