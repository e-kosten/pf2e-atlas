//! Read-time progression connections shared by graph pages and query membership.
mod selectable;
use crate::{
    FeatLevelSelection, IndexError, IndexedFeatAccess, ProgressionPage,
    SourceRelationshipDirection, SqliteIndexReader,
    progression::{indexed_key, page, query_limit},
    progression_families::{admitted_pack, native_ancestry_definitions},
    query::compiler::parameter,
};
use atlas_domain::{ProgressionDepth, ProgressionLinkType, RecordKey};
use atlas_record::{
    progression::{
        access::{AccessMechanism, FeatAccess},
        class_sources::CLASSES,
        selected_class_option,
    },
    source_content::SourceContentLocator,
};
use rusqlite::{
    Row, params_from_iter,
    types::{Value, ValueRef},
};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressionAccessKind {
    ArchetypeFeat,
    ClassFeat,
    ClassOption,
    ClassArchetypeEntry,
    ClassArchetypeDedication,
    MulticlassFeat,
    Selectable,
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
            "selectable" => Self::Selectable,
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
        target_level: Option<u8>,
        authored_target: Option<RecordKey>,
    },
}

pub struct ProgressionPathNeighbor {
    pub record_key: RecordKey,
    pub routes: Vec<ProgressionPathRoute>,
}

/// Verified class membership and the authored selectors that offer this feat.
#[derive(Debug, Default)]
pub struct ClassFeatProviders {
    pub native_classes: Vec<RecordKey>,
    pub multiclass: Vec<IndexedFeatAccess>,
    pub selectable: Vec<IndexedFeatAccess>,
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
    let edges = search_connections(reader, link_types, endpoint, parameters)?;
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
    let edges = search_connections(reader, link_types, None, parameters)?;
    Ok(format!("r.record_id IN (SELECT source FROM ({edges}))"))
}

fn search_connections(
    reader: Option<&SqliteIndexReader>,
    link_types: &BTreeSet<ProgressionLinkType>,
    endpoint: Option<(&RecordKey, SourceRelationshipDirection)>,
    parameters: &mut Vec<Value>,
) -> Result<String, IndexError> {
    let paths = connection_sql(reader, link_types, endpoint, parameters)?;
    let mut connections = format!("SELECT source,target FROM ({paths})");
    let Some(reader) = reader else {
        // Compilation without an admitted reference has only the named edges.
        return Ok(connections);
    };
    let Some(packs) = reader.family_pack_policy()? else {
        return Ok(connections);
    };
    if link_types.contains(&ProgressionLinkType::Prerequisites) {
        let selections = reader.class_selection_pairs(endpoint.map(|(key, _)| key), &packs)?;
        if !selections.is_empty() {
            let input = parameter(parameters, serde_json::to_string(&selections)?.into());
            connections.push_str(&format!(
                " UNION ALL SELECT json_extract(value,'$[0]'),json_extract(value,'$[1]')
                  FROM json_each({input})"
            ));
        }
    }
    if link_types.contains(&ProgressionLinkType::Offers) {
        let packs = parameter(parameters, packs.into());
        let ancestry = native_ancestry_definitions(&packs);
        // The separate native Graph lane retains the heritage and feat witnesses.
        connections = format!(
            "WITH {ancestry} {connections}
             UNION ALL SELECT source,target FROM native_ancestry_feats"
        );
    }
    Ok(connections)
}

