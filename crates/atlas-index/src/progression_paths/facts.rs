//! Additional typed progression relationships. A condition read never
//! implies that the user has acquired an outcome.
use crate::{
    BuildCatalog, IndexError, PrerequisiteDependent, ProgressionPage, SqliteIndexReader,
    prepared_progression::bodies,
    progression::{indexed_key, page, query_limit},
};
use atlas_domain::{BuildCondition, BuildFact, CharacterRequirement, Effect, RecordKey};
pub use atlas_record::progression::facts::INDIVIDUAL;
use atlas_record::progression::{
    build_condition,
    decisions::{Decision, Terms},
    facts::{
        INDIVIDUAL_FIELD, INDIVIDUAL_LEAF, INDIVIDUAL_OWNER, Target, assurance_skills,
        common_language, supports,
        training::{self, Training},
    },
};
use rusqlite::params;
use std::collections::{BTreeMap, BTreeSet};

impl BuildCatalog {
    // A rank visit needs all sources. A record visit only needs the
    // decisions it provides or in which it is an actual candidate.
    pub(super) fn training_members(
        &self,
        providers: Option<&BTreeSet<RecordKey>>,
    ) -> BTreeSet<&RecordKey> {
        self.routes
            .iter()
            .filter(|r| r.decision.choice.is_some_and(training::has_training))
            .filter(|r| {
                providers.is_none_or(|anchors| {
                    anchors.is_empty()
                        || anchors.contains(&r.provider)
                        || !anchors.is_disjoint(&r.candidates)
                })
            })
            .flat_map(|r| r.candidates.iter())
            .collect()
    }

