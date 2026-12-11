//! Selected source presentation, using the same authored DTO for roots and children.
use crate::presentation::spell_context::{
    CastingResolution, RankContext, SpellRank, SpellResolution,
};
use crate::projection::{content_location, field_state, navigation_fingerprint};
use crate::{AppServiceError, AppServiceResult};
use atlas_app_model::*;
use atlas_domain::OwnedContentLocator;
use atlas_domain::{QueryFieldState, RecordKey};
use atlas_record::source_content::{
    ContentAudience, ContentInteractionKind, ContentVisibilityRule, SourceContentLocator,
};
use atlas_record::source_record::{SourceContentFormat, SourceContentSelection, SourceFieldView};

mod inline_damage;

pub(crate) struct RuntimeContentContext {
    pub actor_level: Option<i64>,
    pub badge_value: Option<i64>,
    pub binding: ContentRollEncounterContext,
    pub inline_dc: Option<crate::encounters::InlineDcModifiers>,
    /// None means the actor's variant is unavailable. Conditions have their own context.
    pub npc_damage_delta: Option<i64>,
}

impl RuntimeContentContext {
    pub(crate) fn rank_context(&self) -> RankContext {
        if self.binding.condition_id.is_some() {
            RankContext::Authored
        } else {
            RankContext::Encounter(self.actor_level)
        }
    }
}

/// One field namespace's values and the identities needed to recheck its dice.
#[derive(Clone)]
pub(crate) struct PreparedContentContext<'a> {
    pub include_section_rendering: bool,
    pub fingerprint: &'a str,
    pub retrieval: &'a atlas_search::AtlasRetrievalService,
    pub item_traits: Vec<String>,
    pub formula: atlas_record::source_content::FormulaContext,
    pub spell_rank: Option<u8>,
    actor_content_owner: bool,
    runtime: Option<&'a RuntimeContentContext>,
    effective_formula: Option<atlas_record::source_content::FormulaContext>,
    limited_damage: Option<bool>,
    rank_unavailable: bool,
}
impl<'a> PreparedContentContext<'a> {
    pub fn source(
        retrieval: &'a atlas_search::AtlasRetrievalService,
        record: &atlas_record::source_record::SourceBackedRecord,
        owners: &[OwnedContentLocator],
        resolution: Option<&CastingResolution>,
    ) -> Self {
        use atlas_record::source_record::{ActorQueryView, ItemSourceView, SourceNodeView};
        let node = record.node_at(owners);
        let mut formula = node
            .map(atlas_record::source_record::source_formula_labels)
            .unwrap_or_default();
        let authored_default = match (resolution, node) {
            (None, Some(SourceNodeView::Item(ItemSourceView::SpellSource(spell)))) => Some(
                CastingResolution::Spell(SpellResolution::authored_default(record, spell)),
            ),
            _ => None,
        };
        let rank_unavailable = resolution.is_some_and(CastingResolution::unavailable);
        let resolution = resolution.or(authored_default.as_ref());
        // Incidental authored content keeps its known formula rank even when
        // Atlas cannot preview the spell's heightened mechanics.
        let authored_rank = match &authored_default {
            Some(CastingResolution::Spell(SpellResolution {
                rank: SpellRank::Unavailable { rank, .. },
                ..
            })) => Some(*rank),
            _ => None,
        };
        formula.item_rank = resolution
            .and_then(CastingResolution::value)
            .or(authored_rank);
        if let Some(SourceNodeView::Item(item)) = node {
            formula.item_level = item.item_level().value().and_then(|n| n.as_i64())
        }
        // Resolve actor context only for the root and its immediate owned items.
        let actor_root = record.node_at(&[]).filter(|node| {
            matches!(node, SourceNodeView::Actor(_))
                && (owners.is_empty() || owners.len() == 1 && owners[0].collection == "/items")
        });
        if let Some(root) = actor_root {
            let actor = ActorQueryView { source: root };
            let level = actor.level().value().and_then(|n| n.as_i64());
            formula.actor_level = if let Some(variant) =
                crate::encounters::mechanics::initial_variant(record).0
            {
                level.map(|level| crate::encounters::mechanics::adjusted_npc_level(level, variant))
            } else if matches!(
                root,
                SourceNodeView::Actor(atlas_foundry_model::ActorSourcePF2e::NPCSource(_))
            ) {
                None
            } else {
                level
            };
        }
        let effective_node = resolution
            .and_then(CastingResolution::effective_spell)
            .map(|spell| SourceNodeView::Item(ItemSourceView::SpellSource(spell)))
            .or(node);
        let item_traits = match effective_node {
            Some(SourceNodeView::Item(item)) => item.traits().value().unwrap_or(&[]).to_vec(),
            _ => vec![],
        };
        Self {
            include_section_rendering: false,
            fingerprint: retrieval.source_fingerprint(),
            retrieval,
            item_traits,
            spell_rank: formula.item_rank,
            formula,
            actor_content_owner: actor_root.is_some(),
            runtime: None,
            effective_formula: None,
            rank_unavailable,
            limited_damage: match node {
                Some(SourceNodeView::Item(item)) => crate::encounters::inline_damage_limited(item),
                _ => Some(false),
            },
        }
    }
    pub(crate) fn with_section_rendering(mut self, include: bool) -> Self {
        self.include_section_rendering = include;
        self
    }

