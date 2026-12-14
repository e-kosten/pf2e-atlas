//! Opt-in audit of the real app-service readers on a private reference workspace.
use super::*;
use atlas_app_model::{
    ProgressionAccessOccurrenceView as Route, ProgressionConnectionScope as Scope,
};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Default)]
struct Audit {
    routes: BTreeMap<String, Value>,
    surfaces: BTreeMap<String, BTreeSet<String>>,
    issues: BTreeSet<String>,
    counts: BTreeMap<String, usize>,
}

impl Audit {
    fn observe(&mut self, route: &Route, surface: &str) {
        let mechanism = serde_json::to_value(&route.mechanism).unwrap();
        let kind = mechanism["kind"].as_str().unwrap();
        let witness = serde_json::to_string(&(
            &route.provider,
            &route.target,
            kind,
            route
                .evidence
                .iter()
                .map(|e| (&e.location, &e.occurrence))
                .collect::<Vec<_>>(),
            &route.id,
        ))
        .unwrap();
        let qualification = serde_json::to_value(&route.qualification).unwrap();
        if qualification.is_null() {
            self.issues
                .insert(format!("Missing qualification {witness}"));
        }
        let surfaces = self.surfaces.entry(witness.clone()).or_default();
        if !surfaces.insert(surface.to_string()) {
            self.issues.insert(format!("Repeated {surface} {witness}"));
        }
        if let Some(prior) = self.routes.get(&witness) {
            if prior != &qualification {
                self.issues
                    .insert(format!("Inconsistent projection {witness}"));
            }
            return;
        }
        self.routes.insert(witness, qualification);
    }

    fn check_graph(
        &mut self,
        reader: &AtlasRetrievalService,
        key: &RecordKey,
        direction: ProgressionPathDirection,
        scope: Scope,
    ) {
        let subject = ProgressionGraphSubject::Record {
            record_key: key.to_string(),
        };
        let surface = format!("{direction:?}/{scope:?}");
        let mut offset = 0;
        loop {
            let page = graph::page(reader, &subject, direction, offset, Some(scope)).unwrap();
            let routes = page
                .record_routes
                .iter()
                .flat_map(|row| &row.access)
                .chain(page.links.iter().map(|link| &link.route));
            for route in routes.filter_map(|path| path.occurrence.as_ref()) {
                self.observe(route, &surface);
            }
            let Some(next) = page.next_offset else { break };
            assert!(next > offset, "stalled {surface} {key}");
            offset = next;
        }
    }

    fn check_families(&mut self, reader: &AtlasRetrievalService, record: &SourceRecordSummary) {
        use atlas_app_model::ProgressionFamilyView as Family;
        let pools = match directory::family(reader, record).unwrap() {
            Family::Class { feat_pool, .. } | Family::Ancestry { feat_pool, .. } => vec![feat_pool],
            Family::Heritage { feat_pools, .. } => feat_pools,
            Family::Archetype { feat_pool } if feat_pool.groups.is_empty() => vec![],
            Family::Archetype { feat_pool } => {
                let mut after = None;
                loop {
                    let groups = access::archetype_feat_groups(reader, record, after).unwrap();
                    for group in groups.groups {
                        for route in group
                            .page
                            .entries
                            .iter()
                            .flat_map(|row| &row.access_occurrences)
                        {
                            self.observe(route, "Grouped");
                        }
                    }
                    let Some(level) = groups.next_after_level else {
                        break;
                    };
                    assert!(Some(level) > after);
                    after = Some(level);
                }
                vec![feat_pool]
            }
            Family::Other => vec![],
        };
        for pool in pools.into_iter().flat_map(|pool| pool.groups) {
            let mut offset = 0;
            loop {
                let contents = pool_page(reader, record, pool.clone(), offset)
                    .unwrap()
                    .contents;
                let ProgressionPoolContentsView::Access { page } = contents else {
                    panic!("unexpected family pool")
                };
                for route in page.entries.iter().flat_map(|row| &row.access_occurrences) {
                    self.observe(route, "Family");
                }
                let Some(next) = page.next_offset else { break };
                assert!(next > offset);
                offset = next;
            }
        }
        let mut offset = 0;
        loop {
            let page = ancestry_routes(reader, record, offset, true).unwrap();
            for route in page.entries.iter().flat_map(|row| &row.access_occurrences) {
                self.observe(route, "Ancestry");
            }
            let Some(next) = page.next_offset else { break };
            assert!(next > offset);
            offset = next;
        }
    }