impl SqliteIndexReader {
    /// Search can discover a dependent from the selected option. Graph keeps
    /// the reference and the prerequisite as separate hops through the subject.
    fn class_selection_pairs(
        &self,
        anchor: Option<&RecordKey>,
        packs: &str,
    ) -> Result<Vec<(i64, i64)>, IndexError> {
        let mut parameters = vec![Value::from(packs.to_owned())];
        let scope = if let Some(key) = anchor {
            parameters.push(key.to_string().into());
            "AND e.referenced_record_id=(SELECT record_id FROM records WHERE key=?2)"
        } else {
            ""
        };
        // Only prerequisite edges can have a referenced_record_id. This predicate
        // uses the partial reference index even for unanchored traversal. Group
        // before decoding so repeated references share a single subject check.
        let sql = format!(
            "WITH excluded(pack_id) AS MATERIALIZED (
                 SELECT key FROM json_each(?1) WHERE value IS NOT 'pf2e'
             )
             SELECT e.referenced_record_id,s.key,e.source_subject,
                    json_group_array(DISTINCT e.target_record_id)
             FROM progression_edges e
             JOIN records s ON s.record_id=e.referenced_record_id
             JOIN records t ON t.record_id=e.target_record_id
             WHERE e.referenced_record_id IS NOT NULL
               AND e.referenced_record_id<>e.target_record_id {scope}
               AND s.pack_id NOT IN excluded AND t.pack_id NOT IN excluded
             GROUP BY e.referenced_record_id,e.source_subject",
        );
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let mut rows = statement.query(params_from_iter(parameters))?;
        let mut pairs = Vec::new();
        while let Some(row) = rows.next()? {
            let subject: String = row.get(2)?;
            if let Some(option) = selected_class_option(&subject)
                && option == indexed_key(row.get(1)?)?
            {
                let source = row.get(0)?;
                let targets = serde_json::from_str::<Vec<i64>>(&row.get::<_, String>(3)?)?;
                pairs.extend(targets.into_iter().map(|target| (source, target)));
            }
        }
        Ok(pairs)
    }
}

