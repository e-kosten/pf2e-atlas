//! Read-time progression connections shared by graph pages and query membership.
mod choices;
pub mod facts;
mod pools;
pub use pools::*;
mod selectable;
pub(crate) use crate::progression_families::membership_terms;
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
        awards::Award,
    },
    source_content::SourceContentLocator,
};
pub use choices::*;
use rusqlite::{
    Row, params_from_iter,
    types::{Value, ValueRef},
};
pub(crate) use selectable::SelectorPreparation;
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
        evidence: Option<SourceContentLocator>,
        mechanism: Option<Box<AccessMechanism>>,
        ancestry_trait: Option<String>,
        target_level: Option<u8>,
        authored_target: Option<RecordKey>,
        receipt: Option<Box<Award>>,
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
    let anchor = format!("anchor(id) AS (SELECT record_id FROM records WHERE key={key})");
    if mode == ProgressionDepth::Direct {
        return Ok(format!(
            "r.record_id IN (WITH {anchor} SELECT target FROM ({edges})
                WHERE source=(SELECT id FROM anchor) AND target<>source)"
        ));
    }

    // Reference the materialized relation only once. SQLite expands CTE
    // references before planning and can exhaust its cursor budget in a
    // paged query. UNION terminates cycles. A record reached both directly
    // and indirectly is still direct for the purpose of exclusion.
    let (direct, exclusion) = if mode == ProgressionDepth::Indirect {
        (
            "source=(SELECT id FROM anchor)",
            " GROUP BY id HAVING max(direct)=0",
        )
    } else {
        ("0", "")
    };
    Ok(format!(
        "r.record_id IN (WITH RECURSIVE {anchor},
         edges AS MATERIALIZED ({edges}),
         reachable(id,direct) AS (
             SELECT id,0 FROM anchor
             UNION
             SELECT target,{direct} FROM edges JOIN reachable ON source=reachable.id
         ) SELECT id FROM reachable WHERE id NOT IN anchor{exclusion})"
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
    let paths = connection_sql(reader, Traversal::Search(link_types), endpoint, parameters)?;
    let mut connections = format!("SELECT source,target FROM ({paths})");
    let Some(reader) = reader else {
        // Compilation without an admitted reference has only the named edges.
        return Ok(connections);
    };
    let Some(packs) = reader.family_pack_policy()? else {
        return Ok(connections);
    };
    if !link_types.contains(&ProgressionLinkType::Prerequisites)
        && !link_types.contains(&ProgressionLinkType::Offers)
    {
        return Ok(connections);
    }
    let packs = parameter(parameters, packs.into());
    // A selected class option is a Search shortcut. Graph retains the
    // separate reference and prerequisite hops through the subject.
    if link_types.contains(&ProgressionLinkType::Prerequisites) {
        connections.push_str(&format!(
            " UNION ALL SELECT e.referenced_record_id,e.target_record_id
            FROM progression_edges e JOIN records s ON s.record_id=e.referenced_record_id
            JOIN records t ON t.record_id=e.target_record_id
            WHERE e.kind='prerequisite' AND e.is_class_option=1
              AND e.referenced_record_id IS NOT NULL AND e.referenced_record_id<>e.target_record_id
              AND {} AND {}",
            admitted_pack("s", &packs),
            admitted_pack("t", &packs)
        ));
    }
    if link_types.contains(&ProgressionLinkType::Offers) {
        let ancestry = native_ancestry_definitions(&packs);
        // The separate native Graph lane retains the heritage and feat witnesses.
        connections = format!(
            "WITH {ancestry} {connections}
             UNION ALL SELECT source,target FROM native_ancestry_feats"
        );
    }
    Ok(connections)
}

/// Display sections have distinct ownership. Declared and earlier-choice
/// grants are paged by their own section readers, even if Search can traverse
/// those same receipts as automatic, conditional or selected destinations.
enum Traversal<'a> {
    Search(&'a BTreeSet<ProgressionLinkType>),
    Display { browse_selections: bool },
    ClassProviders,
    Selections,
}

