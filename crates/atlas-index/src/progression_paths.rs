//! Read-time progression connections shared by graph pages and query membership.
use crate::{
    IndexError, ProgressionPage, SourceRelationshipDirection, SqliteIndexReader,
    progression::{indexed_key, page, query_limit},
    query::compiler::parameter,
};
use atlas_domain::{ProgressionDepth, ProgressionLinkType, RecordKey};
use atlas_record::{
    progression::{
        access::{AccessMechanism, checked_class_grant_level, feat_facts, grants_fixed_feat},
        class_sources::CLASSES,
    },
    source_content::SourceContentLocator,
};
use rusqlite::{
    Row, params_from_iter,
    types::{Value, ValueRef},
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
};

// The projected occurrence path identifies a typed expression. For example,
// /requirements/0/expression/children/1 becomes $[0].expression.children[1].
// Named spells and linked build conditions also publish prerequisite occurrences.
const NAMED_PREREQUISITE_JOINS: &str = "JOIN record_progression p ON p.record_id=o.record_id
    WHERE o.kind='Prerequisite' AND o.origin='structured'
    AND o.resolution='resolved_record' AND o.owners_json='[]'
    AND o.target_owners_json IS NULL AND o.target_record_id<>o.record_id
    AND json_extract(p.requirements_json,
        '$[' || replace(replace(substr(o.occurrence_path,length('/requirements/')+1) || ']',
         '/children/', '].children['), '/expression]', '].expression') || '.kind'
    )='record'";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressionAccessKind {
    ArchetypeFeat,
    ClassFeat,
    ClassOption,
    ClassArchetypeEntry,
    ClassArchetypeDedication,
    MulticlassFeat,
    AncestryFeat,
    ScheduledGrant,
    FixedGrant,
}

impl ProgressionAccessKind {
    const REQUIRED_DEDICATION_KIND: &str = "class_archetype_dedication";

    pub fn is_required_dedication(self) -> bool {
        self == Self::ClassArchetypeDedication
    }

    pub fn is_grant(self) -> bool {
        matches!(self, Self::ScheduledGrant | Self::FixedGrant)
    }

