//! Opt-in audit of the real app-service readers on a private reference workspace.
use super::*;
use atlas_app_model::{
    ProgressionAccessEntryView, ProgressionAccessOccurrenceView as Route,
    ProgressionAccessPageView, ProgressionConnectionScope as Scope, ProgressionRequirementCoverage,
};
use atlas_record::progression::EntryTest;
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Default)]
struct Audit {
    routes: BTreeMap<String, Value>,
    details: BTreeMap<String, BTreeMap<String, Value>>,
    text_leaves: BTreeMap<String, Vec<ProgressionRequirementView>>,
    surfaces: BTreeMap<String, BTreeSet<String>>,
    issues: BTreeSet<String>,
    counts: BTreeMap<String, usize>,
}

fn check_entry_evidence(route: &Route) {
    use atlas_app_model::{
        ProgressionEntryEvidenceKind as Kind, ProgressionRouteLevelView as Level,
    };
    fn contains(tree: &[ProgressionRequirementView], path: &str) -> bool {
        tree.iter()
            .any(|node| node.path == path || contains(node.children(), path))
    }
    let Some(q) = route.qualification.as_ref() else {
        return;
    };
    let mut paths = BTreeSet::new();
    for fact in &q.entry_evidence {
        assert!(
            paths.insert(&fact.path),
            "repeated entry evidence {}",
            route.id
        );
        assert_eq!(fact.source.record.to_string(), route.provider);
        assert!(contains(q.route_requirements.applicable(), &fact.path));
        assert_eq!(
            contains(q.at_normal_entry().applicable(), &fact.path),
            fact.kind == Kind::PriorCompanionGrant,
            "entry evidence {}",
            route.id
        );
        match (fact.kind, route.route_level) {
            (Kind::StartingSkill, Some(Level::Printed {})) => {
                assert_eq!(fact.level, 1);
                assert_eq!(fact.support.record_key, route.provider);
                assert!(
                    fact.source
                        .field
                        .starts_with("/system/trainedSkills/value/")
                );
            }
            (_, Some(Level::Printed {})) => {
                assert!(fact.level < route.printed_level.unwrap());
                assert!(fact.source.field.starts_with("/system/items/"));
            }
            (Kind::PriorCompanionGrant, Some(Level::Offered { level })) => {
                assert!(fact.level < level);
                assert_eq!(fact.support.record_key, route.provider);
            }
            _ => panic!("unexpected entry evidence {}", route.id),
        }
    }
}

