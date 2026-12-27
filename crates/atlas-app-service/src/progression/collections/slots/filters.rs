//! Visit-local narrowing, counts, and dependent inputs for a single pick.
use super::*;

impl Selection {
    pub(super) fn choices(
        &self,
        reader: &ChoiceProjection<'_>,
        browse: &Browse,
    ) -> AppServiceResult<State> {
        let mut questions = vec![];
        if let Some(SkillRule::Tricks { styles, .. }) = &self.rule {
            let mut q = Question::new(STYLE, "Style", 1);
            for s in styles {
                q.values
                    .insert(s.key.to_string(), format!("{} · {}", s.name, s.skill));
            }
            questions.push(q);
        }
        if browse.answer(GROUP) == Some("ordinary") {
            return Err(invalid());
        }
        let style = browse.answer(STYLE);
        let mut structural = Keys::new();
        let mut display = Keys::new();
        let mut domains = BTreeMap::new();
        let mut visible = BTreeMap::new();
        let level = browse.level.as_deref();
        let mut exact = false;
        let n = match level {
            None => self.slot.level,
            Some(s) => {
                let token = if let Some(v) = s.strip_prefix("exact:") {
                    exact = true;
                    v
                } else {
                    s
                };
                let value = token.parse::<u8>().map_err(|_| invalid())?;
                if !(1..=self.slot.level).contains(&value)
                    || token != value.to_string()
                    || !exact && value == self.slot.level
                {
                    return Err(invalid());
                }
                value
            }
        };
        let general = if browse.general_only {
            if self.base != PoolKey::General {
                return Err(invalid());
            }
            Some(reader.feat_role_keys(Role::General)?)
        } else {
            None
        };
        for (pool, all) in &self.domains {
            let visit = Visit::bind(reader, pool, &self.pools, None)?;
            let keys: Keys = all
                .iter()
                .filter(|k| self.match_skill(k, style).is_some())
                .cloned()
                .collect();
            let matches: Keys = keys
                .iter()
                .filter(|k| {
                    general.as_ref().is_none_or(|keys| keys.contains(*k))
                        && visit.matches(
                            k,
                            exact.then_some(levels::Exact::At(n)),
                            (!exact).then_some(n),
                        )
                })
                .cloned()
                .collect();
            structural.extend(keys.iter().cloned());
            display.extend(matches.iter().cloned());
            domains.insert(pool.clone(), keys);
            visible.insert(pool.clone(), matches);
        }
        if browse.positive {
            let positive = choices::totals::positive(reader, &display)?;
            for keys in visible.values_mut() {
                keys.retain(|k| positive.contains(k));
            }
            display = positive;
        }
        let forced = self.slot.via.is_some();
        let mut active = if forced {
            PoolKey::Dedication
        } else {
            self.base.clone()
        };
        let mut empty = None;
        if self.slot.kind != GeneralFeat && !forced {
            let mut group = Question::new(GROUP, "Choose one feat", 1);
            let native = if self.slot.kind == ClassFeat {
                "Class feats"
            } else {
                "Skill feats"
            };
            group.values.insert(
                "ordinary".into(),
                format!("{native} ({})", visible[&self.base].len()),
            );
            if let Some(keys) = visible.get(&PoolKey::Dedication)
                && !self.domains[&PoolKey::Dedication].is_empty()
            {
                group.values.insert(
                    "dedications".into(),
                    format!("Dedications ({})", keys.len()),
                );
            }
            let mut providers = Keys::new();
            let mut arch_keys = Keys::new();
            for (pool, keys) in &visible {
                if let PoolKey::Archetype(key) = pool
                    && !keys.is_empty()
                {
                    providers.insert(key.clone());
                    arch_keys.extend(keys.iter().cloned());
                }
            }
            if self
                .domains
                .keys()
                .any(|pool| matches!(pool, PoolKey::Archetype(_)))
            {
                group.values.insert(
                    "archetypes".into(),
                    format!("Archetype feats ({})", arch_keys.len()),
                );
            }
            if group.values.len() > 1 {
                questions.push(group);
            }
            match browse.answer(GROUP) {
                Some("dedications") => active = PoolKey::Dedication,
                Some("archetypes") => {
                    let mut q = Question::new(ARCH, "Archetype", 1);
                    q.records(reader, &providers)?;
                    if let Some(id) = browse.answer(ARCH) {
                        active = PoolKey::Archetype(RecordKey::parse(id).map_err(|_| invalid())?);
                    } else {
                        empty = Some(
                            if providers.is_empty() {
                                "No archetypes offer feats with these filters."
                            } else {
                                "Choose an archetype to explore its feats."
                            }
                            .into(),
                        );
                    }
                    if !providers.is_empty() {
                        questions.push(q);
                    }
                }
                _ => {}
            }
        }
        inputs::validate(&questions, &browse.answers)?;
        if let PoolKey::Archetype(provider) = &active {
            // Narrow only the archetype group. Other groups remain alternatives for the pick.
            display = visible
                .iter()
                .filter(|(key, _)| !matches!(key,PoolKey::Archetype(k) if k != provider))
                .flat_map(|(_, keys)| keys.iter().cloned())
                .collect();
        }
        let mut domain = domains.remove(&active).ok_or_else(invalid)?;
        let mut keys = visible.remove(&active).ok_or_else(invalid)?;
        if empty.is_some() {
            domain.clear();
            keys.clear();
        } else if keys.is_empty() {
            empty = Some("No feats in this group match the current filters.".to_string());
        }
        Ok(State {
            pool: active,
            domain,
            keys,
            total: display.len(),
            structural: structural.len(),
            questions,
            empty,
        })
    }
}

