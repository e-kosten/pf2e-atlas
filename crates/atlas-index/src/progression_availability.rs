//! The admitted progression evidence shared by record readers and search.
use crate::{
    IndexError, SqliteIndexReader,
    progression_families::native_ancestry_definitions,
    progression_paths::{ancestry_feat_sql, class_feat_membership_sql, multiclass_selector_sql},
    progression_subjects::batched_declared_grant_relation,
    query::compiler::parameter,
};
use atlas_domain::RecordKey;
use atlas_record::progression::companions::catalogs;
use rusqlite::{params_from_iter, types::Value};

pub(crate) fn compile_has_progression(
    reader: Option<&SqliteIndexReader>,
    parameters: &mut Vec<Value>,
    keys: Option<&[RecordKey]>,
) -> Result<String, IndexError> {
    let reader = reader.ok_or_else(|| {
        IndexError::Invalid("progression availability requires an admitted reader".into())
    })?;
    if let Some(membership) = reader.full_progression_membership.get() {
        let members = parameter(parameters, membership.clone().into());
        return Ok(format!(
            "r.record_id IN (SELECT value FROM json_each({members}))"
        ));
    }
    let Some(policy) = reader
        .context()
        .reference_preparation
        .as_ref()
        .filter(|policy| policy.source_package.as_deref() == Some("pf2e"))
    else {
        return Ok("FALSE".into());
    };
    let packs = parameter(
        parameters,
        serde_json::to_string(&policy.pack_systems)?.into(),
    );
    let classes = class_feat_membership_sql(&packs, parameters)?;
    let providers = parameter(
        parameters,
        reader.progression_provider_keys()?.to_owned().into(),
    );
    let admitted = |alias: &str| {
        format!(
            "NOT EXISTS(SELECT 1 FROM json_each({packs}) p
                    WHERE p.key={alias}.pack_id AND p.value IS NOT 'pf2e')"
        )
    };
    let explicit = |endpoint: &str, other: &str| {
        format!(
            "EXISTS(SELECT 1 FROM progression_edges e
          CROSS JOIN records peer ON peer.record_id=e.{other}_record_id
          WHERE e.{endpoint}_record_id=r.record_id AND e.kind='feat_access'
            AND json_extract(e.mechanism_json,'$.kind')<>'multiclass_pool' AND {})",
            admitted("peer")
        )
    };
    let selections = reader.selection_sql(&packs, None, parameters)?.map_or(String::new(), |rows| format!(
        "OR r.record_id IN (WITH choices AS MATERIALIZED (SELECT source,target FROM ({rows})) SELECT source FROM choices UNION ALL SELECT target FROM choices)"
    ));
    let reviewed = reader.reviewed_substitutions(keys)?;
    let excluded = parameter(
        parameters,
        serde_json::to_string(&reviewed.excluded())?.into(),
    );
    let admitted_ids = parameter(
        parameters,
        serde_json::to_string(&reviewed.occurrences())?.into(),
    );
    let declared = batched_declared_grant_relation(&packs);
    let native_ancestry = native_ancestry_definitions(&packs);
    // EXISTS probes only one endpoint at a time. A class feat reached through a
    // multiclass selector already matches its native class pool in reverse.
    Ok(format!(
        "({record_pack} AND (
           EXISTS(SELECT 1 FROM record_progression q WHERE q.record_id=r.record_id
                  AND q.requirements_json IS NOT NULL)
           OR EXISTS(SELECT 1 FROM progression_edges e WHERE e.source_record_id=r.record_id
                     AND e.kind='prerequisite')
           OR EXISTS(SELECT 1 FROM progression_outcomes o WHERE o.owner_record_id=r.record_id)
           OR EXISTS(SELECT 1 FROM progression_outcomes o WHERE o.target_subject=r.key AND o.operation='deferred_grant')
           OR EXISTS(SELECT 1 FROM progression_edges e WHERE e.referenced_record_id=r.record_id
                     AND e.kind='prerequisite')
           OR {explicit_out}
           OR {explicit_in}
           {selections}
           OR r.record_id IN (
                 WITH granted AS MATERIALIZED (
                     SELECT o.record_id AS source,o.target_record_id AS target {declared}
                     AND o.occurrence_id NOT IN (SELECT value FROM json_each({excluded}))
                     UNION ALL
                     SELECT record_id,target_record_id FROM relationship_occurrences
                     WHERE occurrence_id IN (SELECT value FROM json_each({admitted_ids})) AND origin='content'
                 )
                 SELECT source FROM granted UNION ALL SELECT target FROM granted)
           OR r.key IN (SELECT value FROM json_each({providers}))
           OR (r.pack_id='classes' AND EXISTS(
                 SELECT 1 FROM ({classes}) f WHERE f.class_id=r.record_id))
           OR r.record_id IN (SELECT f.feat_id FROM ({classes}) f)
           OR EXISTS(
                 SELECT 1 FROM progression_edges e
                 CROSS JOIN ({classes}) f ON f.class_id=e.target_record_id
                 WHERE e.source_record_id=r.record_id AND e.kind='feat_access'
                   AND json_extract(e.mechanism_json,'$.kind')='multiclass_pool'
                   AND {selector})
           OR EXISTS(
                 SELECT 1 FROM record_progression h
                 CROSS JOIN json_each(h.ancestry_access_json) a
                 CROSS JOIN trait_members t ON t.value=json_extract(a.value,'$.trait_key')
                                           AND t.owners_json='[]' AND t.lookup_member=1
                 CROSS JOIN records f ON f.key=t.record_key
                 WHERE h.record_id=r.record_id AND h.ancestry_access_json IS NOT NULL
                   AND f.record_id<>r.record_id AND {feat_pack} AND {ancestry_feat})
           OR r.record_id IN (
                 SELECT f.record_id FROM record_progression h
                 CROSS JOIN json_each(h.ancestry_access_json) a
                 CROSS JOIN trait_members t ON t.value=json_extract(a.value,'$.trait_key')
                                           AND t.owners_json='[]' AND t.lookup_member=1
                 CROSS JOIN records f ON f.key=t.record_key
                 CROSS JOIN records provider ON provider.record_id=h.record_id
                 WHERE h.ancestry_access_json IS NOT NULL AND h.record_id<>f.record_id
                   AND {feat_pack} AND {provider_pack} AND {ancestry_feat})
           OR r.record_id IN (
                 WITH {native_ancestry}, pairs AS MATERIALIZED (
                     SELECT source,target FROM heritage_choices
                     UNION ALL SELECT source,target FROM native_ancestry_feats
                 )
                 SELECT source FROM pairs UNION ALL SELECT target FROM pairs)
        ))",
        record_pack = admitted("r"),
        feat_pack = admitted("f"),
        provider_pack = admitted("provider"),
        explicit_out = explicit("source", "target"),
        explicit_in = explicit("target", "source"),
        ancestry_feat = ancestry_feat_sql("f"),
        selector = multiclass_selector_sql("e.mechanism_json", "e.source_record_id"),
    ))
}

