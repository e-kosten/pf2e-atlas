//! Join the printed skills and Lore to a named prompt option. A table row
//! identifies the option, not its ordinal or its (possibly shared) skills.
use super::*;
use reviewed::evidence::{Review, Rule};
use scraper::{Html, Selector};
use std::collections::BTreeMap;

pub(super) struct Binding {
    pub(super) producer: usize,
    pub(super) target: String,
}

type Bundle = [Subject; 3];

pub(super) fn printed(text: &str, flag: &str) -> Option<BTreeMap<String, Option<Bundle>>> {
    let html = Html::parse_fragment(text);
    let tables = Selector::parse("table").ok()?;
    let mut tables = html.select(&tables);
    let table = tables.next()?;
    if tables.next().is_some() {
        return None;
    }
    let rows = Selector::parse("tr").ok()?;
    let cells = Selector::parse("th, td").ok()?;
    let mut rows = table.select(&rows).map(|row| {
        row.select(&cells)
            .map(|cell| cell.text().collect::<String>().trim().to_owned())
            .collect::<Vec<_>>()
    });
    let [name, skills, lore]: [String; 3] = rows.next()?.try_into().ok()?;
    if !name.eq_ignore_ascii_case(flag) || skills != "Skills" || lore != "Lore" {
        return None;
    }
    let mut bundles = BTreeMap::new();
    for cells in rows {
        let [name, skills, lore] = cells.as_slice() else {
            continue;
        };
        let Some((kind, name)) = name.split_once(' ') else {
            continue;
        };
        if !kind.eq_ignore_ascii_case(flag) {
            continue;
        }
        let bundle = (|| {
            let (a, b) = skills.split_once(" and ")?;
            let [a, b] = [named_skill(a)?, named_skill(b)?];
            let lore = subject(lore)?;
            (a != b && matches!(lore, Subject::Lore { .. })).then_some([a, b, lore])
        })();
        bundles
            .entry(name.to_ascii_lowercase())
            .and_modify(|b| *b = None)
            .or_insert(bundle);
    }
    Some(bundles)
}

fn identity<'a>(entry: &'a Entry, flag: &str) -> Option<&'a str> {
    let Value::Object(SourceValue::Object(object)) = entry.value.as_value()? else {
        return None;
    };
    let SourceValue::String(slug) = member(object, flag)? else {
        return None;
    };
    entry
        .label
        .as_value()?
        .rsplit('.')
        .next()?
        .eq_ignore_ascii_case(slug)
        .then_some(slug)
}

fn slot(context: &Context<'_>, flag: &str, row: &ProficiencyOutcome) -> Option<u8> {
    row.producer?;
    let index = row
        .field
        .strip_prefix("/system/rules/")?
        .parse::<usize>()
        .ok()?;
    let RuleSource::ActiveEffectLike(rule) = context.rules.get(index)?.as_ref()? else {
        return None;
    };
    let name = rule
        .path
        .as_value()?
        .strip_prefix(&format!(
            "system.skills.{{item|flags.system.rulesSelections.{flag}."
        ))?
        .strip_suffix("}.rank")?;
    match name {
        "skillOne" => Some(1),
        "skillTwo" => Some(2),
        _ => None,
    }
}

pub(super) fn bind(
    context: &Context<'_>,
    review: &Review,
    evidence: &mut SourceDecisions,
    limited: bool,
) -> Option<Binding> {
    let Rule::SkillLoreTable {
        flag, restriction, ..
    } = &review.rule
    else {
        return None;
    };
    let binding = if limited {
        None
    } else {
        checked(context, review, flag, restriction, evidence)
    };
    if binding.is_none() {
        // The automation is known to contradict the printed table. Do not
        // fall back to it when its witness is lost. A different declaration
        // for the same skill remains independent.
        evidence.grants.retain(|p| slot(context, flag, p).is_none());
    }
    binding
}

fn checked(
    context: &Context<'_>,
    review: &Review,
    flag: &str,
    restriction: &str,
    evidence: &mut SourceDecisions,
) -> Option<Binding> {
    let text = context.description()?;
    let target = format!("the two skills of your {flag}");
    let tail = reviewed::sentence(text, &review.clause)?;
    if text.matches(&review.clause).count() != 1
        || !tail.trim_start().starts_with(restriction)
        || text
            .matches(&format!(
                "You gain the trained proficiency rank in {target}."
            ))
            .count()
            != 1
    {
        return None;
    }
    let (producer, prompt) = context.prompt(context.rules.len(), flag)?;
    let Choices::Array(entries) = prompt.choices.as_value()? else {
        return None;
    };
    let table = printed(text, flag)?;
    let mut by_option = BTreeMap::<_, Vec<_>>::new();
    let mut indices = vec![];
    for (i, p) in evidence
        .grants
        .located()
        .filter(|(_, p)| p.producer == Some(producer))
    {
        if p.selection != Named
            || !matches!(p.subject, Subject::Skill { .. })
            || !replacements::ordinary(p)
            || p.eligibility.is_some()
        {
            return None;
        }
        by_option
            .entry(p.option?)
            .or_default()
            .push((slot(context, flag, p)?, p));
        indices.push(i);
    }
    let mut rows = vec![];
    for (option, mut pair) in by_option {
        let Some(id) = identity(entries.get(option)?, flag) else {
            continue;
        };
        if entries
            .iter()
            .filter(|e| identity(e, flag) == Some(id))
            .count()
            != 1
        {
            continue;
        }
        let Some(Some(bundle)) = table.get(id) else {
            continue;
        };
        pair.sort_by_key(|&(slot, _)| slot);
        let [(1, a), (2, b)] = pair.as_slice() else {
            continue;
        };
        // The checked printed row is authoritative. The pinned audit
        // separately compares the uncorrected automation to the table.
        for (source, subject) in [*a, *b, *a].into_iter().zip(bundle) {
            let mut row = source.clone();
            row.subject = subject.clone();
            if matches!(subject, Subject::Lore { .. }) {
                row.field = access::description().into();
                row.written = Some(review.clause.clone());
            }
            row.restrictions.push(restriction.to_owned());
            rows.push(row);
        }
    }
    evidence
        .grants
        .join(
            &format!("{}:table", access::description()),
            &indices,
            Picks::One,
            |_| rows,
        )
        .then_some(Binding { producer, target })
}
