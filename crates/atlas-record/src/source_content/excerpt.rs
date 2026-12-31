//! Compact public prose from an authored root description.
use super::{
    ContentAudience, ContentDiagnosticCode, ContentReferenceResolution, ContentReferenceResolver,
    ContentVisibilityRule, FormulaContext, PreparedSourceContent, SourceContentLocator,
    prepare_source_content,
};
use crate::source_record::{
    SourceBackedRecord, SourceContentFormat, SourceContentRole, SourceContentSelection,
    SourceNodeView,
};
use atlas_foundry_model::ActorSourcePF2e;
use scraper::{ElementRef, Html, Selector};
use std::sync::LazyLock;

const MAX_CHARACTERS: usize = 200;
static PARAGRAPH: LazyLock<Option<Selector>> = LazyLock::new(|| Selector::parse("p").ok());

/// Extract a short sentence or word-bounded lead fragment with a truncation flag.
/// The prepared artifact may include GM and owner material, so re-prepare the
/// checked authored field using an explicit public audience.
pub fn public_description_excerpt(record: &SourceBackedRecord) -> Option<(String, bool)> {
    let field = match SourceNodeView::from(record.source()) {
        SourceNodeView::Item(_) => "/system/description/value",
        SourceNodeView::Actor(ActorSourcePF2e::HazardSource(_)) => "/system/details/description",
        _ => return None,
    };
    let locator = SourceContentLocator {
        record: record.key().clone(),
        owners: Vec::new(),
        field: field.into(),
    };
    let selection = record.content_selection_at(&locator)?;
    if selection.role != SourceContentRole::Description {
        return None;
    }
    let prepared = prepare_public_table_content(locator, selection, None)?;
    prepared_excerpt(&prepared)
}

pub(super) fn prepare_public_table_content(
    locator: SourceContentLocator,
    selection: SourceContentSelection<'_>,
    resolver: Option<&dyn ContentReferenceResolver>,
) -> Option<PreparedSourceContent> {
    if selection.format.value() != Some(SourceContentFormat::Html)
        || selection.visibility.value() != Some(ContentVisibilityRule::All)
    {
        return None;
    }
    let markup = selection.text.value()?.trim();
    if markup.is_empty() {
        return None;
    }
    let prepared = prepare_source_content(
        locator,
        markup,
        ContentAudience {
            include_gm: false,
            include_owner: false,
            implicit_check_dc: ContentVisibilityRule::None,
        },
        ContentVisibilityRule::All,
        None,
        resolver,
        &FormulaContext::default(),
    )
    .ok()?;
    (!prepared
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == ContentDiagnosticCode::UnknownVisibility))
    .then_some(prepared)
}

fn prepared_excerpt(prepared: &PreparedSourceContent) -> Option<(String, bool)> {
    let fragment = Html::parse_fragment(&prepared.html);
    let selector = PARAGRAPH.as_ref()?;
    let mut paragraphs = fragment.select(selector).peekable();
    if paragraphs.peek().is_none() {
        return paragraph_excerpt(fragment.root_element(), prepared);
    }
    paragraphs
        .filter(|paragraph| {
            !paragraph
                .ancestors()
                .filter_map(ElementRef::wrap)
                .any(structural)
        })
        .find_map(|paragraph| paragraph_excerpt(paragraph, prepared))
}

fn structural(element: ElementRef<'_>) -> bool {
    matches!(
        element.value().name(),
        "table"
            | "caption"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "th"
            | "td"
            | "ul"
            | "ol"
            | "li"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "aside"
            | "blockquote"
            | "details"
            | "summary"
            | "pre"
    )
}

fn paragraph_excerpt(
    paragraph: ElementRef<'_>,
    prepared: &PreparedSourceContent,
) -> Option<(String, bool)> {
    let mut prefix = String::new();
    let mut stopped = false;
    for node in paragraph.descendants() {
        if ElementRef::wrap(node).is_some_and(|element| unsupported(element, prepared)) {
            stopped = true;
            break;
        }
        if let Some(text) = node.value().as_text() {
            prefix.push_str(text);
        }
    }
    if let Some(index) = unresolved_macro(&prefix) {
        prefix.truncate(index);
        stopped = true;
    }
    let terminal_boundary = !stopped || prefix.ends_with(char::is_whitespace);
    let text = prefix.split_whitespace().collect::<Vec<_>>().join(" ");
    if !text.chars().any(char::is_alphabetic) || metadata_paragraph(paragraph, &text) {
        return None;
    }
    let lead = match first_sentence_end(&text, terminal_boundary) {
        Some(end) => &text[..end],
        None if stopped => return None,
        None => &text,
    };
    Some(bound_table_text(lead))
}

