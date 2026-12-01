//! Bounded, audience-safe text for rules cells in Search tables.
use super::excerpt::{bound_table_text, prepare_public_table_content, unresolved_macro};
use super::{
    ContentDiagnosticCode, ContentInteractionKind, ContentInteractionLabel,
    ContentReferenceResolution, ContentReferenceResolver, FormulaContext, PreparedSourceContent,
    SourceContentLocator, read_only_text,
};
use crate::source_record::{
    SourceBackedRecord, SourceContentRole, SourceContentSelection, SourceFieldView, SourceNodeView,
};
use ego_tree::iter::Edge;
use scraper::{ElementRef, Html};

pub enum PublicTableRules {
    Missing,
    SeeRecord,
    Text { text: String, truncated: bool },
}

pub fn public_feat_prerequisites(record: &SourceBackedRecord) -> PublicTableRules {
    let node = SourceNodeView::from(record.source());
    let selections = node.content_selections();
    public_rules(
        record,
        selections
            .into_iter()
            .filter(|selection| selection.role == SourceContentRole::Prerequisite),
        None,
    )
}

pub fn hazard_disable_locator(record: &SourceBackedRecord) -> SourceContentLocator {
    root_locator(record, "/system/details/disable")
}

pub fn public_hazard_disable(
    record: &SourceBackedRecord,
    resolver: Option<&dyn ContentReferenceResolver>,
) -> PublicTableRules {
    let selection = record
        .content_selection_at(&hazard_disable_locator(record))
        .filter(|selection| selection.role == SourceContentRole::Disable);
    public_rules(record, selection.into_iter(), resolver)
}

fn root_locator(record: &SourceBackedRecord, field: &str) -> SourceContentLocator {
    SourceContentLocator {
        record: record.key().clone(),
        owners: Vec::new(),
        field: field.into(),
    }
}

fn public_rules<'a>(
    record: &SourceBackedRecord,
    selections: impl Iterator<Item = SourceContentSelection<'a>>,
    resolver: Option<&dyn ContentReferenceResolver>,
) -> PublicTableRules {
    let mut entries = Vec::new();
    for selection in selections {
        match &selection.text {
            SourceFieldView::Value(value) if value.trim().is_empty() => continue,
            SourceFieldView::Value(_) => {}
            SourceFieldView::Missing | SourceFieldView::Null | SourceFieldView::NotApplicable
                if !selection.field.starts_with("/system/prerequisites/value/") =>
            {
                continue;
            }
            _ => return PublicTableRules::SeeRecord,
        }
        let locator = root_locator(record, &selection.field);
        let Some(text) = prepare_public_table_content(locator, selection, resolver)
            .as_ref()
            .and_then(static_rules_text)
        else {
            return PublicTableRules::SeeRecord;
        };
        entries.push(text);
    }
    if entries.is_empty() {
        return PublicTableRules::Missing;
    }
    let (text, truncated) = bound_table_text(&entries.join("\n"));
    PublicTableRules::Text { text, truncated }
}

fn static_rules_text(prepared: &PreparedSourceContent) -> Option<String> {
    if prepared.diagnostics.iter().any(|diagnostic| {
        matches!(
            diagnostic.code,
            ContentDiagnosticCode::UnknownMacro
                | ContentDiagnosticCode::MalformedSyntax
                | ContentDiagnosticCode::UnresolvedLocalization
                | ContentDiagnosticCode::RuntimeContextRequired
                | ContentDiagnosticCode::MissingCheckType
                | ContentDiagnosticCode::UnknownVisibility
        )
    }) {
        return None;
    }
    let fragment = Html::parse_fragment(&prepared.html);
    let mut lines = Vec::new();
    let mut text = String::new();
    for edge in fragment.root_element().traverse() {
        let (node, opening) = match edge {
            Edge::Open(node) => (node, true),
            Edge::Close(node) => (node, false),
        };
        if node
            .ancestors()
            .filter_map(ElementRef::wrap)
            .any(|element| element.attr("data-atlas-interaction").is_some())
        {
            continue;
        }
        if let Some(element) = ElementRef::wrap(node) {
            match element.value().name() {
                // Flattening these loses the meaning of row, term, or step order.
                "table" | "dl" | "ol" => return None,
                "p" | "br" | "li" | "div" | "blockquote" | "ul" | "hr" | "h1" | "h2" | "h3"
                | "h4" | "h5" | "h6" => finish_line(&mut lines, &mut text),
                _ => {}
            }
            if !opening {
                continue;
            }
            if element.attr("data-atlas-action-glyph").is_some() {
                return None;
            }
            if let Some(marker) = element.attr("data-atlas-reference") {
                let reference = prepared.references.get(marker.parse::<usize>().ok()?)?;
                if !reference.visible
                    || (!reference.label.explicit
                        && matches!(
                            reference.resolution,
                            ContentReferenceResolution::Unresolved
                                | ContentReferenceResolution::Blocked
                        ))
                {
                    return None;
                }
            }
            if let Some(marker) = element.attr("data-atlas-interaction") {
                let interaction = prepared.interactions.get(marker.parse::<usize>().ok()?)?;
                let ContentInteractionKind::Check {
                    statistic: Some(statistic),
                    options,
                } = &interaction.kind
                else {
                    return None;
                };
                let (noun, secret_in_prose) = match &interaction.label {
                    ContentInteractionLabel::Check {
                        noun,
                        secret_in_prose,
                    } => (noun.as_deref(), *secret_in_prose),
                    ContentInteractionLabel::Authored => (None, false),
                    _ => return None,
                };
                let safe_label = read_only_text::check_text(
                    statistic,
                    options,
                    noun,
                    secret_in_prose,
                    &FormulaContext::default(),
                );
                // An authored label may contain a suppressed DC or extra rules.
                // If the canonical label cannot replace it faithfully, defer the field.
                if interaction.label == ContentInteractionLabel::Authored
                    && normalize(&element.text().collect::<String>()) != safe_label
                {
                    return None;
                }
                text.push_str(&safe_label);
            }
        } else if opening && let Some(node_text) = node.value().as_text() {
            text.push_str(node_text);
        }
    }
    finish_line(&mut lines, &mut text);
    let text = lines.join("\n");
    (!text.is_empty() && unresolved_macro(&text).is_none()).then_some(text)
}

