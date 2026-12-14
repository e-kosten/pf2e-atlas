use std::collections::BTreeMap;

use super::parser::parse_foundry_content_with_localization;
use scraper::{Html, Selector};

use super::parsed_markup::{ParsedLink, ParsedLinkBehavior, ParsedMacro, ParsedNode};

use super::{
    CONTENT_INTERPRETATION_VERSION, ContentAudience, ContentDiagnosticCode, ContentInteraction,
    ContentInteractionKind, ContentInterpretationDiagnostic, ContentReferenceKind,
    ContentReferenceOccurrence, ContentReferenceResolution, ContentReferenceResolver,
    ContentReferenceTarget, ContentVisibilityRule, LocalizationResolver, PreparedSourceContent,
    SourceContentLocator,
};

/// Interpret an authored HTML field once for all projections. Callers must use
/// upstream format metadata when choosing fields (for example HTML journal
/// pages). Markdown/plain-text document formats are not inferred from strings.
/// Context inputs are explicit; no database,
/// UI routes, Foundry document preparation or embedding is involved. Canonical
/// callers supply source-kind labels without runtime numeric values.
pub fn prepare_source_content(
    locator: SourceContentLocator,
    markup: &str,
    audience: ContentAudience,
    visibility: ContentVisibilityRule,
    localization: Option<&dyn LocalizationResolver>,
    references: Option<&dyn ContentReferenceResolver>,
    formula_context: &super::FormulaContext,
) -> Result<PreparedSourceContent, html2text::Error> {
    let authored_hash = format!(
        "{:x}",
        <sha2::Sha256 as sha2::Digest>::digest(markup.as_bytes())
    );
    let parsed = parse_foundry_content_with_localization(markup, localization);
    let resolve = |kind: &ContentReferenceKind, target: &str| {
        references.and_then(|resolver| resolver.resolve_reference(&locator, kind, target))
    };
    let mut projection = Projection {
        origin: PreparationOrigin::Record(&locator),
        authored_hash: &authored_hash,
        audience,
        localization,
        resolver: Some(&resolve),
        references: Vec::new(),
        interactions: Vec::new(),
        diagnostics: Vec::new(),
        block: String::new(),
        rule_tag_list: false,
        formula_context,
    };
    let audiences = match visibility {
        ContentVisibilityRule::All => Vec::new(),
        ContentVisibilityRule::Gm => vec!["gm".into()],
        ContentVisibilityRule::Owner => vec!["owner".into()],
        ContentVisibilityRule::None => vec!["none".into()],
    };
    let html = projection.nodes(
        &parsed.document.nodes,
        "",
        &audiences,
        audience.permits(visibility),
        false,
    );
    let html = sanitizer().clean(&html).to_string();
    let text = super::text_projection::plain_text(&html)?;
    Ok(PreparedSourceContent {
        locator: locator.clone(),
        interpretation_version: CONTENT_INTERPRETATION_VERSION.to_string(),
        authored_markup_sha256: authored_hash.clone(),
        html,
        text,
        references: projection.references,
        interactions: projection.interactions,
        diagnostics: projection.diagnostics,
    })
}

/// Prepare a localization-backed definition using the same content interpreter as documents.
/// The exact term identity binds reference markers without inventing a record locator.
pub fn prepare_reference_definition(
    key: atlas_domain::DefinitionKey,
    markup: &str,
    audience: ContentAudience,
    localization: Option<&dyn LocalizationResolver>,
    references: Option<&super::ContentReferenceLookup<'_>>,
) -> Result<super::PreparedReferenceDefinition, html2text::Error> {
    let authored_hash = format!(
        "{:x}",
        <sha2::Sha256 as sha2::Digest>::digest(markup.as_bytes())
    );
    let parsed = parse_foundry_content_with_localization(markup, localization);
    let formula_context = &super::FormulaContext::default();
    let mut projection = Projection {
        origin: PreparationOrigin::Definition(&key),
        authored_hash: &authored_hash,
        audience,
        localization,
        resolver: references,
        references: Vec::new(),
        interactions: Vec::new(),
        diagnostics: Vec::new(),
        block: String::new(),
        rule_tag_list: false,
        formula_context,
    };
    let html = projection.nodes(&parsed.document.nodes, "", &[], true, false);
    let html = sanitizer().clean(&html).to_string();
    let text = super::text_projection::plain_text(&html)?;
    Ok(super::PreparedReferenceDefinition {
        key: key.clone(),
        interpretation_version: CONTENT_INTERPRETATION_VERSION.to_string(),
        authored_markup_sha256: authored_hash.clone(),
        html,
        text,
        references: projection.references,
        interactions: projection.interactions,
        diagnostics: projection.diagnostics,
    })
}