pub(super) fn bound_table_text(text: &str) -> (String, bool) {
    let Some((end, _)) = text.char_indices().nth(MAX_CHARACTERS) else {
        return (text.to_owned(), false);
    };
    let prefix = &text[..end];
    let cutoff = if text[end..].starts_with(char::is_whitespace) {
        prefix.len()
    } else {
        prefix.rfind(char::is_whitespace).unwrap_or(prefix.len())
    };
    (prefix[..cutoff].trim_end().to_owned(), true)
}

fn unsupported(element: ElementRef<'_>, prepared: &PreparedSourceContent) -> bool {
    structural(element)
        || element.attr("data-atlas-action-glyph").is_some()
        || element.attr("data-atlas-interaction").is_some()
        || element
            .attr("data-atlas-reference")
            .and_then(|index| index.parse::<usize>().ok())
            .and_then(|index| prepared.references.get(index))
            .is_some_and(|reference| {
                !reference.label.explicit
                    && matches!(
                        &reference.resolution,
                        ContentReferenceResolution::Unresolved
                            | ContentReferenceResolution::Blocked
                    )
            })
}

pub(super) fn unresolved_macro(text: &str) -> Option<usize> {
    let foundry = text.match_indices('@').find_map(|(index, _)| {
        let suffix = &text[index + 1..];
        let name_length = suffix.bytes().take_while(u8::is_ascii_alphabetic).count();
        (name_length > 0 && suffix[name_length..].starts_with('[')).then_some(index)
    });
    foundry.into_iter().chain(text.find("[[/")).min()
}

fn first_sentence_end(text: &str, terminal_boundary: bool) -> Option<usize> {
    text.char_indices().find_map(|(index, character)| {
        if !matches!(character, '.' | '!' | '?')
            || (character == '.' && ends_with_abbreviation(&text[..index]))
        {
            return None;
        }
        let mut end = index + character.len_utf8();
        end += text[end..]
            .chars()
            .take_while(|character| matches!(character, '"' | '\'' | '”' | '’' | ')'))
            .map(char::len_utf8)
            .sum::<usize>();
        (text[end..].starts_with(' ') || (end == text.len() && terminal_boundary)).then_some(end)
    })
}

fn ends_with_abbreviation(prefix: &str) -> bool {
    prefix.split_whitespace().next_back().is_some_and(|word| {
        (word.len() == 1 && word.starts_with(|character: char| character.is_ascii_alphabetic()))
            || matches!(
                word,
                "Dr" | "Mr" | "Mrs" | "Ms" | "St" | "e.g" | "i.e" | "vs"
            )
    })
}