fn finish_line(lines: &mut Vec<String>, text: &mut String) {
    let line = normalize(text);
    if !line.is_empty() {
        lines.push(line);
    }
    text.clear();
}

fn normalize(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_foundry_model::{SourceContext, admit_document_source};
    use serde_json::{Value, json};

    fn record(family: &str, kind: &str, system: Value) -> SourceBackedRecord {
        let data = serde_json::to_vec(&json!({
            "_id": "tableRules000001", "type": kind, "system": system
        }))
        .unwrap();
        let source =
            admit_document_source(family, SourceContext::new("fixture", "rules", "$"), &data)
                .unwrap()
                .model
                .unwrap();
        SourceBackedRecord::new("fixture", source).unwrap()
    }

    fn disable(text: &str) -> PublicTableRules {
        public_hazard_disable(
            &record("Actor", "hazard", json!({"details": {"disable": text}})),
            None,
        )
    }

    #[test]
    fn rules_text_shows_only_public_check_values_and_keeps_alternatives() {
        let PublicTableRules::Text { text, truncated } = disable(concat!(
            "<span data-visibility='gm'>Hidden step.</span>",
            "<span data-visibility='owner'>Owner step.</span>",
            "<p>@Check[type:thievery|dc:21|showDC:all] to disable the trigger or ",
            "@Check[type:arcana|dc:47|showDC:gm] to dispel the ward. ",
            "Then attempt a @Check[type:flat|dc:36] and a ",
            "@Check[type:acrobatics|dc:32|showDC:owner].</p>"
        )) else {
            panic!("expected visible rules");
        };
        assert!(!truncated);
        assert_eq!(
            text,
            "DC 21 Thievery check to disable the trigger or Arcana check to dispel the ward. Then attempt a flat check and a Acrobatics check."
        );
    }

    #[test]
    fn unsupported_or_unsafe_alternative_defers_the_entire_field() {
        assert!(matches!(disable(""), PublicTableRules::Missing));
        for alternative in [
            "@Check[type:flat|dc:47|showDC:gm]{DC 47 flat check}",
            "@Check[type:flat|dc:47]{<strong>DC 47</strong> flat check}",
            "@UUID[Compendium.pf2e.spells-srd.Item.Missing]",
            "@Unknown[stuff]",
            "<span data-visibility='something-new'>unverified</span>",
            "<table><tr><td>Key</td><td>Latch</td></tr></table>",
            "<ol><li>Turn the key</li><li>Lift the latch</li></ol>",
        ] {
            assert!(
                matches!(
                    disable(&format!("Use a key or {alternative}.")),
                    PublicTableRules::SeeRecord
                ),
                "{alternative}"
            );
        }
    }

    #[test]
    fn disable_keeps_separate_instructions_and_normalizes_inline_whitespace() {
        let PublicTableRules::Text { text, truncated } = disable(concat!(
            "<p>@Check[thievery] to jam the\n <em>latch</em></p>",
            "<p>@Check[athletics] to brace the frame<br>Hold it steady</p>",
            "Then lift the handle",
            "<ul><li>Release the lever</li><li>Check the pulley</li></ul>"
        )) else {
            panic!("expected visible rules");
        };
        assert_eq!(
            text,
            "Thievery check to jam the latch\nAthletics check to brace the frame\nHold it steady\nThen lift the handle\nRelease the lever\nCheck the pulley"
        );
        assert!(!truncated);
    }

    #[test]
    fn prerequisite_entries_keep_authored_order_and_alternatives() {
        let item = record(
            "Item",
            "feat",
            json!({
                "prerequisites": {"value": [
                    {"value": "trained in <em>Medicine</em> or <em>Nature</em>"},
                    {"value": "Battle Medicine"}
                ]}
            }),
        );
        let PublicTableRules::Text { text, truncated } = public_feat_prerequisites(&item) else {
            panic!("expected visible prerequisites");
        };
        assert_eq!(text, "trained in Medicine or Nature\nBattle Medicine");
        assert!(!truncated);
    }
}
