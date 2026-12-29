//! A UUID can come from a different rule than its selecting prompt. Bind
//! each offer through the stored grant address, never its field path.
use super::*;
use crate::prepared_progression::{Key, bodies};

type Decisions = [(RecordKey, Decision)];

#[derive(Default)]
pub(super) struct Specializations {
    // Each key is the exact decision in this read's immutable selector order.
    members: BTreeMap<usize, BTreeSet<RecordKey>>,
}

fn direct(decision: &Decision) -> bool {
    decision.mode == Terms::Specialization && decision.choice.is_none() && decision.via.is_none()
}

fn producer(grant: &atlas_domain::Grant, index: usize) -> Option<usize> {
    let step = grant.steps.get(index)?;
    let option = grant.choice.as_ref()?.options.get(step.option?)?;
    option.slots.get(step.slot?)?.producer
}

fn source(decisions: &Decisions, provider: &RecordKey, position: usize) -> Option<usize> {
    let mut matches = decisions
        .iter()
        .enumerate()
        .filter(|(_, (key, d))| key == provider && direct(d) && d.positions.contains(&position));
    let (i, _) = matches.next()?;
    matches.next().is_none().then_some(i)
}

impl Specializations {
    pub(super) fn candidates(&self, decisions: &Decisions, index: usize) -> BTreeSet<RecordKey> {
        let (_, route) = &decisions[index];
        let origin = if let Some(provider) = &route.via {
            // A handoff must resolve to one direct declaration, even when
            // multiple specializations are offered by the same school.
            let mut positions = route
                .positions
                .iter()
                .map(|&p| source(decisions, provider, p));
            let Some(Some(i)) = positions.next() else {
                return BTreeSet::new();
            };
            if !positions.all(|p| p == Some(i)) || decisions[i].1.positions != route.positions {
                return BTreeSet::new();
            }
            i
        } else {
            index
        };
        self.members.get(&origin).cloned().unwrap_or_default()
    }
}

