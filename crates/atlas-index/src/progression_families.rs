//! Exact native heritage choices and ancestry feat membership.
mod classes;
use crate::{
    IndexError, ProgressionPage, SourceRelationshipDirection, SqliteIndexReader,
    progression::{FeatLevelSelection, indexed_key, page, query_limit},
    progression_paths::ancestry_feat_sql,
};
use atlas_domain::{OwnedContentLocator, RecordKey};
use atlas_record::{
    progression::access::selectable,
    source_content::{ContentReferenceResolution, ContentReferenceTarget},
    source_record::{SourceBackedRecord, SourceContentOutcome, SourceContentStatus},
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Compact owner context missing from the existing projection tables.
/// Neither a candidate tag nor a chapter reference constitutes a grant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct MembershipTerms {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selector: Option<selectable::MembershipTerms>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    feat: Option<atlas_record::progression::feat_slots::Role>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    associations: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    class_trait: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    chapters: Vec<Chapter>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Chapter {
    key: RecordKey,
    owners: [OwnedContentLocator; 1],
}

pub(crate) fn membership_terms(
    record: &SourceBackedRecord,
    content: &[SourceContentOutcome],
    hash: &str,
) -> Option<MembershipTerms> {
    let selector = selectable::membership_terms(record);
    let feat = atlas_record::progression::feat_slots::role(record);
    let class_trait = atlas_record::progression::class_sources::feature_trait(record);
    let mut chapters = Vec::new();
    for outcome in content {
        let SourceContentStatus::Prepared(body) = &outcome.status else {
            continue;
        };
        if body.locator.record != *record.key()
            || !body.locator.owners.is_empty()
            || body.locator.field != "/system/description/value"
        {
            continue;
        }
        for reference in &body.references {
            if let ContentReferenceResolution::Resolved(ContentReferenceTarget::OwnedNode {
                key,
                owners,
            }) = &reference.resolution
                && let [page] = owners.as_slice()
                && page.collection == "/pages"
            {
                let chapter = Chapter {
                    key: key.clone(),
                    owners: [page.clone()],
                };
                if !chapters.contains(&chapter) {
                    chapters.push(chapter);
                }
            }
        }
    }
    (feat.is_some() || selector.is_some() || class_trait.is_some() || !chapters.is_empty())
        .then_some(MembershipTerms {
            selector,
            feat,
            associations: atlas_record::progression::feat_slots::exceptions(record.key(), hash),
            class_trait,
            chapters,
        })
}

pub struct ProgressionJournalLink {
    pub journal: RecordKey,
    pub page: OwnedContentLocator,
    pub title: String,
}

pub struct ProgressionHeritage {
    pub key: RecordKey,
    pub parent: Option<RecordKey>,
    pub versatile: bool,
}

pub struct NativeAncestryConnection {
    pub neighbor: RecordKey,
    /// The heritage selected by a choice, or cited for the ancestry slug.
    pub heritage: RecordKey,
    pub feat: Option<NativeAncestryFeat>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct NativeAncestryFeat {
    pub ancestry: RecordKey,
    pub target: RecordKey,
    pub trait_key: String,
    pub level: Option<u8>,
}

pub(crate) fn admitted_pack(alias: &str, packs: &str) -> String {
    format!(
        "NOT EXISTS (SELECT 1 FROM json_each({packs}) rules
                     WHERE rules.key={alias}.pack_id AND rules.value IS NOT 'pf2e')"
    )
}

