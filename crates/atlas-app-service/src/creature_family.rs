use crate::{AppServiceResult, AtlasAppService, ReadExecutionContext};
use atlas_app_model::{
    CreatureDisplayView, CreatureFamilyGroupView, CreatureFamilyGroupingView,
    CreatureFamilyMemberView, CreatureFamilyView, CreatureScenarioUseView, NamedCreatureLinksView,
    VariantFamilyView,
};
use atlas_domain::SourceRecordSummary;
use atlas_search::{
    AtlasRetrievalService, CreatureDisplay, CreatureFamilyRecords, CreatureScenarioUse,
};
use std::collections::{BTreeMap, BTreeSet};

fn compact_pair_link_covers_family(
    explicit_peers: bool,
    declared_record_count: usize,
    members: &[CreatureFamilyMemberView],
    links: &NamedCreatureLinksView,
) -> bool {
    !explicit_peers
        && declared_record_count == 2
        && links.base.iter().chain(&links.named).any(|link| {
            members
                .iter()
                .flat_map(|member| &member.records)
                .any(|record| record.record_key == link.record_key)
        })
}

pub(crate) fn creature_display(
    record: &SourceRecordSummary,
    display: CreatureDisplay,
) -> Option<CreatureDisplayView> {
    if display.qualifier.is_none() && display.scenario_uses.is_empty() {
        return None;
    }
    let uses: Vec<_> = display
        .scenario_uses
        .iter()
        .map(|use_| CreatureScenarioUseView {
            id: use_.id.into(),
            label: scenario_use_label(use_, true)
                .or_else(|| record.publication_title.as_value().cloned())
                .unwrap_or_else(|| use_.publication.clone()),
        })
        .collect();
    let qualifiers = display
        .label
        .as_ref()
        .and(display.qualifier)
        .map(str::to_owned)
        .into_iter()
        .collect();
    Some(CreatureDisplayView {
        qualifiers,
        scenario_context: scenario_context(&display.scenario_uses, &uses),
        uses,
    })
}

fn party_levels_label(range: [u8; 2]) -> String {
    format!("Party levels {}", party_range_label(range))
}

fn party_range_label([low, high]: [u8; 2]) -> String {
    format!("{low}–{high}")
}

fn scenario_context(
    uses: &[CreatureScenarioUse],
    labels: &[CreatureScenarioUseView],
) -> Option<String> {
    if labels.is_empty() {
        return None;
    }
    if uses.len() > 1 && uses.iter().all(|use_| use_.party_levels.is_some()) {
        let ranges = uses.iter().filter_map(|use_| {
            let range = party_range_label(use_.party_levels?);
            Some(match scenario_use_label(use_, false) {
                Some(conditions) => format!("{range} ({conditions})"),
                None => range,
            })
        });
        return Some(format!(
            "Party levels {}",
            ranges.collect::<Vec<_>>().join(" · ")
        ));
    }
    Some(
        labels
            .iter()
            .map(|use_| use_.label.as_str())
            .collect::<Vec<_>>()
            .join(" · "),
    )
}

fn scenario_use_label(use_: &CreatureScenarioUse, include_range: bool) -> Option<String> {
    let mut labels = Vec::new();
    let range = use_.party_levels.filter(|_| include_range);
    if let Some(range) = range {
        let label = party_levels_label(range);
        labels.push(match use_.qualifier {
            Some(qualifier) => format!("{label} ({qualifier})"),
            None => label,
        });
    }
    if let Some(points) = use_.minimum_challenge_points {
        labels.push(format!("{points}+ Challenge Points"));
    }
    if range.is_none()
        && let Some(qualifier) = use_.qualifier
    {
        labels.push(qualifier.into());
    }
    (!labels.is_empty()).then(|| labels.join(" · "))
}

struct PartyLevelGrouping {
    view: CreatureFamilyGroupingView,
    complete_partition: bool,
}

