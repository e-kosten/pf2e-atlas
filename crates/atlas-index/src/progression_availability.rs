//! The admitted progression evidence shared by record readers and search.
use crate::{
    IndexError, SqliteIndexReader,
    progression_families::{admitted_pack, native_ancestry_definitions},
    progression_paths::{ancestry_feat_sql, class_feat_membership_sql, multiclass_selector_sql},
    query::compiler::parameter,
};
use atlas_domain::RecordKey;
use rusqlite::{params_from_iter, types::Value};

pub(crate) fn compile_has_progression(
    reader: Option<&SqliteIndexReader>,
    parameters: &mut Vec<Value>,
) -> Result<String, IndexError> {
    let reader = reader.ok_or_else(|| {
        IndexError::Invalid("progression availability requires an admitted reader".into())
    })?;
    let Some(policy) = reader.family_pack_policy()? else {
        return Ok("FALSE".into());
    };
    let packs = parameter(parameters, policy.into());
    let classes = class_feat_membership_sql(&packs);
    let admitted = |alias: &str| admitted_pack(alias, &packs);
    let explicit = |endpoint: &str, other: &str| {
        format!(
            "EXISTS(SELECT 1 FROM progression_edges e
          CROSS JOIN records peer ON peer.record_id=e.{other}_record_id
          WHERE e.{endpoint}_record_id=r.record_id AND e.kind='feat_access'
            AND json_extract(e.mechanism_json,'$.kind')<>'multiclass_pool' AND {})",
            admitted("peer")
        )
    };
    let selections = reader.selection_sql(&packs, None, parameters, false, false)?.map_or(String::new(), |rows| format!(
        "OR r.record_id IN (WITH choices AS MATERIALIZED (SELECT source,target FROM ({rows})) SELECT source FROM choices UNION ALL SELECT target FROM choices)"
    ));
    let native_ancestry = native_ancestry_definitions(&packs);
    // EXISTS probes only one endpoint at a time. A class feat reached through a
    // multiclass selector already matches its native class pool in reverse.
    Ok(format!(
        "({record_pack} AND (
           EXISTS(SELECT 1 FROM record_progression q WHERE q.record_id=r.record_id
                  AND (q.part>0 OR (q.part=0 AND (q.requirements_json IS NOT NULL OR q.companions_json IS NOT NULL))))
           OR EXISTS(SELECT 1 FROM progression_edges e WHERE e.source_record_id=r.record_id
                     AND e.kind='prerequisite')
           OR EXISTS(SELECT 1 FROM progression_edges e WHERE e.target_record_id=r.record_id
                     AND e.kind='award')
           OR EXISTS(SELECT 1 FROM progression_edges e WHERE e.contributor_record_id=r.record_id)
           OR EXISTS(SELECT 1 FROM progression_edges e WHERE e.referenced_record_id=r.record_id
                     AND e.kind='prerequisite')
           OR {explicit_out}
           OR {explicit_in}
           {selections}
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
                 WHERE h.record_id=r.record_id AND h.part=0 AND h.ancestry_access_json IS NOT NULL
                   AND f.record_id<>r.record_id AND {feat_pack} AND {ancestry_feat})
           OR r.record_id IN (
                 SELECT f.record_id FROM record_progression h
                 CROSS JOIN json_each(h.ancestry_access_json) a
                 CROSS JOIN trait_members t ON t.value=json_extract(a.value,'$.trait_key')
                                           AND t.owners_json='[]' AND t.lookup_member=1
                 CROSS JOIN records f ON f.key=t.record_key
                 CROSS JOIN records provider ON provider.record_id=h.record_id
                 WHERE h.part=0 AND h.ancestry_access_json IS NOT NULL AND h.record_id<>f.record_id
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
    pub fn has_spell_advancement(&self, key: &RecordKey) -> Result<bool, IndexError> {
        self.count_statement();
        Ok(self.native()?.prepare_cached("SELECT 1 FROM records r JOIN progression_outcomes o ON o.owner_record_id=r.record_id WHERE r.key=?1 AND o.spell_benefit IS NOT NULL AND o.operation NOT IN ('grant','spell_receipt','deferred_grant')")?.exists([key.to_string()])?)
    }

    pub fn record_has_progression(&self, key: &RecordKey) -> Result<bool, IndexError> {
        let mut parameters = Vec::new();
        let requested = parameter(&mut parameters, key.to_string().into());
        let eligible = compile_has_progression(Some(self), &mut parameters)?;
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
        let eligible = compile_has_progression(Some(self), &mut parameters)?;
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