pub(crate) fn native_ancestry_definitions(packs: &str) -> String {
    format!(
        "ancestry_names AS MATERIALIZED (
             SELECT other.record_id,({other_name}) AS slug FROM records other
             WHERE other.source_type='ancestry' AND other.document_kind='Item' AND {other_pack}
         ),
         heritage_choices AS MATERIALIZED (
             SELECT p.record_id AS source, h.root_record_id AS target,
                    r.key AS heritage_key, h.ancestry_slug AS slug
             FROM heritage_projection h
             CROSS JOIN records r ON r.record_id=h.root_record_id
             CROSS JOIN records p ON p.key=replace(substr(h.ancestry_uuid,17),'.Item.',':')
             WHERE h.versatile=0 AND h.ancestry_uuid GLOB 'Compendium.pf2e.*.Item.*'
               AND r.document_kind='Item' AND r.source_type='heritage'
               AND p.document_kind='Item' AND p.source_type='ancestry'
               AND h.ancestry_uuid='Compendium.pf2e.' || p.pack_id || '.Item.' ||
                   substr(p.key, length(p.pack_id)+2)
               AND {heritage_pack} AND {parent_pack}
               AND NOT EXISTS (
                   SELECT 1 FROM ancestry_names other
                   WHERE other.record_id<>p.record_id AND other.slug=h.ancestry_slug
                     AND replace(p.name_lookup_key,' ','-') IS NOT h.ancestry_slug
               )
         ),
         named_ancestry_traits AS (
             SELECT c.source,min(c.slug) AS trait,
                    min(c.heritage_key) FILTER (WHERE c.slug IS NOT NULL) AS heritage_key
             FROM heritage_choices c
             GROUP BY c.source
             HAVING count(DISTINCT c.slug)=1
         ),
         ancestry_traits AS (
             SELECT bindings.source,p.key AS ancestry_key,bindings.trait,bindings.heritage_key
             FROM named_ancestry_traits bindings
             JOIN records p ON p.record_id=bindings.source
             WHERE NOT EXISTS (
                 SELECT 1 FROM named_ancestry_traits other
                 WHERE other.trait=bindings.trait AND other.source<>bindings.source
             )
             AND (
                 replace(p.name_lookup_key,' ','-')=bindings.trait
                 OR EXISTS (
                     SELECT 1 FROM trait_members t
                     WHERE t.record_key=p.key AND t.value=bindings.trait
                       AND t.owners_json='[]' AND t.lookup_member=1
                 )
             )
             AND NOT EXISTS (
                 SELECT 1 FROM trait_members t JOIN records other ON other.key=t.record_key
                 WHERE t.value=bindings.trait AND t.owners_json='[]' AND t.lookup_member=1
                   AND other.source_type='ancestry' AND other.document_kind='Item'
                   AND {other_pack} AND other.record_id<>bindings.source
             )
         ),
         native_ancestry_feats AS (
             SELECT a.source,r.record_id AS target,a.trait,a.ancestry_key,a.heritage_key
             FROM ancestry_traits a
             CROSS JOIN trait_members t ON t.value=a.trait AND t.owners_json='[]' AND t.lookup_member=1
             CROSS JOIN records r ON r.key=t.record_key
             WHERE {ancestry_feat} AND {feat_pack}
         )",
        heritage_pack = admitted_pack("r", packs),
        parent_pack = admitted_pack("p", packs),
        other_pack = admitted_pack("other", packs),
        other_name = "replace(other.name_lookup_key,' ','-')",
        feat_pack = admitted_pack("r", packs),
        ancestry_feat = ancestry_feat_sql("r"),
    )
}

pub(crate) const ANCESTRY_FEAT_LEVEL: &str =
    "CASE WHEN typeof(r.level)='integer' AND r.level BETWEEN 0 AND 255 THEN r.level END";

impl SqliteIndexReader {
    pub(crate) fn family_pack_policy(&self) -> Result<Option<String>, IndexError> {
        self.context()
            .reference_preparation
            .as_ref()
            .filter(|policy| policy.source_package.as_deref() == Some("pf2e"))
            .map(|policy| {
                // Omitted and PF2e packs are admitted. Only explicit
                // exclusions need to travel through the membership joins.
                let excluded = policy
                    .pack_systems
                    .iter()
                    .filter(|(_, system)| system.as_deref() != Some("pf2e"))
                    .collect::<std::collections::BTreeMap<_, _>>();
                Ok(serde_json::to_string(&excluded)?)
            })
            .transpose()
    }