fn party_level_grouping<'a>(
    records: impl IntoIterator<Item = (&'a str, Option<atlas_search::CreatureDisplay>)>,
) -> Option<PartyLevelGrouping> {
    let mut by_range = BTreeMap::<_, CreatureFamilyGroupView>::new();
    let mut general = Vec::new();
    let mut unavailable = Vec::new();
    let mut has_repeated_member = false;
    for (key, display) in records {
        if display
            .as_ref()
            .is_some_and(|display| display.scenario_uses_unavailable)
        {
            unavailable.push(key.into());
            continue;
        }
        let Some(display) = display.filter(|display| !display.scenario_uses.is_empty()) else {
            general.push(key.into());
            continue;
        };
        let mut ranges = BTreeMap::<_, Vec<String>>::new();
        for use_ in &display.scenario_uses {
            let labels = ranges.entry(use_.party_levels).or_default();
            let context = scenario_use_label(use_, false).map_or_else(
                || use_.publication.clone(),
                |label| format!("{} · {label}", use_.publication),
            );
            if !labels.contains(&context) {
                labels.push(context);
            }
        }
        has_repeated_member |= ranges.len() > 1;
        for (range, mut labels) in ranges {
            let group = by_range
                .entry(range)
                .or_insert_with(|| CreatureFamilyGroupView {
                    heading: range
                        .map_or_else(|| "Party range unspecified".into(), party_levels_label),
                    members: Vec::new(),
                    qualifiers: BTreeMap::new(),
                });
            group.members.push(key.into());
            if !labels.is_empty() {
                if let Some(qualifier) = display.qualifier {
                    labels.insert(0, qualifier.into());
                }
                group.qualifiers.insert(key.into(), labels);
            }
        }
    }
    let unspecified = by_range.remove(&None);
    if by_range.len() < 2 {
        return None;
    }
    let complete_partition = !has_repeated_member
        && general.is_empty()
        && unavailable.is_empty()
        && unspecified.is_none();
    // Each row already shows its party range in the flat list.
    if complete_partition && by_range.values().all(|group| group.members.len() == 1) {
        return None;
    }
    let general = (!general.is_empty()).then_some(CreatureFamilyGroupView {
        heading: "General stat blocks".into(),
        members: general,
        qualifiers: BTreeMap::new(),
    });
    let unavailable = (!unavailable.is_empty()).then_some(CreatureFamilyGroupView {
        heading: "Scenario context unavailable".into(),
        members: unavailable,
        qualifiers: BTreeMap::new(),
    });
    Some(PartyLevelGrouping {
        complete_partition,
        view: CreatureFamilyGroupingView {
            id: "scenario:party-levels".into(),
            label: "Party levels".into(),
            groups: general
                .into_iter()
                .chain(by_range.into_values())
                .chain(unspecified)
                .chain(unavailable)
                .collect(),
        },
    })
}

fn group_membership(grouping: &CreatureFamilyGroupingView) -> BTreeSet<BTreeSet<&str>> {
    grouping
        .groups
        .iter()
        .map(|group| group.members.iter().map(String::as_str).collect())
        .collect()
}

fn with_party_level_grouping(
    mut groupings: Vec<CreatureFamilyGroupingView>,
    party_levels: Option<PartyLevelGrouping>,
) -> Vec<CreatureFamilyGroupingView> {
    let Some(party_levels) = party_levels else {
        return groupings;
    };
    if !party_levels.complete_partition {
        groupings.push(party_levels.view);
        return groupings;
    }

    // Authored axes each partition the verified variants. Prefer the party
    // ranges when they provide the same groups, keeping the first matched slot.
    let party_membership = group_membership(&party_levels.view);
    let mut first_match = None;
    let mut groupings: Vec<_> = groupings
        .into_iter()
        .enumerate()
        .filter_map(|(index, grouping)| {
            if group_membership(&grouping) == party_membership {
                first_match.get_or_insert(index);
                None
            } else {
                Some(grouping)
            }
        })
        .collect();
    groupings.insert(first_match.unwrap_or(groupings.len()), party_levels.view);
    groupings
}

