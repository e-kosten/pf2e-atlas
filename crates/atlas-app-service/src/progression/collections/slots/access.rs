//! Bind a schedule occurrence to its checked class and offered feat routes.
use super::*;

pub(super) fn node(
    reader: &ChoiceProjection<'_>,
    key: &RecordKey,
) -> AppServiceResult<ProgressionSubjectView> {
    let records = record_summaries(reader, [key])?;
    Ok(graph::record_node(
        reader,
        records.get(key).ok_or_else(invalid)?,
    ))
}

impl Selection {
    pub(super) fn load(reader: &ChoiceProjection<'_>, key: &str) -> AppServiceResult<Self> {
        if key.len() > MAX_BYTES {
            return Err(invalid());
        }
        let slot: Slot = serde_json::from_str(key.strip_prefix(KEY).ok_or_else(invalid)?)
            .map_err(|_| invalid())?;
        if slot.key()? != key || !(1..=20).contains(&slot.level) {
            return Err(invalid());
        }
        let schedule = reader
            .class_schedule(&slot.class)?
            .filter(|s| s.slug.is_some())
            .ok_or_else(invalid)?;
        let (base, levels) = match slot.kind {
            ClassFeat => (PoolKey::Class(slot.class.clone()), schedule.feat_levels),
            SkillFeat => (PoolKey::Skill, schedule.skill_levels),
            GeneralFeat => (PoolKey::General, schedule.general_levels),
            _ => return Err(invalid()),
        };
        if levels.value.as_ref().and_then(|ns| ns.get(slot.position)) != Some(&slot.level) {
            return Err(invalid());
        }
        let rule = schedule
            .skill_rule
            .filter(|r| slot.kind == SkillFeat && r.applies(slot.level, schedule.slug.as_deref()));
        let mut pools = reader.feat_slot_pools(&reader.catalog, &base)?;
        let owner = node(reader, &slot.class)?;
        let mut instructions = vec![];
        let mut via = None;
        let mut excluded = Keys::new();
        let mut required = None;
        let mut conditions = BTreeMap::new();
        if slot.kind != GeneralFeat {
            for a in reader.feat_access_to(std::slice::from_ref(&slot.class))? {
                if let AccessMechanism::MulticlassPool { dedication, .. } = a.fact.mechanism {
                    excluded.insert(dedication);
                }
            }
            // Kineticist Dedication has no multiclass feat selector. The
            // verified class identity still excludes its own dedication.
            if schedule.slug.as_deref() == Some("kineticist") {
                excluded
                    .insert(RecordKey::parse("feats-srd:CbfszeYw3cf99kdv").map_err(|_| invalid())?);
            }
            let entries = reader
                .feat_access_from(&slot.class)?
                .into_iter()
                .filter(|a| {
                    matches!(
                        a.fact.mechanism,
                        AccessMechanism::ClassArchetypeEntry { .. }
                    )
                })
                .map(|a| a.fact.target)
                .collect::<Keys>();
            if let Some(entry) = &slot.via {
                if slot.kind != ClassFeat || !entries.contains(entry) {
                    return Err(invalid());
                }
                let targets = reader
                    .feat_access_from(entry)?
                    .into_iter()
                    .filter_map(|a| match a.fact.mechanism {
                        AccessMechanism::ClassArchetypeDedication { level, .. }
                            if level == slot.level =>
                        {
                            Some(a.fact.target)
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                let [target] = targets.as_slice() else {
                    return Err(invalid());
                };
                required = Some(target.clone());
                via = Some(node(reader, entry)?);
                instructions
                    .push("This class archetype requires its dedication for this pick.".into());
            }
            let providers = pools
                .pools
                .get(&PoolKey::Dedication)
                .ok_or_else(invalid)?
                .members
                .iter()
                .cloned()
                .collect::<Vec<_>>();
            let class_offers = reader
                .feat_access_to(&providers)?
                .into_iter()
                .filter_map(|a| {
                    let AccessMechanism::ClassArchetypeDedication { notes, .. } = a.fact.mechanism
                    else {
                        return None;
                    };
                    Some((a.fact.source.record, a.fact.target, notes))
                })
                .collect::<Vec<_>>();
            let features = class_offers
                .iter()
                .map(|(entry, _, _)| entry.clone())
                .collect::<Vec<_>>();
            let class_specific = reader
                .feat_access_to(&features)?
                .into_iter()
                .filter_map(|a| {
                    matches!(
                        a.fact.mechanism,
                        AccessMechanism::ClassArchetypeEntry { .. }
                    )
                    .then_some(a.fact.target)
                })
                .collect::<Keys>();
            for (entry, target, notes) in class_offers {
                if entries.contains(&entry)
                    || (!class_specific.contains(&entry) && !notes.is_empty())
                {
                    conditions.insert(target, notes);
                } else {
                    excluded.insert(target);
                }
            }
        } else if slot.via.is_some() {
            return Err(invalid());
        }
        let mut domains = BTreeMap::new();
        let mut allowed = BTreeMap::new();
        if let Some(rule) = &rule {
            let (feature, note) = match rule {
                SkillRule::Lessons { feature } => (
                    feature,
                    "Skillful Lessons • Choose a feat for an Intelligence, Wisdom or Charisma skill, or the skill from your methodology.",
                ),
                SkillRule::Tricks { feature, .. } => (
                    feature,
                    "Stylish Tricks • Choose a feat for Acrobatics or the skill from your style.",
                ),
                SkillRule::Unavailable => return Err(invalid()),
            };
            via = Some(node(reader, feature)?);
            instructions.push(note.into());
            allowed =
                reader.skill_associations(&pools.pools.get(&base).ok_or_else(invalid)?.members)?;
        }
        let mut archetype_skills = Keys::new();
        // Explicitly distinguish intrinsic archetype skills from ordinary
        // feats also offered at an archetype-specific level.
        if slot.kind == SkillFeat {
            archetype_skills = reader.feat_role_keys(Role::ArchetypeSkill)?;
        }
        for (pool, data) in &mut pools.pools {
            let mut keys = Keys::new();
            match pool {
                PoolKey::Archetype(provider)
                    if !excluded.contains(provider) && required.is_none() =>
                {
                    for offer in &mut data.offers {
                        for (key, routes) in &mut offer.witnesses {
                            routes.retain(|a| {
                                matches!(
                                    a.fact.mechanism,
                                    AccessMechanism::ArchetypeFeat {level, skill, ..}
                                    if skill == (slot.kind == SkillFeat) && level <= slot.level
                                )
                            });
                            if !routes.is_empty() {
                                keys.insert(key.clone());
                            }
                        }
                    }
                    if keys.is_empty() {
                        continue;
                    }
                }
                PoolKey::Dedication if slot.kind == ClassFeat => {
                    keys.extend(
                        data.members
                            .iter()
                            .filter(|k| {
                                !excluded.contains(*k)
                                    && required.as_ref().is_none_or(|v| v == *k)
                                    && data.level(k).is_some_and(|l| l <= slot.level)
                            })
                            .cloned(),
                    );
                    if required.is_some() && keys.len() != 1 {
                        return Err(invalid());
                    }
                }
                _ if *pool == base && required.is_none() => {
                    keys.extend(
                        data.members
                            .iter()
                            .filter(|k| {
                                data.level(k).is_some_and(|l| l <= slot.level)
                                    && !archetype_skills.contains(*k)
                            })
                            .cloned(),
                    );
                }
                _ => continue,
            }
            domains.insert(pool.clone(), keys);
        }
        if required.is_none() && !domains.contains_key(&base) {
            return Err(invalid());
        }
        Ok(Self {
            slot,
            base,
            pools,
            owner,
            via,
            rule,
            domains,
            allowed,
            conditions,
            instructions,
        })
    }

    pub(super) fn match_skill(&self, key: &RecordKey, style: Option<&str>) -> Option<String> {
        let Some(rule) = &self.rule else {
            return Some(String::new());
        };
        let skills = self.allowed.get(key)?;
        if let Some(choice) = self.skill_choice(key, style) {
            return Some(format!(
                "{} from {}",
                choice.label,
                choice.options.join(", ")
            ));
        }
        match rule {
            SkillRule::Lessons { .. } => {
                let matching = MENTAL
                    .into_iter()
                    .filter(|s| skills.contains(*s))
                    .collect::<Vec<_>>();
                (!matching.is_empty())
                    .then(|| format!("Skillful Lessons • {}", matching.join(", ")))
            }
            SkillRule::Tricks { .. } if skills.contains("Acrobatics") => Some("Acrobatics".into()),
            SkillRule::Tricks { styles, .. } => {
                let names = styles
                    .iter()
                    .filter(|s| {
                        style.is_none_or(|id| s.key.to_string() == id) && skills.contains(&s.skill)
                    })
                    .map(|s| format!("{} ({})", s.name, s.skill))
                    .collect::<Vec<_>>();
                (!names.is_empty()).then(|| names.join(" or "))
            }
            SkillRule::Unavailable => None,
        }
    }
}

/// Only a member explicitly offering a skill choice can carry this input.
/// A partial selection never satisfies the rest of a feat's prerequisites.
pub(in crate::progression) struct SkillChoice {
    label: &'static str,
    limit: usize,
    options: Vec<String>,
}
impl SkillChoice {
    pub(in crate::progression) fn question(&self) -> Question {
        let mut q = Question::new("scheduled-skill", self.label, self.limit);
        q.values = self
            .options
            .iter()
            .map(|s| (s.clone(), s.clone()))
            .collect();
        q
    }
}
impl Selection {
    pub(super) fn skill_choice(&self, key: &RecordKey, style: Option<&str>) -> Option<SkillChoice> {
        let skills = self.allowed.get(key)?;
        if key.to_string() == "feats-srd:kIXFNPFBStOKunq4"
            && matches!(self.rule, Some(SkillRule::Lessons { .. }))
            && !skills.is_empty()
        {
            return Some(SkillChoice {
                label: "Choose two skills",
                limit: 2,
                options: skills.iter().cloned().collect(),
            });
        }
        if !skills.contains("Any") {
            return None;
        }
        let options = match self.rule.as_ref()? {
            SkillRule::Lessons { .. } => MENTAL.map(String::from).to_vec(),
            SkillRule::Tricks { styles, .. } => std::iter::once("Acrobatics".to_string())
                .chain(
                    styles
                        .iter()
                        .filter(|s| style.is_none_or(|k| s.key.to_string() == k))
                        .map(|s| s.skill.clone()),
                )
                .collect(),
            SkillRule::Unavailable => return None,
        };
        Some(SkillChoice {
            label: "Choose a skill",
            limit: 1,
            options,
        })
    }
}
