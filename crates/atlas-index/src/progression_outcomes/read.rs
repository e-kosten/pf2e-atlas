//! Select complete display units, then resolve addressed effects in one snapshot.
use super::*;
use crate::{
    OutcomePage, OutcomePath, SqliteIndexReader,
    prepared_progression::{bodies, decode_list, decode_part, resolve_prompts},
};
use atlas_domain::Grant;
use rusqlite::OptionalExtension;

pub(crate) struct Witness {
    broad_only: bool,
    contributor: Option<String>,
    role: Option<String>,
    selection: String,
    timing: OutcomeTiming,
    pub owner: RecordKey,
    ordinal: usize,
    pub target: String,
    operation: String,
    spell_benefit: Option<String>,
    address: Address,
    field: String,
    producer: Option<usize>,
    option: Option<usize>,
}

impl Witness {
    pub(crate) fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        let key: String = row.get(0)?;
        Ok(Self {
            owner: RecordKey::parse(&key).map_err(|_| rusqlite::Error::InvalidQuery)?,
            ordinal: row.get(1)?,
            selection: row.get(14)?,
            contributor: row.get(15)?,
            role: row.get(16)?,
            target: row.get(2)?,
            operation: row.get(3)?,
            spell_benefit: row.get(17)?,
            broad_only: row.get(4)?,
            timing: read_timing(row, 5)?,
            address: Address::read(row, 7)?,
            field: row.get(11)?,
            producer: row.get(12)?,
            option: row.get(13)?,
        })
    }
    fn resolve(self, grant: &Grant) -> Result<OutcomePath, IndexError> {
        let step = grant.steps.get(self.address.effect.1).ok_or_else(stale)?;
        if step.timing != self.timing {
            return Err(stale());
        }
        let (outcome, rank_context, condition) =
            match step.effects.get(self.address.effect.2).ok_or_else(stale)? {
                Effect::Proficiency(p) => {
                    if matches!(
                        p.subject,
                        atlas_domain::ProficiencySubject::RestrictedLore { .. }
                    ) {
                        return Err(stale());
                    }
                    let rank = grant
                        .rank_occurrence(step, p, self.address.member)
                        .ok_or_else(stale)?;
                    if self.field != rank.effect.field
                        || self.producer != rank.effect.producer
                        || self.option != rank.effect.option
                        || proficiency_operation(&rank.effect) != self.operation
                        || skill_rank_subject_key(rank.effect.subject.clone(), rank.effect.rank)?
                            != self.target
                    {
                        return Err(stale());
                    }
                    (
                        Effect::Proficiency(Box::new(rank.effect)),
                        Some(rank.context),
                        rank.condition,
                    )
                }
                Effect::Advancement(value) => {
                    if self.address.member.is_some()
                        || self.field != value.field()
                        || self.producer.is_some()
                        || self.option.is_some()
                        || spell_role(value) != self.spell_benefit
                        || operation(value) != Some(&self.operation)
                        || progression::capability_key(value.target())? != self.target
                    {
                        return Err(stale());
                    }
                    (
                        Effect::Advancement(value.clone()),
                        None,
                        step.condition.clone(),
                    )
                }
                Effect::Receive(receipt) => {
                    if self.address.member.is_some()
                        || self.field != receipt.field
                        || self.option.is_some()
                        || self.producer != receipt.contributor.as_ref().and_then(|b| b.selector)
                        || receipt_role(receipt) != self.spell_benefit
                        || self.operation
                            != if self.contributor.is_some() {
                                DEFERRED_GRANT
                            } else {
                                "spell_receipt"
                            }
                        || (self.contributor.is_none() && self.spell_benefit.is_none())
                        || self.contributor
                            != receipt.contributor.as_ref().map(|b| b.producer.to_string())
                        || receipt.role.as_str() != self.role.as_deref()
                        || selection_name(
                            receipt
                                .role
                                .contributed_selection()
                                .unwrap_or(OutcomeSelection::Fixed),
                        ) != self.selection
                        || receipt.target.to_string() != self.target
                    {
                        return Err(stale());
                    }
                    (
                        Effect::Receive(receipt.clone()),
                        None,
                        step.condition.clone(),
                    )
                }
            };
        Ok(OutcomePath {
            address: self.address.effect,
            declaration_support: vec![],
            picks: step
                .option
                .and_then(|i| grant.choice.as_ref()?.options.get(i))
                .map(|o| o.picks),
            inherited_from: grant.inherited_from.clone(),
            prompts: grant.prompts.clone(),
            record: self.owner,
            ordinal: self.ordinal,
            broad_only: self.broad_only,
            subject: self.target,
            timing: self.timing,
            condition,
            rank_context,
            outcome,
        })
    }
}

