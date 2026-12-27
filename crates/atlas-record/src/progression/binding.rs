//! Only prepared root fields can own a declaration. Match by text and
//! preserve the actual field address even when unrelated siblings move.
use super::*;
use crate::source_content::{ContentVisibilityRule, standalone_labeled_paragraph};
use mappings::{Clause, Example, Operand};
use std::sync::LazyLock;

pub(super) fn matches_example(record: &SourceBackedRecord, item: ItemSourceView<'_>) -> bool {
    // Each target has a single checked witness. Retain only its result in the index.
    static TARGETS: LazyLock<BTreeMap<&RecordKey, &Example>> = LazyLock::new(|| {
        prerequisite_mappings()
            .into_iter()
            .flat_map(|catalog| catalog.records.values())
            .flatten()
            .filter_map(|c| match c.require.as_ref()? {
                Operand::Examples { candidates } => Some(candidates),
                _ => None,
            })
            .flatten()
            .map(|e| (&e.target, e))
            .collect()
    });
    let Some(example) = TARGETS.get(record.key()) else {
        return false;
    };
    if item.heritage_ancestry_uuid().value()
        != Some(format!("Compendium.pf2e.ancestries.Item.{}", example.ancestry.id()).as_str())
    {
        return false;
    }
    let locator = SourceContentLocator {
        record: record.key().clone(),
        owners: Vec::new(),
        field: "/system/description/value".into(),
    };
    let Some(description) = record.content_selection_at(&locator) else {
        return false;
    };
    description.visibility.value() == Some(ContentVisibilityRule::All)
        && description.text.value().is_some_and(|markup| {
            standalone_labeled_paragraph(markup, &example.heading).as_deref()
                == Some(example.paragraph.as_str())
        })
}

pub(super) fn root(outcome: &SourceContentOutcome) -> Option<&PreparedSourceContent> {
    if outcome.role != SourceContentRole::Prerequisite || !outcome.locator().owners.is_empty() {
        return None;
    }
    match &outcome.status {
        SourceContentStatus::Prepared(p) => Some(p),
        _ => None,
    }
}

pub(super) fn verified(
    claim: &Clause,
    record: &SourceBackedRecord,
    content: &[SourceContentOutcome],
) -> bool {
    let fields = || {
        content.iter().filter_map(root).filter_map(|p| {
            let raw = record.authored_content_at(&p.locator).value()?;
            (!clause_text(p)?.trim().is_empty()).then_some((p.locator.field.as_str(), raw))
        })
    };
    if fields().filter(|(_, s)| *s == claim.clause).count() != 1 {
        return false;
    }
    if let Some(Operand::SameSkill { first_clause, .. }) = &claim.require {
        let mut hits = fields().filter(|(_, s)| s == first_clause);
        return matches!(
            hits.next(),
            Some(("/system/prerequisites/value/0/value", _))
        ) && hits.next().is_none();
    }
    true
}
