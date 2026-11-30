//! Terminal layout over the app-service's selected semantic facts.
use super::{
    args::TerminalDetail,
    terminal::{TerminalLayout, render_html},
};
use atlas_app_model::{
    DamageComponentView, EmbeddedReadingEntryView, FactView, NumberFactView,
    PreparedContentFieldView, PreparedFieldBodyView, RecordBodyView, RecordDetailView,
    RecordSummaryView,
};
use atlas_domain::QueryFieldState;

pub(super) mod actor;
mod effect;
mod reference_profiles;
pub(super) mod spell;

pub(super) fn render_record(
    record: &RecordDetailView,
    detail: TerminalDetail,
    width: TerminalLayout,
    reading: &[EmbeddedReadingEntryView],
) -> Result<String, String> {
    let mut out = String::new();
    let presentation = &record.presentation;
    selected_identity(&mut out, record);
    if record.selected.field.is_some() {
        for field in &presentation.content {
            content_field(&mut out, field, width, true)?;
        }
        return Ok(out);
    }
    if detail == TerminalDetail::Summary || record.selected.passage.is_some() {
        return Ok(out);
    }
    out.push_str(&crate::commands::remaster_presentation::lines(
        &record.remaster_relationships,
    ));
    if let Some(context) = &record.source_remaster_context {
        out.push_str(&crate::commands::remaster_presentation::source_context(
            context,
        ));
    }
    if let Some(canonical) = &record.canonical_record {
        line(
            &mut out,
            format!(
                "Canonical record · {} ({})",
                canonical.title, canonical.record_key
            ),
        );
    }
    if let Some(template) = &record.adapted_from {
        line(
            &mut out,
            format!(
                "Adapted from · {} ({})",
                template.title, template.record_key
            ),
        );
    }
    if let Some(links) = &record.named_creature_links {
        if let Some(base) = &links.base {
            line(
                &mut out,
                format!("Base creature · {} ({})", base.title, base.record_key),
            );
        }
        if !links.named.is_empty() {
            let names = links
                .named
                .iter()
                .map(|link| format!("{} ({})", link.title, link.record_key))
                .collect::<Vec<_>>()
                .join(", ");
            line(&mut out, format!("Named creatures · {names}"));
        }
    }
    if detail == TerminalDetail::Full {
        if let Some(family) = &record.creature_family {
            line(
                &mut out,
                format!("Creature family: {} ({})", family.name, family.id),
            );
        }
        if let Some(family) = &record.equipment_family {
            line(
                &mut out,
                format!("Equipment family: {} ({})", family.name, family.id),
            );
        }
        if let Some(adjustment) = &record.encounter_adjustment {
            line(
                &mut out,
                format!("Default encounter adjustment: {adjustment:?}"),
            );
        }
    }
    render_prerequisites(&mut out, &presentation.content, width)?;
    line(&mut out, "");
    for field in presentation.content.iter().filter(|field| {
        is_intro(field) && !matches!(presentation.body, RecordBodyView::Creature(_))
    }) {
        content_field(
            &mut out,
            field,
            width,
            !matches!(&presentation.body, RecordBodyView::JournalPage(page) if page.show_body_heading.value == Some(false)),
        )?;
    }
    line(&mut out, "");
    match &presentation.body {
        RecordBodyView::Creature(_) | RecordBodyView::Hazard(_) => {
            render_actor(&mut out, presentation, reading, width, detail)?;
        }
        RecordBodyView::Spell(body) => {
            if presentation.identity.level_label.is_none() {
                number(&mut out, "Rank", &body.rank, false, "");
            }
            spell::render(&mut out, body);
        }
        RecordBodyView::Activity(body) => actor::activity_facts(&mut out, body, false),
        RecordBodyView::PhysicalReference(body) => {
            if body
                .base_type
                .value
                .as_ref()
                .is_some_and(|value| !value.value.trim().is_empty())
                || body.base_type.state == QueryFieldState::Invalid
            {
                fact(&mut out, "Base type", &body.base_type, |value| {
                    value.label.clone()
                });
            }
            optional_text(&mut out, "Usage", &body.usage);
            number(&mut out, "Bulk", &body.bulk, false, "");
            let price_label = body
                .price_per
                .value
                .as_ref()
                .and_then(|value| value.as_f64())
                .filter(|value| *value > 1.0)
                .map_or_else(|| "Price".into(), |value| format!("Price per {value}"));
            fact(&mut out, &price_label, &body.price, |price| {
                let coins = [
                    ("pp", "platinum", &price.pp),
                    ("gp", "gold", &price.gp),
                    ("sp", "silver", &price.sp),
                    ("cp", "copper", &price.cp),
                ]
                .into_iter()
                .filter(|(_, _, value)| {
                    !matches!(
                        value.state,
                        QueryFieldState::Missing | QueryFieldState::NotApplicable
                    )
                })
                .map(|(unit, name, value)| match value.state {
                    QueryFieldState::Null => format!("{name} not specified"),
                    QueryFieldState::Invalid => format!("{name} value unreadable"),
                    _ => format!("{} {unit}", number_text(value, false, "")),
                })
                .collect::<Vec<_>>();
                if coins.is_empty() {
                    "Empty".into()
                } else {
                    coins.join(" · ")
                }
            });
            if body.price_per.state != QueryFieldState::Value
                || body
                    .price_per
                    .value
                    .as_ref()
                    .and_then(|v| v.as_f64())
                    .is_some_and(|v| v < 1.0)
            {
                optional_number(&mut out, "Price per", &body.price_per, false, "items");
            }
            if body
                .quantity
                .value
                .as_ref()
                .is_some_and(|v| v.as_f64() != Some(1.0))
                || body.quantity.state == QueryFieldState::Invalid
            {
                number(&mut out, "Quantity", &body.quantity, false, "");
            }
            if let Some(consumable) = &body.consumable {
                for (label, value) in [
                    ("Maximum HP", &consumable.maximum_hp),
                    ("Hardness", &consumable.hardness),
                ] {
                    if value
                        .value
                        .as_ref()
                        .and_then(|v| v.as_f64())
                        .is_some_and(|v| v != 0.0)
                        || matches!(
                            value.state,
                            QueryFieldState::Invalid | QueryFieldState::Null
                        )
                    {
                        optional_number(&mut out, label, value, false, "");
                    }
                }
                if consumable.auto_destroy.state == QueryFieldState::Value
                    || matches!(
                        consumable.auto_destroy.state,
                        QueryFieldState::Invalid | QueryFieldState::Null
                    )
                {
                    fact(&mut out, "After final use", &consumable.auto_destroy, |v| {
                        if *v { "Consumed" } else { "Retained" }.into()
                    });
                }
                required_text(&mut out, "Category", &consumable.category);
                if let Some(damage) = &consumable.damage.value {
                    required_text(&mut out, "Damage or healing", &damage.kind);
                    required_text(&mut out, "Formula", &damage.formula);
                    required_text(&mut out, "Type", &damage.damage_type);
                }
                if consumable.damage.state == QueryFieldState::Invalid {
                    line(&mut out, "Damage or healing: [invalid]");
                }
                if consumable.spell.state == QueryFieldState::Invalid {
                    line(&mut out, "Spell: [invalid]");
                }
                let maximum = consumable
                    .maximum_uses
                    .value
                    .as_ref()
                    .and_then(|v| v.as_f64());
                if maximum.is_some_and(|v| v > 1.0)
                    || consumable.maximum_uses.state == QueryFieldState::Invalid
                    || consumable.source_uses.state == QueryFieldState::Invalid
                    || consumable.source_uses.value != consumable.maximum_uses.value
                {
                    let uses = if consumable.source_uses.value == consumable.maximum_uses.value {
                        number_text(&consumable.maximum_uses, false, "")
                    } else {
                        format!(
                            "{} / {}",
                            number_text(&consumable.source_uses, false, ""),
                            number_text(&consumable.maximum_uses, false, "")
                        )
                    };
                    line(&mut out, format!("Uses: {uses}"));
                }
                if let Some(spell) = &consumable.spell.value {
                    line(
                        &mut out,
                        format!(
                            "Spell: {}{}",
                            spell.title,
                            spell
                                .navigation
                                .spell_rank
                                .map(|rank| format!(" (Rank {rank})"))
                                .unwrap_or_default()
                        ),
                    );
                }
            }
        }
        RecordBodyView::RollTable(body) => {
            line(&mut out, &body.roll_note);
            required_text(&mut out, "Formula", &body.formula);
            if body.results.state != QueryFieldState::Value {
                fact(&mut out, "Results", &body.results, |_| String::new());
            }
        }
        RecordBodyView::TableResult(body) => {
            required_text(&mut out, "Range", &body.range);
            number(&mut out, "Weight", &body.weight, false, "");
            required_text(&mut out, "Result type", &body.result_type);
        }
        RecordBodyView::Journal(journal) => {
            render_journal(&mut out, journal, &presentation.identity.title, width)?;
        }
        RecordBodyView::JournalPage(body) => {
            if let Some(notice) = &body.media_notice {
                line(&mut out, notice);
            }
        }
        RecordBodyView::Heritage(_)
        | RecordBodyView::Ancestry(_)
        | RecordBodyView::Deity(_)
        | RecordBodyView::Vehicle(_)
        | RecordBodyView::Army(_) => reference_profiles::render(&mut out, &presentation.body),
        RecordBodyView::Class(class) => {
            reference_profiles::render(&mut out, &presentation.body);
            if let Some(chapter) = &class.journal {
                let locator = super::navigation::Locator::new(
                    &record.artifact_generation,
                    &chapter.navigation,
                );
                let locator = serde_json::to_string(&locator).map_err(|error| error.to_string())?;
                line(&mut out, format!("Full class rules · {locator}"));
            }
        }
        RecordBodyView::Content => {}
    }
    for field in presentation.content.iter().filter(|field| {
        !(field.role == "prerequisite"
            || (is_intro(field) && !matches!(presentation.body, RecordBodyView::Creature(_)))
            || matches!(presentation.body, RecordBodyView::Hazard(_))
                && matches!(field.role.as_str(), "stealth" | "disable"))
    }) {
        content_field(&mut out, field, width, true)?;
    }
    if detail != TerminalDetail::Full
        && !matches!(
            presentation.body,
            RecordBodyView::Creature(_) | RecordBodyView::Hazard(_)
        )
    {
        let owned: Vec<_> = match &presentation.body {
            RecordBodyView::RollTable(table) => table
                .results
                .value
                .iter()
                .flatten()
                .map(|row| &row.link)
                .collect(),
            RecordBodyView::PhysicalReference(physical) => physical
                .consumable
                .as_ref()
                .and_then(|c| c.spell.value.as_ref())
                .into_iter()
                .collect(),
            _ => presentation.owned.iter().collect(),
        };
        for owned in owned {
            line(
                &mut out,
                format!(
                    "\n{} — {}{}",
                    owned.title,
                    owned.family,
                    owned
                        .action_cost
                        .value
                        .as_ref()
                        .map(|v| format!("; {}", v.label))
                        .or_else(|| owned.usage.as_ref().map(|v| format!("; {v}")))
                        .unwrap_or_default()
                ),
            );
        }
    }
    if let Some(grants) = &presentation.grants {
        line(&mut out, "\nGrants");
        for entry in &grants.entries {
            line(&mut out, format!("- {}", entry.title));
        }
        if grants.unavailable_count > 0 {
            line(
                &mut out,
                if grants.unavailable_count == 1 {
                    "One granted reference is unavailable.".into()
                } else {
                    format!(
                        "{} granted references are unavailable.",
                        grants.unavailable_count
                    )
                },
            );
        }
        if grants.truncated {
            line(&mut out, "Some granted references could not be loaded.");
        }
    }
    Ok(out.lines().fold(String::new(), |mut rendered, line| {
        if !line.is_empty() || !rendered.ends_with("\n\n") {
            rendered.push_str(line);
            rendered.push('\n');
        }
        rendered
    }))
}