impl SqliteIndexReader {
    pub(crate) fn provider_outcomes(
        &self,
        key: &RecordKey,
        offset: usize,
        limit: usize,
    ) -> Result<OutcomePage, IndexError> {
        let mut page = OutcomePage::default();
        self.count_statement();
        let header = self.native()?.prepare_cached(
            "SELECT p.record_id,p.choices_json,CASE WHEN ?2=0 THEN p.diagnostics_json END,
              CASE WHEN ?2=0 THEN p.unresolved_json END,
              (SELECT count(*) FROM record_progression g WHERE g.record_id=p.record_id AND g.part>0 AND (g.has_proficiency=1 OR EXISTS(
                  SELECT 1 FROM progression_edges a WHERE a.kind='award' AND a.owner_record_id=g.record_id
                  AND a.grant_part=g.part AND a.lane='outcome' AND a.contributor_record_id IS NOT NULL)))
             FROM records r JOIN record_progression p ON p.record_id=r.record_id AND p.part=0 WHERE r.key=?1")?
            .query_row(params![key.to_string(), offset], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get::<_, usize>(4)?,
                ))
            }).optional()?;
        let Some((id, choices, diagnostics, unresolved, count)) = header else {
            return Ok(page);
        };
        page.diagnostics = decode_list(diagnostics)?;
        page.unresolved = decode_list(unresolved)?;
        if offset < count {
            let mut definitions = None;
            let mut choices: Option<String> = choices;
            self.count_statement();
            let mut grants = self.native()?.prepare_cached(
                "SELECT part,grant_json FROM record_progression g WHERE g.record_id=? AND g.part>0 AND (g.has_proficiency=1 OR EXISTS(
                  SELECT 1 FROM progression_edges a WHERE a.kind='award' AND a.owner_record_id=g.record_id
                  AND a.grant_part=g.part AND a.lane='outcome' AND a.contributor_record_id IS NOT NULL)) ORDER BY part LIMIT ? OFFSET ?")?;
            let mut rows = grants.query(params![id, limit, offset])?;
            while let Some(row) = rows.next()? {
                let mut part = decode_part(row.get_ref(1)?.as_str().map_err(|_| stale())?)?;
                if !part.shared.is_empty() {
                    if definitions.is_none() {
                        definitions = Some(decode_list(choices.take())?);
                    }
                    resolve_prompts(&mut part, definitions.as_deref().unwrap_or_default())?;
                }
                page.grants.insert(row.get(0)?, part.grant);
            }
            self.count_statement();
            let mut stmt = self.native()?.prepare_cached(
                "SELECT ?1,o.ordinal,o.target_subject,o.operation,0,o.timing,o.earliest_level,o.grant_part,o.step_index,
                     o.effect_index,o.member_index,o.field_path,o.producer,o.option_index,o.selection,c.key,a.role,o.spell_benefit
                 FROM progression_outcomes o
                 LEFT JOIN progression_edges a ON a.kind='award' AND a.owner_record_id=o.owner_record_id AND a.grant_part=o.grant_part
                    AND a.step_index=o.step_index AND a.effect_index=o.effect_index AND a.member_index=o.member_index
                 LEFT JOIN records c ON c.record_id=a.contributor_record_id
                 WHERE o.owner_record_id=?2 AND (o.rank IS NOT NULL OR (a.lane='outcome' AND a.contributor_record_id IS NOT NULL))
                    AND o.member_index=-1 AND o.grant_part IN (SELECT value FROM json_each(?3)) ORDER BY o.ordinal")?;
            let parts = page.grants.keys().collect::<Vec<_>>();
            for witness in stmt.query_map(
                params![key.to_string(), id, serde_json::to_string(&parts)?],
                Witness::read,
            )? {
                let witness = witness?;
                let a = witness.address;
                let grant = page.grants.get(&a.effect.0).ok_or_else(stale)?;
                page.rank_routes.insert(a.effect, page.entries.len());
                page.entries.push(witness.resolve(grant)?);
            }
            if offset.saturating_add(limit) < count {
                page.has_more = true;
                return Ok(page);
            }
        }
        let remaining = limit - page.grants.len();
        let (hits, more) = self.outcome_witnesses(
            &key.to_string(),
            true,
            offset.saturating_sub(count),
            remaining,
        )?;
        page.has_more = more;
        page.entries.extend(self.resolve_outcomes(hits)?);
        Ok(page)
    }

    /// Follow a decision that borrows another provider's list. There must be
    /// exactly one open list allowance on this provider, independent of which
    /// display units or contributing receipts happen to fit on a page.
    pub fn spell_list_choice(&self, owner: &RecordKey) -> Result<OutcomePath, IndexError> {
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(
            "SELECT r.key,o.ordinal,o.target_subject,o.operation,0,o.timing,o.earliest_level,
               o.grant_part,o.step_index,o.effect_index,o.member_index,o.field_path,o.producer,o.option_index,o.selection,NULL,NULL,o.spell_benefit
             FROM progression_outcomes o JOIN records r ON r.record_id=o.owner_record_id
             WHERE r.key=?1 AND o.operation='spell_rule' AND o.spell_benefit='list'
               AND o.selection='open' LIMIT 2")?;
        let rows = stmt
            .query_map([owner.to_string()], Witness::read)?
            .collect::<Result<Vec<_>, _>>()?;
        if rows.len() != 1 {
            return Err(stale());
        }
        self.resolve_outcomes(rows)?.pop().ok_or_else(stale)
    }

    /// All dependent results for one provider, including separate occurrences
    /// and conditional grants. Only the contributing grant parts are hydrated.
    pub fn selection_receipts(
        &self,
        owner: &RecordKey,
    ) -> Result<
        Vec<(
            atlas_domain::Receipt,
            Option<atlas_domain::ActivationCondition>,
        )>,
        IndexError,
    > {
        self.receipts_for(owner, "o.owner_record_id")
    }

    /// All checked dependent receipts contributed by this producer. A prompt
    /// can be hosted on a different record from the provider of a benefit.
    pub fn contributed_receipts(
        &self,
        producer: &RecordKey,
    ) -> Result<
        Vec<(
            atlas_domain::Receipt,
            Option<atlas_domain::ActivationCondition>,
        )>,
        IndexError,
    > {
        self.receipts_for(producer, "a.contributor_record_id")
    }

    fn receipts_for(
        &self,
        key: &RecordKey,
        column: &str,
    ) -> Result<
        Vec<(
            atlas_domain::Receipt,
            Option<atlas_domain::ActivationCondition>,
        )>,
        IndexError,
    > {
        self.receipt_paths(key, column)?
            .into_iter()
            .map(|path| match path.outcome {
                Effect::Receive(receipt) => Ok((*receipt, path.condition)),
                _ => Err(stale()),
            })
            .collect()
    }

    /// Preserve each consumer when binding a selected input to later offers.
    pub fn contributed_paths(&self, producer: &RecordKey) -> Result<Vec<OutcomePath>, IndexError> {
        self.receipt_paths(producer, "a.contributor_record_id")
    }

    fn receipt_paths(&self, key: &RecordKey, column: &str) -> Result<Vec<OutcomePath>, IndexError> {
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(&format!(
            "SELECT r.key,o.ordinal,o.target_subject,o.operation,0,o.timing,o.earliest_level,
                o.grant_part,o.step_index,o.effect_index,o.member_index,o.field_path,o.producer,o.option_index,o.selection,c.key,a.role,o.spell_benefit
             FROM progression_outcomes o
             JOIN progression_edges a USING(owner_record_id,grant_part,step_index,effect_index,member_index)
             JOIN records r ON r.record_id=o.owner_record_id
             JOIN records c ON c.record_id=a.contributor_record_id
             JOIN records t ON t.record_id=a.target_record_id
             WHERE {column}=(SELECT record_id FROM records WHERE key=?1)
               AND a.kind='award' AND t.key=o.target_subject AND o.operation=?2
             ORDER BY r.key,o.ordinal"))?;
        let rows = stmt
            .query_map(params![key.to_string(), DEFERRED_GRANT], Witness::read)?
            .collect::<Result<Vec<_>, _>>()?;
        self.resolve_outcomes(rows)
    }

    /// Page scoped decisions first. No contributor is an additional graph edge.
    /// A focused read binds the provider, decision, role and result together.
    pub fn contributed_outcomes(
        &self,
        input: &RecordKey,
        focus: Option<(
            &RecordKey,
            &str,
            atlas_domain::query::ContributionRole,
            &RecordKey,
        )>,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<OutcomePath>, bool), IndexError> {
        crate::progression::query_limit(limit)?;
        self.count_statement();
        let mut stmt=self.native()?.prepare_cached(
            "WITH eligible AS MATERIALIZED (
                SELECT a.owner_record_id,a.grant_part,a.step_index,a.effect_index,a.member_index,a.role,r.key,r.name_lookup_key,r.level,
                       t.key target
                FROM progression_edges a JOIN records r ON r.record_id=a.source_record_id
                JOIN records t ON t.record_id=a.target_record_id
                WHERE a.contributor_record_id=(SELECT record_id FROM records WHERE key=?1)
                AND a.kind='award' AND (?4 IS NULL OR (r.key=?4 AND a.field_path=?5 AND a.role=?6))
             ), groups AS (
                SELECT owner_record_id,grant_part FROM eligible GROUP BY owner_record_id,grant_part
                HAVING ?7 IS NULL OR MAX(target=?7)
                ORDER BY level IS NULL,level,name_lookup_key,key,grant_part LIMIT ?2 OFFSET ?3
             )
             SELECT a.key,o.ordinal,o.target_subject,o.operation,0,o.timing,o.earliest_level,
                o.grant_part,o.step_index,o.effect_index,o.member_index,o.field_path,o.producer,o.option_index,o.selection,?1,a.role,o.spell_benefit
             FROM groups g JOIN eligible a USING(owner_record_id,grant_part)
             JOIN progression_outcomes o USING(owner_record_id,grant_part,step_index,effect_index,member_index)
             WHERE a.target=o.target_subject
             ORDER BY a.level IS NULL,a.level,a.name_lookup_key,a.key,o.grant_part,o.ordinal")?;
        let mut rows = stmt
            .query_map(
                params![
                    input.to_string(),
                    limit + 1,
                    offset,
                    focus.map(|f| f.0.to_string()),
                    focus.map(|f| f.1),
                    focus.map(|f| f.2.as_str()),
                    focus.map(|f| f.3.to_string())
                ],
                Witness::read,
            )?
            .collect::<Result<Vec<_>, _>>()?;
        let shown = rows
            .chunk_by(|a, b| a.owner == b.owner && a.address.effect.0 == b.address.effect.0)
            .take(limit)
            .map(<[_]>::len)
            .sum();
        let more = rows.len() > shown;
        rows.truncate(shown);
        Ok((self.resolve_outcomes(rows)?, more))
    }

    pub(crate) fn resolve_outcomes(
        &self,
        witnesses: Vec<Witness>,
    ) -> Result<Vec<OutcomePath>, IndexError> {
        if witnesses.is_empty() {
            return Ok(vec![]);
        }
        let keys = witnesses
            .iter()
            .map(|w| (w.owner.clone(), w.address.effect.0))
            .collect();
        self.count_statement();
        let grants = bodies(self.native()?, &keys)?;
        witnesses
            .into_iter()
            .map(|w| {
                let grant = grants
                    .get(&(w.owner.clone(), w.address.effect.0))
                    .ok_or_else(stale)?;
                let address = w.address.effect;
                let mut path = w.resolve(&grant.grant)?;
                if matches!(&path.outcome, Effect::Receive(r) if r.lane == atlas_domain::ReceiptLane::Declared) {
                    path.declaration_support = grant.award(address).ok_or_else(stale)?.proof.supporting;
                }
                Ok(path)
            })
            .collect()
    }
}

#[test]
#[ignore = "requires a prepared private index via ATLAS_AUDIT_INDEX"]
fn selected_member_must_still_match_its_pick_option_and_domain() {
    let reader =
        crate::test_support::open_reader(std::env::var("ATLAS_AUDIT_INDEX").unwrap()).unwrap();
    let mut sql = reader
        .native()
        .unwrap()
        .prepare(
            "SELECT r.key,o.ordinal,o.target_subject,o.operation,1,o.timing,o.earliest_level,
                o.grant_part,o.step_index,o.effect_index,o.member_index,o.field_path,o.producer,o.option_index,o.selection,NULL,NULL,o.spell_benefit,g.grant_json
         FROM progression_outcomes o JOIN records r ON r.record_id=o.owner_record_id
         JOIN record_progression g ON g.record_id=r.record_id AND g.part=o.grant_part
         WHERE r.key='classfeatures:oADE2kM43wpF7MT5' AND o.rank=4 AND o.member_index=0 ORDER BY o.ordinal LIMIT 1",
        )
        .unwrap();
    let mut rows = sql.query([]).unwrap();
    let row = rows.next().unwrap().unwrap();
    let witness = || Witness::read(row).unwrap();
    let mut grant: Grant = serde_json::from_str(&row.get::<_, String>(18).unwrap()).unwrap();
    witness().resolve(&grant).unwrap();
    // Both picks can confer Legendary in the same skill at the same time.
    // A stale address must not silently select the other source occurrence.
    let a = witness().address;
    let mut swapped = grant.clone();
    let last = swapped.steps.len() - 1;
    swapped.steps.swap(a.effect.1, last);
    assert!(witness().resolve(&swapped).is_err());
    let mut other = witness();
    other.option = Some(usize::MAX);
    assert!(other.resolve(&grant).is_err());
    let Effect::Proficiency(p) = &mut grant.steps[a.effect.1].effects[a.effect.2] else {
        panic!("expected a rank")
    };
    p.subject = ProficiencySubject::RestrictedLore {
        restriction: "A profession".into(),
    };
    assert!(witness().resolve(&grant).is_err());
}