    pub fn member_training(&self, member: &RecordKey) -> &[Training] {
        self.training
            .get(member)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}

pub fn matches(
    fact: &str,
    provider: &RecordKey,
    route: &Decision,
    member: &RecordKey,
    catalog: &BuildCatalog,
) -> bool {
    let Some(target) = Target::from_key(fact) else {
        return false;
    };
    if let Target::Trained(name) = &target
        && route.choice.is_some_and(training::has_training)
    {
        return training_for(catalog, route, member)
            .iter()
            .any(|t| &t.name == name);
    }
    supports(
        &target,
        provider,
        route,
        member,
        catalog.members.get(member),
        catalog.member_training(member),
    )
}

pub fn training_for(catalog: &BuildCatalog, route: &Decision, member: &RecordKey) -> Vec<Training> {
    let (Some(choice), Some(data)) = (route.choice, catalog.members.get(member)) else {
        return vec![];
    };
    training::effective(choice, route.mode, data, catalog.member_training(member))
}

/// These paths have evidence in addition to the consumer's bare subject
/// key. The common identity remains usable outside this occurrence.
pub fn has_individual_requirement(catalog: &BuildCatalog) -> bool {
    catalog
        .routes
        .iter()
        .any(|r| r.decision.mode == Terms::Individual && r.provider.to_string() == INDIVIDUAL_OWNER)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Following {
    /// The specific consumer's restriction.
    Individual,
    /// Only paths that support the broader test.
    GeneralOnly,
    /// An individual deity can also meet the narrower test.
    Both,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Source {
    /// A positively granted language. Keep the original grade of evidence
    /// visible on the outcome rather than assuming an unconditional grant.
    Language {
        language: String,
    },
    OpenLanguages,
    CommonLanguage,
    MultilingualAward {
        conditional: bool,
        awards: usize,
    },
    Assurance {
        skills: Vec<String>,
        conditional: bool,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Contribution {
    pub record: RecordKey,
    pub subject: String,
    pub source: Source,
}

/// All subjects in these small families are discovered from the actual tests.
/// Never invent specific languages or traditions by expanding a player build.
#[derive(Clone, Copy)]
pub enum OperandFamily {
    Language,
    LanguageCount,
    Tradition,
    Assurance,
}
impl OperandFamily {
    fn operand(self) -> &'static str {
        match self {
            Self::Language => "language",
            Self::LanguageCount => "language_count",
            Self::Tradition => "tradition",
            Self::Assurance => "assurance_in_recall_knowledge_skill",
        }
    }
}

fn scheduled_divine_font(
    db: &rusqlite::Connection,
    provider: &RecordKey,
) -> Result<bool, IndexError> {
    use atlas_record::progression::class_sources::{CLASSES, DIVINE_FONT};
    if provider.pack().as_str() != "classes"
        || !CLASSES
            .iter()
            .any(|c| c.slug == "cleric" && provider.id().as_str() == c.id)
    {
        return Ok(false);
    }
    let (feature, digest) = DIVINE_FONT;
    Ok(db
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM progression_edges e
         JOIN records c ON c.record_id=e.source_record_id
         JOIN records f ON f.record_id=e.target_record_id
         WHERE c.key=?1 AND f.key=?2 AND f.content_hash=?3
           AND e.owner_record_id=c.record_id AND e.field_path='/system/items/7gkd0/uuid'
           AND e.kind='award' AND e.role='grants' AND e.lane='scheduled')",
        )?
        .query_row(params![provider.to_string(), feature, digest], |r| r.get(0))?)
}

pub(super) const LOCAL_FACTS: &str = "EXISTS(SELECT 1 FROM progression_outcomes e
                     WHERE e.owner_record_id=r.record_id AND e.operation='grant'
                       AND e.rank IS NULL AND json_valid(e.target_subject)
                       AND json_extract(e.target_subject,'$.condition.requirement.kind')='language'),
                    EXISTS(SELECT 1 FROM progression_edges a WHERE a.kind='award' AND a.source_record_id=r.record_id
                       AND a.role IS NOT NULL AND a.target_record_id IN
                           (SELECT e.referenced_record_id FROM progression_edges e
                            WHERE e.kind='prerequisite' AND e.referenced_record_id IS NOT NULL
                               AND json_extract(e.source_subject,'$.condition.requirement.kind')='assurance_in_recall_knowledge_skill'))";

impl SqliteIndexReader {
    /// Read only candidate skill addresses, then decode each selected grant
    /// part once, including prompts shared with earlier parts of the award.
    pub(super) fn member_training(
        &self,
        catalog: &BuildCatalog,
        providers: Option<&BTreeSet<RecordKey>>,
    ) -> Result<BTreeMap<RecordKey, Vec<Training>>, IndexError> {
        let members = catalog.training_members(providers);
        let mut result = BTreeMap::new();
        if members.is_empty() {
            return Ok(result);
        }
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(
            "SELECT r.key,o.grant_part,o.step_index,o.effect_index,o.target_subject
             FROM json_each(?1) members JOIN records r ON r.key=members.value
             JOIN progression_outcomes o ON o.owner_record_id=r.record_id
             WHERE o.operation='proficiency_floor' AND o.rank=1 AND o.duration='permanent'
               AND o.selection IN ('fixed','automatic','named')
               AND json_extract(o.target_subject,'$.subject.kind')='skill'
             ORDER BY r.key,o.ordinal",
        )?;
        let mut rows = stmt.query([serde_json::to_string(&members)?])?;
        let mut parts = BTreeSet::new();
        let mut addresses = vec![];
        while let Some(row) = rows.next()? {
            let key = (indexed_key(row.get(0)?)?, row.get::<_, usize>(1)?);
            parts.insert(key.clone());
            addresses.push((
                key,
                row.get::<_, usize>(2)?,
                row.get::<_, usize>(3)?,
                row.get::<_, String>(4)?,
            ));
        }
        if parts.is_empty() {
            return Ok(result);
        }
        self.count_statement();
        let grants = bodies(self.native()?, &parts)?;
        for (address, step, effect, subject) in addresses {
            let Some(step) = grants.get(&address).and_then(|p| p.grant.steps.get(step)) else {
                return Err(IndexError::Invalid("Missing training step".into()));
            };
            let Some(Effect::Proficiency(outcome)) = step.effects.get(effect) else {
                return Err(IndexError::Invalid("Missing training effect".into()));
            };
            if atlas_record::progression::skill_rank_subject_key(
                outcome.subject.clone(),
                outcome.rank,
            )? != subject
            {
                return Err(IndexError::Invalid("Mismatched training outcome".into()));
            }
            for &family in &catalog.members[&address.0].families {
                let Some(term) = training::from_outcome(family, step.condition.as_ref(), outcome)
                else {
                    continue;
                };
                let terms = result.entry(address.0.clone()).or_default();
                if !terms.contains(&term) {
                    terms.push(term)
                }
            }
        }
        Ok(result)
    }

    /// A deity offers a font. The full cleric class also awards Divine Font.
    /// Require both the reviewed benefit and its actual scheduled occurrence
    /// in the same reference as the cleric's choice.
    pub fn verified_divine_font(&self, provider: &RecordKey) -> Result<bool, IndexError> {
        self.count_statement();
        scheduled_divine_font(self.native()?, provider)
    }