    fn parse(value: &str) -> Result<Self, IndexError> {
        Ok(match value {
            "archetype_feat" => Self::ArchetypeFeat,
            "class_feat" => Self::ClassFeat,
            "class_option" => Self::ClassOption,
            "class_archetype_entry" => Self::ClassArchetypeEntry,
            Self::REQUIRED_DEDICATION_KIND => Self::ClassArchetypeDedication,
            "multiclass_feat" => Self::MulticlassFeat,
            "ancestry_feat" => Self::AncestryFeat,
            "scheduled_grant" => Self::ScheduledGrant,
            "fixed_grant" => Self::FixedGrant,
            _ => {
                return Err(IndexError::Invalid(format!(
                    "unexpected progression route {value}"
                )));
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgressionPathRoute {
    Prerequisite {
        occurrence_path: String,
    },
    Access {
        id: String,
        kind: ProgressionAccessKind,
        level: Option<u8>,
        feat_level: Option<u8>,
        selector_level: Option<u8>,
        evidence: Option<SourceContentLocator>,
        mechanism: Option<Box<AccessMechanism>>,
        ancestry_trait: Option<String>,
    },
}

pub struct ProgressionPathNeighbor {
    pub record_key: RecordKey,
    pub routes: Vec<ProgressionPathRoute>,
}

pub(crate) fn compile_progression_from(
    reader: Option<&SqliteIndexReader>,
    record_key: &RecordKey,
    link_types: &BTreeSet<ProgressionLinkType>,
    mode: ProgressionDepth,
    parameters: &mut Vec<Value>,
) -> Result<String, IndexError> {
    let key = parameter(parameters, record_key.to_string().into());
    let endpoint = (mode == ProgressionDepth::Direct)
        .then_some((record_key, SourceRelationshipDirection::Outgoing));
    let edges = connection_sql(reader, link_types, endpoint, parameters)?;
    let anchor_filter = if endpoint.is_some() {
        " WHERE source=(SELECT id FROM anchor)"
    } else {
        ""
    };
    let definitions = format!(
        "anchor(id) AS (SELECT record_id FROM records WHERE key={key}),
         edges AS MATERIALIZED (SELECT source,target FROM ({edges}){anchor_filter}),
         direct(id) AS (SELECT DISTINCT target FROM edges JOIN anchor ON source=anchor.id)"
    );
    if mode == ProgressionDepth::Direct {
        return Ok(format!(
            "r.record_id IN (WITH {definitions} SELECT id FROM direct WHERE id NOT IN anchor)"
        ));
    }
    let exclude_direct = if mode == ProgressionDepth::Indirect {
        " AND id NOT IN direct"
    } else {
        ""
    };
    // UNION visits each record once even when several paths or a cycle reach it.
    Ok(format!(
        "r.record_id IN (WITH RECURSIVE {definitions},
         reachable(id) AS (
             SELECT id FROM direct
             UNION
             SELECT target FROM edges JOIN reachable ON source=reachable.id
         ) SELECT id FROM reachable WHERE id NOT IN anchor{exclude_direct})"
    ))
}

pub(crate) fn compile_progression_from_anchor(
    reader: Option<&SqliteIndexReader>,
    link_types: &BTreeSet<ProgressionLinkType>,
    parameters: &mut Vec<Value>,
) -> Result<String, IndexError> {
    let edges = connection_sql(reader, link_types, None, parameters)?;
    Ok(format!("r.record_id IN (SELECT source FROM ({edges}))"))
}

fn connection_sql(
    reader: Option<&SqliteIndexReader>,
    link_types: &BTreeSet<ProgressionLinkType>,
    endpoint: Option<(&RecordKey, SourceRelationshipDirection)>,
    parameters: &mut Vec<Value>,
) -> Result<String, IndexError> {
    // Broad reads scan the smaller covering index before touching occurrence
    // rows. One-hop reads leave the planner free to use either endpoint index.
    let (occurrence_index, materialized) = if endpoint.is_none() {
        ("INDEXED BY relationship_outgoing", "MATERIALIZED")
    } else {
        ("", "NOT MATERIALIZED")
    };
    let prerequisite = format!(
        "SELECT o.target_record_id AS source,o.record_id AS target,'prerequisite' AS kind,
                CAST(o.occurrence_id AS TEXT) AS witness,NULL AS level,NULL AS feat_level,
                NULL AS selector_level,NULL AS evidence,o.occurrence_path AS occurrence_path,
                NULL AS mechanism,NULL AS ancestry_trait
         FROM relationship_occurrences o {occurrence_index} {NAMED_PREREQUISITE_JOINS}"
    );
    use ProgressionLinkType::{Grants, Offers, Prerequisites, RequiredDedications};
    let offers = link_types.contains(&Offers);
    let grants = link_types.contains(&Grants);
    let dedications = link_types.contains(&RequiredDedications);
    if !offers && !grants && !dedications {
        return Ok(prerequisite);
    }
    let reader = reader.ok_or_else(|| {
        IndexError::Invalid("progression access requires an admitted reader".into())
    })?;
    let Some(preparation) = reader
        .context()
        .reference_preparation
        .as_ref()
        .filter(|preparation| preparation.source_package.as_deref() == Some("pf2e"))
    else {
        return Ok(if link_types.contains(&Prerequisites) {
            prerequisite
        } else {
            format!("{prerequisite} AND 0")
        });
    };

    let mut definitions = Vec::new();
    let mut branches = Vec::new();
    if link_types.contains(&Prerequisites) {
        branches.push(prerequisite);
    }
    if offers || dedications {
        let packs = parameter(
            parameters,
            serde_json::to_string(&preparation.pack_systems)?.into(),
        );
        definitions.push(format!(
            "eligible_packs AS (
                SELECT pack_id FROM packs
                WHERE NOT EXISTS(SELECT 1 FROM json_each({packs}) excluded
                                 WHERE excluded.key=pack_id AND excluded.value IS NOT 'pf2e')
             )"
        ));
        let dedication_kind = ProgressionAccessKind::REQUIRED_DEDICATION_KIND;
        let dedication_filter = match (offers, dedications) {
            (true, false) => format!(
                " AND json_extract(o.details_json,'$.feat_access.kind')<>'{dedication_kind}'"
            ),
            (false, true) => format!(
                " AND json_extract(o.details_json,'$.feat_access.kind')='{dedication_kind}'"
            ),
            _ => String::new(),
        };
        definitions.push(format!(
            "explicit_access AS {materialized} (
             SELECT o.record_id AS source,o.target_record_id AS target,o.occurrence_id,
                    json_extract(o.details_json,'$.feat_access') mechanism,
                    json_object('record',s.key,'owners',json(o.owners_json),'field',o.field_path) locator,
                    t.level AS printed_level
             FROM relationship_occurrences o {occurrence_index}
             JOIN records s ON s.record_id=o.record_id
             JOIN eligible_packs sp ON sp.pack_id=s.pack_id
             JOIN records t ON t.record_id=o.target_record_id
             JOIN eligible_packs tp ON tp.pack_id=t.pack_id
             WHERE o.kind='FeatAccess' AND o.origin='structured' AND o.resolution='resolved_record'
               AND o.owners_json='[]' AND t.record_id<>s.record_id{dedication_filter}
         )"
        ));
        branches.push(
            "SELECT source,target,json_extract(mechanism,'$.kind') AS kind,
                'offer:' || occurrence_id AS witness,json_extract(mechanism,'$.level') AS level,
                CASE WHEN json_extract(mechanism,'$.kind')='archetype_feat'
                       AND printed_level<>json_extract(mechanism,'$.level')
                     THEN printed_level END AS feat_level,
                NULL AS selector_level,coalesce(json_extract(mechanism,'$.evidence.field'),locator)
                AS evidence,NULL AS occurrence_path,mechanism,NULL AS ancestry_trait
         FROM explicit_access WHERE json_extract(mechanism,'$.kind')<>'multiclass_pool'"
                .to_owned(),
        );
    }
    if offers {
        let classes = parameter(
            parameters,
            serde_json::to_string(
                &CLASSES
                    .iter()
                    .map(|class| (class.id, class.slug, class.sha256))
                    .collect::<Vec<_>>(),
            )?
            .into(),
        );
        let class_kind = crate::query::root_kind::CLASSIFICATION_SQL;
        definitions.push(format!(
            "verified_classes AS (
             SELECT cl.record_id,json_extract(identity.value,'$[1]') slug
             FROM json_each({classes}) identity
             JOIN records cl ON cl.key='classes:' || json_extract(identity.value,'$[0]')
              AND cl.content_hash=json_extract(identity.value,'$[2]')
             JOIN eligible_packs p ON p.pack_id=cl.pack_id
         ),
         class_feats AS {materialized} (
             SELECT cl.record_id AS class_id,r.record_id AS feat_id,r.level AS level
             FROM verified_classes cl
             JOIN trait_members tm ON tm.value=cl.slug AND tm.owners_json='[]'
             JOIN records r ON r.key=tm.record_key
             JOIN eligible_packs p ON p.pack_id=r.pack_id
             WHERE r.traits_state='value' AND ({class_kind})='class_feat'
               AND NOT EXISTS (SELECT 1 FROM trait_members t
                               WHERE t.record_key=r.key AND t.owners_json='[]' AND t.value='archetype')
         )"
        ));
        branches.push(
            "SELECT class_id,feat_id,'class_feat','class',level,NULL,NULL,NULL,NULL,NULL,NULL
         FROM class_feats
         UNION ALL
         SELECT a.source,f.feat_id,'multiclass_feat','selector:' || a.occurrence_id,NULL,f.level,
                json_extract(a.mechanism,'$.selector_level'),a.locator,NULL,a.mechanism,NULL
         FROM explicit_access a JOIN class_feats f ON f.class_id=a.target
         WHERE json_extract(a.mechanism,'$.kind')='multiclass_pool'
           AND a.source<>f.feat_id
           AND (json_extract(a.mechanism,'$.maximum_feat_level') IS NULL
                OR (typeof(f.level)='integer' AND f.level BETWEEN 0 AND 255
                    AND f.level<=json_extract(a.mechanism,'$.maximum_feat_level')))
         UNION ALL
         SELECT pool.record_id,r.record_id,'ancestry_feat',
                'ancestry:' || json_extract(access.value,'$.trait_key'),r.level,NULL,NULL,NULL,NULL,
                NULL,json_extract(access.value,'$.trait_key')
         FROM record_progression pool
         CROSS JOIN json_each(pool.ancestry_access_json) access
         CROSS JOIN trait_members tm ON tm.value=json_extract(access.value,'$.trait_key')
                                    AND tm.owners_json='[]' AND tm.lookup_member=1
         CROSS JOIN records r ON r.key=tm.record_key
         CROSS JOIN records provider ON provider.record_id=pool.record_id
         JOIN eligible_packs pp ON pp.pack_id=provider.pack_id
         JOIN eligible_packs rp ON rp.pack_id=r.pack_id
         WHERE pool.ancestry_access_json IS NOT NULL AND r.source_type='feat'
           AND r.record_id<>pool.record_id
           AND EXISTS(SELECT 1 FROM ability_projection a
                      WHERE a.root_record_id=r.record_id AND a.category='ancestry')"
                .to_owned(),
        );
    }
    if grants {
        let input = parameter(parameters, reader.progression_grant_input(endpoint)?.into());
        branches.push(format!(
            "SELECT json_extract(value,'$[0]') AS source,json_extract(value,'$[1]') AS target,
                json_extract(value,'$[2]') AS kind,'grant:' || json_extract(value,'$[3]') AS witness,
                json_extract(value,'$[4]') AS level,NULL AS feat_level,NULL AS selector_level,
                json_extract(value,'$[5]') AS evidence,NULL AS occurrence_path,
                NULL AS mechanism,NULL AS ancestry_trait
         FROM json_each({input})"
        ));
    }

    let edges = branches.join(" UNION ALL ");
    if definitions.is_empty() {
        Ok(edges)
    } else {
        Ok(format!("WITH {} {edges}", definitions.join(", ")))
    }
}

// Repeated facet alternatives share the same checked bodies only inside the
// admitted reader. A direct read keeps its endpoint scope.
#[derive(Default)]
pub(crate) struct CheckedGrantInputs {
    encoded: RefCell<BTreeMap<Option<(RecordKey, bool)>, String>>,
}

impl SqliteIndexReader {
    fn progression_grant_input(
        &self,
        endpoint: Option<(&RecordKey, SourceRelationshipDirection)>,
    ) -> Result<String, IndexError> {
        let key = endpoint.map(|(record, direction)| {
            (
                record.clone(),
                direction == SourceRelationshipDirection::Incoming,
            )
        });
        if let Some(input) = self.progression_grants.encoded.borrow().get(&key) {
            return Ok(input.clone());
        }
        let input = self.checked_progression_grants(endpoint)?;
        self.progression_grants
            .encoded
            .borrow_mut()
            .insert(key, input.clone());
        Ok(input)
    }