impl SqliteIndexReader {
    pub(super) fn specializations(
        &self,
        packs: &str,
        decisions: &Decisions,
        order: &mut OrderingData,
    ) -> Result<Specializations, IndexError> {
        // Only admitted selector sources enter this join. Check the target
        // pack separately and decode each referenced grant part once.
        let providers: BTreeSet<_> = decisions
            .iter()
            .filter(|(_, d)| direct(d))
            .map(|(key, _)| key)
            .collect();
        let mut result = Specializations::default();
        if providers.is_empty() {
            return Ok(result);
        }
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(&format!(
            "SELECT s.key,e.grant_part,e.step_index,r.key,r.level,r.name_lookup_key
             FROM json_each(?2) p CROSS JOIN records s ON s.key=p.value
             JOIN progression_edges e ON e.source_record_id=s.record_id AND e.owner_record_id=s.record_id
             JOIN records r ON r.record_id=e.target_record_id
             WHERE e.kind='award' AND e.role='offers' AND {}", admitted_pack("r", "?1")
        ))?;
        let mut rows = stmt.query([packs, &serde_json::to_string(&providers)?])?;
        let mut parts = BTreeSet::new();
        let mut offers = Vec::new();
        while let Some(row) = rows.next()? {
            let part: Key = (indexed_key(row.get(0)?)?, row.get(1)?);
            parts.insert(part.clone());
            offers.push((
                part,
                row.get(2)?,
                indexed_key(row.get(3)?)?,
                (row.get(4)?, row.get(5)?),
            ));
        }
        if parts.is_empty() {
            return Ok(result);
        }
        self.count_statement();
        let grants = bodies(self.native()?, &parts)?;
        for (part, step, target, sort) in offers {
            let Some(position) = producer(&grants[&part].grant, step) else {
                continue;
            };
            let Some(i) = source(decisions, &part.0, position) else {
                continue;
            };
            order.insert(target.clone(), sort);
            result.members.entry(i).or_default().insert(target);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn route(position: usize) -> Decision {
        Decision {
            choice: None,
            mode: Terms::Specialization,
            positions: vec![position],
            picks: 1,
            via: None,
            level: None,
        }
    }
    #[test]
    fn siblings_and_handoffs_are_isolated_in_either_order() {
        let school = RecordKey::parse("classfeatures:aYWPtW5T4Lx07Occ").unwrap();
        let runelord = RecordKey::parse("classfeatures:HYTaibaCGE85rhbZ").unwrap();
        let a = RecordKey::parse("classfeatures:Fh5Khtx5bgGpBeOu").unwrap();
        let b = RecordKey::parse("classfeatures:hzATJ1FV3lTPgeG9").unwrap();
        for order in [[0, 1], [1, 0]] {
            let mut decisions = vec![
                (
                    school.clone(),
                    Decision {
                        mode: Terms::Literal,
                        ..route(2)
                    },
                ),
                (school.clone(), route(order[0])),
                (school.clone(), route(order[1])),
                (
                    runelord.clone(),
                    Decision {
                        via: Some(school.clone()),
                        ..route(0)
                    },
                ),
            ];
            let mut domains = Specializations::default();
            for (p, target) in [a.clone(), b.clone()].into_iter().enumerate() {
                let i = source(&decisions, &school, p).unwrap();
                domains.members.insert(i, BTreeSet::from([target.clone()]));
                assert_eq!(domains.candidates(&decisions, i), BTreeSet::from([target]));
            }
            assert_eq!(
                domains.candidates(&decisions, 3),
                BTreeSet::from([a.clone()])
            );
            assert_eq!(source(&decisions, &school, 2), None);
            assert_eq!(source(&decisions, &runelord, 0), None);
            decisions.push((school.clone(), route(0)));
            assert_eq!(source(&decisions, &school, 0), None);
            assert!(domains.candidates(&decisions, 3).is_empty());
        }
    }
    #[test]
    fn a_missing_slot_never_borrows_a_sibling_producer() {
        let mut grant: atlas_domain::Grant = serde_json::from_value(serde_json::json!({
            "key":"/system/rules/1/uuid","choice":{"options":[{"slots":[{"producer":0,"position":null,"optional":false,
            "availability":null,"domain":{"records":["classfeatures:Fh5Khtx5bgGpBeOu"]}}],"picks":1,"distinct":false,"replacement":null}]},
            "steps":[{"timing":{"trigger":"acquisition","earliest_level":1},"option":0,"slot":0,"effects":[]}]
        })).unwrap();
        assert_eq!(producer(&grant, 0), Some(0));
        assert_eq!(producer(&grant, 1), None);
        grant.steps[0].slot = None;
        assert_eq!(producer(&grant, 0), None);
        grant.steps[0].slot = Some(1);
        assert_eq!(producer(&grant, 0), None);
    }
    #[test]
    #[ignore = "requires an explicit private full-corpus index"]
    fn runelord_keeps_all_seven_school_offers() {
        let path = std::path::PathBuf::from(std::env::var_os("ATLAS_AUDIT_INDEX").unwrap());
        let reader = crate::test_support::open_reader(&path).unwrap();
        let catalog = reader
            .build_catalog(Some(&BTreeSet::new()), None, false)
            .unwrap();
        let expected: BTreeSet<_> = [
            "Fh5Khtx5bgGpBeOu",
            "hzATJ1FV3lTPgeG9",
            "COMhWWNBJOdaJqp7",
            "MpZ0sdwMJ8fdZmtR",
            "GI09dKNZVCPdSGZC",
            "cz9fwc6KSkqxD3Nn",
            "wtPywk3wqEg3iYOP",
        ]
        .map(|id| RecordKey::parse(&format!("classfeatures:{id}")).unwrap())
        .into();
        for provider in [
            "classfeatures:aYWPtW5T4Lx07Occ",
            "classfeatures:HYTaibaCGE85rhbZ",
        ] {
            let route = catalog
                .routes
                .iter()
                .find(|r| {
                    r.provider.to_string() == provider && r.decision.mode == Terms::Specialization
                })
                .unwrap();
            assert_eq!(route.candidates, expected);
        }
    }
}