    fn check_lists(&mut self, reader: &AtlasRetrievalService, record: &SourceRecordSummary) {
        for pool in access::pools(reader, record).unwrap() {
            let mut offset = 0;
            loop {
                let page = access::from_pool(reader, record, pool.kind, offset).unwrap();
                for route in page.entries.iter().flat_map(|row| &row.access_occurrences) {
                    self.observe(route, "Pool");
                }
                let Some(next) = page.next_offset else { break };
                assert!(next > offset);
                offset = next;
            }
        }
        let mut offset = 0;
        loop {
            let page = access::reverse(reader, record, offset).unwrap();
            for route in page.entries.iter().flat_map(|row| &row.access_occurrences) {
                self.observe(route, "Providers");
            }
            let Some(next) = page.next_offset else { break };
            assert!(next > offset);
            offset = next;
        }
    }
}

fn families(expr: &Value, counts: &mut BTreeMap<String, usize>) {
    if expr.is_null() {
        return;
    }
    let kind = expr["kind"].as_str().unwrap();
    let detail = ["reason", "family", "comparison"]
        .iter()
        .find_map(|key| expr[*key].as_str())
        .unwrap_or("group");
    *counts
        .entry(format!("predicate/{kind}/{detail}"))
        .or_default() += 1;
    families(&expr["child"], counts);
    for child in expr["children"].as_array().into_iter().flatten() {
        families(child, counts);
    }
}

fn passage(qualification: &Value) -> bool {
    qualification["evidence"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|e| !e["navigation"]["passage"].is_null())
}

