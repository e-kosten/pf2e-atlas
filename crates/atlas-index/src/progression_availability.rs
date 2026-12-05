//! The admitted progression evidence shared by record readers and search.
use crate::{
    IndexError, SourceRelationshipDirection, SqliteIndexReader, progression_paths::connection_sql,
    progression_subjects::declared_grant_relation, query::compiler::parameter,
};
use atlas_domain::{ProgressionLinkType, RecordKey};
use atlas_record::progression::companions::catalogs;
use rusqlite::{OptionalExtension, params_from_iter, types::Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressionAvailability {
    pub has_dependents: bool,
    pub has_list: bool,
    pub has_access: bool,
    pub has_graph: bool,
}

pub(crate) fn compile_has_progression(
    reader: Option<&SqliteIndexReader>,
    parameters: &mut Vec<Value>,
) -> Result<String, IndexError> {
    let reader = reader.ok_or_else(|| {
        IndexError::Invalid("progression availability requires an admitted reader".into())
    })?;
    let members = parameter(
        parameters,
        reader.progression_membership()?.to_owned().into(),
    );
    Ok(format!(
        "r.record_id IN (SELECT value FROM json_each({members}))"
    ))
}

impl SqliteIndexReader {
    fn progression_membership(&self) -> Result<&str, IndexError> {
        if let Some(members) = self.progression_membership.get() {
            return Ok(members);
        }
        let mut parameters = Vec::new();
        let sql = availability_sql(self, None, &mut parameters)?;
        self.count_statement();
        let ids = self
            .native()?
            .prepare_cached(&sql)?
            .query_map(params_from_iter(parameters.iter()), |row| {
                row.get::<_, i64>(0)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let members = serde_json::to_string(&ids)?;
        // Counts, results and facets may repeat the predicate within this
        // admitted snapshot. They can share its bounded record ID set.
        Ok(self.progression_membership.get_or_init(|| members))
    }

    pub fn progression_availability(
        &self,
        key: &RecordKey,
    ) -> Result<Option<ProgressionAvailability>, IndexError> {
        let mut parameters = Vec::new();
        let sql = availability_sql(self, Some(key), &mut parameters)?;
        self.count_statement();
        Ok(self
            .native()?
            .prepare_cached(&sql)?
            .query_row(params_from_iter(parameters.iter()), |row| {
                Ok(ProgressionAvailability {
                    has_dependents: row.get(1)?,
                    has_list: row.get(2)?,
                    has_access: row.get(3)?,
                    has_graph: row.get(4)?,
                })
            })
            .optional()?)
    }
}

fn availability_sql(
    reader: &SqliteIndexReader,
    key: Option<&RecordKey>,
    parameters: &mut Vec<Value>,
) -> Result<String, IndexError> {
    let Some(policy) = reader
        .context()
        .reference_preparation
        .as_ref()
        .filter(|policy| policy.source_package.as_deref() == Some("pf2e"))
    else {
        return Ok("SELECT 0 AS id, 0, 0, 0, 0 WHERE FALSE".into());
    };
    if key.is_some_and(|key| {
        !crate::reference_pack_applies(Some(policy), "pf2e", key.pack().as_str())
    }) {
        return Ok("SELECT 0 AS id, 0, 0, 0, 0 WHERE FALSE".into());
    }

    let scope = key.map(|key| parameter(parameters, key.to_string().into()));
    let predicate = |column: &str| match &scope {
        Some(scope) => format!(" AND {column}=(SELECT record_id FROM records WHERE key={scope})"),
        None => String::new(),
    };
    let links = ProgressionLinkType::ALL
        .into_iter()
        // A checked grant already qualifies both endpoints via the declared
        // graph relation. Verify grant bodies only for a keyed reader's List.
        .filter(|kind| key.is_some() || *kind != ProgressionLinkType::Grants)
        .collect();
    let routes = match key {
        Some(key) => {
            let incoming = connection_sql(
                Some(reader),
                &links,
                Some((key, SourceRelationshipDirection::Incoming)),
                parameters,
            )?;
            let outgoing = connection_sql(
                Some(reader),
                &links,
                Some((key, SourceRelationshipDirection::Outgoing)),
                parameters,
            )?;
            format!(
                "SELECT * FROM ({incoming}) WHERE kind<>'prerequisite' {incoming_scope}
                 UNION ALL
                 SELECT * FROM ({outgoing}) WHERE kind<>'prerequisite' {outgoing_scope}",
                incoming_scope = predicate("target"),
                outgoing_scope = predicate("source"),
            )
        }
        None => format!(
            "SELECT * FROM ({}) WHERE kind<>'prerequisite'",
            connection_sql(Some(reader), &links, None, parameters)?,
        ),
    };
    let packs = parameter(
        parameters,
        serde_json::to_string(&policy.pack_systems)?.into(),
    );
    let known_catalogs = catalogs().map_err(|error| IndexError::Invalid(error.into()))?;
    let capabilities = known_catalogs
        .iter()
        .filter(|(_, catalog)| {
            key.is_none_or(|key| catalog.keys().any(|candidate| candidate == key))
        })
        .map(|(capability, _)| *capability)
        .collect();
    let providers = reader
        .companion_providers(&capabilities)?
        .into_values()
        .flatten()
        .filter(|provider| key.is_none_or(|key| key == &provider.key))
        .map(|provider| provider.key.to_string())
        .collect::<Vec<_>>();
    let providers = parameter(parameters, serde_json::to_string(&providers)?.into());
    let grants = declared_grant_relation(&packs);
    Ok(format!(
        "WITH routes AS MATERIALIZED ({routes}),
         declared AS MATERIALIZED (
             SELECT s.record_id AS source,t.record_id AS target {grants} {declared_scope}
         ),
         flags(id,dependents,in_list,access,in_graph) AS (
             SELECT p.record_id,0,1,0,1 FROM record_progression p
             WHERE p.requirements_json IS NOT NULL {requirements_scope}
             UNION ALL
             SELECT e.source_record_id,1,1,0,1 FROM progression_edges e
             WHERE e.kind='prerequisite' AND e.source_record_id IS NOT NULL {source_scope}
             UNION ALL
             SELECT e.referenced_record_id,1,1,0,1 FROM progression_edges e
             WHERE e.kind='prerequisite' AND e.referenced_record_id IS NOT NULL {reference_scope}
             UNION ALL
             SELECT source,0,1,kind<>'ancestry_feat',1 FROM routes {route_source}
             UNION ALL
             SELECT target,0,1,kind<>'ancestry_feat',1 FROM routes {route_target}
             UNION ALL
             SELECT e.source_record_id,0,0,0,1 FROM progression_edges e
             WHERE e.kind='skill_grant' {source_scope}
             UNION ALL
             SELECT source,0,0,0,1 FROM declared {route_source}
             UNION ALL
             SELECT target,0,0,0,1 FROM declared {route_target}
             UNION ALL
             SELECT r.record_id,0,0,0,1
             FROM json_each({providers}) provider JOIN records r ON r.key=provider.value
         )
         SELECT id,MAX(dependents),MAX(in_list),MAX(access),MAX(in_graph)
         FROM flags JOIN records results ON results.record_id=flags.id
         WHERE results.document_kind<>'Macro'
           AND NOT EXISTS(SELECT 1 FROM json_each({packs}) scope
                          WHERE scope.key=results.pack_id AND scope.value IS NOT 'pf2e')
         GROUP BY id",
        requirements_scope = predicate("p.record_id"),
        source_scope = predicate("e.source_record_id"),
        reference_scope = predicate("e.referenced_record_id"),
        route_source = scope.as_ref().map_or(String::new(), |scope| {
            format!("WHERE source=(SELECT record_id FROM records WHERE key={scope})")
        }),
        route_target = scope.as_ref().map_or(String::new(), |scope| {
            format!("WHERE target=(SELECT record_id FROM records WHERE key={scope})")
        }),
        declared_scope = scope.as_ref().map_or(String::new(), |scope| {
            format!("AND (s.key={scope} OR t.key={scope})")
        }),
    ))
}