fn connection_sql(
    reader: Option<&SqliteIndexReader>,
    link_types: &BTreeSet<ProgressionLinkType>,
    endpoint: Option<(&RecordKey, SourceRelationshipDirection)>,
    parameters: &mut Vec<Value>,
) -> Result<String, IndexError> {
    let materialized = if endpoint.is_none() {
        "MATERIALIZED"
    } else {
        "NOT MATERIALIZED"
    };
    // Only named-record leaves have a record as their source. Qualified
    // leaves retain their separate subject even when they reference a record.
    let prerequisite = "SELECT e.source_record_id AS source,e.target_record_id AS target,
                'prerequisite' AS kind,CAST(e.edge_id AS TEXT) AS witness,
                NULL AS level,NULL AS feat_level,NULL AS selector_level,NULL AS evidence,
                e.occurrence_path,NULL AS mechanism,NULL AS ancestry_trait,NULL AS authored_target
         FROM progression_edges e WHERE e.kind='prerequisite' AND e.source_record_id IS NOT NULL"
        .to_owned();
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
    let packs = if offers || dedications {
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
            (true, false) => {
                format!(" AND json_extract(e.mechanism_json,'$.kind')<>'{dedication_kind}'")
            }
            (false, true) => {
                format!(" AND json_extract(e.mechanism_json,'$.kind')='{dedication_kind}'")
            }
            _ => String::new(),
        };
        definitions.push(format!(
            "explicit_access AS {materialized} (
             SELECT e.source_record_id AS source,e.target_record_id AS target,e.edge_id AS occurrence_id,
                    e.mechanism_json AS mechanism,
                    json_object('record',s.key,'owners',json_array(),'field',e.field_path) locator,
                    t.level AS printed_level
             FROM progression_edges e
             JOIN records s ON s.record_id=e.source_record_id
             JOIN eligible_packs sp ON sp.pack_id=s.pack_id
             JOIN records t ON t.record_id=e.target_record_id
             JOIN eligible_packs tp ON tp.pack_id=t.pack_id
             WHERE e.kind='feat_access'{dedication_filter}
         )"
        ));
        branches.push(
            "SELECT source,target,json_extract(mechanism,'$.kind') AS kind,
                'offer:' || occurrence_id AS witness,json_extract(mechanism,'$.level') AS level,
                CASE WHEN json_extract(mechanism,'$.kind')='archetype_feat'
                       AND printed_level<>json_extract(mechanism,'$.level')
                     THEN printed_level END AS feat_level,
                NULL AS selector_level,coalesce(json_extract(mechanism,'$.evidence.field'),locator)
                AS evidence,NULL AS occurrence_path,mechanism,NULL AS ancestry_trait,NULL AS authored_target
         FROM explicit_access WHERE json_extract(mechanism,'$.kind')<>'multiclass_pool'"
                .to_owned(),
        );
        Some(packs)
    } else {
        None
    };
    if let Some(packs) = packs.filter(|_| offers) {
        if let Some(selectable) = reader.selection_sql(&packs, endpoint, parameters)? {
            branches.push(format!("SELECT * FROM ({selectable})"));
        }
        let class_feats = class_feat_membership_sql(&packs, parameters)?;
        definitions.push(format!("class_feats AS {materialized} ({class_feats})"));
        let selector = multiclass_selector_sql("a.mechanism", "a.source");
        let ancestry_feat = ancestry_feat_sql("r");
        branches.push(format!(
            "SELECT class_id,feat_id,'class_feat','class',level,NULL,NULL,NULL,NULL,NULL,NULL,NULL
         FROM class_feats
         UNION ALL
         SELECT a.source,f.feat_id,'multiclass_feat','selector:' || a.occurrence_id,NULL,f.level,
                json_extract(a.mechanism,'$.selector_level'),a.locator,NULL,a.mechanism,NULL,a.target
         FROM explicit_access a JOIN class_feats f ON f.class_id=a.target
         WHERE json_extract(a.mechanism,'$.kind')='multiclass_pool'
           AND {selector}
         UNION ALL
         SELECT pool.record_id,r.record_id,'ancestry_feat',
                'ancestry:' || json_extract(access.value,'$.trait_key'),r.level,NULL,NULL,
                json_extract(access.value,'$.locator'),NULL,
                NULL,json_extract(access.value,'$.trait_key'),NULL
         FROM record_progression pool
         CROSS JOIN json_each(pool.ancestry_access_json) access
         CROSS JOIN trait_members tm ON tm.value=json_extract(access.value,'$.trait_key')
                                    AND {root_member}
         CROSS JOIN records r ON r.key=tm.record_key
         CROSS JOIN records provider ON provider.record_id=pool.record_id
         JOIN eligible_packs pp ON pp.pack_id=provider.pack_id
         JOIN eligible_packs rp ON rp.pack_id=r.pack_id
         WHERE pool.ancestry_access_json IS NOT NULL AND {ancestry_feat}
           AND r.record_id<>pool.record_id",
            root_member = crate::progression::ROOT_ANCESTRY_TRAIT_MEMBER,
        ));
    }
    if grants {
        let input = parameter(parameters, reader.progression_grant_input(endpoint)?.into());
        branches.push(format!(
            "SELECT json_extract(value,'$[0]') AS source,json_extract(value,'$[1]') AS target,
                json_extract(value,'$[2]') AS kind,'grant:' || json_extract(value,'$[3]') AS witness,
                json_extract(value,'$[4]') AS level,NULL AS feat_level,NULL AS selector_level,
                json_extract(value,'$[5]') AS evidence,NULL AS occurrence_path,
                NULL AS mechanism,NULL AS ancestry_trait,NULL AS authored_target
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

fn verified_classes_sql(parameters: &mut Vec<Value>) -> Result<String, IndexError> {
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
    Ok(format!(
        "SELECT cl.record_id, cl.pack_id, json_extract(identity.value,'$[1]') AS slug
         FROM json_each({classes}) identity
         CROSS JOIN records cl ON cl.key='classes:' || json_extract(identity.value,'$[0]')
            AND cl.content_hash=json_extract(identity.value,'$[2]')"
    ))
}

pub(crate) fn class_feat_membership_sql(
    packs: &str,
    parameters: &mut Vec<Value>,
) -> Result<String, IndexError> {
    let classes = verified_classes_sql(parameters)?;
    let class_pack = admitted_pack("cl", packs);
    let feat_pack = admitted_pack("f", packs);
    let class_feat = class_feat_sql("f");
    Ok(format!(
        "SELECT cl.record_id AS class_id,f.record_id AS feat_id,f.key AS feat_key,f.level
         FROM ({classes}) cl
         CROSS JOIN trait_members t ON t.value=cl.slug AND t.owners_json='[]'
         CROSS JOIN records f ON f.key=t.record_key
         WHERE {class_pack} AND {feat_pack} AND {class_feat}"
    ))
}

#[derive(Debug, Clone, Copy)]
pub enum ClassFeatSelection<'a> {
    List(FeatLevelSelection),
    Native,
    Multiclass(&'a IndexedFeatAccess),
}

const CLASS_FEAT_LEVEL: &str =
    "CASE WHEN typeof(f.level)='integer' AND f.level BETWEEN 0 AND 255 THEN f.level END";

fn class_feat_sql(record: &str) -> String {
    format!(
        "({record}.document_kind='Item' AND {record}.source_type='feat'
           AND {record}.traits_state='value'
           AND EXISTS(SELECT 1 FROM ability_projection a
                      WHERE a.root_record_id={record}.record_id AND a.category='class')
           AND NOT EXISTS(SELECT 1 FROM trait_members t WHERE t.record_key={record}.key
                       AND t.owners_json='[]' AND t.value='archetype'))"
    )
}

pub(crate) fn ancestry_feat_sql(record: &str) -> String {
    format!(
        "({record}.source_type='feat' AND EXISTS(SELECT 1 FROM ability_projection a
                     WHERE a.root_record_id={record}.record_id AND a.category='ancestry'))"
    )
}