    pub fn fact_operands(&self, family: OperandFamily) -> Result<Vec<String>, IndexError> {
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(
            "SELECT DISTINCT e.source_subject FROM progression_edges e
             WHERE e.kind='prerequisite' AND e.source_subject IS NOT NULL
               AND json_extract(e.source_subject,'$.condition.requirement.kind')=?1
             ORDER BY e.source_subject",
        )?;
        Ok(stmt
            .query_map([family.operand()], |r| r.get::<_, String>(0))?
            .collect::<Result<_, _>>()?)
    }

    /// This is the exact same order as read_subject_dependents. Narrow the
    /// owning occurrence *before* grouping and limiting the visible page.
    pub fn following_dependents(
        &self,
        catalog: &BuildCatalog,
        key: &str,
        filter: Following,
        offset: usize,
        limit: usize,
    ) -> Result<ProgressionPage<PrerequisiteDependent>, IndexError> {
        let requested = query_limit(limit)?;
        let include_specific =
            filter != Following::GeneralOnly && has_individual_requirement(catalog);
        self.count_statement();
        let mut stmt=self.native()?.prepare_cached(
            "SELECT r.key,json_group_array(e.occurrence_path ORDER BY e.ordinal)
             FROM progression_edges e JOIN records r ON r.record_id=e.target_record_id
             WHERE e.kind='prerequisite' AND e.source_subject=?1
               AND ((r.key<>?2 AND ?3) OR (r.key=?2 AND ?4 AND e.occurrence_path=?5 AND e.field_path=?6))
             GROUP BY r.record_id ORDER BY r.level IS NULL,r.level,r.name_lookup_key,r.key
             LIMIT ?7 OFFSET ?8"
        )?;
        let rows = stmt.query_map(
            params![
                key,
                INDIVIDUAL_OWNER,
                filter != Following::Individual,
                include_specific,
                INDIVIDUAL_LEAF,
                INDIVIDUAL_FIELD,
                requested,
                offset
            ],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )?;
        let mut entries = Vec::new();
        for row in rows {
            let (record, paths) = row?;
            entries.push(PrerequisiteDependent {
                record_key: indexed_key(record)?,
                leaf_paths: serde_json::from_str(&paths)?,
            });
        }
        Ok(page(entries, limit))
    }

    /// Only known outcome addresses participate. Qualified references to an
    /// Assurance feat in prose are not awards. Resolve the owning prompt even
    /// if the training decision is on a different page or part.
    fn assurance_contributions(
        &self,
        owner: Option<&RecordKey>,
        requirement: &str,
        assurance: &RecordKey,
    ) -> Result<Vec<Contribution>, IndexError> {
        self.count_statement();
        let mut stmt=self.native()?.prepare_cached(
            "SELECT provider.key,e.grant_part,e.step_index,e.effect_index
             FROM progression_edges e JOIN records provider ON e.source_record_id=provider.record_id
             WHERE e.kind='award' AND e.role IN ('grants','conditional_grants','offers')
               AND e.target_record_id=(SELECT record_id FROM records WHERE key=?1)
               AND (?2 IS NULL OR provider.key=?2)
             ORDER BY provider.name_lookup_key,provider.key,e.grant_part,e.step_index,e.effect_index"
        )?;
        let mut rows = stmt.query(params![
            assurance.to_string(),
            owner.map(ToString::to_string)
        ])?;
        let mut parts = BTreeSet::new();
        let mut addresses = Vec::new();
        while let Some(row) = rows.next()? {
            let key = (indexed_key(row.get(0)?)?, row.get::<_, usize>(1)?);
            parts.insert(key.clone());
            addresses.push((key, row.get::<_, usize>(2)?, row.get::<_, usize>(3)?));
        }
        if parts.is_empty() {
            return Ok(vec![]);
        }
        self.count_statement();
        let bodies = bodies(self.native()?, &parts)?;
        let mut result = Vec::new();
        for (key, step, effect) in addresses {
            let Some(body) = bodies.get(&key) else {
                return Err(IndexError::Invalid("Missing part at fact binding".into()));
            };
            let grant = &body.grant;
            let Some(Effect::Receive(receipt)) =
                grant.steps.get(step).and_then(|s| s.effects.get(effect))
            else {
                return Err(IndexError::Invalid("Missing award at fact binding".into()));
            };
            if &receipt.target != assurance {
                return Err(IndexError::Invalid("Wrong award at fact binding".into()));
            }
            if let Some(skills) = assurance_skills(grant, receipt)
                && !skills.is_empty()
            {
                result.push(Contribution {
                    record: key.0,
                    subject: requirement.to_owned(),
                    source: Source::Assurance {
                        skills,
                        conditional: receipt.role != atlas_domain::ReceiptRole::Automatic,
                    },
                });
            }
        }
        Ok(result)
    }