pub(super) fn sanitizer() -> ammonia::Builder<'static> {
    let mut builder = ammonia::Builder::default();
    builder
        .add_generic_attributes([
            "data-atlas-reference",
            "data-atlas-reference-binding",
            "data-atlas-interaction",
            "data-atlas-interaction-kind",
        ])
        .add_tag_attributes(
            "span",
            ["data-atlas-action-glyph", "data-atlas-roll-formula"],
        )
        .add_tag_attributes("ol", ["start"])
        .add_tag_attributes("ul", ["data-atlas-rule-tags"])
        .add_tag_attributes(
            "li",
            ["value", "data-atlas-rarity", "data-atlas-tag-spacer"],
        )
        .add_tag_attributes("td", ["colspan", "rowspan"])
        .add_tag_attributes("th", ["colspan", "rowspan"]);
    builder
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn class_tokens(attributes: &BTreeMap<String, Option<String>>) -> impl Iterator<Item = &str> {
    attributes
        .get("class")
        .and_then(Option::as_deref)
        .unwrap_or_default()
        .split_ascii_whitespace()
}

fn has_class(attributes: &BTreeMap<String, Option<String>>, name: &str) -> bool {
    class_tokens(attributes).any(|class| class == name)
}

fn rarity_class(attributes: &BTreeMap<String, Option<String>>) -> Option<&str> {
    if !has_class(attributes, "tag") || !has_class(attributes, "rarity") {
        return None;
    }
    class_tokens(attributes)
        .find(|class| matches!(*class, "common" | "uncommon" | "rare" | "unique"))
}

fn is_blank_tag_item(children: &[ParsedNode]) -> bool {
    children.iter().all(|child| match child {
        ParsedNode::Text { text } => text.trim().is_empty(),
        ParsedNode::HtmlElement { tag, children, .. } if tag == "p" => children
            .iter()
            .all(|child| matches!(child, ParsedNode::Text { text } if text.trim().is_empty())),
        _ => false,
    })
}

fn is_rule_tag_list(children: &[ParsedNode]) -> bool {
    let mut has_tag = false;
    for child in children {
        match child {
            ParsedNode::Text { text } if text.trim().is_empty() => {}
            ParsedNode::HtmlElement {
                tag, attributes, ..
            } if tag == "li"
                && ((has_class(attributes, "tag") && has_class(attributes, "traits"))
                    || rarity_class(attributes).is_some()) =>
            {
                has_tag = true;
            }
            ParsedNode::HtmlElement { tag, children, .. }
                if tag == "li" && is_blank_tag_item(children) => {}
            _ => return false,
        }
    }
    has_tag
}

struct Projection<'a> {
    origin: PreparationOrigin<'a>,
    authored_hash: &'a str,
    audience: ContentAudience,
    localization: Option<&'a dyn LocalizationResolver>,
    resolver: Option<&'a super::ContentReferenceLookup<'a>>,
    references: Vec<ContentReferenceOccurrence>,
    interactions: Vec<ContentInteraction>,
    diagnostics: Vec<ContentInterpretationDiagnostic>,
    block: String,
    rule_tag_list: bool,
    formula_context: &'a super::FormulaContext,
}

struct InlineContext<'a> {
    previous: Option<&'a ParsedNode>,
    following: Option<&'a ParsedNode>,
}