fn connection_sql(
    reader: Option<&SqliteIndexReader>,
    traversal: Traversal<'_>,
    endpoint: Option<(&RecordKey, SourceRelationshipDirection)>,
    parameters: &mut Vec<Value>,
) -> Result<String, IndexError> {
    // Batch totals bind a wanted(id,key) relation. Restrict each branch
    // before expanding a pool, leaving Search and ordinary navigation alone.
    let batch = matches!(traversal, Traversal::Selections);
    let restrict = |predicate| if batch { predicate } else { "" };
    let source = restrict(" AND e.source_record_id IN (SELECT id FROM wanted)");
    let materialized = if endpoint.is_none() {
        "MATERIALIZED"
    } else {
        "NOT MATERIALIZED"
    };
    // Only named-record leaves have a record as their source. Qualified
    // leaves retain their separate subject even when they reference a record.
    let prerequisite = "SELECT e.source_record_id AS source,e.target_record_id AS target,
                'prerequisite' AS kind,CAST(e.edge_id AS TEXT) AS witness,
                NULL AS evidence,
                e.occurrence_path,NULL AS mechanism,NULL AS ancestry_trait,NULL AS authored_target
         FROM progression_edges e WHERE e.kind='prerequisite' AND e.source_record_id IS NOT NULL"
        .to_owned()
        + source;
    use ProgressionLinkType::{
        ConditionalGrants, Grants, Offers, Prerequisites, RequiredDedications,
    };
    let (prerequisites, offers, dedications, awards) = match traversal {
        Traversal::Display { .. } | Traversal::Selections => (
            true,
            true,
            true,
            Some("e.lane IN ('scheduled','fixed')".to_owned()),
        ),
        Traversal::ClassProviders => (false, true, false, None),
        Traversal::Search(types) => {
            if types.len() == 1 && types.contains(&Prerequisites) {
                return Ok(prerequisite);
            }
            let roles = [
                (Grants, "'grants'"),
                (ConditionalGrants, "'conditional_grants'"),
                (Offers, "'offers'"),
            ]
            .into_iter()
            .filter_map(|(role, value)| types.contains(&role).then_some(value))
            .collect::<Vec<_>>();
            (
                types.contains(&Prerequisites),
                types.contains(&Offers),
                types.contains(&RequiredDedications),
                (!roles.is_empty()).then(|| format!("e.role IN ({})", roles.join(","))),
            )
        }
    };
    let reader = reader.ok_or_else(|| {
        IndexError::Invalid("progression access requires an admitted reader".into())
    })?;
    let Some(policy) = reader.family_pack_policy()? else {
        return Ok(if prerequisites {
            prerequisite
        } else {
            format!("{prerequisite} AND 0")
        });
    };

    let mut definitions = Vec::new();
    let mut branches = Vec::new();
    if prerequisites {
        branches.push(prerequisite);
    }
    let packs = if offers || dedications {
        let packs = parameter(parameters, policy.into());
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
             SELECT e.source_record_id AS source,e.target_record_id AS target,json_array(s.key,t.key,e.field_path) AS occurrence,
                    e.mechanism_json AS mechanism,
                    json_object('record',s.key,'owners',json_array(),'field',e.field_path) locator
             FROM progression_edges e
             JOIN records s ON s.record_id=e.source_record_id
             JOIN eligible_packs sp ON sp.pack_id=s.pack_id
             JOIN records t ON t.record_id=e.target_record_id
             JOIN eligible_packs tp ON tp.pack_id=t.pack_id
             WHERE e.kind='feat_access'{dedication_filter}{source}
         )"
        ));
        branches.push(
            "SELECT source,target,json_extract(mechanism,'$.kind') AS kind,
                occurrence AS witness,coalesce(json_extract(mechanism,'$.evidence.field'),locator)
                AS evidence,NULL AS occurrence_path,mechanism,NULL AS ancestry_trait,NULL AS authored_target
         FROM explicit_access WHERE json_extract(mechanism,'$.kind')<>'multiclass_pool'"
                .to_owned(),
        );
        Some(packs)
    } else {
        None
    };
    if let Some(packs) = packs.filter(|_| offers) {
        let browse = matches!(
            traversal,
            Traversal::Display {
                browse_selections: true
            }
        );
        if let Some(selectable) = reader.selection_sql(
            &packs,
            endpoint,
            parameters,
            batch,
            batch
                || (browse
                    && endpoint.is_some_and(|(_, d)| d == SourceRelationshipDirection::Outgoing)),
        )? {
            branches.push(format!("SELECT * FROM ({selectable})"));
        }
        let class_feats = class_feat_membership_sql(&packs) + restrict(
            " AND h.record_id IN (SELECT id FROM wanted UNION SELECT target FROM explicit_access
                 WHERE json_extract(mechanism,'$.kind')='multiclass_pool')"
        );
        let unique_pool = restrict(" AND (SELECT count(*) FROM explicit_access sibling
            WHERE sibling.source=a.source AND json_extract(sibling.mechanism,'$.kind')='multiclass_pool')=1");
        let requested_pool = restrict(" AND pool.record_id IN (SELECT id FROM wanted)");
        definitions.push(format!("class_feats AS {materialized} ({class_feats})"));
        let selector = multiclass_selector_sql("a.mechanism", "a.source");
        let ancestry_feat = ancestry_feat_sql("r");
        branches.push(format!(
            "SELECT class_id,feat_id,'class_feat','class',NULL,NULL,NULL,NULL,NULL
         FROM class_feats
         UNION ALL
         SELECT a.source,f.feat_id,'multiclass_feat',a.occurrence,a.locator,NULL,a.mechanism,NULL,a.target
         FROM explicit_access a JOIN class_feats f ON f.class_id=a.target
         WHERE json_extract(a.mechanism,'$.kind')='multiclass_pool'
           AND {selector}{unique_pool}
         UNION ALL
         SELECT pool.record_id,r.record_id,'ancestry_feat',
                'ancestry:' || json_extract(access.value,'$.trait_key'),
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
         WHERE pool.part=0 AND pool.ancestry_access_json IS NOT NULL AND {ancestry_feat}
           AND r.record_id<>pool.record_id{requested_pool}",
            root_member = crate::progression::ROOT_ANCESTRY_TRAIT_MEMBER,
        ));
    }
    if let Some(awards) = awards {
        branches.push(format!(
            "SELECT e.source_record_id AS source,e.target_record_id AS target,
                e.lane || '_grant' AS kind,e.edge_id AS witness,
                NULL AS evidence,NULL AS occurrence_path,
                NULL AS mechanism,NULL AS ancestry_trait,NULL AS authored_target
             FROM progression_edges e WHERE e.kind='award' AND {awards}{source}"
        ));
    }

    let edges = branches.join(" UNION ALL ");
    if definitions.is_empty() {
        Ok(edges)
    } else {
        Ok(format!("WITH {} {edges}", definitions.join(", ")))
    }
}