    fn language_contributions(
        &self,
        owner: Option<&RecordKey>,
        subject: &str,
    ) -> Result<Vec<Contribution>, IndexError> {
        self.count_statement();
        let mut stmt = self.native()?.prepare_cached(
            "SELECT DISTINCT r.key,e.target_subject
             FROM progression_outcomes e JOIN records r ON r.record_id=e.owner_record_id
             WHERE (?1 IS NULL OR r.key=?1) AND e.operation='grant'
               AND e.duration='permanent' AND e.rank IS NULL AND json_valid(e.target_subject)
               AND json_extract(e.target_subject,'$.condition.requirement.kind')='language'
             ORDER BY r.name_lookup_key,r.key,e.target_subject",
        )?;
        let mut rows = stmt.query([owner.map(ToString::to_string)])?;
        let mut links = Vec::new();
        while let Some(row) = rows.next()? {
            let target = row.get::<_, String>(1)?;
            if let Some((
                BuildCondition::Character(CharacterRequirement::Language { language }),
                None,
            )) = build_condition(&target)
            {
                links.push(Contribution {
                    record: indexed_key(row.get(0)?)?,
                    subject: subject.to_owned(),
                    source: Source::Language { language },
                });
            }
        }
        Ok(links)
    }

    fn language_picks(
        &self,
        catalog: &BuildCatalog,
        owner: Option<&RecordKey>,
    ) -> Result<Vec<(RecordKey, Source)>, IndexError> {
        let mut picks = vec![];
        let mut multilingual = vec![];
        for route in &catalog.routes {
            if route.decision.mode == Terms::Languages {
                multilingual.push(&route.provider)
            }
            if owner.is_some_and(|key| key != &route.provider) {
                continue;
            }
            let source = match route.decision.mode {
                Terms::Languages => Source::OpenLanguages,
                Terms::Officer => Source::CommonLanguage,
                _ => continue,
            };
            picks.push((route.provider.clone(), source));
        }
        if multilingual.is_empty() {
            return Ok(picks);
        }
        // An actual award delivers its selections after entry. Keep optional
        // awards separate and never add mutually exclusive alternatives.
        self.count_statement();
        let mut stmt=self.native()?.prepare_cached(
            "SELECT provider.key, e.role, COUNT(*)
             FROM progression_edges e JOIN records provider ON provider.record_id=e.source_record_id
             WHERE e.kind='award' AND e.role IS NOT NULL
               AND e.target_record_id IN (SELECT record_id FROM records JOIN json_each(?1) checked ON records.key=checked.value)
               AND (?2 IS NULL OR provider.key=?2)
             GROUP BY provider.record_id,e.role ORDER BY provider.name_lookup_key,provider.key,e.role"
        )?;
        let mut rows = stmt.query(params![
            serde_json::to_string(&multilingual)?,
            owner.map(ToString::to_string)
        ])?;
        while let Some(row) = rows.next()? {
            let conditional = row.get::<_, String>(1)? != "grants";
            let awards = if conditional { 1 } else { row.get(2)? };
            picks.push((
                indexed_key(row.get(0)?)?,
                Source::MultilingualAward {
                    conditional,
                    awards,
                },
            ));
        }
        Ok(picks)
    }

    pub fn fact_contributions(
        &self,
        catalog: &BuildCatalog,
        subject: &str,
    ) -> Result<Vec<Contribution>, IndexError> {
        let picks = if matches!(
            build_condition(subject),
            Some((
                BuildCondition::Character(
                    CharacterRequirement::LanguageCount { .. }
                        | CharacterRequirement::Language { .. }
                ),
                None
            ))
        ) {
            self.language_picks(catalog, None)?
        } else {
            Vec::new()
        };
        self.contributions(None, subject, &picks)
    }