impl Audit {
    fn observe(&mut self, route: &Route, surface: &str) {
        check_entry_evidence(route);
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
        let mut qualification = serde_json::to_value(&route.qualification).unwrap();
        if qualification.is_null() {
            self.issues
                .insert(format!("Missing qualification {witness}"));
        }
        if kind == "declared_grant" {
            if route.award.is_none() {
                self.issues.insert(format!("Missing declaration {witness}"));
            }
            qualification["declaration"] = serde_json::to_value(&route.award).unwrap();
        }
        let mut details = serde_json::to_value(route).unwrap();
        details.as_object_mut().unwrap().remove("qualification");
        self.details
            .entry(witness.clone())
            .or_default()
            .insert(surface.into(), details);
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

    /// Check standalone clauses too, including records with no indexed access routes.
    fn check_text(&mut self, reader: &AtlasRetrievalService, keys: &[RecordKey]) {
        use atlas_app_model::ProgressionRequirementBody as Kind;
        let projection = RequirementProjection::load(reader, keys).unwrap();
        for (key, record) in &projection.records {
            let (tree, _) = projection.tree(key);
            let mut pending: Vec<_> = tree.iter().rev().collect();
            let mut leaves = Vec::new();
            for (index, clause) in record.requirements.iter().enumerate() {
                clause.visit_nodes(index, |expression, path, _, _| {
                    let EntryCondition::Test(EntryTest::Unresolved { text }) = expression else {
                        return;
                    };
                    let leaf = loop {
                        let node = pending.pop().expect("missing source clause");
                        if matches!(node.body, Kind::AuthoredText {} | Kind::Unavailable {}) {
                            break node;
                        }
                        pending.extend(node.children().iter().rev());
                    };
                    assert_eq!(&leaf.label, text, "{key}");
                    assert_eq!(leaf.path, path, "{key}");
                    assert_eq!(
                        leaf.source_location,
                        Some(crate::projection::content_location(clause.locator.clone()))
                    );
                    assert!(leaf.subject_key.is_none() && leaf.navigation.is_none());
                    let category = match leaf.body {
                        Kind::AuthoredText {} => "text/authored",
                        Kind::Unavailable {} => "text/unavailable",
                        _ => panic!("incorrect source clause fact for {key} {path}"),
                    };
                    *self.counts.entry(category.into()).or_default() += 1;
                    leaves.push(leaf.clone());
                });
            }
            if !leaves.is_empty() {
                self.text_leaves.insert(key.to_string(), leaves);
            }
        }
    }

    fn check_graph(
        &mut self,
        reader: &AtlasRetrievalService,
        key: &RecordKey,
        direction: ProgressionPathDirection,
        scope: Scope,
    ) {
        let surface = format!("{direction:?}/{scope:?}");
        self.check_pages(&surface, |offset, limit| {
            let page = graph::record_paths(
                reader,
                key,
                direction,
                offset,
                Some(scope),
                limit,
                Default::default(),
            )
            .unwrap();
            let routes = page
                .record_routes
                .into_iter()
                .flat_map(|row| row.routes)
                .chain(
                    page.links
                        .into_iter()
                        .filter_map(|link| link.route.into_occurrence()),
                )
                .collect();
            (routes, page.next_offset)
        });
    }

    // Only multi-page reads can change membership across the two page budgets.
    fn check_pages(
        &mut self,
        surface: &str,
        read: impl Fn(usize, usize) -> (Vec<Route>, Option<usize>),
    ) {
        let collect = |limit| {
            let mut offset = 0;
            let mut routes = Vec::new();
            loop {
                let (page, next) = read(offset, limit);
                routes.extend(page);
                let Some(next) = next else { break };
                assert!(next > offset, "stalled {surface}");
                offset = next;
            }
            (routes, offset)
        };
        let (routes, last) = collect(PAGE_SIZE);
        if last > 0 {
            let (list, _) = collect(LIST_PAGE_SIZE);
            assert_eq!(
                routes, list,
                "List and embedded pages disagree on {surface}"
            );
            *self.counts.entry(format!("paged/{surface}")).or_default() += 1;
        }
        for route in &routes {
            self.observe(route, surface);
        }
    }

    fn check_families(&mut self, reader: &AtlasRetrievalService, record: &SourceRecordSummary) {
        use ProgressionFeatGroupSelection as Selection;
        for descriptor in directory::family(reader, record, false).unwrap().feat_pools {
            let pool = descriptor.pool;
            let read = |selection, list_page| {
                let mut offset = 0;
                let mut rows = Vec::new();
                loop {
                    let request = ProgressionRead::FeatGroups {
                        include_entry_requirements: false,
                        pool: pool.clone(),
                        selection,
                        offset,
                    };
                    let limit = progression_page_limit(&request, list_page).unwrap();
                    let page = check_access(
                        reader,
                        &record.key,
                        |projection| {
                            access::feat_groups(
                                projection,
                                record,
                                pool.clone(),
                                selection,
                                offset,
                                limit,
                            )
                            .unwrap()
                        },
                        |page| {
                            page.groups
                                .iter_mut()
                                .flat_map(|group| &mut group.entries)
                                .collect()
                        },
                    );
                    for group in page.groups {
                        match selection {
                            Selection::Any {} => {}
                            Selection::Level { level } => assert_eq!(group.level, Some(level)),
                            Selection::Unlisted {} => assert_eq!(group.level, None),
                        }
                        rows.extend(group.entries.into_iter().map(|entry| (group.level, entry)));
                    }
                    let Some(next) = page.next_offset else { break };
                    assert_eq!(next, offset + limit);
                    assert_eq!(next, rows.len());
                    offset = next;
                }
                assert!(!rows.is_empty());
                rows
            };
            let [Selection::Any {}, exact @ ..] = descriptor.selections.as_slice() else {
                panic!("missing Any selection for {} {pool:?}", record.key);
            };
            let all = read(Selection::Any {}, true);
            assert_eq!(
                all,
                read(Selection::Any {}, false),
                "group paging for {} {pool:?}",
                record.key
            );
            for list_page in [false, true] {
                let partitions = exact
                    .iter()
                    .flat_map(|&selection| read(selection, list_page))
                    .collect::<Vec<_>>();
                assert_eq!(all, partitions, "partitions for {} {pool:?}", record.key);
                let surface = if list_page { "Grouped" } else { "Family" };
                let rows = if list_page { &all } else { &partitions };
                for route in rows.iter().flat_map(|(_, row)| &row.routes) {
                    self.observe(route, surface);
                }
            }
        }
    }

    fn check_access_pages(
        &mut self,
        reader: &AtlasRetrievalService,
        anchor: &RecordKey,
        surface: &str,
        read: impl Fn(
            &mut access::Projection<'_>,
            usize,
            usize,
        ) -> AppServiceResult<ProgressionAccessPageView>,
    ) {
        self.check_pages(surface, |offset, limit| {
            let page = check_access(
                reader,
                anchor,
                |projection| read(projection, offset, limit).unwrap(),
                |page| page.entries.iter_mut().collect(),
            );
            (
                page.entries
                    .into_iter()
                    .flat_map(|entry| entry.routes)
                    .collect(),
                page.next_offset,
            )
        });
    }

    fn check_lists(&mut self, reader: &AtlasRetrievalService, record: &SourceRecordSummary) {
        for pool in access::pools(reader, record, Default::default()).unwrap() {
            self.check_access_pages(reader, &record.key, "Pool", |projection, offset, limit| {
                access::from_pool(projection, record, pool.kind, offset, limit)
            });
        }
        self.check_access_pages(
            reader,
            &record.key,
            "Providers",
            |projection, offset, limit| access::reverse(projection, record, offset, limit),
        );
        self.check_access_pages(
            reader,
            &record.key,
            "Ancestry",
            |projection, offset, limit| {
                access::ancestry_routes(projection, record, offset, true, limit)
            },
        );
    }
}

fn check_access<P: PartialEq + std::fmt::Debug>(
    reader: &AtlasRetrievalService,
    anchor: &RecordKey,
    read: impl Fn(&mut access::Projection<'_>) -> P,
    entries: impl Fn(&mut P) -> Vec<&mut ProgressionAccessEntryView>,
) -> P {
    let anchor = anchor.to_string();
    let mut compact_projection = access::Projection::new(reader, false, Default::default());
    let mut compact = read(&mut compact_projection);
    if entries(&mut compact).is_empty() {
        return compact;
    }
    let mut full_projection = access::Projection::new(reader, true, Default::default());
    let mut full = read(&mut full_projection);
    assert_eq!(
        compact_projection.capabilities, full_projection.capabilities,
        "{anchor}"
    );
    let rows = entries(&mut full);
    let keys = rows
        .iter()
        .map(|entry| RecordKey::parse(&entry.navigation.record_key).unwrap())
        .collect::<Vec<_>>();
    let ordinary = RequirementProjection::load(reader, &keys).unwrap();
    for (key, entry) in keys.iter().zip(rows) {
        let ProgressionRequirementCoverage::Included {
            tree, witnesses, ..
        } = std::mem::replace(
            &mut entry.requirements,
            ProgressionRequirementCoverage::Omitted,
        )
        else {
            panic!("missing full tree for {anchor} → {key}")
        };
        assert_eq!(
            tree,
            ordinary.tree(key).0,
            "ordinary requirements for {key}"
        );
        let mut pending = tree.iter().rev().collect::<Vec<_>>();
        let mut matches = Vec::new();
        while let Some(node) = pending.pop() {
            if node
                .navigation
                .as_ref()
                .is_some_and(|link| link.record_key == anchor)
            {
                matches.push(&node.path);
            }
            pending.extend(node.children().iter().rev());
        }
        assert_eq!(
            matches,
            witnesses.iter().map(|w| &w.path).collect::<Vec<_>>(),
            "witnesses for {anchor} → {key}"
        );
    }
    assert_eq!(compact, full, "detail changed access page for {anchor}");
    compact
}

/// Occurrence IDs identify a row only within one generation. Use every
/// authored coordinate across generations, rejecting ambiguous comparisons.
fn route_keys(report: &Value, same_generation: bool) -> BTreeMap<String, &str> {
    let mut keys = BTreeMap::new();
    for witness in report["routes"].as_object().unwrap().keys() {
        let key = if same_generation {
            witness.clone()
        } else {
            let (provider, target, kind, locations, _id): (String, String, String, Value, String) =
                serde_json::from_str(witness).unwrap();
            // Two picks can offer the same target from one source paragraph.
            // Only the authored pick distinguishes them across generations.
            let mut pick = None;
            for detail in report["details"][witness].as_object().unwrap().values() {
                if let Some(number) = detail.pointer("/mechanism/selection/pick") {
                    let number = number.as_u64().unwrap();
                    assert_eq!(
                        *pick.get_or_insert(number),
                        number,
                        "conflicting picks {witness}"
                    );
                }
            }
            serde_json::to_string(&(provider, target, kind, locations, pick)).unwrap()
        };
        assert!(
            keys.insert(key, witness.as_str()).is_none(),
            "ambiguous occurrence {witness}"
        );
    }
    keys
}

/// The control represented equivalent journal listings with exactly one
/// authored address. Require that exact witness to survive on one distinct
/// offer. Extra corroboration may sort before or after it. Keep the full
/// address set on both reports and reject reused or ambiguous witnesses.
fn match_listing_support<'a>(
    prior: &BTreeMap<String, &str>,
    current: BTreeMap<String, &'a str>,
) -> BTreeMap<String, &'a str> {
    let mut aligned = BTreeMap::new();
    for (key, witness) in current {
        let mut candidate: Value = serde_json::from_str(&key).unwrap();
        let mut matches = Vec::new();
        if candidate[2] == "archetype_feat"
            && let Some(locations) = candidate[3].take().as_array()
            && locations.len() > 1
        {
            for address in locations {
                candidate[3] = json!([address]);
                let historical = serde_json::to_string(&candidate).unwrap();
                if prior.contains_key(&historical) {
                    matches.push(historical);
                }
            }
        }
        if prior.contains_key(&key) {
            matches.push(key.clone());
        }
        assert!(matches.len() <= 1, "collapsed distinct listings for {key}");
        assert!(
            aligned
                .insert(matches.pop().unwrap_or(key), witness)
                .is_none(),
            "reused listing support for {witness}"
        );
    }
    aligned
}

