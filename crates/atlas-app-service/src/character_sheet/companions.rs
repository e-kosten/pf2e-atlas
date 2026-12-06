use super::*;
use crate::pathbuilder_sheet::ImportedCompanion;

pub(super) enum Layout {
    Sheet,
    Report,
}

pub(super) fn rows(sheet: &PathbuilderSheet, layout: Layout) -> Vec<SheetRowView> {
    values(&sheet.pets)
        .filter_map(|companion| {
            let label = nonblank(&companion.name);
            let mut display = row(label.unwrap_or("Unnamed companion"), Vec::new());
            match layout {
                Layout::Sheet => prepare(companion, &mut display),
                Layout::Report => add_facts(
                    &mut display.facts,
                    [
                        ("Type", shown(&companion.kind)),
                        ("Animal", shown(&companion.animal)),
                        ("Mature", yes_no(&companion.mature)),
                        ("Incredible", yes_no(&companion.incredible)),
                        ("Incredible type", shown(&companion.incredible_type)),
                    ],
                ),
            }
            add_facts(
                &mut display.facts,
                [
                    ("Specializations", text_list(&companion.specializations)),
                    ("Armor", shown(&companion.armor)),
                ],
            );
            display.facts.retain(|fact| !fact.value.trim().is_empty());
            (label.is_some() || display.summary_value.is_some() || !display.facts.is_empty())
                .then_some(display)
        })
        .collect()
}

fn prepare(companion: &ImportedCompanion, display: &mut SheetRowView) {
    let kind = nonblank(&companion.kind).map(|kind| match kind.trim() {
        "Animal Companion" => "Animal companion",
        _ => kind.trim(),
    });
    let animal = nonblank(&companion.animal)
        .map(str::trim)
        .filter(|animal| !kind.is_some_and(|kind| animal.eq_ignore_ascii_case(kind)));
    let identity = [animal, kind].into_iter().flatten().collect::<Vec<_>>();
    if !identity.is_empty() {
        display.summary_value = Some(identity.join(" · "));
    }

    let mature = value(&companion.mature).copied();
    let incredible = value(&companion.incredible).copied();
    let variant = nonblank(&companion.incredible_type).map(str::trim);
    let advancement = [
        (mature == Some(true)).then(|| "Mature".into()),
        (incredible == Some(true)).then(|| {
            variant.map_or_else(
                || "Incredible".into(),
                |variant| format!("Incredible ({variant})"),
            )
        }),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    if !advancement.is_empty() {
        display.facts.push(role_fact(
            SheetFactRole::Primary,
            "Advancement",
            advancement.join(" · "),
        ));
    }

    add_facts(
        &mut display.facts,
        [
            ("Mature", (mature == Some(false)).then(|| "No".into())),
            (
                "Incredible",
                (incredible == Some(false)).then(|| "No".into()),
            ),
            (
                "Recorded variant",
                variant
                    .filter(|_| incredible != Some(true))
                    .map(str::to_owned),
            ),
        ],
    );
}

fn nonblank(field: &ImportedField<String>) -> Option<&str> {
    value(field)
        .map(String::as_str)
        .filter(|text| !text.trim().is_empty())
}