impl SqliteIndexReader {
    /// Facet counterfactuals on an unconstrained corpus can share one full
    /// evaluation in the admitted reader. Lexical and explicit-key reads keep
    /// their candidate-bound path and never cache a partial set.
    pub(crate) fn reuse_full_progression_membership(&self) -> Result<(), IndexError> {
        if self.full_progression_membership.get().is_some() {
            return Ok(());
        }
        let mut parameters = Vec::new();
        let eligibility = compile_has_progression(Some(self), &mut parameters, None)?;
        let sql = format!(
            "SELECT r.record_id FROM records r WHERE r.document_kind<>'Macro' AND {eligibility}"
        );
        self.count_statement();
        let ids = self
            .native()?
            .prepare_cached(&sql)?
            .query_map(params_from_iter(parameters.iter()), |row| {
                row.get::<_, i64>(0)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let membership = serde_json::to_string(&ids)?;
        self.full_progression_membership.get_or_init(|| membership);
        Ok(())
    }

    fn progression_provider_keys(&self) -> Result<&str, IndexError> {
        if let Some(keys) = self.progression_provider_keys.get() {
            return Ok(keys);
        }
        let capabilities = catalogs()
            .map_err(|error| IndexError::Invalid(error.into()))?
            .keys()
            .copied()
            .collect();
        let mut keys = self
            .companion_providers(&capabilities)?
            .into_values()
            .flatten()
            .map(|provider| provider.key.to_string())
            .collect::<std::collections::BTreeSet<_>>();
        // A verified restricted domain can be explained even when there is
        // no exact rank to index. Reuse the generation's provider cache.
        let candidates = atlas_record::progression::symbolic_providers()
            .filter(|k| self.progression_pack_applies(k))
            .cloned()
            .collect::<Vec<_>>();
        for source in self.read_source_records(&candidates)? {
            let grants = atlas_record::progression::proficiency_evidence(&source).grants;
            if grants
                .iter()
                .flat_map(|g| g.branches())
                .any(|(_, b)| b.width() == 0)
            {
                keys.insert(source.key().to_string());
            }
        }
        let keys = serde_json::to_string(&keys)?;
        Ok(self.progression_provider_keys.get_or_init(|| keys))
    }

    pub fn record_has_progression(&self, key: &RecordKey) -> Result<bool, IndexError> {
        let mut parameters = Vec::new();
        let requested = parameter(&mut parameters, key.to_string().into());
        let eligible =
            compile_has_progression(Some(self), &mut parameters, Some(std::slice::from_ref(key)))?;
        let sql = format!(
            "SELECT 1 FROM records r WHERE r.key={requested} AND r.document_kind<>'Macro' AND {eligible}"
        );
        self.count_statement();
        Ok(self
            .native()?
            .prepare_cached(&sql)?
            .exists(params_from_iter(parameters.iter()))?)
    }

    pub fn progression_record_keys(
        &self,
        keys: &[RecordKey],
    ) -> Result<std::collections::BTreeSet<RecordKey>, IndexError> {
        if keys.is_empty() {
            return Ok(Default::default());
        }
        let mut parameters = Vec::new();
        let requested = parameter(&mut parameters, serde_json::to_string(keys)?.into());
        let eligible = compile_has_progression(Some(self), &mut parameters, Some(keys))?;
        let sql = format!(
            "SELECT r.key FROM json_each({requested}) requested
             CROSS JOIN records r ON r.key=requested.value
             WHERE r.document_kind<>'Macro' AND {eligible}"
        );
        self.count_statement();
        self.native()?
            .prepare_cached(&sql)?
            .query_map(params_from_iter(parameters.iter()), |row| {
                row.get::<_, String>(0)
            })?
            .map(|row| crate::progression::indexed_key(row?))
            .collect()
    }

    pub fn progression_prerequisite_dependents(&self, key: &RecordKey) -> Result<bool, IndexError> {
        use crate::progression::HAS_PREREQUISITE_DEPENDENTS;
        self.count_statement();
        Ok(self
            .native()?
            .prepare_cached(&format!(
                "SELECT 1 FROM records r WHERE r.key=?1 AND {HAS_PREREQUISITE_DEPENDENTS}"
            ))?
            .exists([key.to_string()])?)
    }
}