    fn checked_progression_grants(
        &self,
        endpoint: Option<(&RecordKey, SourceRelationshipDirection)>,
    ) -> Result<String, IndexError> {
        let position = match endpoint.map(|(_, direction)| direction) {
            Some(SourceRelationshipDirection::Outgoing) => "s.key=?1 AND",
            Some(SourceRelationshipDirection::Incoming) => "t.key=?1 AND",
            None => "",
        };
        let key = endpoint.map(|(key, _)| key.to_string());
        let sql = format!(
            "SELECT o.record_id,o.target_record_id,o.occurrence_id,s.key,s.content_hash,t.key,
                    o.field_path,o.authored_target
             FROM relationship_occurrences o JOIN records s ON s.record_id=o.record_id
             JOIN records t ON t.record_id=o.target_record_id
             WHERE {position} o.kind='DeclaredGrant' AND o.origin='structured'
               AND o.resolution='resolved_record' AND o.authored_target IS NOT NULL
               AND o.owners_json='[]' AND s.record_id<>t.record_id
               AND ((s.pack_id='classes' AND s.document_kind='Item' AND s.source_type='class'
                    AND o.field_path GLOB '/system/items/*/uuid')
                 OR (s.pack_id='feats-srd' AND s.document_kind='Item' AND s.source_type='feat'
                    AND o.field_path GLOB '/system/rules/*/uuid' AND EXISTS(
                        SELECT 1 FROM trait_members tm WHERE tm.record_key=s.key
                        AND tm.owners_json='[]' AND tm.value='dedication')))"
        );
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let mut rows = statement.query(params_from_iter(key.iter()))?;
        let mut candidates = BTreeMap::<_, Vec<_>>::new();
        while let Some(row) = rows.next()? {
            let source = indexed_key(row.get(3)?)?;
            let target = indexed_key(row.get(5)?)?;
            let preparation = self.context().reference_preparation.as_ref();
            if !crate::reference_pack_applies(preparation, "pf2e", source.pack().as_str())
                || !crate::reference_pack_applies(preparation, "pf2e", target.pack().as_str())
            {
                continue;
            }
            let scheduled = source.pack().as_str() == "classes";
            if scheduled {
                let hash: String = row.get(4)?;
                if !CLASSES
                    .iter()
                    .any(|class| class.id == source.id().as_str() && class.sha256 == hash)
                {
                    continue;
                }
            }
            candidates.entry(source).or_default().push((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                scheduled,
            ));
        }
        let mut grants = Vec::new();
        let keys = candidates.keys().cloned().collect::<Vec<_>>();
        for batch in keys.chunks(256) {
            let sources = self.read_source_records(batch)?;
            if sources.len() != batch.len() {
                return Err(IndexError::Invalid(
                    "progression grant provider has no source snapshot".into(),
                ));
            }
            for source in sources {
                for (source_id, target_id, id, field, authored_target, scheduled) in
                    &candidates[source.key()]
                {
                    let (kind, level) = if *scheduled {
                        let Some(level) =
                            checked_class_grant_level(&source, field, authored_target)
                        else {
                            continue;
                        };
                        ("scheduled_grant", level)
                    } else if grants_fixed_feat(&source, field, authored_target) {
                        (
                            "fixed_grant",
                            feat_facts(&source).map(|(level, _, _, _)| level),
                        )
                    } else {
                        continue;
                    };
                    let evidence = SourceContentLocator {
                        record: source.key().clone(),
                        owners: Vec::new(),
                        field: field.clone(),
                    };
                    grants.push((source_id, target_id, kind, id, level, evidence));
                }
            }
        }
        Ok(serde_json::to_string(&grants)?)
    }