pub(in crate::progression) fn context(
    reader: &ChoiceProjection<'_>,
    request: &ProgressionSubjectRequest,
    edit: Option<&ProgressionInputEdit>,
    query: Option<(&str, &str, usize)>,
) -> AppServiceResult<ProgressionSubjectResult> {
    let selection = Selection::load(reader, &request.key)?;
    let mut browse = Browse::parse(&request.key, request.visit_scope.as_deref())?;
    let mut state = selection.choices(reader, &browse)?;
    let mut base = Visit::bind(reader, &selection.base, &selection.pools, None)?;
    base.ceiling = Some(selection.slot.level);
    let mut recovery = None;
    let mut cleared = vec![];
    if let Some(change) = edit {
        match change.input.as_str() {
            GENERAL_ONLY if selection.base == PoolKey::General => {
                browse.general_only = toggle(change)?
            }
            POSITIVE => browse.positive = toggle(change)?,
            "level" => {
                let scope = base.edit_level(change)?;
                let next = Route::parse(&selection.base, scope.as_deref())?;
                if change.value.is_none()
                    || next.maximum.is_some_and(|l| l > selection.slot.level)
                    || matches!(next.exact,Some(levels::Exact::At(n)) if n>selection.slot.level)
                {
                    let (destination, route) = match &state.pool {
                        // A selected archetype has its own catalog. It supports
                        // exact offered levels, but no upper-bound filter.
                        PoolKey::Archetype(_) => (
                            &state.pool,
                            Route {
                                exact: next.exact,
                                ..Route::default()
                            },
                        ),
                        _ => (&selection.base, next),
                    };
                    let mut exit = visit_link(
                        reader,
                        destination,
                        &route,
                        None,
                        ProgressionLinkRole::Broader,
                        &selection.pools.pools[destination].members,
                        vec![],
                    )?;
                    exit.title = format!("Leave this pick and browse {}", exit.title);
                    recovery = Some(exit);
                } else {
                    browse.level = change
                        .value
                        .clone()
                        .filter(|s| s != &selection.slot.level.to_string());
                }
            }
            _ => {
                inputs::apply(change, &state.questions, &mut browse.answers)?;
                if browse.answer(GROUP) == Some("ordinary") {
                    browse.answers.remove(GROUP);
                }
            }
        }
        // A changed group, style or level can remove a provider. Recheck
        // the dependent answer without mutating other independent visits.
        if change.input != ARCH
            && let Some(old) = browse.answers.remove(ARCH)
        {
            let fresh = selection.choices(reader, &browse)?;
            if fresh
                .questions
                .iter()
                .any(|q| q.key == ARCH && old.iter().all(|v| q.values.contains_key(v)))
            {
                browse.answers.insert(ARCH.into(), old);
            } else {
                cleared.push("Archetype".into());
            }
        }
        state = selection.choices(reader, &browse)?;
    }
    if let Some((input, query, offset)) = query {
        let q = state
            .questions
            .iter()
            .find(|q| q.key == input)
            .ok_or_else(invalid)?;
        return Ok(paths::input_options(
            q.view(&browse.answers, query, offset)?,
            query,
            offset,
        ));
    }
    let mut controls = vec![];
    for q in &state.questions {
        let mut view = q.view(&browse.answers, "", 0)?;
        if q.key == GROUP {
            view.groups = true;
            view.options.sort_by_key(|o| match o.key.as_str() {
                "ordinary" => 0,
                "dedications" => 1,
                _ => 2,
            });
            if view.selected.is_empty() {
                view.selected.push(view.options[0].clone());
            }
        } else if q.key == STYLE {
            view.placeholder = "All styles".into();
        }
        controls.push(view);
    }
    filter_controls(
        &mut controls,
        &selection.base,
        browse.general_only,
        browse.positive,
    );
    let source = selection.source(&browse, &state)?;
    let mut ctx = ProgressionPathContextView {
        target: source.choice.subject.clone(),
        visit_scope: source.choice.visit_scope.clone(),
        anchor: None,
        label: None,
        controls,
        collection: true,
        levels: vec![],
        level: None,
        offer_maximum: Some(selection.slot.level),
        option_count: Some(state.total),
        empty_reason: state.empty,
        traced_member: None,
        exits: vec![],
        cleared,
        recovery,
    };
    base.describe_level(reader, &mut ctx)?;
    ctx.level = Some(
        browse
            .level
            .unwrap_or_else(|| selection.slot.level.to_string()),
    );
    ctx.anchor = Some(source.choice);
    Ok(ProgressionSubjectResult::PathContext {
        context: Box::new(ctx),
    })
}