#[test]
fn historical_listing_requires_the_exact_source_and_occurrence() {
    let key = |addresses: Value| {
        json!(["provider", "target", "archetype_feat", addresses, null]).to_string()
    };
    let old = key(json!([["page", "/2"]]));
    let prior = BTreeMap::from([(old.clone(), "before")]);
    let lookup =
        |addresses| match_listing_support(&prior, BTreeMap::from([(key(addresses), "after")]));
    assert_eq!(
        lookup(json!([["page", "/1"], ["page", "/2"]]))[&old],
        "after"
    );
    assert!(!lookup(json!([["page", "/1"], ["different", "/2"]])).contains_key(&old));
    assert!(!lookup(json!([["page", "/1"], ["page", "/3"]])).contains_key(&old));
}

#[test]
fn repeated_offers_match_by_pick_across_generations() {
    let report = |ids: [&str; 2]| {
        let mut report = json!({"routes": {}, "details": {}});
        for (index, id) in ids.into_iter().enumerate() {
            let witness =
                json!(["provider", "target", "selectable", ["same field"], id]).to_string();
            report["routes"][&witness] = json!({});
            report["details"][&witness] = json!({
                "Incoming/Records": {"mechanism": {"selection": {"pick": index + 1}}}
            });
        }
        report
    };
    let before = report(["a", "b"]);
    let after = report(["d", "c"]);
    let first = route_keys(&before, false);
    let second = route_keys(&after, false);
    assert_eq!(first.len(), 2);
    assert!(first.keys().eq(second.keys()));
    assert_ne!(route_keys(&before, true), route_keys(&after, true));
    for (key, old) in first {
        assert_eq!(before["details"][old], after["details"][second[&key]]);
    }
}