fn render_journal(
    out: &mut String,
    journal: &atlas_app_model::JournalPresentationView,
    title: &str,
    width: TerminalLayout,
) -> Result<(), String> {
    let Some(pages) = known_value(&journal.pages) else {
        line(
            out,
            format!("Pages unavailable {}", unavailable(journal.pages.state)),
        );
        return Ok(());
    };
    if let ([entry], Some(inline)) = (pages.as_slice(), &journal.inline_page) {
        if inline.page.show_body_heading.value == Some(true) && entry.link.title != title {
            line(out, &entry.link.title);
        }
        if let Some(notice) = &inline.page.media_notice {
            line(out, notice);
        }
        for field in &inline.content {
            content_field(out, field, width, false)?;
        }
    } else if pages.is_empty() {
        line(out, "No pages.");
    } else {
        line(out, "Contents");
        let mut depths = Vec::with_capacity(pages.len());
        for entry in pages {
            let depth = entry.parent_index.map_or(0, |index| depths[index] + 1);
            depths.push(depth);
            line(out, format!("{}{}", "  ".repeat(depth), entry.link.title));
        }
    }
    Ok(())
}

pub(super) fn render_actor(
    out: &mut String,
    presentation: &atlas_app_model::RecordPresentationView,
    reading: &[EmbeddedReadingEntryView],
    width: TerminalLayout,
    detail: TerminalDetail,
) -> Result<(), String> {
    match &presentation.body {
        RecordBodyView::Creature(body) => {
            if presentation.identity.level_label.is_none() {
                number(out, "Level", &body.level, false, "");
            }
            actor::render(out, body, None, reading, width, detail)?;
        }
        RecordBodyView::Hazard(body) => {
            if presentation.identity.level_label.is_none() {
                number(out, "Level", &body.actor.level, false, "");
            }
            fact(out, "Hazard", &body.complex, |v| {
                if *v { "Complex" } else { "Simple" }.into()
            });
            line(out, "\nDetection");
            number(out, "Stealth", &body.stealth, true, "");
            optional_number(out, "Detection DC", &body.detection_dc, false, "");
            for field in presentation.content.iter().filter(|f| f.role == "stealth") {
                content_field(out, field, width, false)?;
            }
            for field in presentation.content.iter().filter(|f| f.role == "disable") {
                content_field(out, field, width, true)?;
            }
            actor::render(out, &body.actor, Some(body), reading, width, detail)?;
        }
        _ => {}
    }
    Ok(())
}