    pub fn read_progression_paths(
        &self,
        key: &RecordKey,
        direction: SourceRelationshipDirection,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<ProgressionPathNeighbor>, IndexError> {
        let requested = query_limit(limit)?;
        let mut parameters = Vec::new();
        let anchor = parameter(&mut parameters, key.to_string().into());
        let edges = connection_sql(
            Some(self),
            &ProgressionLinkType::ALL.into_iter().collect(),
            Some((key, direction)),
            &mut parameters,
        )?;
        let (near, far) = match direction {
            SourceRelationshipDirection::Incoming => ("target", "source"),
            SourceRelationshipDirection::Outgoing => ("source", "target"),
        };
        let limit = parameter(&mut parameters, (requested as i64).into());
        let offset = i64::try_from(offset)
            .map_err(|_| IndexError::Invalid("invalid progression offset".into()))?;
        let offset = parameter(&mut parameters, offset.into());
        let sql = format!(
            "WITH edges AS MATERIALIZED (
                SELECT * FROM ({edges}) WHERE {near}=(SELECT record_id FROM records WHERE key={anchor})
             ), neighbors AS (
                SELECT DISTINCT r.record_id,r.key,r.level,r.name_lookup_key FROM edges
                JOIN records r ON r.record_id=edges.{far}
                WHERE r.document_kind<>'Macro'
                ORDER BY r.level IS NULL,r.level,r.name_lookup_key,r.key LIMIT {limit} OFFSET {offset}
             )
             SELECT n.key,e.kind,e.witness,e.level,e.feat_level,e.selector_level,e.evidence,e.occurrence_path,
                    e.mechanism,e.ancestry_trait
             FROM neighbors n JOIN edges e ON e.{far}=n.record_id
             ORDER BY n.level IS NULL,n.level,n.name_lookup_key,n.key,e.kind,e.witness"
        );
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let mut rows = statement.query(params_from_iter(parameters.iter()))?;
        let mut entries: Vec<ProgressionPathNeighbor> = Vec::new();
        while let Some(row) = rows.next()? {
            let record_key = indexed_key(row.get(0)?)?;
            let route = path_route(row)?;
            if let Some(last) = entries
                .last_mut()
                .filter(|last| last.record_key == record_key)
            {
                last.routes.push(route);
            } else {
                entries.push(ProgressionPathNeighbor {
                    record_key,
                    routes: vec![route],
                });
            }
        }
        Ok(page(entries, requested - 1))
    }
}

fn path_route(row: &Row<'_>) -> Result<ProgressionPathRoute, IndexError> {
    let kind: String = row.get(1)?;
    if kind == "prerequisite" {
        return Ok(ProgressionPathRoute::Prerequisite {
            occurrence_path: row.get(7)?,
        });
    }
    let evidence = row.get::<_, Option<String>>(6)?;
    let mechanism = row.get::<_, Option<String>>(8)?;
    Ok(ProgressionPathRoute::Access {
        id: row.get(2)?,
        kind: ProgressionAccessKind::parse(&kind)?,
        level: route_level(row, 3)?,
        feat_level: route_level(row, 4)?,
        selector_level: route_level(row, 5)?,
        evidence: evidence.as_deref().map(serde_json::from_str).transpose()?,
        mechanism: mechanism.as_deref().map(serde_json::from_str).transpose()?,
        ancestry_trait: row.get(9)?,
    })
}

fn route_level(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<u8>> {
    Ok(match row.get_ref(column)? {
        ValueRef::Integer(level) => u8::try_from(level).ok(),
        _ => None,
    })
}
