//! Direct Search actions use the same positive Boolean branches as reference
//! evidence. Only the prepared award address can tie a contributor to a target.
use super::{compile_tree, parameter};
use crate::{IndexError, SqliteIndexReader, ValidatedQuery};
use atlas_domain::query::{
    PROGRESSION_EFFECTS, ProgressionDepth, ProgressionLinkType, QueryCompare, QueryExpression,
    QueryPredicate,
};
use atlas_domain::{QueryRelationshipDirection, RecordKey};
use rusqlite::{params_from_iter, types::Value};

pub struct AwardProof {
    /// Number of distinct focused paths for this result across all matched clauses.
    pub total: u64,
    pub clause_id: String,
    pub direction: QueryRelationshipDirection,
    pub role: ProgressionLinkType,
    pub address: Option<String>,
    pub spell: Option<crate::OutcomePath>,
    pub decision: String,
    pub provider: RecordKey,
    pub contributor: Option<RecordKey>,
    pub target: RecordKey,
    pub provider_label: String,
    pub contributor_label: Option<String>,
    pub target_label: String,
}

fn has_target(p: &QueryPredicate) -> bool {
    match &p.expression {
        QueryExpression::Compare {
            field,
            op: QueryCompare::Eq,
            ..
        }
        | QueryExpression::In { field, .. } => matches!(field.as_str(), "target" | "spell_benefit"),
        QueryExpression::AnyOf { children } | QueryExpression::AllOf { children } => {
            children.iter().any(has_target)
        }
        QueryExpression::Not { predicate } => has_target(predicate),
        _ => false,
    }
}

pub fn has_award_filter(p: &QueryPredicate) -> bool {
    match &p.expression {
        QueryExpression::ProgressionWith { .. } => true,
        QueryExpression::ProgressionFrom {
            mode: ProgressionDepth::Direct,
            link_types,
            ..
        } => {
            link_types.contains(&ProgressionLinkType::Offers)
                || link_types.contains(&ProgressionLinkType::Grants)
                || link_types.contains(&ProgressionLinkType::ConditionalGrants)
        }
        QueryExpression::Exists {
            collection,
            predicate,
            ..
        } => collection == PROGRESSION_EFFECTS && has_target(predicate),
        QueryExpression::AnyOf { children } | QueryExpression::AllOf { children } => {
            children.iter().any(has_award_filter)
        }
        QueryExpression::Not { predicate } => has_award_filter(predicate),
        _ => false,
    }
}

fn matches_award(
    predicate: &QueryPredicate,
    reader: Option<&SqliteIndexReader>,
    params: &mut Vec<Value>,
) -> Result<(bool, String), IndexError> {
    let mut key = |k: &RecordKey| parameter(params, k.to_string().into());
    Ok(match &predicate.expression {
        QueryExpression::ProgressionWith {
            contributor,
            role,
            provider,
        } => {
            let mut condition = format!(
                "input.key={} AND a.role='{}'",
                key(contributor),
                role.as_str()
            );
            if let Some(provider) = provider {
                condition.push_str(&format!(" AND provider.key={}", key(provider)));
            }
            (false, condition)
        }
        QueryExpression::ProgressionFrom {
            record_key,
            link_types,
            ..
        } => {
            let roles = [
                (ProgressionLinkType::Offers, "offers"),
                (ProgressionLinkType::Grants, "grants"),
                (ProgressionLinkType::ConditionalGrants, "conditional_grants"),
            ]
            .into_iter()
            .filter(|(kind, _)| link_types.contains(kind))
            .map(|(_, role)| format!("'{role}'"))
            .collect::<Vec<_>>()
            .join(",");
            (
                false,
                format!("provider.key={} AND a.role IN ({roles})", key(record_key)),
            )
        }
        QueryExpression::Exists { predicate, .. } => {
            // Reuse the complete member expression on this address. Matching
            // two different awards from one provider is never sufficient.
            let member = compile_tree(predicate, Some(PROGRESSION_EFFECTS), reader, params)?;
            let mut targets = vec![];
            member.positive_leaves(true, "1", &mut |leaf, guard, truth| {
                if has_target(leaf) {
                    targets.push(format!("(({guard}) AND ({truth}) IS TRUE)"));
                }
            });
            let matching = if targets.is_empty() {
                "0".to_string()
            } else {
                targets.join(" OR ")
            };
            (true, format!("({}) IS TRUE AND ({matching})", member.truth))
        }
        _ => return Err(IndexError::Invalid("invalid progression action".into())),
    })
}