pub(crate) fn family_view(
    retrieval: &AtlasRetrievalService,
    family: CreatureFamilyRecords,
    named_links: Option<&NamedCreatureLinksView>,
) -> CreatureFamilyView {
    let mut scenario_displays = Vec::new();
    let members: Vec<_> = family
        .members
        .into_iter()
        .map(|member| {
            let records = member
                .records
                .into_iter()
                .map(|block| {
                    let mut record =
                        crate::projection::localized_summary_view(&block.summary, retrieval);
                    if let Some(qualifier) = block.qualifier
                        && record.title != qualifier
                        && !record.creature_display.as_ref().is_some_and(|display| {
                            display.qualifiers.iter().any(|value| value == &qualifier)
                        })
                    {
                        let display =
                            record
                                .creature_display
                                .get_or_insert_with(|| CreatureDisplayView {
                                    qualifiers: Vec::new(),
                                    uses: Vec::new(),
                                    scenario_context: None,
                                });
                        display.qualifiers.insert(0, qualifier);
                    }
                    if !family.explicit_peers && !member.named {
                        scenario_displays
                            .push(atlas_search::creature_display(&block.summary, || None));
                    }
                    record
                })
                .collect();
            CreatureFamilyMemberView {
                id: member.id,
                name: member.name,
                named: member.named,
                records,
            }
        })
        .collect();
    let show_reader_link = !named_links.is_some_and(|links| {
        compact_pair_link_covers_family(
            family.explicit_peers,
            family.declared_record_count,
            &members,
            links,
        )
    });
    let groupings = family
        .groupings
        .into_iter()
        .map(|grouping| CreatureFamilyGroupingView {
            id: grouping.id,
            label: grouping.label,
            groups: grouping
                .groups
                .into_iter()
                .map(|group| CreatureFamilyGroupView {
                    heading: group.heading,
                    members: group.members.iter().map(ToString::to_string).collect(),
                    qualifiers: BTreeMap::new(),
                })
                .collect(),
        })
        .collect();
    let groupings = with_party_level_grouping(
        groupings,
        party_level_grouping(
            members
                .iter()
                .filter(|member| !member.named)
                .flat_map(|member| &member.records)
                .map(|record| record.record_key.as_str())
                .zip(scenario_displays),
        ),
    );
    let version_context = family
        .version_slices
        .map(|context| VariantFamilyView::Concrete {
            slices: context
                .slices
                .into_iter()
                .map(crate::equipment_family::family_slice)
                .collect(),
            other_combinations: context
                .other_combinations
                .iter()
                .map(ToString::to_string)
                .collect(),
            general: None,
        });
    CreatureFamilyView {
        id: family.id.into(),
        name: family.name.into(),
        explicit_peers: family.explicit_peers,
        show_reader_link,
        members,
        selected_member_id: family.selected_member_id,
        groupings,
        all_variants_by_default: family.all_variants_by_default,
        version_context,
    }
}

impl AtlasAppService {
    pub fn creature_family(&self, id: String) -> AppServiceResult<Option<CreatureFamilyView>> {
        self.with_retrieval(&ReadExecutionContext::uncancellable(), move |retrieval| {
            Ok(retrieval
                .creature_family(&id)?
                .map(|family| family_view(retrieval, family, None)))
        })
    }
}