/// Both indexed edges and a bound selector use the same membership test,
/// before paging. Only traits belonging to the root feat can exclude it.
pub(crate) fn multiclass_selector_sql(mechanism: &str, provider_id: &str) -> String {
    format!(
        "f.feat_id <> {provider_id}
         AND (json_extract({mechanism},'$.maximum_feat_level') IS NULL
              OR ({CLASS_FEAT_LEVEL}) <= json_extract({mechanism},'$.maximum_feat_level'))
         AND NOT EXISTS (
             SELECT 1 FROM json_each({mechanism},'$.excluded_traits') excluded
             CROSS JOIN trait_members t ON t.record_key=f.feat_key AND t.owners_json='[]'
                                       AND t.value=excluded.value
         )"
    )
}

impl SqliteIndexReader {
    pub fn class_feat_pool_levels(&self, key: &RecordKey) -> Result<Vec<Option<u8>>, IndexError> {
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(Vec::new());
        };
        let mut parameters = vec![packs.into(), key.to_string().into()];
        let members = class_feat_membership_sql("?1", &mut parameters)?;
        let sql = format!(
            "SELECT DISTINCT {CLASS_FEAT_LEVEL} AS level FROM ({members}) f
             WHERE f.class_id=(SELECT record_id FROM records WHERE key=?2)
             ORDER BY level NULLS LAST"
        );
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let rows = statement.query_map(params_from_iter(parameters), |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn class_feat_pool_page(
        &self,
        key: &RecordKey,
        selection: ClassFeatSelection<'_>,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<RecordKey>, IndexError> {
        let requested = query_limit(limit)?;
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(page(Vec::new(), limit));
        };
        let mut parameters = vec![packs.into(), key.to_string().into()];
        let members = class_feat_membership_sql("?1", &mut parameters)?;
        let (filter, order) = match selection {
            ClassFeatSelection::List(selection) => {
                let filter = match selection {
                    FeatLevelSelection::Any => String::new(),
                    FeatLevelSelection::Level(level) => {
                        let level = parameter(&mut parameters, level.map(i64::from).into());
                        format!("AND ({CLASS_FEAT_LEVEL}) IS {level}")
                    }
                };
                (filter, format!("({CLASS_FEAT_LEVEL}) NULLS LAST,"))
            }
            ClassFeatSelection::Native => (String::new(), "f.level IS NULL,f.level,".into()),
            ClassFeatSelection::Multiclass(route) => {
                if route.fact.target != *key
                    || !matches!(route.fact.mechanism, AccessMechanism::MulticlassPool { .. })
                {
                    return Err(IndexError::Invalid("invalid class feat selector".into()));
                }
                let mechanism = parameter(
                    &mut parameters,
                    serde_json::to_string(&route.fact.mechanism)?.into(),
                );
                let provider =
                    parameter(&mut parameters, route.fact.source.record.to_string().into());
                let predicate = multiclass_selector_sql(
                    &mechanism,
                    &format!("(SELECT record_id FROM records WHERE key={provider})"),
                );
                (
                    format!("AND {predicate}"),
                    "f.level IS NULL,f.level,".into(),
                )
            }
        };
        let requested = parameter(&mut parameters, (requested as i64).into());
        let offset = i64::try_from(offset)
            .map_err(|_| IndexError::Invalid("invalid class feat page offset".into()))?;
        let offset = parameter(&mut parameters, offset.into());
        let sql = format!(
            "SELECT r.key FROM ({members}) f JOIN records r ON r.record_id=f.feat_id
             WHERE f.class_id=(SELECT record_id FROM records WHERE key=?2)
             {filter} ORDER BY {order} r.name_lookup_key IS NULL,r.name_lookup_key,r.key LIMIT {requested} OFFSET {offset}"
        );
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let rows = statement.query_map(params_from_iter(parameters), |row| row.get(0))?;
        let entries = rows
            .map(|row| indexed_key(row?))
            .collect::<Result<_, _>>()?;
        Ok(page(entries, limit))
    }