enum PreparationOrigin<'a> {
    Record(&'a SourceContentLocator),
    Definition(&'a atlas_domain::DefinitionKey),
}

impl Projection<'_> {
    fn reference_binding(&self, ordinal: usize) -> String {
        match self.origin {
            PreparationOrigin::Record(locator) => super::marker_validation::reference_binding(
                locator,
                self.authored_hash,
                &self.references[ordinal],
            ),
            PreparationOrigin::Definition(key) => {
                super::marker_validation::definition_reference_binding(
                    key,
                    self.authored_hash,
                    &self.references[ordinal],
                )
            }
        }
    }

    fn issue(&mut self, path: &str, code: ContentDiagnosticCode, detail: &str) {
        self.diagnostics.push(ContentInterpretationDiagnostic {
            path: path.to_string(),
            code,
            detail: detail.to_string(),
        });
    }

    fn nodes(
        &mut self,
        nodes: &[ParsedNode],
        path: &str,
        audiences: &[String],
        visible: bool,
        in_link: bool,
    ) -> String {
        nodes
            .iter()
            .enumerate()
            .map(|(index, node)| {
                let normalized;
                let previous = index.checked_sub(1).and_then(|index| nodes.get(index));
                let tail = match (node, previous) {
                    (
                        ParsedNode::Text { text },
                        Some(ParsedNode::Foundry {
                            node:
                                ParsedMacro::Check {
                                    label: None,
                                    options,
                                    ..
                                },
                        }),
                    ) => super::read_only_text::check_noun(text)
                        .map(|(_, tail)| tail)
                        .or_else(|| {
                            options
                                .get("dc")
                                .filter(|_| {
                                    options.get("showDC").map_or_else(
                                        || self.audience.permits(self.audience.implicit_check_dc),
                                        |rule| {
                                            ContentVisibilityRule::from_source(rule)
                                                .is_some_and(|rule| self.audience.permits(rule))
                                        },
                                    )
                                })
                                .and_then(|dc| {
                                    super::read_only_text::redundant_dc_clause(
                                        text,
                                        dc,
                                        self.formula_context,
                                    )
                                })
                        }),
                    _ => None,
                };
                let node = if let Some(tail) = tail {
                    normalized = ParsedNode::Text { text: tail.into() };
                    &normalized
                } else {
                    node
                };
                self.node(
                    node,
                    &format!("{path}/{index}"),
                    audiences,
                    visible,
                    in_link,
                    InlineContext {
                        previous: index.checked_sub(1).and_then(|index| nodes.get(index)),
                        following: nodes.get(index + 1),
                    },
                )
            })
            .collect()
    }

    fn node(
        &mut self,
        node: &ParsedNode,
        path: &str,
        audiences: &[String],
        visible: bool,
        in_link: bool,
        context: InlineContext<'_>,
    ) -> String {
        match node {
            ParsedNode::Text { text } => {
                self.literal_diagnostics(path, text);
                if visible { escape(text) } else { String::new() }
            }
            ParsedNode::HtmlElement {
                tag,
                attributes,
                children,
            } => {
                let previous_block = self.block.clone();
                if matches!(
                    tag.as_str(),
                    "p" | "li"
                        | "dt"
                        | "dd"
                        | "td"
                        | "th"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "div"
                        | "section"
                        | "article"
                        | "blockquote"
                        | "pre"
                ) {
                    self.block = path.to_owned();
                }
                let mut audiences = audiences.to_vec();
                let visibility = attributes.get("data-visibility").and_then(Option::as_deref);
                if let Some(visibility) = visibility {
                    audiences.push(visibility.to_string());
                }
                let visible = visible && visibility.is_none_or(|value| self.permits(path, value));
                let excluded = matches!(tag.as_str(), "script" | "style" | "iframe" | "object");
                if excluded {
                    self.issue(path, ContentDiagnosticCode::ExcludedHtmlContent, tag);
                }
                let visible = visible && !excluded;
                let mut attributes = attributes.clone();
                // Only this preparation call may create its fact markers.
                attributes.retain(|name, _| !name.starts_with("data-atlas-"));
                let rule_tag_list = tag == "ul"
                    && matches!(self.origin, PreparationOrigin::Record(locator)
                        if locator.field == "/text/content"
                            && matches!(locator.owners.as_slice(), [page] if page.collection == "/pages"))
                    && has_class(&attributes, "tags")
                    && has_class(&attributes, "paizo-style")
                    && is_rule_tag_list(children);
                if rule_tag_list {
                    attributes.insert("data-atlas-rule-tags".into(), Some(String::new()));
                }
                if tag == "li" && self.rule_tag_list {
                    if let Some(rarity) = rarity_class(&attributes) {
                        attributes.insert("data-atlas-rarity".into(), Some(rarity.to_owned()));
                    } else if is_blank_tag_item(children) {
                        attributes.insert("data-atlas-tag-spacer".into(), Some(String::new()));
                    }
                }
                if tag == "a" {
                    let uuid = attributes.get("data-uuid").and_then(Option::as_deref);
                    let has_uuid = uuid.is_some();
                    let href = attributes.get("href").and_then(Option::as_deref);
                    if let Some(target) = uuid.or(href).map(str::to_string) {
                        let kind = if has_uuid {
                            ContentReferenceKind::Uuid
                        } else {
                            ContentReferenceKind::HtmlLink
                        };
                        let (ordinal, _, _) =
                            self.reference(path, &audiences, visible, kind, &target, true);
                        attributes.insert("data-atlas-reference".into(), Some(ordinal.to_string()));
                        attributes.insert(
                            "data-atlas-reference-binding".into(),
                            Some(self.reference_binding(ordinal)),
                        );
                        if has_uuid {
                            // Product routes bind to the sidecar target at rendering.
                            attributes.remove("href");
                        }
                    }
                }
                let parent_rule_tag_list =
                    std::mem::replace(&mut self.rule_tag_list, rule_tag_list);
                let children_html =
                    self.nodes(children, path, &audiences, visible, in_link || tag == "a");
                self.rule_tag_list = parent_rule_tag_list;
                self.block = previous_block;
                if !visible {
                    return String::new();
                }
                if tag == "img" {
                    let src = attributes
                        .get("src")
                        .and_then(Option::as_deref)
                        .unwrap_or_default();
                    if !available_remote_image(src) {
                        self.issue(path, ContentDiagnosticCode::UnavailableImageAsset, src);
                        let alt = attributes
                            .get("alt")
                            .and_then(Option::as_deref)
                            .filter(|value| !value.is_empty());
                        return format!(
                            "<span>{}</span>",
                            escape(
                                &alt.map(|value| format!("{UNAVAILABLE_IMAGE_PREFIX}: {value}]"))
                                    .unwrap_or_else(|| format!("{UNAVAILABLE_IMAGE_PREFIX}]"))
                            )
                        );
                    }
                }
                let glyph = tag == "pf2-action"
                    || attributes
                        .get("class")
                        .and_then(Option::as_deref)
                        .is_some_and(|classes| {
                            classes
                                .split_whitespace()
                                .any(|class| matches!(class, "action-glyph" | "pf2-icon"))
                        });
                if glyph {
                    if contains_interpretation(children) {
                        self.issue(
                            path,
                            ContentDiagnosticCode::UnknownActionGlyph,
                            "Glyph element contains enrichments; retain its interpreted children",
                        );
                        return format!("<span>{children_html}</span>");
                    }
                    let value = attributes
                        .get("glyph")
                        .or_else(|| attributes.get("action"))
                        .and_then(Option::as_deref)
                        .map(str::to_string)
                        .unwrap_or_else(|| simple_text(children));
                    return self.action_markup(path, &value);
                }
                let attributes = attributes
                    .iter()
                    .map(|(name, value)| {
                        format!(
                            " {name}=\"{}\"",
                            escape(value.as_deref().unwrap_or_default())
                        )
                    })
                    .collect::<String>();
                // Nested authored anchors retain occurrence facts but are not
                // emitted as invalid nested links whose label boundaries shift.
                let tag = if tag == "a" && in_link { "span" } else { tag };
                if matches!(
                    tag,
                    "area"
                        | "base"
                        | "br"
                        | "col"
                        | "embed"
                        | "hr"
                        | "img"
                        | "input"
                        | "link"
                        | "meta"
                        | "param"
                        | "source"
                        | "track"
                        | "wbr"
                ) {
                    format!("<{tag}{attributes}>")
                } else {
                    format!("<{tag}{attributes}>{children_html}</{tag}>")
                }
            }
            ParsedNode::ParsedLink { link } => self.link(link, path, audiences, visible, in_link),
            ParsedNode::Foundry { node } => {
                self.foundry(node, path, audiences, visible, in_link, context)
            }
        }
    }

    fn permits(&mut self, path: &str, value: &str) -> bool {
        let Some(rule) = ContentVisibilityRule::from_source(value) else {
            self.issue(path, ContentDiagnosticCode::UnknownVisibility, value);
            return false;
        };
        self.audience.permits(rule)
    }

    fn literal_diagnostics(&mut self, path: &str, text: &str) {
        // Signals left as text by the shared parser are retained, not silently
        // treated as interpreted controls. This reports syntax, not field loss.
        let unparsed_macro = text.match_indices('@').any(|(index, _)| {
            let suffix = &text[index + 1..];
            suffix.split_once('[').is_some_and(|(name, _)| {
                !name.is_empty()
                    && name
                        .chars()
                        .all(|character| character.is_ascii_alphabetic())
            })
        });
        if unparsed_macro || text.contains("[[/") {
            self.issue(
                path,
                ContentDiagnosticCode::MalformedSyntax,
                "Unparsed enrichment syntax retained as literal text",
            );
        }
    }

    fn reference(
        &mut self,
        path: &str,
        audiences: &[String],
        visible: bool,
        kind: ContentReferenceKind,
        target: &str,
        explicit_label: bool,
    ) -> (usize, Option<String>, ContentReferenceResolution) {
        let resolved = if matches!(kind, ContentReferenceKind::HtmlLink) {
            None
        } else {
            self.resolver.and_then(|resolver| resolver(&kind, target))
        };
        let display = resolved
            .as_ref()
            .and_then(|resolved| resolved.display_name.clone());
        let label = super::ContentReferenceLabel {
            explicit: explicit_label,
            block: self.block.clone(),
            target_name: display.clone(),
            item_family: resolved.as_ref().and_then(|r| r.item_family.clone()),
        };
        let resolution = if let Some(resolved) = resolved {
            if let ContentReferenceTarget::Url { url } = &resolved.target {
                if is_safe_content_url(url) {
                    ContentReferenceResolution::Resolved(resolved.target)
                } else {
                    ContentReferenceResolution::Blocked
                }
            } else {
                ContentReferenceResolution::Resolved(resolved.target)
            }
        } else if matches!(kind, ContentReferenceKind::HtmlLink) {
            if is_safe_content_url(target) {
                ContentReferenceResolution::UnverifiedUrl {
                    url: target.to_string(),
                }
            } else {
                ContentReferenceResolution::Blocked
            }
        } else {
            ContentReferenceResolution::Unresolved
        };
        match &resolution {
            ContentReferenceResolution::Unresolved => {
                self.issue(path, ContentDiagnosticCode::UnresolvedReference, target)
            }
            ContentReferenceResolution::Blocked => {
                self.issue(path, ContentDiagnosticCode::BlockedDestination, target)
            }
            _ => {}
        }
        let ordinal = self.references.len();
        self.references.push(ContentReferenceOccurrence {
            ordinal,
            path: path.to_string(),
            kind,
            authored_target: target.to_string(),
            resolution: resolution.clone(),
            visible,
            audiences: audiences.to_vec(),
            label,
        });
        (ordinal, display, resolution)
    }

    fn link(
        &mut self,
        link: &ParsedLink,
        path: &str,
        audiences: &[String],
        visible: bool,
        in_link: bool,
    ) -> String {
        let kind = match &link.behavior {
            ParsedLinkBehavior::Embed { options, .. } => {
                self.issue(
                    path,
                    ContentDiagnosticCode::EmbedNotExpanded,
                    &link.source.authored_target,
                );
                ContentReferenceKind::Embed {
                    options: options.clone(),
                }
            }
            ParsedLinkBehavior::Reference => match link.source.macro_kind {
                super::parsed_markup::ParsedLinkMacroKind::Uuid => ContentReferenceKind::Uuid,
                _ => ContentReferenceKind::Compendium,
            },
        };
        let (ordinal, display, resolution) = self.reference(
            path,
            audiences,
            visible,
            kind,
            &link.source.authored_target,
            link.label.is_some(),
        );
        let label = link
            .label
            .as_deref()
            .map(|nodes| self.nodes(nodes, &format!("{path}/label"), audiences, visible, true))
            .unwrap_or_else(|| {
                escape(display.as_deref().unwrap_or_else(|| match &resolution {
                    ContentReferenceResolution::Resolved(ContentReferenceTarget::Url { url }) => {
                        url.as_str()
                    }
                    _ => unavailable_reference_label(&link.source.authored_target),
                }))
            });
        if !visible {
            return String::new();
        }
        // Identity markers do not hard-code CLI/web route syntax.
        let href = match resolution {
            ContentReferenceResolution::Resolved(ContentReferenceTarget::Url { url })
                if !in_link =>
            {
                format!(" href=\"{}\"", escape(&url))
            }
            _ => String::new(),
        };
        let tag = if href.is_empty() { "span" } else { "a" };
        let binding = self.reference_binding(ordinal);
        format!(
            "<{tag}{href} data-atlas-reference=\"{ordinal}\" data-atlas-reference-binding=\"{binding}\">{label}</{tag}>"
        )
    }

    fn foundry(
        &mut self,
        node: &ParsedMacro,
        path: &str,
        audiences: &[String],
        visible: bool,
        in_link: bool,
        context: InlineContext<'_>,
    ) -> String {
        if let ParsedMacro::Localize {
            key,
            resolved,
            label,
        } = node
        {
            if let Some(label) = label {
                self.issue(path, ContentDiagnosticCode::IgnoredLocalizationLabel, key);
                // Retain authored label references, without making an ignored
                // label visible or substituting it for the localized body.
                self.nodes(label, &format!("{path}/label"), audiences, false, in_link);
            }
            return if let Some(nodes) = resolved {
                self.nodes(
                    nodes,
                    &format!("{path}/localize"),
                    audiences,
                    visible,
                    in_link,
                )
            } else {
                self.issue(path, ContentDiagnosticCode::UnresolvedLocalization, key);
                if visible {
                    escape(&format!("@Localize[{key}]"))
                } else {
                    String::new()
                }
            };
        }
        let label = match node {
            ParsedMacro::Check { label, .. }
            | ParsedMacro::Damage { label, .. }
            | ParsedMacro::InlineCommand { label, .. }
            | ParsedMacro::Template { label, .. }
            | ParsedMacro::UnknownFoundry { label, .. } => label.as_deref(),
            _ => None,
        };
        let short_damage = matches!(node, ParsedMacro::Damage { options, .. } if options.contains_key("shortLabel"));
        let unknown = matches!(node, ParsedMacro::UnknownFoundry { .. });
        let mut label_html = label.map(|nodes| {
            self.nodes(
                nodes,
                &format!("{path}/label"),
                audiences,
                visible && !unknown && !short_damage,
                in_link,
            )
        });
        if short_damage {
            label_html = None;
        }
        let mut interaction = None;
        let mut derived_html = None;
        let mut action_cost = String::new();
        let mut action_reference = None;
        let mut action_suffix = String::new();
        let text = match node {
            ParsedMacro::Check {
                statistic, options, ..
            } => {
                let mut options = options.clone();
                let show_dc = options
                    .get("showDC")
                    .map(|value| self.permits(path, value))
                    .unwrap_or_else(|| self.audience.permits(self.audience.implicit_check_dc));
                if !show_dc {
                    options.remove("dc");
                }
                let statistic = statistic.clone().or_else(|| options.get("type").cloned());
                if statistic.is_none() {
                    self.issue(path, ContentDiagnosticCode::MissingCheckType, "@Check");
                }
                let noun = match context.following {
                    Some(ParsedNode::Text { text }) => {
                        super::read_only_text::check_noun(text).map(|(noun, _)| noun)
                    }
                    _ => None,
                };
                let already_secret = matches!(context.previous, Some(ParsedNode::Text { text }) if text.split_whitespace().next_back().is_some_and(|word| word.eq_ignore_ascii_case("secret")));
                let text = super::read_only_text::check_text(
                    statistic.as_deref().unwrap_or("[missing check type]"),
                    &options,
                    noun,
                    already_secret,
                    self.formula_context,
                );
                self.dynamic(path, options.values().map(String::as_str));
                interaction = Some(ContentInteractionKind::Check { statistic, options });
                text
            }
            ParsedMacro::Damage {
                formula, options, ..
            } => {
                self.dynamic(path, std::iter::once(formula.as_str()));
                interaction = Some(ContentInteractionKind::Damage {
                    formula: formula.clone(),
                    options: options.clone(),
                });
                super::contextual_damage_text(
                    formula,
                    self.formula_context,
                    options.contains_key("shortLabel"),
                )
                .map_or_else(
                    || formula.clone(),
                    |rendered| {
                        derived_html = Some(rendered.html());
                        rendered.text
                    },
                )
            }
            ParsedMacro::InlineCommand {
                command,
                arguments,
                options,
                ..
            } => {
                self.dynamic(path, std::iter::once(arguments.as_str()));
                interaction = Some(ContentInteractionKind::Command {
                    command: command.clone(),
                    arguments: arguments.clone(),
                    options: options.clone(),
                });
                if command == "act" {
                    if let Some(action) = super::inline_action::inline_action(
                        arguments,
                        options,
                        self.localization,
                        self.audience,
                    ) {
                        if let Some(cost) = action.cost {
                            action_cost = format!(" {}", self.action_markup(path, cost));
                        }
                        let target = format!("Compendium.pf2e.actionspf2e.Item.{}", action.name);
                        let (ordinal, _, _) = self.reference(
                            path,
                            audiences,
                            visible,
                            ContentReferenceKind::Action { slug: action.slug },
                            &target,
                            label.is_some(),
                        );
                        action_reference = Some(ordinal);
                        action_suffix = action.details;
                        action.label
                    } else {
                        format!("/{command} {arguments}")
                    }
                } else if let Some(roll) =
                    super::resolved_contextual_roll(command, arguments, self.formula_context)
                {
                    // Plain authored labels often repeat the literal formula with a
                    // unit. Mark its exact prefix without parsing label mechanics.
                    if let Some([ParsedNode::Text { text }]) = label
                        && let Some(suffix) = text.strip_prefix(&roll.formula)
                        && (suffix.is_empty() || !suffix.starts_with(char::is_alphanumeric))
                    {
                        label_html = Some(format!(
                            "<span data-atlas-roll-formula=\"\">{}</span>{}",
                            escape(&roll.formula),
                            escape(suffix)
                        ));
                    }
                    let caption = if roll.caption.is_empty() {
                        String::new()
                    } else {
                        format!(" {}", roll.caption)
                    };
                    derived_html = Some(format!(
                        "<span data-atlas-roll-formula=\"\">{}</span>{}",
                        escape(&roll.formula),
                        escape(&caption)
                    ));
                    format!("{}{caption}", roll.formula)
                } else if let Some(rendered) =
                    super::contextual_roll_text(command, arguments, self.formula_context)
                {
                    derived_html = Some(rendered.html());
                    rendered.text
                } else {
                    format!("/{command} {arguments}")
                }
            }
            ParsedMacro::Template { shape, options, .. } => {
                let text = if let Some(text) = super::read_only_text::template_text(
                    shape.as_deref(),
                    options,
                    match context.previous {
                        Some(ParsedNode::Text { text }) => Some(text.as_str()),
                        _ => None,
                    },
                ) {
                    text
                } else {
                    self.issue(
                        path,
                        ContentDiagnosticCode::InvalidTemplate,
                        "Authored shape/distance/width retained; no runtime area inferred",
                    );
                    let distance = options.get("distance").map(String::as_str).unwrap_or("");
                    format!(
                        "[template: {}; distance={distance}]",
                        shape.as_deref().unwrap_or("")
                    )
                };
                self.dynamic(path, options.values().map(String::as_str));
                interaction = Some(ContentInteractionKind::Template {
                    shape: shape.clone(),
                    options: options.clone(),
                });
                text
            }
            ParsedMacro::UnknownFoundry { raw, .. } => {
                self.issue(path, ContentDiagnosticCode::UnknownMacro, raw);
                raw.clone()
            }
            ParsedMacro::Localize { .. } => String::new(),
        };
        if !visible {
            return String::new();
        }
        let marker = if let Some(kind) = interaction {
            let ordinal = self.interactions.len();
            let marker_kind = kind.marker_kind();
            self.interactions.push(ContentInteraction {
                ordinal,
                path: path.to_string(),
                label: if label.is_some() && !short_damage {
                    super::ContentInteractionLabel::Authored
                } else {
                    match &kind {
                        ContentInteractionKind::Damage { .. } => super::ContentInteractionLabel::Damage,
                        ContentInteractionKind::Check { .. } => {
                            let noun = match context.following {
                                Some(ParsedNode::Text { text }) => super::read_only_text::check_noun(text).map(|(noun, _)| noun.to_owned()),
                                _ => None,
                            };
                            let secret_in_prose = matches!(context.previous, Some(ParsedNode::Text {text}) if text.split_whitespace().next_back().is_some_and(|word|word.eq_ignore_ascii_case("secret")));
                            super::ContentInteractionLabel::Check { noun, secret_in_prose }
                        }
                        ContentInteractionKind::Command { command, .. } if matches!(command.as_str(), "r" | "gmr" | "br") => super::ContentInteractionLabel::Roll,
                        _ => super::ContentInteractionLabel::Authored,
                    }
                },
                kind,
            });
            format!(
                " data-atlas-interaction=\"{ordinal}\" data-atlas-interaction-kind=\"{marker_kind}\""
            )
        } else {
            String::new()
        };
        // Authored labels remain labels. Mechanics live in the interaction
        // sidecar, rather than silently adding parentheses to custom prose.
        let body = if unknown {
            escape(&text)
        } else {
            label_html.unwrap_or_else(|| derived_html.unwrap_or_else(|| escape(&text)))
        };
        let body = if let Some(ordinal) = action_reference {
            let binding = self.reference_binding(ordinal);
            format!(
                "<span data-atlas-reference=\"{ordinal}\" data-atlas-reference-binding=\"{binding}\">{body}</span>"
            )
        } else {
            body
        };
        format!(
            "<span{marker}>{body}{action_cost}{}</span>",
            escape(&action_suffix)
        )
    }

    fn dynamic<'a>(&mut self, path: &str, values: impl Iterator<Item = &'a str>) {
        if values
            .into_iter()
            .any(|value| value.contains('@') || value.contains("resolve("))
        {
            self.issue(
                path,
                ContentDiagnosticCode::RuntimeContextRequired,
                "Authored expression retained without evaluation",
            );
        }
    }

    fn action_markup(&mut self, path: &str, value: &str) -> String {
        let (glyph, label) = match value.trim() {
            "F" | "f" | "free" | "0" => (Some("free_action"), "free action"),
            "R" | "r" | "reaction" => (Some("reaction"), "reaction"),
            "1" | "A" | "a" => (Some("one_action"), "one action"),
            "2" | "D" | "d" => (Some("two_actions"), "two actions"),
            "3" | "T" | "t" => (Some("three_actions"), "three actions"),
            "1/2" => (None, "one or two actions"),
            "1 - 3" | "1 – 3" => (None, "one to three actions"),
            "2/3" => (None, "two or three actions"),
            "3,3" => (None, "two rounds"),
            _ => {
                self.issue(path, ContentDiagnosticCode::UnknownActionGlyph, value);
                return format!(
                    "<span>{}</span>",
                    escape(&format!("{UNKNOWN_GLYPH_PREFIX} {value}]"))
                );
            }
        };
        let attribute = glyph
            .map(|g| format!(" data-atlas-action-glyph=\"{g}\""))
            .unwrap_or_default();
        format!("<span{attribute}>{label}</span>")
    }
}

