//! Reproducible retrieval-side evidence for the private corpus audit.
//! Set ATLAS_POOL_REPORT to a new file when running pool_inventory.
use super::*;
use serde_json::{Value as Json, json};

fn access(route: &IndexedFeatAccess) -> Json {
    json!({"id":route.occurrence_id,"fact":route.fact})
}

fn offer(o: &PoolOffer) -> Json {
    let spell = o.spell.as_ref().map(|s| {
        json!({
            "benefit":s.advancement,"condition":s.condition,"via":s.via,"trigger":s.trigger,
            "selection":s.is_selection(),"immediate":s.is_immediate(),
        })
    });
    json!({
        "provider":o.provider,"identity":o.source.identity(),"source":o.source,
        "selector":o.selector.as_ref().map(access),"ancestry":o.ancestry,
        "members":o.members, "conditional_members":o.conditional_members,
        "witnesses":o.witnesses.values().flatten().map(access).collect::<Vec<_>>(),
        "spell":spell,
    })
}

fn receipts(reader: &SqliteIndexReader) -> Vec<Json> {
    let mut result = vec![];
    let mut stmt = reader
        .native()
        .unwrap()
        .prepare(
            "SELECT r.key,o.grant_part,o.step_index,o.effect_index,o.timing,o.earliest_level
         FROM progression_outcomes o JOIN records r ON r.record_id=o.owner_record_id
         WHERE o.operation='deferred_grant' ORDER BY r.key,o.ordinal",
        )
        .unwrap();
    let mut rows = stmt.query([]).unwrap();
    let mut next = vec![].into_iter();
    let mut last = None;
    while let Some(row) = rows.next().unwrap() {
        let owner = id(&row.get::<_, String>(0).unwrap());
        if last.as_ref() != Some(&owner) {
            assert!(next.next().is_none());
            next = reader.selection_receipts(&owner).unwrap().into_iter();
            last = Some(owner.clone());
        }
        let (receipt, guard) = next.next().unwrap();
        result.push(json!({
            "provider":owner,"receipt":receipt,"condition":guard,
            "address":[row.get::<_,usize>(1).unwrap(),row.get::<_,usize>(2).unwrap(),row.get::<_,usize>(3).unwrap()],
            "timing":row.get::<_,String>(4).unwrap(),"earliest_level":row.get::<_,Option<u8>>(5).unwrap()
        }));
    }
    assert!(next.next().is_none());
    result
}

pub(super) fn write(
    reader: &SqliteIndexReader,
    catalog: &BuildCatalog,
    all: &PoolCatalog,
    dispositions: &[&str],
    path: &std::path::Path,
) {
    let pools=all.pools.iter().map(|(key,pool)|json!({
        "key":key,"native_evidence":pool.native_evidence,
        "members":pool.ordered(&pool.members).iter().map(|m|(m,pool.level(m))).collect::<Vec<_>>(),
        "offers":pool.offers.iter().map(offer).collect::<Vec<_>>(),
    })).collect::<Vec<_>>();
    assert_eq!(catalog.routes.len(), dispositions.len());
    let decisions = catalog
        .routes
        .iter()
        .zip(dispositions)
        .map(|(route, kind)| {
            json!({
                "provider":route.provider,"decision":route.decision,"disposition":kind,
                "candidates":route.candidates,
                "collections":all.from_provider(&route.provider).filter_map(|(k,o)|
                    matches!(&o.source,PoolSource::Decision(d) if *d==route.decision).then_some(k)
                ).collect::<Vec<_>>(),
            })
        })
        .collect::<Vec<_>>();
    let selectors = reader
        .selector_terms(None)
        .unwrap()
        .into_iter()
        .flat_map(|term| reader.selection_domains(&term.source.record).unwrap())
        .map(|d| {
            json!({
                "source":d.source,"slot":d.mechanism,"members":d.members,"universal":d.universal,
                "collections":d.pools.iter().collect::<Vec<_>>(),"providers":d.providers,
            })
        })
        .collect::<Vec<_>>();
    let receipts = receipts(reader);
    let report = json!({
        "candidate":std::env::var("ATLAS_AUDIT_CANDIDATE").ok(),
        "generation":reader.artifact_instance().generation(),
        "source_revision":reader.context().source_revision,
        "source_fingerprint":reader.context().source_fingerprint,
        "context_sha256":reader.context_sha256(),
        "pools":pools,"decisions":decisions,"selectors":selectors,"receipts":receipts,
    });
    let mut output = std::io::BufWriter::new(std::fs::File::create_new(path).unwrap());
    serde_json::to_writer(&mut output, &report).unwrap();
    std::io::Write::flush(&mut output).unwrap();
}