    pub(crate) fn with_runtime(mut self, runtime: Option<&'a RuntimeContentContext>) -> Self {
        self.runtime = runtime
            .filter(|runtime| runtime.binding.condition_id.is_some() || self.actor_content_owner);
        self
    }

    pub(crate) fn apply_runtime(
        &mut self,
        interactions: &[atlas_record::source_content::ContentInteraction],
    ) {
        let required = interactions.iter().any(|control| match &control.kind {
            ContentInteractionKind::Damage { formula, .. } => formula.contains('@'),
            ContentInteractionKind::Command { arguments, .. } => arguments.contains('@'),
            ContentInteractionKind::Check { options, .. } => {
                options.values().any(|v| v.contains('@'))
            }
            _ => false,
        });
        self.effective_formula = self.runtime.filter(|_| required).map(|runtime| {
            let mut formula = self.formula.clone();
            formula.actor_level = runtime.actor_level;
            formula.badge_value = runtime.badge_value;
            formula
        });
    }

    fn evaluated_formula(&self) -> &atlas_record::source_content::FormulaContext {
        self.effective_formula.as_ref().unwrap_or(&self.formula)
    }

    fn actor_runtime(&self) -> Option<&RuntimeContentContext> {
        self.runtime
            .filter(|runtime| runtime.binding.condition_id.is_none())
    }

    fn roll_binding(&self) -> Option<ContentRollEncounterContext> {
        if self.effective_formula.is_some()
            || self.formula.item_is_spell && self.spell_rank.is_some()
        {
            self.runtime.map(|runtime| runtime.binding.clone())
        } else {
            None
        }
    }
}

pub(crate) fn field_visible(s: &SourceContentSelection<'_>, audience: ContentAudience) -> bool {
    match s.visibility.value() {
        Some(ContentVisibilityRule::All) => true,
        Some(ContentVisibilityRule::Gm) => audience.include_gm,
        Some(ContentVisibilityRule::Owner) => audience.include_owner,
        _ => false,
    }
}