fn read_proofs(
    db: &rusqlite::Connection,
    reader: Option<&SqliteIndexReader>,
    query: &ValidatedQuery,
    keys: &[RecordKey],
    offset: u32,
    limit: u32,
) -> Result<Vec<AwardProof>, IndexError> {
    if keys.is_empty() || !has_award_filter(query.predicate()) {
        return Ok(Vec::new());
    }
    let mut params = Vec::new();
    let tree = compile_tree(query.predicate(), None, reader, &mut params)?;
    let mut leaves = Vec::new();
    tree.positive_leaves(true, "1", &mut |leaf, guard, _| {
        if has_award_filter(leaf) {
            leaves.push((leaf, guard.to_owned()));
        }
    });
    if leaves.is_empty() {
        return Ok(Vec::new());
    }
    let requested = parameter(&mut params, serde_json::to_string(keys)?.into());
    let mut branches = Vec::new();
    let mut guards = Vec::new();
    // Reserve caller IDs even on clauses that do not emit a path.
    let mut next_id = 0;
    for (index, (leaf, guard)) in leaves.into_iter().enumerate() {
        let (reverse, condition) = matches_award(leaf, reader, &mut params)?;
        let result = if reverse {
            "source_record_id"
        } else {
            "target_record_id"
        };
        let id = parameter(
            &mut params,
            leaf.clause_id
                .clone()
                .unwrap_or_else(|| {
                    loop {
                        let id = format!("progression-{next_id}");
                        next_id += 1;
                        if !query.clause_ids.contains(&id) {
                            break id;
                        }
                    }
                })
                .into(),
        );
        guards.push(format!("({guard}) IS TRUE AS branch{index}"));
        branches.push(format!(
            "SELECT accepted.record_id,{id}, {},a.role,a.field_path,
                provider.key,input.key,target.key,
                coalesce(provider.name,provider.key),coalesce(input.name,input.key),coalesce(target.name,target.key),
                CASE WHEN c.spell_benefit IS NOT NULL THEN json_array(c.grant_part,c.step_index,c.effect_index,c.member_index) END,
                c.ordinal,c.target_subject,c.operation,c.timing,c.earliest_level,
                c.grant_part,c.step_index,c.effect_index,c.member_index,c.producer,c.option_index,c.selection,c.spell_benefit
             FROM accepted JOIN progression_edges a ON a.{result}=accepted.record_id
             JOIN records provider ON provider.record_id=a.source_record_id
             LEFT JOIN records input ON input.record_id=a.contributor_record_id
             JOIN records target ON target.record_id=a.target_record_id
             JOIN progression_outcomes c ON c.owner_record_id=a.owner_record_id
                 AND c.grant_part=a.grant_part AND c.step_index=a.step_index
                 AND c.effect_index=a.effect_index AND c.member_index=a.member_index
             WHERE accepted.branch{index} AND a.kind='award' AND ((c.operation='deferred_grant' AND input.key IS NOT NULL)
                    OR (c.operation='spell_receipt' AND a.contributor_record_id IS NULL AND c.spell_benefit IS NOT NULL))
                 AND a.field_path=c.field_path AND a.owner_record_id=a.source_record_id
                 AND c.subject=target.key AND ({condition}) IS TRUE",
            i32::from(reverse)
        ));
    }
    // Repeated positive clauses may explain the same path. Retain one real
    // witness for that path before counting or paging, independently per key.
    let first = parameter(&mut params, i64::from(offset).into());
    let last = parameter(&mut params, (i64::from(offset) + i64::from(limit)).into());
    let sql = format!(
        "WITH accepted AS MATERIALIZED (
            SELECT r.record_id,{} FROM records r
            JOIN json_each({requested}) requested ON r.key=requested.value
            WHERE r.document_kind<>'Macro' AND ({}) IS TRUE
         ), witnesses(result_id,clause,reverse,role,decision,provider,input,target,
                       provider_label,input_label,target_label,address,
                       ordinal,subject,operation,timing,earliest,part,step,effect,member,producer,opt,selection,benefit) AS ({}),
         ranked AS (
            SELECT min(clause) AS proof,reverse,role,decision,provider,input,target,
                   provider_label,input_label,target_label,address,
                   ordinal,subject,operation,timing,earliest,part,step,effect,member,producer,opt,selection,benefit,
                   count(*) OVER (PARTITION BY result_id) AS total,
                   row_number() OVER (
                     PARTITION BY result_id ORDER BY reverse,role,provider_label,input_label,
                     target_label,decision,provider,input,target,address
                   ) AS position, result_id
            FROM witnesses
            GROUP BY result_id,reverse,role,decision,provider,input,target,address
         )
         SELECT provider,ordinal,subject,operation,0,timing,earliest,
                part,step,effect,member,decision,producer,opt,selection,input,role,benefit,
                proof,reverse,target,provider_label,input_label,target_label,total,address
         FROM ranked WHERE position>{first} AND position<={last}
         ORDER BY result_id,position",
        guards.join(","),
        tree.truth,
        branches.join(" UNION ALL ")
    );
    if let Some(reader) = reader {
        reader.count_statement();
    }
    let mut statement = db.prepare(&sql)?;
    let mut rows = statement.query(params_from_iter(params.iter()))?;
    let mut result = vec![];
    let mut witnesses = vec![];
    while let Some(row) = rows.next()? {
        if reader.is_some() && !matches!(row.get_ref(17)?, rusqlite::types::ValueRef::Null) {
            witnesses.push(crate::progression_outcomes::Witness::read(row)?);
        }
        result.push(AwardProof {
            clause_id: row.get(18)?,
            direction: if row.get::<_, bool>(19)? {
                QueryRelationshipDirection::Incoming
            } else {
                QueryRelationshipDirection::Outgoing
            },
            role: match row
                .get_ref(16)?
                .as_str()
                .map_err(|_| IndexError::Invalid("invalid award role".into()))?
            {
                "offers" => ProgressionLinkType::Offers,
                "grants" => ProgressionLinkType::Grants,
                "conditional_grants" => ProgressionLinkType::ConditionalGrants,
                _ => return Err(IndexError::Invalid("invalid contribution role".into())),
            },
            address: row.get(25)?,
            spell: None,
            decision: row.get(11)?,
            provider: crate::read_units::parse_key(row.get(0)?)?,
            contributor: row
                .get::<_, Option<String>>(15)?
                .map(crate::read_units::parse_key)
                .transpose()?,
            target: crate::read_units::parse_key(row.get(20)?)?,
            provider_label: row.get(21)?,
            contributor_label: row.get(22)?,
            target_label: row.get(23)?,
            total: row.get(24)?,
        });
    }
    // Only the bounded page needs grant bodies. Each spell address
    // above already came with its witness from the same qualified row.
    if let Some(reader) = reader {
        let mut paths = reader.resolve_outcomes(witnesses)?.into_iter();
        for proof in result.iter_mut().filter(|p| p.address.is_some()) {
            let path = paths
                .next()
                .ok_or_else(|| IndexError::Invalid("unavailable spell action".into()))?;
            if path.record != proof.provider || path.subject != proof.target.to_string() {
                return Err(IndexError::Invalid("mismatched spell award".into()));
            }
            proof.spell = Some(path);
        }
    }
    Ok(result)
}

impl SqliteIndexReader {
    pub fn award_proofs(
        &self,
        query: &ValidatedQuery,
        keys: &[RecordKey],
        offset: u32,
        limit: u32,
    ) -> Result<Vec<AwardProof>, IndexError> {
        read_proofs(self.native()?, Some(self), query, keys, offset, limit)
    }
}

#[cfg(test)]
mod tests;
