//! CLI conveniences lower to the same validated predicate as CEL and the web editor.
use crate::cli::args::FilterOptions;
use atlas_app_model::{AppError, AppErrorCode, RecordRefResolutionView};
use atlas_app_service::{AtlasAppService, ResolvedRecordRefs};
use atlas_domain::{
    QueryExpression, QueryLiteral, QueryPredicate, QueryRecordSelection, QueryRelationship,
    QueryRelationshipDirection, QuerySetMatch, RecordKey, assign_relationship_clause_ids,
};

pub(super) fn build_filter(options: &FilterOptions) -> Result<Option<QueryPredicate>, AppError> {
    let plan = FilterPlan::parse(options)?;
    let mut keys = Vec::with_capacity(plan.links.len());
    for link in &plan.links {
        keys.push(RecordKey::parse(link.reference).map_err(|_| {
            AppError::new(
                AppErrorCode::FilterInvalid,
                "--print-filter requires canonical keys for link filters. Resolve the name with `atlas record resolve <NAME> --json` and use a returned key.",
            )
        })?);
    }
    plan.finish(keys)
}

pub(super) struct ResolvedFilter {
    pub predicate: Option<QueryPredicate>,
    pub generation: Option<String>,
}

pub(super) fn resolve_filter(
    options: &FilterOptions,
    service: &AtlasAppService,
    expected_generation: Option<&str>,
) -> Result<ResolvedFilter, AppError> {
    let plan = FilterPlan::parse(options)?;
    if plan.links.is_empty() {
        return Ok(ResolvedFilter {
            predicate: plan.finish(Vec::new())?,
            generation: expected_generation.map(str::to_owned),
        });
    }
    let batch = plan.resolve(service, expected_generation, None)?;
    plan.resolved(batch)
}

/// Default retrieval depends on the same workspace that supplied any link targets.
pub(super) fn resolve_default_text(
    options: &FilterOptions,
    service: &AtlasAppService,
    expected_generation: Option<&str>,
) -> Result<(ResolvedFilter, atlas_app_model::RetrievalModeView), AppError> {
    use atlas_app_model::RetrievalModeView;
    let plan = FilterPlan::parse(options)?;
    let batch = plan.resolve(service, expected_generation, None)?;
    let mode = if batch.keyword_only {
        RetrievalModeView::Lexical
    } else {
        RetrievalModeView::Hybrid
    };
    Ok((plan.resolved(batch)?, mode))
}

pub(super) fn resolve_similar(
    options: &FilterOptions,
    service: &AtlasAppService,
    expected_generation: Option<&str>,
    seed: &str,
) -> Result<(ResolvedFilter, RecordKey), AppError> {
    let plan = FilterPlan::parse(options)?;
    let mut batch = plan.resolve(service, expected_generation, Some(seed))?;
    let seed = batch.resolutions.pop().ok_or_else(invalid_batch)?;
    Ok((plan.resolved(batch)?, require_key(seed)?))
}

fn invalid_batch() -> AppError {
    AppError::new(
        AppErrorCode::InternalError,
        "Record resolution did not return one result for each input.",
    )
}

fn require_key(resolution: RecordRefResolutionView) -> Result<RecordKey, AppError> {
    match resolution {
        RecordRefResolutionView::Key(key) => Ok(key),
        RecordRefResolutionView::Miss => Err(AppError::new(
            AppErrorCode::RecordResolutionMiss,
            "No strict name or verified alias matched the selected record.",
        )),
        RecordRefResolutionView::Ambiguous(matches) => Err(AppError::new(
            AppErrorCode::RecordResolutionAmbiguous,
            "The selected record name is ambiguous. Resolve the name and use a returned key.",
        )
        .with_details(
            serde_json::json!({"candidates":matches.iter().map(|m| &m.record).collect::<Vec<_>>()}),
        )),
    }
}

struct Link<'a> {
    reference: &'a str,
    direction: QueryRelationshipDirection,
    include_contents: bool,
}

struct FilterPlan<'a> {
    children: Vec<QueryPredicate>,
    links: Vec<Link<'a>>,
}

fn invalid(error: atlas_domain::QueryError) -> AppError {
    AppError::new(AppErrorCode::FilterInvalid, error.to_string())
        .with_details(serde_json::json!({"query_error":error}))
}

impl<'a> FilterPlan<'a> {
    fn parse(options: &'a FilterOptions) -> Result<Self, AppError> {
        let mut children = Vec::new();
        if let Some(expression) = &options.where_expression {
            children.push(
                atlas_index::parse_where(expression)
                    .map_err(invalid)?
                    .predicate()
                    .clone(),
            );
        }
        for (field, values) in [
            ("kind", &options.kinds),
            ("source.pack.id", &options.pack_names),
            ("rarity", &options.rarities),
        ] {
            if !values.is_empty() {
                children.push(QueryPredicate::new(QueryExpression::In {
                    field: field.into(),
                    values: values.iter().cloned().map(QueryLiteral::String).collect(),
                }));
            }
        }
        if !options.traits.is_empty() {
            children.push(QueryPredicate::new(QueryExpression::SetMatch {
                field: "traits".into(),
                op: QuerySetMatch::IncludesAll,
                values: options.traits.clone(),
            }));
        }
        let mut links = Vec::new();
        for (references, direction, include_contents) in [
            (
                &options.links_to,
                QueryRelationshipDirection::Incoming,
                true,
            ),
            (
                &options.linked_from,
                QueryRelationshipDirection::Outgoing,
                true,
            ),
            (
                &options.links_to_main_entry,
                QueryRelationshipDirection::Incoming,
                false,
            ),
            (
                &options.linked_from_main_entry,
                QueryRelationshipDirection::Outgoing,
                false,
            ),
        ] {
            for reference in references {
                links.push(Link {
                    reference,
                    direction,
                    include_contents,
                });
            }
        }
        Ok(Self { children, links })
    }

