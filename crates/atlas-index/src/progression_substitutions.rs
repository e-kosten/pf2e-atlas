//! Resolve only reviewed feat substitutions, before pagination and existence checks.
//! The raw relationship graph still describes the source as imported.
use crate::{IndexError, SqliteIndexReader};
use atlas_domain::{FeatSubstitution, RecordKey};
use atlas_record::progression::{CheckedSubstitution, checked_substitution, feat_substitutions};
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
        for (owner, pair) in feat_substitutions() {
            if keys.is_some_and(|keys| {
                !keys.contains(owner)
                    && !keys.contains(&pair.original)
                    && !keys.contains(&pair.replacement)
            }) || !self.progression_pack_applies(owner)
            {
                continue;
            }
            let mut cache = self.progression_grants.substitutions.borrow_mut();
            let checked = match cache.entry(owner.clone()) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => {
                    e.insert(self.check_substitution(owner, pair)?)
                }
            };
            selected.reserved.extend(&checked.reserved);
            selected.admitted.extend(checked.admitted.clone());
        }
        Ok(selected)
    }

    fn check_substitution(
        &self,
        owner: &RecordKey,
        pair: &'static FeatSubstitution,
    ) -> Result<Substitutions, IndexError> {
        let mut result = Substitutions::default();
        let mut statement = self.native()?.prepare_cached(
            "SELECT o.occurrence_id, t.key=?2, o.origin, o.field_path
             FROM records s JOIN relationship_occurrences o ON o.record_id=s.record_id
             JOIN records t ON t.record_id=o.target_record_id
             WHERE s.key=?1 AND t.key IN (?2,?3) AND t.source_type='feat'
               AND s.record_id<>t.record_id AND s.document_kind='Item' AND t.document_kind='Item'
               AND o.owners_json='[]' AND o.resolution='resolved_record'
               AND ((o.kind='DeclaredGrant' AND o.origin='structured')
                 OR (o.origin='content' AND o.kind='uuid' AND o.field_path='/system/description/value'))")?;
        self.count_statement();
        let mut rows = statement.query([
            owner.to_string(),
            pair.original.to_string(),
            pair.replacement.to_string(),
        ])?;
        let mut original = Vec::new();
        let mut replacement = Vec::new();
        let mut rules = Vec::new();
        while let Some(row) = rows.next()? {
            let id = row.get::<_, i64>(0)?;
            let first = row.get::<_, bool>(1)?;
            if row.get::<_, String>(2)? == "structured" {
                result.reserved.push(id);
                if first && row.get::<_, String>(3)?.starts_with("/system/rules/") {
                    rules.push(id);
                }
            } else if first {
                original.push(id);
            } else {
                replacement.push(id);
            }
        }
        if let ([_], [written], [rule], [_]) = (
            original.as_slice(),
            replacement.as_slice(),
            rules.as_slice(),
            result.reserved.as_slice(),
        ) && self.progression_pack_applies(&pair.original)
            && self.progression_pack_applies(&pair.replacement)
            && let Some(source) = self
                .progression_grant_sources(std::slice::from_ref(owner))?
                .remove(owner)
            && let Some(award) =
                checked_substitution(&self.proficiency_support([source.as_ref()])?, &source, pair)
        {
            result.admitted.insert(*rule, award.clone());
            result.admitted.insert(*written, award);
            self.progression_grants
                .provider_sources
                .borrow_mut()
                .insert(owner.clone(), source);
        }
        Ok(result)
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
        let before = reader.read_metrics();
        let first = read(&owner, Outgoing, 0, 1);
        let second = read(&owner, Outgoing, 1, 1);
        assert!(first.has_more && !second.has_more);
        assert_eq!(first.entries.len(), 1);
        assert_eq!(second.entries.len(), 1);
        assert_ne!(first.entries[0].record, second.entries[0].record);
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
    }
}