#[test]
#[ignore = "requires an explicit private full-corpus index"]
fn audit_route_qualification() {
    let path = PathBuf::from(std::env::var_os("ATLAS_AUDIT_INDEX").expect("ATLAS_AUDIT_INDEX"));
    let output = PathBuf::from(std::env::var_os("ATLAS_AUDIT_REPORT").expect("ATLAS_AUDIT_REPORT"));
    let workspace = atlas_runtime::Workspace::at(&path).unwrap();
    let read = workspace
        .read(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    let keys = read.connection().prepare(
        "SELECT key FROM records WHERE source_type IN ('class','feat','background','ancestry','heritage')
         OR record_id IN (SELECT record_id FROM relationship_occurrences WHERE kind='DeclaredGrant' AND owners_json='[]')
         OR record_id IN (SELECT target_record_id FROM relationship_occurrences WHERE kind='DeclaredGrant' AND owners_json='[]')
         OR record_id IN (SELECT owner_record_id FROM progression_edges WHERE kind='feat_access')
         OR record_id IN (SELECT target_record_id FROM progression_edges WHERE kind='feat_access') ORDER BY key"
    ).unwrap().query_map([], |row| row.get::<_,String>(0)).unwrap()
        .map(|row| RecordKey::parse(&row.unwrap()).unwrap()).collect::<Vec<_>>();
    drop(read);
    let shards = std::thread::scope(|scope| {
        let handles = keys
            .chunks(keys.len().div_ceil(6))
            .map(|chunk| {
                let path = path.clone();
                scope.spawn(move || {
                    let runtime =
                        atlas_runtime::AtlasRuntime::resolve(atlas_runtime::AtlasRuntimeOptions {
                            overrides: atlas_runtime::AtlasPathOverrides {
                                index_path: Some(path),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .unwrap();
                    let reader = AtlasRetrievalService::from_index(
                        runtime.open_index().unwrap(),
                        atlas_domain::SearchProfileId::new("bge-base"),
                        None,
                    )
                    .unwrap();
                    let mut audit = Audit::default();
                    for (index, batch) in chunk.chunks(64).enumerate() {
                        if index % 8 == 0 {
                            eprintln!("{} {}/{}", chunk[0], index * 64, chunk.len());
                        }
                        let records = reader
                            .get_records(GetRecordsRequest { record_keys: batch })
                            .unwrap()
                            .records;
                        assert_eq!(records.len(), batch.len());
                        for record in &records {
                            for direction in [
                                ProgressionPathDirection::Outgoing,
                                ProgressionPathDirection::Incoming,
                            ] {
                                for scope in
                                    [Scope::Records, Scope::DeclaredGrants, Scope::NativeAncestry]
                                {
                                    audit.check_graph(&reader, &record.key, direction, scope);
                                }
                            }
                            audit.check_lists(&reader, record);
                            audit.check_families(&reader, record);
                        }
                    }
                    (reader.artifact_generation().unwrap(), audit)
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect::<Vec<_>>()
    });
    let generation = shards[0].0.clone();
    let mut audit = Audit::default();
    for (snapshot, shard) in shards {
        assert_eq!(generation, snapshot);
        audit.issues.extend(shard.issues);
        for (key, record) in shard.routes {
            if let Some(previous) = audit.routes.insert(key.clone(), record.clone())
                && previous != record
            {
                audit
                    .issues
                    .insert(format!("Inconsistent projection {key}"));
            }
        }
        for (key, surfaces) in shard.surfaces {
            audit.surfaces.entry(key).or_default().extend(surfaces);
        }
    }
    for (key, qualification) in &audit.routes {
        let witness: Value = serde_json::from_str(key).unwrap();
        let kind = witness[2].as_str().unwrap();
        let residual = &qualification["route_requirements"]["kind"];
        let condition = &qualification["trigger"]["expression"]["kind"];
        let policy = &qualification["prerequisite_policy"];
        *audit
            .counts
            .entry(format!("{kind}/{policy}/{residual}/{condition}"))
            .or_default() += 1;
        let expr = &qualification["trigger"]["expression"];
        families(expr, &mut audit.counts);
        let has_passage = passage(qualification);
        let target = witness[1].as_str().unwrap().split(':').next().unwrap();
        let provider = witness[0].as_str().unwrap().split(':').next().unwrap();
        let coverage = if has_passage {
            "passage"
        } else if qualification["trigger"].is_null() {
            "no_trigger"
        } else if qualification["trigger"]["description"].is_string() {
            "interpreted"
        } else if target == "conditionitems" || provider.ends_with("-effects") {
            "runtime_automation"
        } else {
            "missing_condition"
        };
        if coverage == "missing_condition"
            || residual.is_null()
            || (matches!(
                expr["reason"].as_str(),
                Some("evolution_branch" | "enhancement_branch")
            ) && !has_passage)
            || matches!(
                expr["reason"].as_str(),
                Some("unreadable_declaration" | "predicate_operator" | "predicate_depth")
            )
        {
            audit.issues.insert(format!("Missing coverage {key}"));
        }
        *audit
            .counts
            .entry(format!("coverage/{coverage}"))
            .or_default() += 1;
        if let Some(normal) = qualification["normal_entry"]["kind"].as_str() {
            *audit
                .counts
                .entry(format!("normal_entry/{normal}"))
                .or_default() += 1;
        }
        let surfaces = &audit.surfaces[key];
        for surface in surfaces {
            *audit
                .counts
                .entry(format!("surface/{surface}"))
                .or_default() += 1;
        }
        for scope in ["DeclaredGrants", "Records", "NativeAncestry"] {
            if surfaces.contains(&format!("Incoming/{scope}"))
                != surfaces.contains(&format!("Outgoing/{scope}"))
            {
                audit.issues.insert(format!("Direction mismatch {key}"));
            }
        }
    }
    let pin: Value = serde_json::from_str(include_str!(
        "../../../../dev-tools/source-contracts/source-pin.json"
    ))
    .unwrap();
    let report = json!({
        "pin":pin["commit"],"generation": generation,
        "candidate":std::env::var("ATLAS_AUDIT_CANDIDATE").unwrap(),
        "seeds":keys.len(),"total":audit.routes.len(),"counts":audit.counts,
        "issues":audit.issues,"surfaces":audit.surfaces,"routes":audit.routes
    });
    eprintln!(
        "{} routes, {} issues: {:?}",
        audit.routes.len(),
        audit.issues.len(),
        audit.counts
    );
    std::fs::write(output, serde_json::to_vec(&report).unwrap()).unwrap();
    if let Some(path) = std::env::var_os("ATLAS_AUDIT_BASELINE") {
        let baseline: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(baseline["generation"], report["generation"]);
        let prior = baseline["routes"].as_object().unwrap();
        let lost = prior
            .keys()
            .filter(|key| !audit.routes.contains_key(*key))
            .collect::<Vec<_>>();
        eprintln!(
            "{} new routes, {} missing",
            audit.routes.len() + lost.len() - prior.len(),
            lost.len()
        );
        assert!(lost.is_empty(), "missing witnesses: {:?}", lost.first());
        for (key, before) in prior {
            let after = &audit.routes[key];
            assert!(
                !passage(before) || passage(after) || after["trigger"]["description"].is_string(),
                "lost passage {key}"
            );
            assert!(
                before["trigger"]["description"].is_null()
                    || after["trigger"]["description"].is_string()
                    || passage(after),
                "lost condition {key}"
            );
            assert!(
                before["prerequisite_policy"] == "unresolved"
                    || after["prerequisite_policy"] != "unresolved",
                "lost policy {key}"
            );
        }
        let changed = audit
            .routes
            .iter()
            .filter(|(key, route)| baseline["routes"][key] != **route)
            .count();
        eprintln!("{changed} changed qualifications");
    }
    assert!(audit.issues.is_empty());
}