    fn resolve(
        &self,
        service: &AtlasAppService,
        expected_generation: Option<&str>,
        seed: Option<&str>,
    ) -> Result<ResolvedRecordRefs, AppError> {
        let references = self
            .links
            .iter()
            .map(|link| link.reference)
            .chain(seed)
            .map(str::to_owned)
            .collect();
        service
            .resolve_record_refs_at(references, expected_generation.map(str::to_owned))
            .map_err(|error| error.into_app_error())
    }

    fn resolved(self, batch: ResolvedRecordRefs) -> Result<ResolvedFilter, AppError> {
        let keys = batch
            .resolutions
            .into_iter()
            .map(require_key)
            .collect::<Result<_, _>>()?;
        Ok(ResolvedFilter {
            predicate: self.finish(keys)?,
            generation: Some(batch.artifact_generation),
        })
    }

    fn finish(self, keys: Vec<RecordKey>) -> Result<Option<QueryPredicate>, AppError> {
        if keys.len() != self.links.len() {
            return Err(invalid_batch());
        }
        let mut children = self.children;
        for (link, record_key) in self.links.into_iter().zip(keys) {
            children.push(QueryPredicate::new(QueryExpression::Relationship {
                relationship: QueryRelationship {
                    direction: link.direction,
                    selection: QueryRecordSelection {
                        record_key,
                        owners: Vec::new(),
                        field: None,
                        passage: None,
                        source_fingerprint: None,
                        spell_rank: None,
                    },
                    include_contents: link.include_contents,
                },
            }));
        }
        let mut predicate = match children.len() {
            0 => None,
            1 => children.pop(),
            _ => Some(QueryPredicate::new(QueryExpression::AllOf { children })),
        };
        if let Some(predicate) = &mut predicate {
            assign_relationship_clause_ids(predicate).map_err(invalid)?;
            atlas_index::validate_query(predicate).map_err(invalid)?;
        }
        Ok(predicate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn convenience_and_cel_share_validated_predicate() {
        let predicate = build_filter(&FilterOptions {
            where_expression: Some("defenses.hp.maximum >= 80".into()),
            kinds: vec!["creature".into()],
            traits: vec!["undead".into()],
            ..Default::default()
        })
        .expect("valid");
        let expected: Vec<QueryPredicate> = serde_json::from_value(serde_json::json!([
            {"kind":"compare", "field":"defenses.hp.maximum", "op":"gte", "value":80},
            {"kind":"in", "field":"kind", "values":["creature"]},
            {"kind":"set_match", "field":"traits", "op":"includes_all", "values":["undead"]}
        ]))
        .unwrap();
        let QueryExpression::AllOf { children } = predicate.unwrap().expression else {
            panic!("expected all constraints")
        };
        assert_eq!(
            children
                .iter()
                .map(|child| &child.expression)
                .collect::<Vec<_>>(),
            expected
                .iter()
                .map(|child| &child.expression)
                .collect::<Vec<_>>()
        );
        assert!(children[0].clause_id.is_some());
    }
    #[test]
    fn unknown_fields_and_unsupported_syntax_fail() {
        for expression in ["missing.field == 2", "defenses.hp.maximum + 3 > 5"] {
            let error = build_filter(&FilterOptions {
                where_expression: Some(expression.into()),
                ..Default::default()
            })
            .unwrap_err();
            assert_eq!(error.code, AppErrorCode::FilterInvalid, "{expression}");
        }
    }
    #[test]
    fn named_flags_are_resolved_independently_and_keep_each_direction_and_scope() {
        let options = FilterOptions {
            links_to: vec!["Armor".into()],
            linked_from_main_entry: vec!["Guardian".into()],
            ..Default::default()
        };
        let armor = RecordKey::parse("actions:aaaaaaaaaaaaaaaa").unwrap();
        for guardian in [
            armor.clone(),
            RecordKey::parse("actions:bbbbbbbbbbbbbbbb").unwrap(),
        ] {
            let plan = FilterPlan::parse(&options).unwrap();
            assert_eq!(
                plan.links
                    .iter()
                    .map(|link| link.reference)
                    .collect::<Vec<_>>(),
                ["Armor", "Guardian"]
            );
            let predicate = plan.finish(vec![armor.clone(), guardian.clone()]).unwrap();
            let QueryExpression::AllOf { children } = predicate.unwrap().expression else {
                panic!("expected AND")
            };
            assert_eq!(children.len(), 2);
            for (child, key, direction, contents) in [
                (
                    &children[0],
                    &armor,
                    QueryRelationshipDirection::Incoming,
                    true,
                ),
                (
                    &children[1],
                    &guardian,
                    QueryRelationshipDirection::Outgoing,
                    false,
                ),
            ] {
                let QueryExpression::Relationship { relationship } = &child.expression else {
                    panic!("expected relationship for {key}")
                };
                assert_eq!(&relationship.selection.record_key, key);
                assert_eq!(relationship.direction, direction);
                assert_eq!(relationship.include_contents, contents);
            }
            assert_ne!(children[0].clause_id, children[1].clause_id);
        }
    }
    #[test]
    fn print_filter_does_not_resolve_names() {
        let error = build_filter(&FilterOptions {
            links_to: vec!["Leather Armor".into()],
            ..Default::default()
        })
        .unwrap_err();
        assert_eq!(error.code, AppErrorCode::FilterInvalid);
        assert!(error.message.contains("atlas record resolve"));
    }
}
