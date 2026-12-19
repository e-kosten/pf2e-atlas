//! Resolve only reviewed feat substitutions, before pagination and existence checks.
//! The raw relationship graph still describes the source as imported.
use crate::{IndexError, SqliteIndexReader};
use atlas_domain::RecordKey;
use atlas_record::progression::{
    CheckedSubstitution, ProficiencyEvidence, ProficiencyLink, ProficiencySupport,
    feat_substitutions,
};
use atlas_record::source_record::SourceBackedRecord;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Substitutions {
    // An incomplete pair must not revive the unguarded automation.
    reserved: Vec<i64>,
    pub(super) admitted: BTreeMap<i64, CheckedSubstitution>,
}

impl Substitutions {
    pub(super) fn excluded(&self) -> Vec<i64> {
        self.reserved
            .iter()
            .copied()
            .filter(|id| !self.admitted.contains_key(id))
            .collect()
    }

    pub(super) fn occurrences(&self) -> Vec<i64> {
        self.admitted.keys().copied().collect()
    }
}

impl SqliteIndexReader {
    pub(super) fn reviewed_substitutions(
        &self,
        keys: Option<&[RecordKey]>,
    ) -> Result<Substitutions, IndexError> {
        let mut selected = Substitutions::default();
        for claim in feat_substitutions() {
            let owner = claim.owner;
            if !self.progression_pack_applies(owner)
                || keys.is_some_and(|keys| {
                    !keys
                        .iter()
                        .any(|k| k == owner || k.pack() == claim.pair.original.pack())
                })
            {
                continue;
            }
            let mut cache = self.progression_grants.substitutions.borrow_mut();
            let entry = match cache.entry(owner.clone()) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => e.insert(SubstitutionReview {
                    occurrences: self
                        .proficiency_links(std::slice::from_ref(owner))?
                        .remove(owner)
                        .unwrap_or_default(),
                    ..Default::default()
                }),
            };
            // A moved ID can be incident even when neither reviewed key was requested.
            if keys.is_some_and(|keys| {
                !keys.contains(owner)
                    && !keys.contains(&claim.pair.original)
                    && !keys.contains(&claim.pair.replacement)
                    && !entry.occurrences.links.iter().any(|link| {
                        link.occurrence.is_none()
                            && link.authored == claim.original_uuid
                            && link.target.as_ref().is_some_and(|t| keys.contains(t))
                    })
            }) {
                continue;
            }
            if entry.evidence.is_none()
                && let Some(source) = self
                    .progression_grant_sources(std::slice::from_ref(owner))?
                    .remove(owner)
            {
                entry.check(&source, &self.proficiency_support([source.as_ref()])?);
                self.progression_grants
                    .provider_sources
                    .borrow_mut()
                    .insert(owner.clone(), source);
            }
            selected.reserved.extend(&entry.checked.reserved);
            selected.admitted.extend(entry.checked.admitted.clone());
        }
        Ok(selected)
    }

    // When a substitution also owns proficiency outcomes, use the same
    // admitted evidence in either traversal order and omit it from batch replay.
    pub(super) fn substitution_evidence(
        &self,
        keys: &[RecordKey],
    ) -> Result<BTreeMap<RecordKey, ProficiencyEvidence>, IndexError> {
        let mut evidence = BTreeMap::new();
        for claim in feat_substitutions().filter(|c| keys.contains(c.owner)) {
            self.reviewed_substitutions(Some(std::slice::from_ref(claim.owner)))?;
            if let Some(facts) = self
                .progression_grants
                .substitutions
                .borrow()
                .get(claim.owner)
                .and_then(|entry| entry.evidence.as_ref())
            {
                evidence.insert(claim.owner.clone(), facts.clone());
            }
        }
        Ok(evidence)
    }

    // Read the resolutions captured at publication, including failed links.
    // Restrict the lookup to providers in this page that use references.
    pub(super) fn proficiency_links(
        &self,
        owners: &[RecordKey],
    ) -> Result<BTreeMap<RecordKey, ProviderLinks>, IndexError> {
        let mut providers = BTreeMap::<RecordKey, ProviderLinks>::new();
        if owners.is_empty() {
            return Ok(providers);
        }
        let keys = owners.iter().map(ToString::to_string).collect::<Vec<_>>();
        let mut statement=self.native()?.prepare_cached(
            "SELECT s.key,o.occurrence_id,o.field_path,o.occurrence_path,o.authored_target,
                    CASE WHEN o.resolution='resolved_record' THEN t.key END
             FROM records s JOIN relationship_occurrences o ON o.record_id=s.record_id
             LEFT JOIN records t ON t.record_id=o.target_record_id
             WHERE s.key IN (SELECT value FROM json_each(?1)) AND o.owners_json='[]' AND o.authored_target IS NOT NULL
               AND ((o.kind='DeclaredGrant' AND o.origin='structured')
                 OR (o.origin='content' AND o.kind='uuid' AND o.field_path='/system/description/value'))")?;
        self.count_statement();
        let mut rows = statement.query([serde_json::to_string(&keys)?])?;
        while let Some(row) = rows.next()? {
            let provider = providers
                .entry(crate::progression::indexed_key(row.get(0)?)?)
                .or_default();
            provider.ids.push(row.get(1)?);
            provider.links.push(ProficiencyLink {
                field: row.get(2)?,
                occurrence: row.get(3)?,
                authored: row.get(4)?,
                target: row
                    .get::<_, Option<String>>(5)?
                    .map(crate::progression::indexed_key)
                    .transpose()?,
            });
        }
        Ok(providers)
    }
}