// Let the same URL sanitizer decide both navigation and occurrence status.
pub fn is_safe_content_url(url: &str) -> bool {
    let html = sanitizer()
        .clean(&format!("<a href=\"{}\">link</a>", escape(url)))
        .to_string();
    let fragment = Html::parse_fragment(&html);
    Selector::parse("a")
        .ok()
        .and_then(|selector| {
            fragment
                .select(&selector)
                .next()
                .map(|element| element.value().attr("href").is_some())
        })
        .unwrap_or(false)
}
pub(super) fn available_remote_image(src: &str) -> bool {
    src.split_once(':').is_some_and(|(scheme, _)| {
        scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")
    }) && is_safe_content_url(src)
}

const UNAVAILABLE_REFERENCE: &str = "Reference unavailable";
const UNAVAILABLE_IMAGE_PREFIX: &str = "[image unavailable";
const UNKNOWN_GLYPH_PREFIX: &str = "[action glyph:";

/// Check visible, prepared wording before presenting it as an intact clause.
/// Reference resolution is independent: an explicit label can still be read.
pub fn is_intact_prepared_text(text: &str) -> bool {
    !text.trim().is_empty()
        && !text.contains(UNAVAILABLE_REFERENCE)
        && !text.contains(UNAVAILABLE_IMAGE_PREFIX)
        && !text.contains(UNKNOWN_GLYPH_PREFIX)
        && super::excerpt::unresolved_macro(text).is_none()
}