fn has_unavailable_leaf(nodes: &Value) -> bool {
    nodes.as_array().into_iter().flatten().any(|node| {
        node["body"]["kind"] == "unavailable" || has_unavailable_leaf(&node["body"]["children"])
    })
}

fn test_kind(expr: &Value) -> &Value {
    if expr["kind"] == "test" {
        &expr["value"]
    } else {
        expr
    }
}

fn families(expr: &Value, counts: &mut BTreeMap<String, usize>) {
    if expr.is_null() {
        return;
    }
    let test = test_kind(expr);
    let kind = test["kind"].as_str().unwrap();
    let detail = ["reason", "family", "comparison"]
        .iter()
        .find_map(|key| test[*key].as_str())
        .unwrap_or("group");
    *counts
        .entry(format!("predicate/{kind}/{detail}"))
        .or_default() += 1;
    match kind {
        "not" => families(&expr["value"], counts),
        "all" | "any" => {
            for child in expr["value"].as_array().unwrap() {
                families(child, counts);
            }
        }
        "choice" => families(&test["parent"], counts),
        _ => {}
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
    // Prepared awards can have endpoints outside the character packs (such
    // as deity spell lists) with no matching Foundry GrantItem occurrence.
    // Exercise both directions even if neither endpoint was a prior seed.
    let keys = read.connection().prepare(
        "SELECT key FROM records WHERE source_type IN ('class','feat','background','ancestry','heritage')
         OR record_id IN (SELECT record_id FROM relationship_occurrences WHERE kind='DeclaredGrant' AND owners_json='[]')
         OR record_id IN (SELECT target_record_id FROM relationship_occurrences WHERE kind='DeclaredGrant' AND owners_json='[]')
         OR record_id IN (SELECT owner_record_id FROM progression_edges WHERE kind='feat_access')
         OR record_id IN (SELECT target_record_id FROM progression_edges WHERE kind='feat_access')
         OR record_id IN (SELECT source_record_id FROM progression_edges WHERE kind='award')
         OR record_id IN (SELECT target_record_id FROM progression_edges WHERE kind='award')
         ORDER BY key"
    ).unwrap().query_map([], |row| row.get::<_,String>(0)).unwrap()
        .map(|row| RecordKey::parse(&row.unwrap()).unwrap()).collect::<Vec<_>>();
    drop(read);
    let shards = std::thread::scope(|scope| {
        let handles = keys
            .chunks(keys.len().div_ceil(6))
            .map(|chunk| {
                let path = path.clone();
                scope.spawn(move || {
                    let reader = audit_reader(path);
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
                        audit.check_text(&reader, batch);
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
        audit.text_leaves.extend(shard.text_leaves);
        for (key, details) in shard.details {
            audit.details.entry(key).or_default().extend(details);
        }
        for (category, count) in shard.counts {
            *audit.counts.entry(category).or_default() += count;
        }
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
    let mut branch_sources = BTreeSet::new();
    for (key, qualification) in &audit.routes {
        let witness: Value = serde_json::from_str(key).unwrap();
        let kind = witness[2].as_str().unwrap();
        let details = &audit.details[key];
        for evidence in qualification["entry_evidence"]
            .as_array()
            .into_iter()
            .flatten()
        {
            *audit
                .counts
                .entry(format!("entry/{}", evidence["kind"]))
                .or_default() += 1;
        }
        let mut printed_levels = details.values().map(|route| &route["printed_level"]);
        if let Some(level) = printed_levels.next()
            && printed_levels.any(|other| other != level)
        {
            audit
                .issues
                .insert(format!("Different printed levels for {key}"));
        }
        let residual = &qualification["route_requirements"]["kind"];
        for context in ["route_requirements", "normal_entry"] {
            let result = &qualification[context];
            if result["kind"] == "incomplete" && !has_unavailable_leaf(&result["requirements"]) {
                audit.issues.insert(format!(
                    "Intact wording marked incomplete in {context} {key}"
                ));
            }
        }
        let condition = &test_kind(&qualification["declaration"]["condition"])["kind"];
        let policy = &qualification["prerequisite_policy"];
        *audit
            .counts
            .entry(format!("{kind}/{policy}/{residual}/{condition}"))
            .or_default() += 1;
        let expr = &qualification["declaration"]["condition"];
        families(expr, &mut audit.counts);
        let expr = test_kind(expr);
        let has_passage = passage(qualification);
        if matches!(expr["family"].as_str(), Some("evolution" | "enhancement")) {
            // Distinct branch references can share a section address.
            let evidence = qualification["evidence"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| !e["navigation"]["passage"].is_null())
                .expect("authored branch passage");
            let path = evidence["occurrence"]
                .as_str()
                .expect("authored branch reference");
            assert!(
                branch_sources.insert((witness[0].as_str().unwrap().to_owned(), path)),
                "reused branch reference {key}"
            );
        }
        let target = witness[1].as_str().unwrap().split(':').next().unwrap();
        let provider = witness[0].as_str().unwrap().split(':').next().unwrap();
        let coverage = if has_passage {
            "passage"
        } else if expr.is_null() {
            "no_trigger"
        } else if qualification["declaration"]["description"].is_string() {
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
                Some(
                    "unreadable_declaration"
                        | "predicate_operator"
                        | "predicate_limit"
                        | "cyclic_choice"
                )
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
        if surfaces.contains("Grouped") != surfaces.contains("Family") {
            audit
                .issues
                .insert(format!("Grouped and exact level pages disagree for {key}"));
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
        "text_leaves":audit.text_leaves,"details":audit.details,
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
        assert_eq!(baseline["pin"], report["pin"]);
        assert_eq!(baseline["seeds"], report["seeds"]);
        let same = baseline["generation"] == report["generation"];
        eprintln!(
            "comparing {} to {}",
            baseline["generation"], report["generation"]
        );
        let prior = route_keys(&baseline, same);
        let current = route_keys(&report, same);
        let current = if same {
            current
        } else {
            match_listing_support(&prior, current)
        };
        let mut changed = 0;
        for (key, old) in &prior {
            let new = current
                .get(key)
                .unwrap_or_else(|| panic!("missing occurrence {key}"));
            assert_eq!(
                baseline["surfaces"][*old], report["surfaces"][*new],
                "surfaces {key}"
            );
            let before = &baseline["routes"][*old];
            let after = &report["routes"][*new];
            changed += usize::from(before != after);
            assert!(
                !passage(before)
                    || passage(after)
                    || after["declaration"]["description"].is_string(),
                "lost passage {key}"
            );
            assert!(
                before["declaration"]["description"].is_null()
                    || after["declaration"]["description"].is_string()
                    || passage(after),
                "lost condition {key}"
            );
            assert!(
                before["prerequisite_policy"] == "unresolved"
                    || after["prerequisite_policy"] != "unresolved",
                "lost policy {key}"
            );
        }
        eprintln!(
            "{} new routes, {changed} changed qualifications",
            current.len() - prior.len()
        );
    }
    assert!(audit.issues.is_empty());
}

pub(super) fn audit_reader(path: PathBuf) -> AtlasRetrievalService {
    let runtime = atlas_runtime::AtlasRuntime::resolve(atlas_runtime::AtlasRuntimeOptions {
        overrides: atlas_runtime::AtlasPathOverrides {
            index_path: Some(path),
            ..Default::default()
        },
        ..Default::default()
    })
    .unwrap();
    AtlasRetrievalService::from_index(
        runtime.open_index().unwrap(),
        atlas_domain::SearchProfileId::new("bge-base"),
        None,
    )
    .unwrap()
}

/// The qualified route census intentionally keeps its historical seeds and
/// keys. Check the additional earlier-choice population independently, down
/// to the binding payload and the split between the two graph sections.
#[test]
#[ignore = "requires an explicit private full-corpus index"]
fn audit_earlier_awards() {
    use ProgressionPathDirection::{Incoming, Outgoing};
    use atlas_app_model::{
        ProgressionAccessMechanismView, ProgressionPathAccessView, ProgressionSubject,
    };
    let path = PathBuf::from(std::env::var_os("ATLAS_AUDIT_INDEX").expect("ATLAS_AUDIT_INDEX"));
    let workspace = atlas_runtime::Workspace::at(&path).unwrap();
    let read = workspace
        .read(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    let mut providers = BTreeSet::new();
    let mut targets = BTreeSet::new();
    let mut expected = BTreeMap::new();
    let mut counts = BTreeMap::new();
    let mut psychic = BTreeMap::new();
    let mut statement = read.connection().prepare(
        "SELECT r.key,o.target_subject,o.field_path,o.ordinal,o.selection,e.lane,e.role
         FROM progression_outcomes o JOIN records r ON r.record_id=o.owner_record_id
         LEFT JOIN progression_edges e USING(owner_record_id,grant_part,step_index,effect_index,member_index)
         WHERE operation='deferred_grant'"
    ).unwrap();
    let witnesses = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, usize>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
            ))
        })
        .unwrap();
    for row in witnesses {
        let (provider, target, field, ordinal, selection, lane, role) = row.unwrap();
        providers.insert(RecordKey::parse(&provider).unwrap());
        targets.insert(RecordKey::parse(&target).unwrap());
        let declared = lane == "declared";
        assert_eq!(
            role,
            if selection == "automatic" {
                "conditional_grants"
            } else {
                "offers"
            }
        );
        if target.starts_with("spells-srd:") {
            *psychic.entry(provider.clone()).or_insert(0) += 1;
            assert!(selection == "named" && !declared);
        } else {
            assert_eq!(
                selection == "named",
                matches!(
                    provider.as_str(),
                    "classfeatures:Obm4ItMIIr0whYeO" | "classfeatures:QEtgbY8N2V4wTbsI"
                )
            );
            *counts.entry((declared, selection)).or_insert(0) += 1;
        }
        let id = if declared {
            format!(
                "{}:{provider}{}:{target}declared-grant:{field}",
                provider.len(),
                target.len()
            )
        } else {
            assert_eq!(lane, "outcome");
            format!("outcome:{provider}:{ordinal}:{target}")
        };
        assert!(
            expected
                .insert(id, (provider, target, field, declared))
                .is_none()
        );
    }
    drop(statement);
    drop(read);
    assert_eq!(
        counts,
        BTreeMap::from([
            ((true, "automatic".into()), 12),
            ((false, "automatic".into()), 67),
            ((false, "named".into()), 22)
        ])
    );
    assert_eq!(
        psychic,
        BTreeMap::from([
            ("feats-srd:OW3W2vMARiojda7e".into(), 12),
            ("feats-srd:HkbP5zbN2meRiP7w".into(), 18),
            ("feats-srd:KgD26HpSrKyciB8f".into(), 18),
        ])
    );
    assert_eq!((providers.len(), targets.len()), (21, 97));
    let reader = audit_reader(path);
    let collect = |anchors: &BTreeSet<RecordKey>, direction, scope, limit| {
        let mut found = BTreeMap::new();
        for key in anchors {
            let mut offset = 0;
            loop {
                let page = graph::record_paths(
                    &reader,
                    key,
                    direction,
                    offset,
                    scope,
                    limit,
                    Default::default(),
                )
                .unwrap();
                for link in page.links {
                    let route = &link.route;
                    let (receipt, timing, declared) = match route {
                        ProgressionPathAccessView::Access(occurrence) => {
                            if !matches!(
                                &occurrence.mechanism,
                                ProgressionAccessMechanismView::DeclaredGrant {}
                            ) {
                                continue;
                            }
                            let terms = occurrence.award.as_deref().unwrap();
                            if terms.receipt.contributor.is_none() {
                                continue;
                            }
                            assert!(
                                terms.condition.is_some() && occurrence.qualification.is_some()
                            );
                            assert_eq!(occurrence.target, terms.receipt.target.to_string());
                            (&terms.receipt, terms.timing, true)
                        }
                        ProgressionPathAccessView::Relation(relation) => {
                            let Some(effect) = relation.outcome() else {
                                continue;
                            };
                            let atlas_domain::Effect::Receive(value) = &effect.effect else {
                                continue;
                            };
                            assert!(value.contributor.is_some());
                            assert_eq!(effect.grant_id.is_some(), direction == Outgoing);
                            (value.as_ref(), effect.timing, false)
                        }
                    };
                    assert_eq!(timing.trigger, atlas_domain::OutcomeTrigger::Acquisition);
                    let ProgressionSubject::Record { record_key } = &link.neighbor.subject else {
                        panic!("award must connect two records")
                    };
                    let (provider, target) = if direction == Incoming {
                        (record_key.clone(), key.to_string())
                    } else {
                        (key.to_string(), record_key.clone())
                    };
                    assert_eq!(target, receipt.target.to_string());
                    assert_eq!(
                        expected[route.id()],
                        (provider, target, receipt.field.clone(), declared)
                    );
                    assert!(
                        found
                            .insert(route.id().to_owned(), {
                                let mut route = link.route;
                                if let ProgressionPathAccessView::Relation(relation) = &mut route
                                    && let atlas_app_model::ProgressionPathAccessKind::Effect {
                                        outcome,
                                    } = &mut relation.kind
                                {
                                    outcome.grant_id = None;
                                }
                                (route, link.contribution)
                            })
                            .is_none(),
                        "repeated earlier award at {key} {direction:?} {scope:?}"
                    );
                }
                let Some(next) = page.next_offset else { break };
                assert!(next > offset);
                offset = next;
            }
        }
        found
    };
    let mut outbound = None;
    for (anchors, direction) in [(&providers, Outgoing), (&targets, Incoming)] {
        let full = collect(anchors, direction, None, PAGE_SIZE);
        let mut declared = collect(anchors, direction, Some(Scope::DeclaredGrants), 2);
        let outcomes = collect(anchors, direction, Some(Scope::Outcomes), 2);
        assert_eq!((full.len(), declared.len(), outcomes.len()), (149, 12, 137));
        declared.extend(outcomes);
        assert_eq!(declared, full);
        if let Some(previous) = outbound.as_ref() {
            assert_eq!(previous, &full);
        }
        outbound = Some(full);
    }
    // Contributor and focused reads must draw the very same occurrence,
    // including when a declaration also supplies the award.
    let full = outbound.as_ref().unwrap();
    let mut inputs = BTreeSet::new();
    for (_, context) in full.values() {
        let ProgressionSubject::Record { record_key } = &context.as_ref().unwrap().input.subject
        else {
            panic!("expected an input record")
        };
        inputs.insert(RecordKey::parse(record_key).unwrap());
    }
    let mut from_inputs = BTreeMap::new();
    for input in inputs {
        let mut offset = 0;
        loop {
            let page = graph::record_paths(
                &reader,
                &input,
                Outgoing,
                offset,
                Some(Scope::Outcomes),
                1,
                Default::default(),
            )
            .unwrap();
            for link in page.contributions {
                assert!(
                    from_inputs
                        .insert(link.route.id().to_owned(), link.contribution)
                        .is_none()
                );
            }
            let Some(next) = page.next_offset else { break };
            assert!(next > offset);
            offset = next;
        }
    }
    assert_eq!(from_inputs.len(), full.len());
    for (id, (_, context)) in full {
        assert_eq!(from_inputs.get(id), Some(context), "from input for {id}");
    }
    if let Some(output) = std::env::var_os("ATLAS_AUDIT_EARLIER") {
        std::fs::write(output, serde_json::to_vec(&outbound.unwrap()).unwrap()).unwrap();
    }
}

/// Recover every adjacent choice from ordinary, paginated navigation. A
/// directory path alone cannot establish that the user can follow it back.
#[test]
#[ignore = "requires an explicit private full-corpus index"]
fn audit_companion_navigation() {
    use ProgressionPathDirection::{Incoming, Outgoing};
    use atlas_app_model::{ProgressionPathAccessKind as Kind, ProgressionPathAccessView as Path};
    let reader = audit_reader(PathBuf::from(
        std::env::var_os("ATLAS_AUDIT_INDEX").unwrap(),
    ));
    let mut paths = 0;
    let mut supplemental = BTreeSet::new();
    for (capability, count) in [
        (CompanionCapability::Familiar, 23),
        (CompanionCapability::AnimalCompanion, 13),
        (CompanionCapability::ConstructCompanion, 4),
    ] {
        let directory = reader
            .companion_providers(&BTreeSet::from([capability]))
            .unwrap();
        assert_eq!(directory[&capability].len(), count);
        // The explicit CLI directory is the independent reference order.
        let explicit = companion_acquisition(&reader, BTreeSet::from([capability])).unwrap();
        let mut offset = 0;
        for expected in &explicit[0].providers {
            let page = reader
                .companion_page(
                    atlas_search::CompanionAnchor::Capability(capability),
                    offset,
                    1,
                )
                .unwrap();
            assert_eq!(page.entries.len(), 1);
            assert_eq!(
                page.entries[0].1.key.to_string(),
                expected.record.navigation.record_key
            );
            offset += 1;
            assert_eq!(page.has_more, offset < count);
        }
        assert_eq!(offset, count);
        for provider in &directory[&capability] {
            reader.reset_read_metrics();
            let own = reader
                .companion_page(
                    atlas_search::CompanionAnchor::Provider(&provider.key),
                    0,
                    100,
                )
                .unwrap();
            assert!(own.entries.iter().all(|(_, p)| p.key == provider.key));
            assert!(own.entries.iter().any(|(c, _)| *c == capability));
            assert_eq!(reader.read_metrics().sql_statements, 1);
            reader.reset_read_metrics();
            let links = graph::record_paths(
                &reader,
                &provider.key,
                Outgoing,
                0,
                Some(Scope::CompanionAccess),
                100,
                graph::Options {
                    browse_selections: true,
                    native_pools: true,
                    ..Default::default()
                },
            )
            .unwrap();
            let metrics = reader.read_metrics();
            assert_eq!(metrics.summary_batches, 1);
            assert_eq!(metrics.source_body_decodes, 0);
            assert!(links.links.iter().any(|link| {
                let Path::Relation(relation) = &link.route else {
                    return false;
                };
                matches!(&relation.kind, Kind::CompanionAccess { companion_provider }
                    if companion_provider.navigation.record_key == provider.key.to_string())
            }));
            if capability == CompanionCapability::Familiar
                && provider.key.to_string() == "feats-srd:bcxIg7wi8ZAhvhOD"
            {
                eprintln!(
                    "Familiar direct providers={} bytes={} reads={metrics:?}",
                    own.entries.len(),
                    serde_json::to_vec(&links).unwrap().len()
                );
            }
            for path in &provider.paths {
                paths += 1;
                for step in path {
                    let mut ids = Vec::new();
                    for (direction, anchor, neighbor) in [
                        (Incoming, &step.target, &step.source),
                        (Outgoing, &step.source, &step.target),
                    ] {
                        let mut offset = 0;
                        let mut found = BTreeSet::new();
                        loop {
                            let page = graph::record_paths(
                                &reader,
                                anchor,
                                direction,
                                offset,
                                None,
                                50,
                                graph::Options {
                                    browse_selections: true,
                                    native_pools: true,
                                    ..Default::default()
                                },
                            )
                            .unwrap();
                            for row in &page.record_routes {
                                if row.navigation.record_key != neighbor.to_string() {
                                    continue;
                                }
                                for route in &row.routes {
                                    let choice = matches!(route.mechanism, atlas_app_model::ProgressionAccessMechanismView::ClassChoice {});
                                    let grant = matches!(
                                        route.kind,
                                        atlas_app_model::ProgressionAccessRole::Grant
                                    );
                                    if (step.kind == RouteKind::Choice && choice)
                                        || (step.kind == RouteKind::Grant && grant)
                                    {
                                        assert!(found.insert(route.id.clone()));
                                    }
                                }
                            }
                            for link in &page.links {
                                if link
                                    .neighbor
                                    .navigation
                                    .as_ref()
                                    .is_none_or(|nav| nav.record_key != neighbor.to_string())
                                {
                                    continue;
                                }
                                match &link.route {
                                    Path::Access(route) if step.kind == RouteKind::Grant => {
                                        if let Some(note) = provider.notes.get(&step.source) {
                                            assert!(route.notes.contains(note), "{step:?}");
                                        }
                                    }
                                    Path::Relation(r) if matches!(r.kind,Kind::CompanionChoice{choice} if choice==companion_edge(step.kind)) =>
                                    {
                                        supplemental.insert(step.clone());
                                        assert!(!r.notes.is_empty());
                                        if let Some(note) = provider.notes.get(&step.source) {
                                            assert!(r.notes.contains(note));
                                        }
                                    }
                                    _ => continue,
                                }
                                assert!(found.insert(link.route.id().to_owned()));
                            }
                            let Some(next) = page.next_offset else { break };
                            assert!(next > offset);
                            offset = next;
                        }
                        assert!(!found.is_empty(), "missing {direction:?} {step:?}");
                        ids.push(found);
                    }
                    assert_eq!(ids[0], ids[1], "{step:?}");
                }
            }
        }
    }
    assert_eq!((paths, supplemental.len()), (13, 4));
}