pub(crate) fn overrides(
    retrieval: &AtlasRetrievalService,
    record: &SourceRecordSummary,
    display: Option<&CreatureDisplayView>,
) -> AppServiceResult<Vec<atlas_app_model::CreatureOverrideView>> {
    use atlas_app_model::{CreatureOverrideView, EncounterParticipantVariantView as Variant};
    use atlas_search::CreatureAdjustment;

    let mut overrides = Vec::new();
    for use_ in display.into_iter().flat_map(|display| &display.uses) {
        for (adjustment, variant) in [
            (CreatureAdjustment::Weak, Variant::Weak),
            (CreatureAdjustment::Elite, Variant::Elite),
        ] {
            if let Some(target) =
                retrieval.creature_adjustment_override(record, adjustment, Some(&use_.id))?
            {
                overrides.push(CreatureOverrideView {
                    use_id: use_.id.clone(),
                    adjustment: variant,
                    record_key: target.to_string(),
                });
            }
        }
    }
    Ok(overrides)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_placement_uses_the_declared_family_size_and_verified_targets() {
        use serde_json::json;

        let members: Vec<CreatureFamilyMemberView> = serde_json::from_value(json!([
            {"id": "base", "name": "Base", "named": false, "records": [{
                "record_key": "bestiary:base", "title": "Base", "kind": "creature",
                "kind_label": "Creature", "traits": []
            }]},
            {"id": "named", "name": "Named", "named": true, "records": [{
                "record_key": "bestiary:named", "title": "Named", "kind": "creature",
                "kind_label": "Creature", "traits": []
            }]}
        ]))
        .unwrap();
        let links = |keys: &[&str]| NamedCreatureLinksView {
            base: None,
            named: keys
                .iter()
                .map(|key| atlas_app_model::RecordTitleLinkView {
                    record_key: (*key).into(),
                    title: (*key).into(),
                })
                .collect(),
        };
        let external_only = links(&["bestiary:external"]);
        assert!(!compact_pair_link_covers_family(
            false,
            2,
            &members,
            &external_only
        ));
        let mixed = links(&["bestiary:named", "bestiary:external"]);
        assert!(compact_pair_link_covers_family(false, 2, &members, &mixed));
        assert!(!compact_pair_link_covers_family(false, 3, &members, &mixed));
        assert!(!compact_pair_link_covers_family(true, 2, &members, &mixed));
    }

    #[test]
    fn scenario_context_labels_keep_each_qualifier_with_its_party_range() {
        let use_ = |party_levels, qualifier, minimum_challenge_points| CreatureScenarioUse {
            id: "use",
            publication: "Cavern".into(),
            party_levels,
            minimum_challenge_points,
            qualifier,
        };
        assert_eq!(
            scenario_use_label(&use_(Some([9, 10]), Some("Advanced"), None), true).as_deref(),
            Some("Party levels 9–10 (Advanced)"),
        );
        assert_eq!(
            scenario_use_label(&use_(Some([11, 12]), None, Some(28)), true).as_deref(),
            Some("Party levels 11–12 · 28+ Challenge Points"),
        );
        assert_eq!(scenario_use_label(&use_(None, None, None), true), None);
        let uses = [
            use_(Some([9, 10]), Some("Advanced"), None),
            use_(Some([11, 12]), None, Some(28)),
        ];
        let labels = uses.each_ref().map(|use_| CreatureScenarioUseView {
            id: use_.id.into(),
            label: scenario_use_label(use_, true).unwrap(),
        });
        assert_eq!(
            scenario_context(&uses, &labels).as_deref(),
            Some("Party levels 9–10 (Advanced) · 11–12 (28+ Challenge Points)"),
        );
    }

    #[test]
    fn party_level_grouping_omits_a_distinct_single_record_per_range() {
        let display = |party_levels| CreatureDisplay {
            label: None,
            qualifier: None,
            scenario_uses_unavailable: false,
            scenario_uses: vec![CreatureScenarioUse {
                id: "use",
                publication: "Mean Streets".into(),
                party_levels: Some(party_levels),
                minimum_challenge_points: None,
                qualifier: None,
            }],
        };
        assert!(
            party_level_grouping([
                ("lower", Some(display([7, 8]))),
                ("upper", Some(display([9, 10]))),
            ])
            .is_none()
        );
    }

    fn grouping(id: &str, groups: &[&[&str]]) -> CreatureFamilyGroupingView {
        CreatureFamilyGroupingView {
            id: id.into(),
            label: id.into(),
            groups: groups
                .iter()
                .map(|members| CreatureFamilyGroupView {
                    heading: members.join(", "),
                    members: members.iter().map(|member| (*member).into()).collect(),
                    qualifiers: BTreeMap::new(),
                })
                .collect(),
        }
    }

    fn scenario_display(range: Option<[u8; 2]>) -> CreatureDisplay {
        CreatureDisplay {
            label: None,
            qualifier: None,
            scenario_uses_unavailable: false,
            scenario_uses: vec![CreatureScenarioUse {
                id: "use",
                publication: "Adventure".into(),
                party_levels: range,
                minimum_challenge_points: None,
                qualifier: None,
            }],
        }
    }

    #[test]
    fn party_levels_replace_equivalent_axes_in_the_first_matching_slot() {
        let party_levels = party_level_grouping([
            ("lower-acid", Some(scenario_display(Some([1, 2])))),
            ("lower-reach", Some(scenario_display(Some([1, 2])))),
            ("upper-acid", Some(scenario_display(Some([3, 4])))),
            ("upper-reach", Some(scenario_display(Some([3, 4])))),
        ]);
        let form_members: &[&[&str]] = &[
            &["upper-reach", "upper-acid"],
            &["lower-reach", "lower-acid"],
        ];
        let views = with_party_level_grouping(
            vec![
                grouping("form", form_members),
                grouping(
                    "ability",
                    &[
                        &["lower-acid", "upper-acid"],
                        &["lower-reach", "upper-reach"],
                    ],
                ),
                grouping("duplicate-form", form_members),
            ],
            party_levels,
        );
        assert_eq!(
            views
                .iter()
                .map(|view| view.id.as_str())
                .collect::<Vec<_>>(),
            ["scenario:party-levels", "ability"],
        );
        assert_eq!(views[0].groups[0].heading, "Party levels 1–2");
        assert_eq!(views[0].groups[0].qualifiers["lower-acid"], ["Adventure"],);
    }

    #[test]
    fn party_levels_with_a_fallback_group_keep_the_authored_axis() {
        let mut unavailable = scenario_display(None);
        unavailable.scenario_uses.clear();
        unavailable.scenario_uses_unavailable = true;
        for fallback in [None, Some(unavailable), Some(scenario_display(None))] {
            let party_levels = party_level_grouping([
                ("lower", Some(scenario_display(Some([1, 2])))),
                ("upper", Some(scenario_display(Some([3, 4])))),
                ("fallback", fallback),
            ]);
            let views = with_party_level_grouping(
                vec![grouping("form", &[&["lower"], &["upper"], &["fallback"]])],
                party_levels,
            );
            assert_eq!(
                views
                    .iter()
                    .map(|view| view.id.as_str())
                    .collect::<Vec<_>>(),
                ["form", "scenario:party-levels"],
            );
        }
    }

    #[test]
    fn party_level_groups_repeat_actors_only_across_distinct_uses() {
        let use_ = |party_levels, minimum_challenge_points| CreatureScenarioUse {
            id: "use",
            publication: "Cavern".into(),
            party_levels,
            minimum_challenge_points,
            qualifier: None,
        };
        let group = party_level_grouping([
            (
                "multi",
                Some(CreatureDisplay {
                    label: Some("Eltha".into()),
                    qualifier: None,
                    scenario_uses_unavailable: false,
                    scenario_uses: vec![
                        use_(Some([11, 12]), Some(28)),
                        use_(Some([9, 10]), None),
                        use_(Some([11, 12]), Some(28)),
                        use_(Some([11, 12]), Some(30)),
                        use_(None, None),
                    ],
                }),
            ),
            ("general", None),
            (
                "unavailable",
                Some(CreatureDisplay {
                    label: None,
                    qualifier: None,
                    scenario_uses: vec![],
                    scenario_uses_unavailable: true,
                }),
            ),
        ])
        .unwrap();
        assert!(!group.complete_partition);
        let groups = group.view.groups;
        assert_eq!(
            groups
                .iter()
                .map(|group| group.heading.as_str())
                .collect::<Vec<_>>(),
            [
                "General stat blocks",
                "Party levels 9–10",
                "Party levels 11–12",
                "Party range unspecified",
                "Scenario context unavailable",
            ]
        );
        assert_eq!(groups[0].members, ["general"]);
        assert_eq!(groups[1].members, ["multi"]);
        assert_eq!(groups[2].members, ["multi"]);
        assert_eq!(
            groups[2].qualifiers["multi"],
            [
                "Cavern · 28+ Challenge Points",
                "Cavern · 30+ Challenge Points"
            ]
        );
        assert_eq!(groups[3].members, ["multi"]);
        assert_eq!(groups[4].members, ["unavailable"]);
    }
}