fn unavailable_reference_label(target: &str) -> &str {
    // Qualified root names are authored text, not an inferred destination. An
    // opaque ID has no readable name; retain it in occurrence diagnostics rather
    // than displaying the internal UUID path as prose.
    let mut parts = target.splitn(5, '.');
    if parts.next() == Some("Compendium")
        && parts.next() == Some("pf2e")
        && parts.next().is_some_and(|pack| !pack.is_empty())
        && matches!(
            parts.next(),
            Some("Item" | "Actor" | "JournalEntry" | "RollTable")
        )
        && let Some(name) = parts.next()
        && !name.is_empty()
        // Foundry v12's isValidId uses a 16-character alphanumeric UID.
        // Keep ambiguous ID-shaped tails unavailable rather than guessing names.
        // https://foundryvtt.com/api/v12/functions/foundry.data.validators.isValidId.html
        && !(name.len() == 16 && name.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        && !name.contains(".Item.")
        && !name.contains(".JournalEntryPage.")
        && !name.contains(".TableResult.")
    {
        name
    } else {
        UNAVAILABLE_REFERENCE
    }
}

fn simple_text(nodes: &[ParsedNode]) -> String {
    nodes
        .iter()
        .map(|node| match node {
            ParsedNode::Text { text } => text.clone(),
            ParsedNode::HtmlElement { children, .. } => simple_text(children),
            _ => String::new(),
        })
        .collect()
}

fn contains_interpretation(nodes: &[ParsedNode]) -> bool {
    nodes.iter().any(|node| match node {
        ParsedNode::Text { .. } => false,
        ParsedNode::HtmlElement {
            tag,
            attributes,
            children,
        } => {
            (tag == "a"
                && (attributes.contains_key("href") || attributes.contains_key("data-uuid")))
                || contains_interpretation(children)
        }
        ParsedNode::ParsedLink { .. } | ParsedNode::Foundry { .. } => true,
    })
}