    pub fn progression_heritages(&self) -> Result<Vec<ProgressionHeritage>, IndexError> {
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(Vec::new());
        };
        let definitions = native_ancestry_definitions("?1");
        let heritage_pack = admitted_pack("r", "?1");
        let sql = format!(
            "WITH {definitions}
             SELECT r.key,p.key,coalesce(h.versatile=1,0)
             FROM heritage_projection h JOIN records r ON r.record_id=h.root_record_id
             LEFT JOIN heritage_choices c ON c.target=r.record_id
             LEFT JOIN records p ON p.record_id=c.source
             WHERE r.document_kind='Item' AND r.source_type='heritage' AND {heritage_pack}
             ORDER BY r.name_lookup_key,r.key"
        );
        self.count_statement();
        self.native()?
            .prepare_cached(&sql)?
            .query_map(params![packs], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, bool>(2)?,
                ))
            })?
            .map(|row| {
                let (key, parent, versatile) = row?;
                Ok(ProgressionHeritage {
                    key: indexed_key(key)?,
                    parent: parent.map(indexed_key).transpose()?,
                    versatile,
                })
            })
            .collect()
    }

    pub fn progression_class_attributes(
        &self,
        keys: &[RecordKey],
    ) -> Result<BTreeMap<RecordKey, Vec<String>>, IndexError> {
        if keys.is_empty() {
            return Ok(BTreeMap::new());
        }
        self.count_statement();
        let mut result = BTreeMap::<RecordKey, Vec<String>>::new();
        let mut statement = self.native()?.prepare_cached(
            "SELECT r.key,a.value FROM json_each(?1) requested
             CROSS JOIN records r ON r.key=requested.value
             JOIN class_projection c ON c.root_record_id=r.record_id
             JOIN class_key_attributes a ON a.class_id=c.id
             WHERE c.key_attributes_state='value'
             ORDER BY r.key,CASE a.value
                 WHEN 'str' THEN 0 WHEN 'dex' THEN 1 WHEN 'con' THEN 2
                 WHEN 'int' THEN 3 WHEN 'wis' THEN 4 WHEN 'cha' THEN 5 END,a.value",
        )?;
        for row in statement.query_map(params![serde_json::to_string(keys)?], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })? {
            let (key, attribute) = row?;
            result.entry(indexed_key(key)?).or_default().push(attribute);
        }
        Ok(result)
    }

    pub fn progression_journal_links(
        &self,
        keys: &[RecordKey],
        journal: Option<&str>,
    ) -> Result<BTreeMap<RecordKey, ProgressionJournalLink>, IndexError> {
        if keys.is_empty() {
            return Ok(BTreeMap::new());
        }
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(BTreeMap::new());
        };
        let scope = admitted_pack("target", "?3");
        let sql = format!(
            "WITH links AS (
                 SELECT DISTINCT r.key AS source,target.key AS journal,
                     lu.owners_json AS owners,lu.definition_terms AS title
                 FROM json_each(?1) requested
                 CROSS JOIN records r ON r.key=requested.value
                 CROSS JOIN record_progression h ON h.record_id=r.record_id AND h.part=0
                 CROSS JOIN json_each(h.membership_json,'$.chapters') chapter
                 CROSS JOIN records target ON target.key=json_extract(chapter.value,'$.key')
                 CROSS JOIN lexical_units lu ON lu.record_id=target.record_id
                  AND lu.owners_json=json_extract(chapter.value,'$.owners') AND lu.unit_kind='owned_name'
                 WHERE target.document_kind='JournalEntry' AND (?2 IS NULL OR target.key=?2)
                   AND {scope}
             )
             SELECT source,journal,owners,title FROM links GROUP BY source HAVING count(*)=1"
        );
        self.count_statement();
        self.native()?
            .prepare_cached(&sql)?
            .query_map(params![serde_json::to_string(keys)?, journal, packs], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?
            .map(|row| {
                let (source, journal, owners, title) = row?;
                let [page] = serde_json::from_str::<[OwnedContentLocator; 1]>(&owners)?;
                Ok((
                    indexed_key(source)?,
                    ProgressionJournalLink {
                        journal: indexed_key(journal)?,
                        page,
                        title,
                    },
                ))
            })
            .collect()
    }

    /// Native pools for the concrete Adopted Ancestry targets on the selected page.
    pub fn ancestry_feat_memberships(
        &self,
        targets: &[&RecordKey],
    ) -> Result<BTreeMap<RecordKey, Vec<String>>, IndexError> {
        let mut result = BTreeMap::<RecordKey, Vec<String>>::new();
        if targets.is_empty() {
            return Ok(result);
        }
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(result);
        };
        let definitions = native_ancestry_definitions("?1");
        let sql = format!(
            "WITH {definitions}
             SELECT DISTINCT r.key, a.trait
             FROM native_ancestry_feats a
             JOIN records r ON r.record_id=a.target
             WHERE r.key IN (SELECT value FROM json_each(?2))
             ORDER BY r.key,a.trait"
        );
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let mut rows = statement.query(params![packs, serde_json::to_string(targets)?])?;
        while let Some(row) = rows.next()? {
            result
                .entry(indexed_key(row.get(0)?)?)
                .or_default()
                .push(row.get(1)?);
        }
        Ok(result)
    }

    pub fn native_ancestry_feat_levels(
        &self,
        key: &RecordKey,
    ) -> Result<Vec<Option<u8>>, IndexError> {
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(Vec::new());
        };
        let definitions = native_ancestry_definitions("?1");
        let sql = format!(
            "WITH {definitions}
             SELECT DISTINCT {ANCESTRY_FEAT_LEVEL} AS level
             FROM native_ancestry_feats feats
             JOIN records r ON r.record_id=feats.target
             WHERE feats.source=(SELECT record_id FROM records WHERE key=?2)
             ORDER BY level NULLS LAST"
        );
        self.count_statement();
        let mut statement = self.native()?.prepare_cached(&sql)?;
        let levels = statement.query_map(params![packs, key.to_string()], |row| row.get(0))?;
        Ok(levels.collect::<Result<_, _>>()?)
    }

    pub fn native_ancestry_feat_page(
        &self,
        key: &RecordKey,
        selection: FeatLevelSelection,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<NativeAncestryConnection>, IndexError> {
        let requested = query_limit(limit)?;
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(page(vec![], limit));
        };
        let definitions = native_ancestry_definitions("?1");
        let (all_levels, level) = match selection {
            FeatLevelSelection::Any => (true, None),
            FeatLevelSelection::Level(level) => (false, level),
        };
        let sql = format!(
            "WITH {definitions}
             SELECT r.key,feats.heritage_key,feats.trait,feats.ancestry_key,r.key,{ANCESTRY_FEAT_LEVEL}
             FROM native_ancestry_feats feats
             JOIN records r ON r.record_id=feats.target
             WHERE feats.source=(SELECT record_id FROM records WHERE key=?2)
               AND (?3 OR ({ANCESTRY_FEAT_LEVEL}) IS ?4)
             ORDER BY ({ANCESTRY_FEAT_LEVEL}) NULLS LAST,r.name_lookup_key,r.key
             LIMIT ?5 OFFSET ?6"
        );
        self.read_native_ancestry_connections(
            &sql,
            params![packs, key.to_string(), all_levels, level, requested, offset],
            limit,
        )
    }

    pub fn native_ancestry_connections(
        &self,
        key: &RecordKey,
        direction: SourceRelationshipDirection,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<NativeAncestryConnection>, IndexError> {
        let requested = query_limit(limit)?;
        let Some(packs) = self.family_pack_policy()? else {
            return Ok(page(vec![], limit));
        };
        let (near, far) = match direction {
            SourceRelationshipDirection::Incoming => ("target", "source"),
            SourceRelationshipDirection::Outgoing => ("source", "target"),
        };
        // Other record and feat families cannot be native ancestry endpoints.
        self.count_statement();
        if !self
            .native()?
            .prepare_cached(
                "SELECT 1 FROM records r WHERE r.key=?1 AND (
                 r.source_type IN ('ancestry','heritage') OR
                 (r.source_type='feat' AND EXISTS(
                     SELECT 1 FROM ability_projection a
                     WHERE a.root_record_id=r.record_id AND a.category='ancestry'
                 ))
             )",
            )?
            .exists([key.to_string()])?
        {
            return Ok(page(vec![], limit));
        }
        let definitions = native_ancestry_definitions("?1");
        let sql = format!(
            "WITH {definitions},
             pairs AS (
                 SELECT source,target,heritage_key,NULL AS trait,NULL AS ancestry_key,NULL AS feat FROM heritage_choices
                 UNION ALL
                 SELECT source,target,heritage_key,trait,ancestry_key,target AS feat FROM native_ancestry_feats
             )
             SELECT r.key,pairs.heritage_key,pairs.trait,pairs.ancestry_key,feat.key,
                    CASE WHEN typeof(feat.level)='integer' AND feat.level BETWEEN 0 AND 255 THEN feat.level END
             FROM pairs
             JOIN records r ON r.record_id=pairs.{far}
             LEFT JOIN records feat ON feat.record_id=pairs.feat
             WHERE pairs.{near}=(SELECT record_id FROM records WHERE key=?2)
             ORDER BY pairs.trait IS NOT NULL,r.level IS NULL,r.level,r.name_lookup_key,r.key
             LIMIT ?3 OFFSET ?4"
        );
        self.read_native_ancestry_connections(
            &sql,
            params![packs, key.to_string(), requested, offset],
            limit,
        )
    }

    fn read_native_ancestry_connections(
        &self,
        sql: &str,
        params: impl rusqlite::Params,
        limit: usize,
    ) -> Result<ProgressionPage<NativeAncestryConnection>, IndexError> {
        self.count_statement();
        let entries = self
            .native()?
            .prepare_cached(sql)?
            .query_map(params, |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<u8>>(5)?,
                ))
            })?
            .map(|row| {
                let (neighbor, heritage, trait_key, ancestry, target, level) = row?;
                let feat = match (trait_key, ancestry, target) {
                    (Some(trait_key), Some(ancestry), Some(target)) => Some(NativeAncestryFeat {
                        ancestry: indexed_key(ancestry)?,
                        target: indexed_key(target)?,
                        trait_key,
                        level,
                    }),
                    (None, None, None) => None,
                    _ => {
                        return Err(IndexError::Invalid(
                            "incomplete native ancestry route".into(),
                        ));
                    }
                };
                Ok(NativeAncestryConnection {
                    neighbor: indexed_key(neighbor)?,
                    heritage: indexed_key(heritage)?,
                    feat,
                })
            })
            .collect::<Result<Vec<_>, IndexError>>()?;
        Ok(page(entries, limit))
    }
}