    fn contributions(
        &self,
        owner: Option<&RecordKey>,
        subject: &str,
        picks: &[(RecordKey, Source)],
    ) -> Result<Vec<Contribution>, IndexError> {
        let Some((condition, None)) = build_condition(subject) else {
            return Ok(vec![]);
        };
        let (mut links, language) = match condition {
            BuildCondition::Fact(BuildFact::AssuranceInRecallKnowledgeSkill {
                assurance, ..
            }) => return self.assurance_contributions(owner, subject, &assurance),
            BuildCondition::Character(CharacterRequirement::LanguageCount { .. }) => {
                (self.language_contributions(owner, subject)?, None)
            }
            BuildCondition::Character(CharacterRequirement::Language { language }) => {
                (vec![], Some(language))
            }
            _ => return Ok(vec![]),
        };
        // Language choices depend on access. Keep those separate from the
        // concrete languages already represented by exact indexed outcomes.
        for (record, source) in picks {
            if *source != Source::CommonLanguage || language.as_deref().is_none_or(common_language)
            {
                links.push(Contribution {
                    record: record.clone(),
                    subject: subject.to_owned(),
                    source: source.clone(),
                });
            }
        }
        Ok(links)
    }

    pub fn local_facts(
        &self,
        catalog: &BuildCatalog,
        owner: &RecordKey,
    ) -> Result<Vec<Contribution>, IndexError> {
        // Probe only this source's indexed grants and typed capabilities. For
        // ordinary records this finishes without decoding any grant parts.
        let (language, award) = match catalog.direction_probe(owner) {
            Some(probe) => probe.facts,
            None => {
                self.count_statement();
                self.native()?
                    .prepare_cached(&format!(
                        "SELECT {LOCAL_FACTS} FROM records r WHERE r.key=?1"
                    ))?
                    .query_row([owner.to_string()], |r| {
                        Ok((r.get::<_, bool>(0)?, r.get::<_, bool>(1)?))
                    })?
            }
        };
        let picks = self.language_picks(catalog, Some(owner))?;
        let open = !picks.is_empty();
        let mut families = vec![];
        if open {
            families.push(OperandFamily::Language)
        }
        if open || language {
            families.push(OperandFamily::LanguageCount)
        }
        if award {
            families.push(OperandFamily::Assurance)
        }
        let mut result = vec![];
        for family in families {
            for key in self.fact_operands(family)? {
                result.extend(self.contributions(Some(owner), &key, &picks)?);
            }
        }
        Ok(result)
    }
}

#[test]
fn divine_font_needs_the_clerics_scheduled_grant_and_reviewed_feature() {
    use atlas_record::progression::class_sources::DIVINE_FONT;
    let db = rusqlite::Connection::open_in_memory().unwrap();
    let cleric = RecordKey::parse("classes:EizrWvUPMS67Pahd").unwrap();
    let other = RecordKey::parse("classes:x8iwnpdLbfcoZkHA").unwrap();
    db.execute_batch("CREATE TABLE records(record_id INTEGER PRIMARY KEY, key TEXT, content_hash TEXT);
        CREATE TABLE progression_edges(owner_record_id,source_record_id,target_record_id,field_path,kind,role,lane);").unwrap();
    db.execute(
        "INSERT INTO records VALUES(1,?1,NULL),(2,?2,?3),(3,?4,NULL)",
        params![
            cleric.to_string(),
            DIVINE_FONT.0,
            DIVINE_FONT.1,
            other.to_string()
        ],
    )
    .unwrap();
    assert!(!scheduled_divine_font(&db, &cleric).unwrap());
    db.execute_batch("INSERT INTO progression_edges VALUES(1,1,2,'/system/items/7gkd0/uuid','award','grants','scheduled'),
        (3,3,2,'/system/items/7gkd0/uuid','award','grants','scheduled');").unwrap();
    assert!(scheduled_divine_font(&db, &cleric).unwrap());
    assert!(!scheduled_divine_font(&db, &other).unwrap());
    for sql in [
        "UPDATE records SET content_hash='changed' WHERE record_id=2",
        "UPDATE progression_edges SET field_path='other' WHERE source_record_id=1",
        "UPDATE progression_edges SET kind='prerequisite' WHERE source_record_id=1",
        "UPDATE progression_edges SET role='offers' WHERE source_record_id=1",
        "UPDATE progression_edges SET lane='elective' WHERE source_record_id=1",
        "UPDATE progression_edges SET owner_record_id=3 WHERE source_record_id=1",
    ] {
        db.execute_batch("SAVEPOINT change").unwrap();
        assert_eq!(db.execute(sql, []).unwrap(), 1, "{sql}");
        assert!(!scheduled_divine_font(&db, &cleric).unwrap(), "{sql}");
        db.execute_batch("ROLLBACK TO change; RELEASE change")
            .unwrap();
    }
}