pub(crate) fn prepared_fields(
    key: &RecordKey,
    owners: &[OwnedContentLocator],
    selections: &[SourceContentSelection<'_>],
    cache: &[atlas_search::SourcePreparedContent],
    bounded: &[SourceContentLocator],
    audience: ContentAudience,
    context: &PreparedContentContext<'_>,
) -> AppServiceResult<Vec<PreparedContentFieldView>> {
    let mut fields = Vec::new();
    for s in selections {
        let locator = SourceContentLocator {
            record: key.clone(),
            owners: owners.to_vec(),
            field: s.field.to_string(),
        };
        if !field_visible(s, audience) {
            continue;
        }
        let cached = cache.iter().find(|c| c.locator == locator);
        let runtime_context = context.runtime.and(cached).map(|cached| {
            let mut context = context.clone();
            context.apply_runtime(&cached.interactions);
            context
        });
        let context = runtime_context.as_ref().unwrap_or(context);
        let body = match (s.text, s.format) {
            (SourceFieldView::Value(text), SourceFieldView::Value(SourceContentFormat::Plain)) => {
                PreparedFieldBodyView::Plain { text: text.clone() }
            }
            (SourceFieldView::Value(_), SourceFieldView::Value(SourceContentFormat::Html)) => {
                if bounded.contains(&locator) {
                    fields.push(PreparedContentFieldView {
                        routine_header: None,
                        rule_tag_help: Default::default(),
                        locator: content_location(locator),
                        role: format!("{:?}", s.role).to_lowercase(),
                        source_fingerprint: navigation_fingerprint(owners, context.fingerprint),
                        section_rendering: None,
                        body: PreparedFieldBodyView::Bounded {
                            reason: "This field exceeds the reference-link reading limit.".into(),
                        },
                    });
                    continue;
                }
                let cached = cached.ok_or_else(|| {
                    AppServiceError::new(
                        AppErrorCode::ArtifactIncompatible,
                        "selected rich field has no prepared outcome",
                    )
                })?;
                match &cached.html {
                    Some(html) => PreparedFieldBodyView::Html {
                        inclusions: vec![],
                        html: render_field_content(html, &cached.interactions, context),
                        controls: content_controls(
                            &cached.interactions,
                            Some((&locator, context)),
                            context.retrieval,
                        )?,
                    },
                    None if cached.outcome == "empty" => PreparedFieldBodyView::Html {
                        inclusions: vec![],
                        html: String::new(),
                        controls: vec![],
                    },
                    None => PreparedFieldBodyView::Unavailable {
                        state: QueryFieldState::Invalid,
                    },
                }
            }
            (text, _) if !matches!(text, SourceFieldView::Value(_)) => {
                PreparedFieldBodyView::Unavailable {
                    state: field_state(text.availability()),
                }
            }
            (_, format) => PreparedFieldBodyView::Unavailable {
                state: if matches!(format, SourceFieldView::Value(_)) {
                    QueryFieldState::NotApplicable
                } else {
                    field_state(format.availability())
                },
            },
        };
        // Section ordinals bind canonical prepared content, before contextual
        // substitutions change the displayed text. Render both copies with the
        // same field context after deriving those annotations.
        let section_rendering = if context.include_section_rendering {
            match cached.and_then(|cached| cached.html.as_ref().map(|html| (cached, html))) {
                Some((cached, html)) if matches!(body, PreparedFieldBodyView::Html { .. }) => {
                    let mut rendering = section_rendering(&PreparedFieldBodyView::Html {
                        html: html.clone(),
                        controls: vec![],
                        inclusions: vec![],
                    })?;
                    if let Some(rendering) = &mut rendering {
                        rendering.html =
                            render_field_content(&rendering.html, &cached.interactions, context);
                    }
                    rendering
                }
                _ => section_rendering(&body)?,
            }
        } else {
            None
        };
        let mut field = PreparedContentFieldView {
            routine_header: None,
            rule_tag_help: Default::default(),
            section_rendering,
            locator: content_location(locator),
            role: format!("{:?}", s.role).to_lowercase(),
            source_fingerprint: navigation_fingerprint(owners, context.fingerprint),
            body,
        };
        project_routine_header(&mut field, context.retrieval)?;
        fields.push(field);
    }
    Ok(fields)
}

fn inline_check_dc(
    interaction: &atlas_record::source_content::ContentInteraction,
    statistic: Option<&str>,
    options: &std::collections::BTreeMap<String, String>,
    context: &PreparedContentContext<'_>,
) -> Option<InlineCheckDcView> {
    let modifiers = context.runtime?.inline_dc.as_ref()?;
    if ["immutable", "against", "defense"]
        .iter()
        .any(|key| options.contains_key(*key))
    {
        return None;
    }
    let dc = options
        .get("dc")?
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|dc| *dc > 0)?;
    let statistics = statistic?.split(',').map(str::trim).collect::<Vec<_>>();
    let adjustments = options
        .get("adjustment")
        .map(|text| {
            text.split(',')
                .map(|part| part.trim().parse::<i64>())
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()
        .ok()?
        .unwrap_or_default();
    if adjustments.len() > statistics.len() || statistics.iter().any(|name| name.is_empty()) {
        return None;
    }

    let mut replacements = vec![None; statistics.len()];
    let mut values = Vec::new();
    for (alternative, name) in statistics.into_iter().enumerate() {
        if name == "flat" {
            continue;
        }
        let printed = dc.checked_add(adjustments.get(alternative).copied().unwrap_or(0))?;
        let effective = modifiers.value.and_then(|delta| printed.checked_add(delta));
        replacements[alternative] = effective;
        values.push(InlineCheckDcValueView {
            alternative,
            printed,
            effective,
        });
    }
    if values.is_empty() {
        return None;
    }
    let mut label_options = options.clone();
    apply_check_traits(&mut label_options, &context.item_traits);
    let label = atlas_record::source_content::inline_check_label(
        interaction,
        &label_options,
        &replacements,
    );
    Some(InlineCheckDcView {
        label,
        values,
        modifiers: crate::presentation::actor::modifier_views(&modifiers.applied),
    })
}

pub(crate) fn content_controls(
    interactions: &[atlas_record::source_content::ContentInteraction],
    source: Option<(&SourceContentLocator, &PreparedContentContext<'_>)>,
    retrieval: &atlas_search::AtlasRetrievalService,
) -> AppServiceResult<Vec<ContentControlView>> {
    let mut controls = interactions
        .iter()
        .map(|i| ContentControlView {
            ordinal: i.ordinal,
            control: match &i.kind {
                ContentInteractionKind::Check { statistic, options } => {
                    ContentControlKindView::Check {
                        statistic: statistic.clone(),
                        options: options.clone(),
                        inline_dc: source.and_then(|(_, ctx)| {
                            inline_check_dc(i, statistic.as_deref(), options, ctx)
                        }),
                        details: check_details(
                            options,
                            source
                                .map(|(_, ctx)| ctx.item_traits.as_slice())
                                .unwrap_or(&[]),
                            retrieval,
                            matches!(
                                i.label,
                                atlas_record::source_content::ContentInteractionLabel::Check { .. }
                            ),
                        ),
                    }
                }
                ContentInteractionKind::Damage { formula, options } => {
                    let mut parts = source
                        .and_then(|(_, ctx)| {
                            atlas_record::source_content::resolved_contextual_damage(
                                formula,
                                ctx.evaluated_formula(),
                            )
                        })
                        .or_else(|| atlas_record::source_content::literal_damage(formula));
                    let encounter_damage = source.and_then(|(_, ctx)| {
                        inline_damage::project(i, formula, options, ctx, &mut parts)
                    });
                    let roll = source.and_then(|(locator, context)| {
                        if context.rank_unavailable {
                            return None;
                        }
                        let parts = parts.as_ref()?;
                        (parts.iter().any(|p| p.has_dice)
                            && options.keys().all(|key| {
                                matches!(
                                    key.as_str(),
                                    "name"
                                        | "shortLabel"
                                        | "immutable"
                                        | "overrideTraits"
                                        | "traits"
                                        | "domains"
                                        | "options"
                                )
                            })
                            && options
                                .values()
                                .all(|value| !value.contains('@') && !value.contains("resolve(")))
                        .then(|| ContentRollOffer {
                            content_interpretation_version:
                                atlas_record::source_content::CONTENT_INTERPRETATION_VERSION.into(),
                            source: content_location(locator.clone()),
                            source_fingerprint: context.fingerprint.to_owned(),
                            spell_rank: context.spell_rank,
                            encounter: context
                                .actor_runtime()
                                .map(|runtime| runtime.binding.clone())
                                .or_else(|| context.roll_binding()),
                            ordinal: i.ordinal,
                            authored_formula: formula.clone(),
                            authored_command: None,
                        })
                    });
                    ContentControlKindView::Damage {
                        formula: formula.clone(),
                        options: options.clone(),
                        literal: parts.map(super::content_roll_presentation::damage_presentation),
                        roll,
                        encounter_damage,
                    }
                }
                ContentInteractionKind::Command {
                    command,
                    arguments,
                    options,
                } => {
                    let literal = source
                        .and_then(|(_, ctx)| {
                            atlas_record::source_content::resolved_contextual_roll(
                                command,
                                arguments,
                                ctx.evaluated_formula(),
                            )
                        })
                        .or_else(|| {
                            atlas_record::source_content::literal_content_roll(command, arguments)
                        });
                    let roll = source.and_then(|(locator, context)| {
                        if context.rank_unavailable {
                            return None;
                        }
                        literal.as_ref().filter(|roll| roll.has_dice)?;
                        Some(ContentRollOffer {
                            content_interpretation_version:
                                atlas_record::source_content::CONTENT_INTERPRETATION_VERSION.into(),
                            source: content_location(locator.clone()),
                            source_fingerprint: context.fingerprint.to_owned(),
                            spell_rank: context.spell_rank,
                            encounter: context.roll_binding(),
                            ordinal: i.ordinal,
                            authored_formula: arguments.clone(),
                            authored_command: Some(command.clone()),
                        })
                    });
                    ContentControlKindView::Command {
                        command: command.clone(),
                        arguments: arguments.clone(),
                        options: options.clone(),
                        literal: literal
                            .map(super::content_roll_presentation::command_presentation),
                        roll,
                    }
                }
                ContentInteractionKind::Template { shape, options } => {
                    ContentControlKindView::Template {
                        shape: shape.clone(),
                        options: options.clone(),
                    }
                }
            },
        })
        .collect::<Vec<_>>();
    annotate_trait_badges(
        controls
            .iter_mut()
            .filter_map(|control| match &mut control.control {
                ContentControlKindView::Check {
                    details: Some(details),
                    ..
                } => Some(details.traits.iter_mut()),
                _ => None,
            })
            .flatten(),
        retrieval,
    )?;
    Ok(controls)
}

/// One bounded rendering copy per selected field. Selection policy remains in
/// atlas-record; the original body is never rewritten to carry view metadata.
pub(crate) fn contextual_section_rendering(
    html: &str,
    interactions: &[atlas_record::source_content::ContentInteraction],
    formula: &atlas_record::source_content::FormulaContext,
) -> AppServiceResult<Option<PreparedSectionRenderingView>> {
    let mut rendering = section_rendering(&PreparedFieldBodyView::Html {
        html: html.to_owned(),
        controls: vec![],
        inclusions: vec![],
    })?;
    if let Some(rendering) = &mut rendering {
        rendering.html = atlas_record::source_content::render_contextual_interactions(
            &rendering.html,
            interactions,
            formula,
            None,
        );
    }
    Ok(rendering)
}

fn section_rendering(
    body: &PreparedFieldBodyView,
) -> AppServiceResult<Option<PreparedSectionRenderingView>> {
    use atlas_record::source_record::{
        SOURCE_CONTENT_SELECTION_VERSION, section_annotated_prepared_html,
    };
    let (html, canonical_html_sha256) = match body {
        PreparedFieldBodyView::Html { html, .. } => {
            use sha2::{Digest, Sha256};
            let hash = format!("{:x}", Sha256::digest(html.as_bytes()));
            let html = section_annotated_prepared_html(html).map_err(|error| {
                AppServiceError::new(AppErrorCode::ArtifactIncompatible, error.to_string())
            })?;
            (html, Some(hash))
        }
        PreparedFieldBodyView::Plain { text } => (
            format!(
                "<span data-atlas-source-section=\"0\">{}</span>",
                atlas_record::source_content::escape_content_text(text)
            ),
            None,
        ),
        _ => return Ok(None),
    };
    Ok(Some(PreparedSectionRenderingView {
        html,
        selection_version: SOURCE_CONTENT_SELECTION_VERSION.into(),
        canonical_html_sha256,
    }))
}

/// Rebuild the host namespace from its checked prepared row before composing
/// inclusions. A participant's values never reach an included foreign record.
pub(crate) fn resolve_runtime_content(
    r: &atlas_search::AtlasRetrievalService,
    source: &atlas_record::source_record::SourceBackedRecord,
    view: &mut RecordDetailView,
    runtime: RuntimeContentContext,
    rank: &CastingResolution,
) -> AppServiceResult<()> {
    let needs_context = view
        .presentation
        .content
        .iter()
        .any(|field| match &field.body {
            PreparedFieldBodyView::Html { controls, .. } => {
                controls.iter().any(|control| match &control.control {
                    ContentControlKindView::Damage { formula, .. } => {
                        formula.contains('@') || runtime.binding.condition_id.is_none()
                    }
                    ContentControlKindView::Command { arguments, .. } => {
                        arguments.contains('@')
                            || (rank.value().is_some() && runtime.binding.condition_id.is_none())
                    }
                    ContentControlKindView::Check { options, .. } => {
                        options.values().any(|v| v.contains('@'))
                            || (runtime.inline_dc.is_some() && options.contains_key("dc"))
                    }
                    ContentControlKindView::Template { .. } => false,
                })
            }
            _ => false,
        });
    if !needs_context {
        return Ok(());
    }
    // Recompose the complete selection so all included records share one budget and namespace.
    let locators = view
        .presentation
        .content
        .iter()
        .filter(|field| matches!(field.body, PreparedFieldBodyView::Html { .. }))
        .map(|field| SourceContentLocator {
            record: field.locator.record.clone(),
            owners: field.locator.owners.clone(),
            field: field.locator.field.clone(),
        })
        .collect::<Vec<_>>();
    let context = PreparedContentContext::source(r, source, &view.selected.owners, Some(rank))
        .with_runtime(Some(&runtime));
    if context.runtime.is_none() {
        return Ok(());
    }
    let content = r.read_attributed_content(&locators)?;
    for field in &mut view.presentation.content {
        if let PreparedFieldBodyView::Html {
            html,
            controls,
            inclusions,
        } = &mut field.body
            && let Some(cached) = content.content.fields.iter().find(|c| {
                c.locator.record == field.locator.record
                    && c.locator.owners == field.locator.owners
                    && c.locator.field == field.locator.field
            })
            && let Some(authored) = &cached.html
        {
            let mut context = context.clone();
            context.apply_runtime(&cached.interactions);
            let marked;
            let authored = if let Some(address) = view.selected.passage.as_ref()
                && view.selected.field.as_deref() == Some(field.locator.field.as_str())
            {
                marked = atlas_record::source_record::mark_source_html_passage(authored, address)
                    .map_err(|e| {
                    AppServiceError::invalid_request(format!("stale or invalid passage: {e}"))
                })?;
                marked.as_str()
            } else {
                authored
            };
            *html = render_field_content(authored, &cached.interactions, &context);
            if field.section_rendering.is_some() {
                field.section_rendering =
                    contextual_section_rendering(authored, &cached.interactions, &context.formula)?;
            }
            *controls =
                content_controls(&cached.interactions, Some((&cached.locator, &context)), r)?;
            inclusions.clear();
            if let Some(rendering) = &mut field.section_rendering {
                rendering.html =
                    render_field_content(&rendering.html, &cached.interactions, &context);
            }
            project_routine_header(field, r)?;
        }
    }
    crate::inline_content::compose_inline_content(
        r,
        view.presentation.content.iter_mut(),
        &content.relationships,
    )
}

fn trait_badges(
    traits: &[String],
    retrieval: &atlas_search::AtlasRetrievalService,
) -> Vec<RecordBadgeView> {
    traits
        .iter()
        .map(|value| RecordBadgeView {
            help: None,
            kind: "trait".into(),
            value: value.clone(),
            label: retrieval.trait_label(value).unwrap_or(value).to_owned(),
            trait_key: retrieval
                .trait_label(value)
                .and_then(|_| atlas_domain::TraitKey::new(value.clone()).ok())
                .map(|key| key.to_string()),
        })
        .collect()
}

fn annotate_trait_badges<'a>(
    badges: impl Iterator<Item = &'a mut RecordBadgeView>,
    retrieval: &atlas_search::AtlasRetrievalService,
) -> AppServiceResult<()> {
    let mut badges = badges.collect::<Vec<_>>();
    if badges.is_empty() {
        return Ok(());
    }
    let keys = badges
        .iter()
        .filter_map(|badge| {
            atlas_domain::DefinitionKey::new(
                atlas_domain::DefinitionNamespace::Trait,
                badge.value.clone(),
            )
            .ok()
        })
        .collect();
    let context = crate::definitions::HelpContext::load(retrieval, keys)?;
    for badge in &mut badges {
        context.keyed(
            atlas_domain::DefinitionNamespace::Trait,
            &badge.value,
            &mut badge.label,
            &mut badge.help,
        );
    }
    Ok(())
}
fn check_details(
    options: &std::collections::BTreeMap<String, String>,
    item_traits: &[String],
    retrieval: &atlas_search::AtlasRetrievalService,
    generated_check_label: bool,
) -> Option<CheckDetailsView> {
    let traits = atlas_record::source_content::check_traits(options, item_traits);
    (!traits.is_empty() && (!generated_check_label || traits.iter().any(|t| t != "secret"))).then(
        || CheckDetailsView {
            traits: trait_badges(&traits, retrieval),
        },
    )
}

pub(crate) fn project_routine_header(
    field: &mut PreparedContentFieldView,
    retrieval: &atlas_search::AtlasRetrievalService,
) -> AppServiceResult<()> {
    if field.role != "routine" {
        return Ok(());
    }
    let PreparedFieldBodyView::Html { html, .. } = &mut field.body else {
        return Ok(());
    };
    let Some(header) = atlas_record::source_content::routine_header(html) else {
        return Ok(());
    };
    if let Some(rendering) = &mut field.section_rendering {
        // Derive ordinals first, then remove exactly the same supported prefix.
        let Some(section) = atlas_record::source_content::routine_header(&rendering.html) else {
            return Ok(());
        };
        rendering.html = section.html;
    }
    *html = header.html;
    let mut traits = trait_badges(&header.traits, retrieval);
    annotate_trait_badges(traits.iter_mut(), retrieval)?;
    field.routine_header = Some(RoutineHeaderView {
        actions: header.actions,
        traits,
    });
    Ok(())
}

/// Inherited traits affect generated check labels (notably secret), while
/// control options retain their authored values and custom labels remain intact.
pub(crate) fn render_field_content(
    html: &str,
    interactions: &[atlas_record::source_content::ContentInteraction],
    context: &PreparedContentContext<'_>,
) -> String {
    let mut effective = interactions.to_vec();
    for interaction in &mut effective {
        if let ContentInteractionKind::Check { options, .. } = &mut interaction.kind {
            apply_check_traits(options, &context.item_traits);
        }
    }
    atlas_record::source_content::render_contextual_interactions(
        html,
        &effective,
        context.evaluated_formula(),
        context.actor_runtime().map(|_| &context.formula),
    )
}

fn apply_check_traits(
    options: &mut std::collections::BTreeMap<String, String>,
    item_traits: &[String],
) {
    let traits = atlas_record::source_content::check_traits(options, item_traits);
    options.remove("overrideTraits");
    options.insert("traits".into(), traits.join(","));
}

pub(crate) fn reference_body(
    content: atlas_record::source_content::PreparedReferenceDefinition,
    retrieval: &atlas_search::AtlasRetrievalService,
    selection_version: &str,
    include_section_rendering: bool,
) -> AppServiceResult<ReferenceContentView> {
    Ok(ReferenceContentView {
        section_rendering: include_section_rendering.then(|| PreparedSectionRenderingView {
            html: atlas_record::source_record::single_section_annotated_prepared_html(
                &content.html,
            ),
            selection_version: selection_version.into(),
            canonical_html_sha256: None,
        }),
        body: PreparedFieldBodyView::Html {
            inclusions: vec![],
            controls: content_controls(&content.interactions, None, retrieval)?,
            html: content.html,
        },
        references: content
            .references
            .into_iter()
            .filter(|reference| reference.visible)
            .map(|reference| {
                let destination = crate::projection::content_reference_destination(
                    reference.resolution,
                    retrieval.source_fingerprint(),
                );
                PreparedReferenceView {
                    self_action_reference: None,
                    ordinal: reference.ordinal,
                    destination,
                    effect_label: None,
                    contextual_target: None,
                }
            })
            .collect(),
    })
}

#[cfg(test)]
mod section_rendering_tests {
    use super::*;

    #[test]
    fn contextual_copy_retains_source_section_and_passage_markers() {
        use atlas_record::source_content::{ContentInteraction, ContentInteractionLabel};
        let canonical = "<h2>Breath</h2><p data-atlas-passage-target=\"true\">Deals <span data-atlas-interaction=\"0\">unresolved damage</span>.</p>";
        let interactions = [ContentInteraction {
            ordinal: 0,
            path: "/system/description/value".into(),
            kind: ContentInteractionKind::Damage {
                formula: "@actor.level[fire]".into(),
                options: Default::default(),
            },
            label: ContentInteractionLabel::Damage,
        }];
        let rendering = contextual_section_rendering(
            canonical,
            &interactions,
            &atlas_record::source_content::FormulaContext {
                actor_level: Some(7),
                ..Default::default()
            },
        )
        .unwrap()
        .unwrap();
        assert!(rendering.html.contains("7 fire"));
        assert!(rendering.html.contains("data-atlas-source-section=\"0\""));
        assert!(
            rendering
                .html
                .contains("data-atlas-passage-target=\"true\"")
        );
        assert!(canonical.contains("unresolved damage"));
    }

    #[test]
    fn plain_rendering_escapes_original_text_and_unavailable_has_no_metadata() {
        let body = PreparedFieldBodyView::Plain {
            text: "<rules> & facts".into(),
        };
        let rendering = section_rendering(&body).unwrap().unwrap();
        assert_eq!(
            rendering.html,
            "<span data-atlas-source-section=\"0\">&lt;rules&gt; &amp; facts</span>"
        );
        assert_eq!(
            body,
            PreparedFieldBodyView::Plain {
                text: "<rules> & facts".into()
            }
        );
        assert!(
            section_rendering(&PreparedFieldBodyView::Bounded {
                reason: "bounded".into()
            })
            .unwrap()
            .is_none()
        );
    }
}