#[derive(Default)]
pub(super) struct ProviderLinks {
    ids: Vec<i64>,
    pub(super) links: Vec<ProficiencyLink>,
}

// Scope to this reader snapshot. Looking up an unrelated feat needs no body decodes.
#[derive(Default)]
pub(super) struct SubstitutionReview {
    occurrences: ProviderLinks,
    evidence: Option<ProficiencyEvidence>,
    checked: Substitutions,
}
impl SubstitutionReview {
    fn check(&mut self, source: &SourceBackedRecord, support: &ProficiencySupport) {
        let (evidence, decision) = support.interpret_with_links(source, &self.occurrences.links);
        self.checked.reserved = decision
            .reserved
            .into_iter()
            .map(|i| self.occurrences.ids[i])
            .collect();
        if let Some((original, replacement, award)) = decision.admitted {
            self.checked
                .admitted
                .insert(self.occurrences.ids[original], award.clone());
            self.checked
                .admitted
                .insert(self.occurrences.ids[replacement], award);
        }
        self.evidence = Some(evidence);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        SourceRelationshipDirection::{Incoming, Outgoing},
        test_support::open_reader,
    };

    #[test]
    #[ignore = "requires ATLAS_PROGRESSION_CORPUS"]
    fn reviewed_feat_pair_is_complete_before_paging_in_both_directions() {
        let path = std::env::var_os("ATLAS_PROGRESSION_CORPUS").unwrap();
        let reader = open_reader(&path).unwrap();
        let owner = RecordKey::parse("heritages:PQuJEYI0UFl8W7fH").unwrap();
        let read = |key: &RecordKey, dir, offset, limit| {
            let fixed = reader.checked_progression_grants(key, dir).unwrap();
            reader
                .read_declared_grant_paths(key, dir, &fixed, offset, limit)
                .unwrap()
        };
        let unrelated = RecordKey::parse("classes:8zn3cD6GSmoo1LW4").unwrap();
        assert!(reader.record_has_progression(&unrelated).unwrap());
        assert!(
            reader
                .progression_record_keys(std::slice::from_ref(&unrelated))
                .unwrap()
                .contains(&unrelated)
        );
        assert!(reader.progression_grants.substitutions.borrow().is_empty());
        let missing = RecordKey::parse("feats-srd:NotPresent000001").unwrap();
        reader.reset_read_metrics();
        assert!(!reader.record_has_progression(&missing).unwrap());
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
        let negative = reader.read_metrics();
        assert!(!reader.record_has_progression(&missing).unwrap());
        assert_eq!(reader.read_metrics().source_body_decodes, 0);
        eprintln!(
            "Missing feat {negative:?}, repeated {:?}",
            reader.read_metrics()
        );
        let before = reader.read_metrics();
        let first = read(&owner, Outgoing, 0, 1);
        let second = read(&owner, Outgoing, 1, 1);
        assert!(first.has_more && !second.has_more);
        assert_eq!(first.entries.len(), 1);
        assert_eq!(second.entries.len(), 1);
        assert_ne!(first.entries[0].record, second.entries[0].record);
        assert_eq!(
            reader.provider_outcomes(&owner, 0, 1).unwrap().grants.len(),
            1
        );
        let both = reader.reviewed_substitutions(None).unwrap();
        assert_eq!(both.admitted.len(), 2);
        assert!(both.excluded().is_empty());
        for entry in first.entries.iter().chain(&second.entries) {
            let pair = entry.substitution.as_ref().unwrap().pair;
            assert_eq!(entry.occurrence.is_some(), entry.record == pair.replacement);
            let incoming = read(&entry.record, Incoming, 0, 50);
            let mut matches = incoming.entries.iter().filter(|e| e.record == owner);
            let reverse = matches.next().unwrap();
            assert!(matches.next().is_none());
            assert_eq!(reverse.substitution.as_ref().unwrap().pair, pair);
            assert_eq!(reverse.occurrence, entry.occurrence);
        }
        assert_eq!(
            reader.read_metrics().source_body_decodes - before.source_body_decodes,
            3
        );
        eprintln!("Mixed reads {:?}", reader.read_metrics());
        let reverse = open_reader(&path).unwrap();
        let before = reverse.read_metrics();
        assert_eq!(
            reverse
                .provider_outcomes(&owner, 0, 1)
                .unwrap()
                .grants
                .len(),
            1
        );
        assert_eq!(
            reverse
                .reviewed_substitutions(Some(&[owner]))
                .unwrap()
                .admitted
                .len(),
            2
        );
        assert_eq!(
            reverse.read_metrics().source_body_decodes - before.source_body_decodes,
            3
        );
        eprintln!("Provider then declared {:?}", reverse.read_metrics());
    }
}