fn metadata_paragraph(paragraph: ElementRef<'_>, text: &str) -> bool {
    paragraph.child_elements().next().is_some_and(|first| {
        if !matches!(first.value().name(), "strong" | "b") {
            return false;
        }
        let label = first.text().collect::<String>();
        let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
        let editorial = label
            .strip_prefix("[Legacy")
            .and_then(|rest| rest.strip_suffix(']'))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(" - "));
        if editorial && label == text {
            return true;
        }
        let label = label.trim_end_matches(':');
        text.starts_with(label)
            && (matches!(
                label,
                "Activate"
                    | "Activation"
                    | "Area"
                    | "Bulk"
                    | "Cast"
                    | "Cost"
                    | "Craft Requirements"
                    | "Duration"
                    | "Frequency"
                    | "Failure"
                    | "Critical Failure"
                    | "Critical Success"
                    | "Level"
                    | "Price"
                    | "Range"
                    | "Requirements"
                    | "Saving Throw"
                    | "Success"
                    | "Target"
                    | "Targets"
                    | "Traditions"
                    | "Trigger"
                    | "Usage"
            ) || label.starts_with("Heightened ("))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_foundry_model::{SourceContext, admit_document_source};
    use serde_json::json;

    fn excerpt(description: &str) -> Option<(String, bool)> {
        let source = json!({
            "_id": "excerpt000000001",
            "type": "equipment",
            "system": {"description":{"value":description,"gm":"<p>GM field.</p>"}}
        });
        let bytes = serde_json::to_vec(&source).unwrap();
        let source = admit_document_source(
            "Item",
            SourceContext::new("fixture", "excerpt", "$"),
            &bytes,
        )
        .unwrap()
        .model
        .unwrap();
        let record = SourceBackedRecord::new("equipment", source).unwrap();
        public_description_excerpt(&record)
    }

    #[test]
    fn excerpt_skips_private_prose_and_interaction_labels() {
        let description = concat!(
            "<p data-visibility='gm'>GM paragraph.</p>",
            "<p data-visibility='owner'>Owner paragraph.</p>",
            "<p>@Check[type:flat|dc:11]{Implicit DC 11}</p>",
            "<p>@Check[type:flat|dc:12|showDC:gm]{GM DC 12}</p>",
            "<p>@Check[type:flat|dc:13|showDC:owner]{Owner DC 13}</p>",
            "<p>@Check[type:flat|dc:14|showDC:all]{Public DC 14}</p>",
            "<p>A <span data-visibility='gm'>hidden</span>useful thing.</p>",
        );
        assert_eq!(
            excerpt(description),
            Some(("A useful thing.".into(), false))
        );
    }

    #[test]
    fn excerpt_skips_form_structure_and_unavailable_localization() {
        let description = concat!(
            "<p><strong>Usage</strong> held in one hand</p>",
            "<table><tr><td><p>Table prose.</p></td></tr></table>",
            "<p>@Localize[PF2E.Missing]</p>",
            "<p>Ready for travel. Later details.</p>",
        );
        assert_eq!(
            excerpt(description),
            Some(("Ready for travel.".into(), false))
        );
    }

    #[test]
    fn complete_lead_prose_survives_a_later_unresolved_macro() {
        for markup in [
            "@UUID[Compendium.pf2e.equipment-srd.Item.Padded Armor]",
            "@Localize[PF2E.Missing]",
        ] {
            let description = format!(
                "<p>A steel carapace covers the wearer. It comes with {markup} and a helmet.</p>"
            );
            assert_eq!(
                excerpt(&description),
                Some(("A steel carapace covers the wearer.".into(), false))
            );
        }
    }

    #[test]
    fn an_unsafe_cut_never_turns_an_incomplete_prefix_into_an_excerpt() {
        let description = concat!(
            "<p>Assembled by Dr. @UUID[Compendium.pf2e.equipment-srd.Item.Padded Armor] in his shop.</p>",
            "<p>A sturdy shell named @Localize[PF2E.Missing] covers the wearer. Its plates gleam.</p>",
            "<p>The steel shell covers the wearer.</p>",
        );
        assert_eq!(
            excerpt(description),
            Some(("The steel shell covers the wearer.".into(), false))
        );
    }

    #[test]
    fn standalone_legacy_notice_yields_to_emphasized_prose() {
        let description = concat!(
            "<p><strong>[Legacy - Age of Ashes]</strong></p>",
            "<p><strong>The aiudara were built long ago.</strong></p>",
        );
        assert_eq!(
            excerpt(description),
            Some(("The aiudara were built long ago.".into(), false))
        );
        assert_eq!(
            excerpt("<p><strong>[Legacy - Age of Ashes]</strong> The history survives.</p>"),
            Some((
                "[Legacy - Age of Ashes] The history survives.".into(),
                false
            ))
        );
    }

    #[test]
    fn excerpt_is_capped_at_a_unicode_word_boundary() {
        let prose = "Équipement merveilleux ".repeat(20);
        let (text, clipped) = excerpt(&format!("<p>{prose}</p>")).unwrap();
        assert!(clipped);
        // 194 characters but 203 bytes. The next whole word ends past 200.
        assert_eq!(
            text,
            format!("{}Équipement", "Équipement merveilleux ".repeat(8))
        );
    }
}