    pub fn class_feat_providers(&self, key: &RecordKey) -> Result<ClassFeatProviders, IndexError> {
        let mut parameters = Vec::new();
        let target = parameter(&mut parameters, key.to_string().into());
        let edges = connection_sql(
            Some(self),
            &BTreeSet::from([ProgressionLinkType::Offers]),
            Some((key, SourceRelationshipDirection::Incoming)),
            &mut parameters,
        )?;
        // The List retains the authored class target in its row ID. The directed
        // relation targets the concrete feat that each class selector can offer.
        // Resolve provider summaries from the anchored edge rows.
        let sql = format!(
            "SELECT e.kind,provider.key,e.evidence,authored.key,e.mechanism,e.witness
             FROM ({edges}) e CROSS JOIN records provider ON provider.record_id=e.source
             LEFT JOIN records authored ON authored.record_id=e.authored_target
             WHERE e.target=(SELECT record_id FROM records WHERE key={target})
               AND e.kind IN ('class_feat','multiclass_feat','selectable')"
        );
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let mut rows = statement.query(params_from_iter(parameters.iter()))?;
        let mut providers = ClassFeatProviders::default();
        while let Some(row) = rows.next()? {
            if row.get::<_, String>(0)? == "class_feat" {
                providers.native_classes.push(indexed_key(row.get(1)?)?);
            } else {
                let source: String = row.get(2)?;
                let mechanism: String = row.get(4)?;
                let routes = if row.get::<_, String>(0)? == "selectable" {
                    &mut providers.selectable
                } else {
                    &mut providers.multiclass
                };
                routes.push(IndexedFeatAccess {
                    occurrence_id: row.get(5)?,
                    fact: FeatAccess {
                        source: serde_json::from_str(&source)?,
                        target: indexed_key(row.get(3)?)?,
                        mechanism: serde_json::from_str(&mechanism)?,
                    },
                });
            }
        }
        Ok(providers)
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
                    e.mechanism,e.ancestry_trait,target.level,authored.key
             FROM neighbors n JOIN edges e ON e.{far}=n.record_id
             JOIN records target ON target.record_id=e.target
             LEFT JOIN records authored ON authored.record_id=e.authored_target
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
        target_level: route_level(row, 10)?,
        authored_target: row
            .get::<_, Option<String>>(11)?
            .map(indexed_key)
            .transpose()?,
    })
}

fn route_level(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<u8>> {
    Ok(match row.get_ref(column)? {
        ValueRef::Integer(level) => u8::try_from(level).ok(),
        _ => None,
    })
}