pub(crate) fn class_feat_membership_sql(packs: &str) -> String {
    let class_pack = admitted_pack("cl", packs);
    let feat_pack = admitted_pack("f", packs);
    let class_feat = class_feat_sql("f");
    format!(
        "SELECT cl.record_id AS class_id,f.record_id AS feat_id,f.key AS feat_key,f.level
         FROM record_progression h JOIN records cl ON cl.record_id=h.record_id
         CROSS JOIN trait_members t ON t.value=json_extract(h.advancement_json,'$.slug') AND t.owners_json='[]'
         CROSS JOIN records f ON f.key=t.record_key
         WHERE h.part=0 AND h.advancement_json IS NOT NULL AND {class_pack} AND {feat_pack} AND {class_feat}"
    )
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
        let parameters = [packs, key.to_string()];
        let members = class_feat_membership_sql("?1");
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
        let members = class_feat_membership_sql("?1");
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
            Traversal::ClassProviders,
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
        let mut ids = crate::feat_access::AccessIds::default();
        while let Some(row) = rows.next()? {
            if row.get::<_, String>(0)? == "class_feat" {
                providers.native_classes.push(indexed_key(row.get(1)?)?);
            } else {
                let source: String = row.get(2)?;
                let mechanism = serde_json::from_str(&row.get::<_, String>(4)?)?;
                let selectable = row.get::<_, String>(0)? == "selectable";
                let routes = if selectable {
                    &mut providers.selectable
                } else {
                    &mut providers.multiclass
                };
                let witness = row.get::<_, String>(5)?;
                routes.push(IndexedFeatAccess {
                    occurrence_id: if selectable {
                        witness
                    } else {
                        ids.next(&witness, &mechanism)?
                    },
                    fact: FeatAccess {
                        source: serde_json::from_str(&source)?,
                        target: indexed_key(row.get(3)?)?,
                        mechanism,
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
        browse_selections: bool,
        choices: Option<&BuildCatalog>,
    ) -> Result<ProgressionPage<ProgressionPathNeighbor>, IndexError> {
        self.scoped_progression_paths(
            key,
            direction,
            (offset, limit),
            browse_selections,
            choices,
            None,
        )
    }

    pub fn scoped_progression_paths(
        &self,
        key: &RecordKey,
        direction: SourceRelationshipDirection,
        window: (usize, usize),
        browse_selections: bool,
        choices: Option<&BuildCatalog>,
        allowed: Option<&BTreeSet<RecordKey>>,
    ) -> Result<ProgressionPage<ProgressionPathNeighbor>, IndexError> {
        let (offset, limit) = window;
        let requested = query_limit(limit)?;
        let mut parameters = Vec::new();
        let anchor = parameter(&mut parameters, key.to_string().into());
        let edges = connection_sql(
            Some(self),
            Traversal::Display { browse_selections },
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
        // Suppress only the class-option or adopted selector witness
        // replaced by this decision. Other offers, grants and requirements
        // for the very same neighbor must survive before LIMIT/OFFSET.
        let mut represented = String::new();
        if let Some(catalog) = choices {
            let (keys, adopted) = catalog.represented(key, direction);
            if !keys.is_empty() {
                let keys = parameter(&mut parameters, serde_json::to_string(&keys)?.into());
                let role = if adopted {
                    "(kind='class_option' OR (kind='selectable' AND json_extract(mechanism,'$.pool')='adopted_ancestry'))"
                } else {
                    "kind='class_option'"
                };
                represented = format!(
                    "AND NOT ({role} AND {far} IN (SELECT r.record_id FROM json_each({keys}) k JOIN records r ON r.key=k.value))"
                );
            }
        }
        if direction == SourceRelationshipDirection::Outgoing
            && let Some(keys) = allowed
        {
            let keys = parameter(&mut parameters, serde_json::to_string(keys)?.into());
            represented.push_str(&format!(
                " AND (kind<>'selectable' OR target IN (SELECT r.record_id FROM json_each({keys}) k JOIN records r ON r.key=k.value))"
            ));
        }
        let sql = format!(
            "WITH edges AS MATERIALIZED (
                SELECT * FROM ({edges}) WHERE {near}=(SELECT record_id FROM records WHERE key={anchor}) {represented}
             ), neighbors AS (
                SELECT DISTINCT r.record_id,r.key,r.level,r.name_lookup_key FROM edges
                JOIN records r ON r.record_id=edges.{far}
                WHERE r.document_kind<>'Macro'
                ORDER BY r.level IS NULL,r.level,r.name_lookup_key,r.key LIMIT {limit} OFFSET {offset}
             )
             SELECT n.key,e.kind,e.witness,e.evidence,e.occurrence_path,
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
        let mut award_ids = Vec::new();
        let mut ids = crate::feat_access::AccessIds::default();
        while let Some(row) = rows.next()? {
            let record_key = indexed_key(row.get(0)?)?;
            if entries
                .last()
                .is_some_and(|entry| entry.record_key != record_key)
            {
                ids = Default::default();
            }
            let route = path_route(row, &mut award_ids, &mut ids)?;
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
        let mut visible = page(entries, requested - 1);
        // Do not hydrate the lookahead neighbor, or unrelated grants of a
        // provider that happened to match a single incoming route.
        let routes = visible.entries.iter_mut().flat_map(|entry| &mut entry.routes)
            .filter(|route| matches!(route, ProgressionPathRoute::Access { kind, .. } if kind.is_grant()))
            .collect::<Vec<_>>();
        award_ids.truncate(routes.len());
        for (route, grant) in routes
            .into_iter()
            .zip(self.progression_grants_by_id(&award_ids)?)
        {
            if let ProgressionPathRoute::Access {
                id,
                evidence,
                receipt,
                ..
            } = route
            {
                *id = grant.public_id();
                *evidence = Some(grant.evidence());
                *receipt = Some(Box::new(grant.award));
            }
        }
        Ok(visible)
    }
}

fn path_route(
    row: &Row<'_>,
    awards: &mut Vec<i64>,
    ids: &mut crate::feat_access::AccessIds,
) -> Result<ProgressionPathRoute, IndexError> {
    let kind: String = row.get(1)?;
    if kind == "prerequisite" {
        return Ok(ProgressionPathRoute::Prerequisite {
            occurrence_path: row.get(4)?,
        });
    }
    let evidence = row.get::<_, Option<String>>(3)?;
    let mechanism = row
        .get::<_, Option<String>>(5)?
        .as_deref()
        .map(serde_json::from_str::<Box<AccessMechanism>>)
        .transpose()?;
    let kind = ProgressionAccessKind::parse(&kind)?;
    let id = if kind.is_grant() {
        let edge = row.get::<_, i64>(2)?;
        awards.push(edge);
        String::new() // filled from the addressed receipt on the visible page
    } else if let Some(mechanism) = mechanism.as_deref()
        && kind != ProgressionAccessKind::Selectable
    {
        ids.next(&row.get::<_, String>(2)?, mechanism)?
    } else {
        row.get(2)?
    };
    Ok(ProgressionPathRoute::Access {
        id,
        kind,
        receipt: None,
        evidence: evidence.as_deref().map(serde_json::from_str).transpose()?,
        mechanism,
        ancestry_trait: row.get(6)?,
        target_level: route_level(row, 7)?,
        authored_target: row
            .get::<_, Option<String>>(8)?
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