fn is_intro(field: &PreparedContentFieldView) -> bool {
    matches!(field.role.as_str(), "description" | "notes" | "biography")
}

pub(super) fn content_field(
    out: &mut String,
    field: &PreparedContentFieldView,
    width: TerminalLayout,
    heading: bool,
) -> Result<(), String> {
    let rendered = match &field.body {
        PreparedFieldBodyView::Html { html, .. } => render_html(html, width)?,
        PreparedFieldBodyView::Plain { text } => text.clone(),
        PreparedFieldBodyView::Bounded { reason } => reason.clone(),
        PreparedFieldBodyView::Unavailable {
            state: QueryFieldState::NotApplicable,
        } => return Ok(()),
        PreparedFieldBodyView::Unavailable { state } => unavailable(*state),
    };
    if rendered.trim().is_empty() {
        return Ok(());
    }
    line(out, "");
    if heading {
        let label = match field.role.as_str() {
            "description" => "Description",
            "prerequisite" => "Prerequisites",
            "disable" => "Disable",
            "routine" => "Routine",
            "reset" => "Reset",
            "stealth" => "Detection",
            "notes" => "Notes",
            "biography" => "Biography",
            "caption" => "Caption",
            "tableresult" => "Result",
            "text" => "Text",
            _ => &field.role,
        };
        line(out, label);
    }
    if let Some(header) = &field.routine_header {
        let traits = header
            .traits
            .iter()
            .map(|t| t.label.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        line(
            out,
            format!(
                "({}{})",
                header.actions,
                if traits.is_empty() {
                    String::new()
                } else {
                    format!("; {traits}")
                }
            ),
        );
    }
    line(out, rendered.trim_end());
    Ok(())
}

pub(super) fn selected_identity(out: &mut String, record: &RecordDetailView) {
    identity(out, &record.presentation.identity);
    if !record.selected.owners.is_empty() {
        line(
            out,
            format!(
                "From {} ({})",
                record.record.title, record.record.record_key
            ),
        );
    }
}

pub(super) fn identity(out: &mut String, identity: &RecordSummaryView) {
    line(
        out,
        format!(
            "{} — {}{}",
            identity.title,
            identity.kind_label,
            identity
                .level_label
                .as_ref()
                .map(|v| format!(" {v}"))
                .unwrap_or_default()
        ),
    );
    line(out, format!("Record: {}", identity.record_key));
    if let Some(rarity) = &identity.rarity {
        line(out, format!("Rarity: {}", rarity.label));
    }
    if !identity.traits.is_empty() {
        line(
            out,
            format!(
                "Traits: {}",
                identity
                    .traits
                    .iter()
                    .map(|v| v.label.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
    }
    if let Some(edition) = identity.edition {
        line(
            out,
            match edition {
                atlas_app_model::RecordEditionView::Legacy => "Legacy",
                atlas_app_model::RecordEditionView::Remaster => "Remaster",
            },
        );
    }
    if let Some(context) = identity
        .creature_display
        .as_ref()
        .and_then(|display| display.scenario_context.as_deref())
    {
        line(out, context);
    }
    if let Some(publication) = &identity.publication
        && !publication.trim().is_empty()
        && !identity.creature_display.as_ref().is_some_and(|display| {
            display.scenario_context.is_some()
                && display.uses.iter().any(|use_| &use_.label == publication)
        })
    {
        line(out, format!("Source: {publication}"));
    }
    if let Some(pack) = &identity.pack
        && !pack.trim().is_empty()
    {
        line(out, format!("Pack: {pack}"));
    }
}
fn line(out: &mut String, text: impl AsRef<str>) {
    out.push_str(text.as_ref());
    out.push('\n');
}
fn unavailable(state: QueryFieldState) -> String {
    format!("[{}]", state.as_str())
}
fn fact_string<T>(value: &FactView<T>, format: impl FnOnce(&T) -> String) -> String {
    match (value.state, &value.value) {
        (QueryFieldState::Value, Some(v)) => format(v),
        (state, _) => unavailable(state),
    }
}
fn known_value<T>(fact: &FactView<T>) -> Option<&T> {
    if fact.state == QueryFieldState::Value {
        fact.value.as_ref()
    } else {
        None
    }
}
fn fact<T>(out: &mut String, label: &str, value: &FactView<T>, format: impl FnOnce(&T) -> String) {
    if value.state == QueryFieldState::NotApplicable {
        return;
    }
    let text = fact_string(value, format);
    if value.state == QueryFieldState::Value && text.trim().is_empty() {
        return;
    }
    line(out, format!("{label}: {text}"));
}
trait TextValue {
    fn text_value(&self) -> &str;
}
impl TextValue for String {
    fn text_value(&self) -> &str {
        self
    }
}
impl TextValue for atlas_app_model::ReferenceValueView {
    fn text_value(&self) -> &str {
        &self.label
    }
}
fn text<T: TextValue>(out: &mut String, label: &str, value: &FactView<T>) {
    if known_value(value).is_some_and(|v| v.text_value().trim().is_empty()) {
        return;
    }
    fact(out, label, value, |value| value.text_value().to_owned());
}
fn required_text<T: TextValue>(out: &mut String, label: &str, value: &FactView<T>) {
    fact(out, label, value, |value| {
        if value.text_value().trim().is_empty() {
            "Empty".into()
        } else {
            value.text_value().to_owned()
        }
    });
}
fn optional_text<T: TextValue>(out: &mut String, label: &str, value: &FactView<T>) {
    if !matches!(
        value.state,
        QueryFieldState::Missing | QueryFieldState::NotApplicable
    ) {
        text(out, label, value);
    }
}
fn list_text<T: TextValue>(items: &[T]) -> String {
    if items.is_empty() {
        String::new()
    } else {
        items
            .iter()
            .map(TextValue::text_value)
            .collect::<Vec<_>>()
            .join(", ")
    }
}
fn number_text(value: &NumberFactView, signed: bool, unit: &str) -> String {
    match (value.state, &value.value) {
        (QueryFieldState::Value, Some(v)) => {
            let text = v.to_string();
            let sign = if signed && !text.starts_with('-') {
                "+"
            } else {
                ""
            };
            let mut text = format!("{sign}{text}{unit}");
            if let Some(adjustment) = &value.adjustment {
                let mut explanations = vec![format!("authored {}", adjustment.authored)];
                for modifier in &adjustment.applied {
                    explanations.push(format!("{} {:+}", modifier.label, modifier.value));
                }
                for modifier in &adjustment.suppressed {
                    explanations.push(format!(
                        "{} {:+} suppressed",
                        modifier.label, modifier.value
                    ));
                }
                for note in &adjustment.notes {
                    explanations.push(format!("{}: {}", note.label, note.reason));
                }
                text.push_str(&format!(" ({})", explanations.join("; ")));
            }
            text
        }
        (state, _) => unavailable(state),
    }
}
fn number(out: &mut String, label: &str, value: &NumberFactView, signed: bool, unit: &str) {
    if value.state == QueryFieldState::NotApplicable {
        return;
    }
    line(
        out,
        format!("{label}: {}", number_text(value, signed, unit)),
    );
}
fn optional_number(
    out: &mut String,
    label: &str,
    value: &NumberFactView,
    signed: bool,
    unit: &str,
) {
    if !matches!(
        value.state,
        QueryFieldState::Missing | QueryFieldState::NotApplicable
    ) {
        number(out, label, value, signed, unit);
    }
}
fn damage(out: &mut String, value: &FactView<Vec<DamageComponentView>>) {
    damage_components(out, value, false);
}
fn damage_changes(out: &mut String, value: &FactView<Vec<DamageComponentView>>) {
    damage_components(out, value, true);
}
fn damage_components(out: &mut String, value: &FactView<Vec<DamageComponentView>>, changes: bool) {
    if value.state == QueryFieldState::NotApplicable
        || (changes && value.state == QueryFieldState::Missing)
    {
        return;
    }
    if changes && value.state == QueryFieldState::Null {
        line(out, "Damage: cleared (null)");
        return;
    }
    if value.state != QueryFieldState::Value {
        line(out, format!("Damage: {}", unavailable(value.state)));
        return;
    }
    let Some(components) = &value.value else {
        line(out, "Damage: [value unavailable]");
        return;
    };
    if components.is_empty() {
        if changes {
            line(out, "Damage: Empty");
        }
        return;
    }
    for (index, component) in components.iter().enumerate() {
        let mut parts = Vec::new();
        for (label, state, value) in [
            (
                "formula",
                component.formula.state,
                component.formula.value.as_deref(),
            ),
            (
                "damage type",
                component.damage_type.state,
                component
                    .damage_type
                    .value
                    .as_ref()
                    .map(|value| value.label.as_str()),
            ),
        ] {
            if changes
                && matches!(
                    state,
                    QueryFieldState::Missing | QueryFieldState::NotApplicable
                )
            {
                continue;
            }
            if changes && state == QueryFieldState::Null {
                parts.push(format!("{label}: cleared (null)"));
            } else if state == QueryFieldState::Value {
                parts.push(value.map_or_else(
                    || unavailable(state),
                    |value| {
                        if value.trim().is_empty() {
                            format!("{label}: Empty")
                        } else {
                            value.to_owned()
                        }
                    },
                ));
            } else {
                parts.push(unavailable(state));
            }
        }
        for (label, value) in [
            ("kinds", &component.kinds),
            ("materials", &component.materials),
        ] {
            if value.state == QueryFieldState::NotApplicable
                || (changes && value.state == QueryFieldState::Missing)
            {
                continue;
            }
            if changes && value.state == QueryFieldState::Null {
                parts.push(format!("{label}: cleared (null)"));
                continue;
            }
            if !changes
                && known_value(value)
                    .is_some_and(|v| v.is_empty() || (label == "kinds" && v == &["damage"]))
            {
                continue;
            }
            parts.push(format!(
                "{label}: {}",
                fact_string(value, |v| {
                    if changes && v.is_empty() {
                        "Empty".into()
                    } else {
                        list_text(v)
                    }
                })
            ));
        }
        if !matches!(
            component.category.state,
            QueryFieldState::Missing | QueryFieldState::NotApplicable
        ) {
            if changes && component.category.state == QueryFieldState::Null {
                parts.push("category: cleared (null)".into());
            } else if component.category.state != QueryFieldState::Null
                && (changes
                    || !known_value(&component.category).is_some_and(|v| v.trim().is_empty()))
            {
                parts.push(format!(
                    "category: {}",
                    fact_string(&component.category, |v| if changes && v.trim().is_empty() {
                        "Empty".into()
                    } else {
                        v.clone()
                    })
                ));
            }
        }
        if component.apply_modifier.state != QueryFieldState::NotApplicable
            && !(changes && component.apply_modifier.state == QueryFieldState::Missing)
        {
            if changes && component.apply_modifier.state == QueryFieldState::Null {
                parts.push("apply modifier: cleared (null)".into());
            } else if changes || known_value(&component.apply_modifier) != Some(&false) {
                parts.push(format!(
                    "apply modifier: {}",
                    fact_string(&component.apply_modifier, |v| v.to_string())
                ));
            }
        }
        if parts.is_empty() {
            continue;
        }
        let label = if changes {
            "Damage component changes"
        } else if known_value(&component.kinds).is_some_and(|v| v == &["healing"]) {
            "Healing"
        } else if known_value(&component.kinds)
            .is_some_and(|v| v.contains(&"healing".into()) && v.contains(&"damage".into()))
        {
            "Damage/healing"
        } else {
            "Damage"
        };
        line(
            out,
            format!(
                "{label}{}: {}",
                if components.len() > 1 {
                    format!(" {}", index + 1)
                } else {
                    String::new()
                },
                parts.join("; ")
            ),
        );
    }
}

#[cfg(test)]
mod tests;

fn render_prerequisites(
    out: &mut String,
    fields: &[PreparedContentFieldView],
    width: TerminalLayout,
) -> Result<(), String> {
    let mut values = Vec::new();
    for field in fields.iter().filter(|f| f.role == "prerequisite") {
        let mut value = String::new();
        content_field(&mut value, field, width, false)?;
        if !value.trim().is_empty() {
            values.push(value.trim().to_owned());
        }
    }
    if !values.is_empty() {
        line(out, format!("Prerequisites: {}", values.join("; ")));
    }
    Ok(())
}
