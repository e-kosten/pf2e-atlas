use super::*;

fn requirements(owner: &SourceBackedRecord, index: &ProgressionIndex) -> ProgressionRecord {
    progression(owner, index, &SourceReferenceIndex::default()).unwrap()
}

fn source_text(text: &str) -> PrerequisiteExpression {
    PrerequisiteExpression::Unresolved { text: text.into() }
}

#[test]
fn golem_grafter_keeps_both_actor_skills_in_one_alternative() {
    let ally = "an ally with expert proficiency in those skills willing to augment you";
    let owner = feat(
        "feats-srd",
        "MxNb97qr1yMhbjiP",
        "Golem Grafter Dedication",
        &[&format!("expert in Arcana and Crafting, or {ally}")],
    );
    let result = requirements(&owner, &ProgressionIndex::new().unwrap());
    let skills = ["Arcana", "Crafting"]
        .into_iter()
        .map(|name| PrerequisiteExpression::Proficiency {
            subject: ProficiencySubject::Skill { name: name.into() },
            minimum: ProficiencyRank::Expert,
        })
        .collect();
    assert_eq!(
        result.requirements[0].expression,
        PrerequisiteExpression::AnyOf {
            children: vec![
                PrerequisiteExpression::AllOf { children: skills },
                source_text(ally),
            ],
        }
    );
    assert!(result.record_targets().is_empty());
}

#[test]
fn tattooed_historian_keeps_its_shared_training_threshold_and_other_clause() {
    let owner = feat(
        "feats-srd",
        "oKjyD46NmkKx1OvO",
        "Tattooed Historian Dedication",
        &[
            "Constitution +1",
            "trained in Belkzen Lore, Orc Lore, Orc Pantheon Lore, or (at the GM's discretion) a related Lore skill",
        ],
    );
    let result = requirements(&owner, &ProgressionIndex::new().unwrap());
    assert!(matches!(
        result.requirements[0].expression,
        PrerequisiteExpression::AttributeMinimum { minimum: 1, .. }
    ));
    let PrerequisiteExpression::AnyOf { children } = &result.requirements[1].expression else {
        panic!("the qualifying Lore skills must be alternatives");
    };
    assert_eq!(children.len(), 4);
    for (branch, name) in children
        .iter()
        .zip(["Belkzen Lore", "Orc Lore", "Orc Pantheon Lore"])
    {
        assert_eq!(
            branch,
            &PrerequisiteExpression::Proficiency {
                subject: ProficiencySubject::Lore { name: name.into() },
                minimum: ProficiencyRank::Trained,
            },
        );
    }
    assert_eq!(
        children[3],
        source_text("trained in (at the GM's discretion) a related Lore skill")
    );
}

#[test]
fn taste_blood_links_admitted_lineage_and_keeps_the_vampire_condition() {
    let target = feat("feats-srd", "keMP6xVg4fMloczj", "Cel Rau", &[]);
    let decoy = feat("feats-srd", "UnrelatedFeat001", "Straveika", &[]);
    let written = "Cel Rau, Straveika, Svetocher, or another lineage from a vampire with the Drink Blood ability";
    let owner = feat("feats-srd", "WWSwcvIjGUQOKKuD", "Taste Blood", &[written]);
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&target, "cel-rau.json");
    index.insert(&decoy, "decoy.json");
    let replayed = requirements(&owner, &index);
    index.exclude_name("feats-srd", "Cel Rau");
    let prepared = requirements(&owner, &index);
    assert_eq!(prepared.requirements, replayed.requirements);
    let PrerequisiteExpression::AnyOf { children } = &prepared.requirements[0].expression else {
        panic!("the lineage alternatives must stay open");
    };
    assert_eq!(
        children[0].linked_record(),
        Some((target.key(), Some(TextRange { start: 0, end: 7 })))
    );
    assert_eq!(children[1], source_text("Straveika"));
    assert_eq!(children[2], source_text("Svetocher"));
    assert_eq!(
        children[3],
        source_text("another lineage from a vampire with the Drink Blood ability")
    );
    assert_eq!(prepared.record_targets().len(), 1);
    let edited = written.replace(", or another lineage", ", and another lineage");
    let changed = feat("feats-srd", "WWSwcvIjGUQOKKuD", "Taste Blood", &[&edited]);
    let result = requirements(&changed, &index);
    assert_eq!(result.requirements[0].expression, source_text(&edited));
    assert!(result.record_targets().is_empty());
}

#[test]
fn avowed_insight_requires_current_yaksha_edicts_and_leaves_the_authored_route_open() {
    let written =
        "Yaksha heritage with an edict that requires you to confront a certain type of creature";
    let owner = feat(
        "feats-srd",
        "G0Iw8ltK3Dfav8B8",
        "Avowed Insight",
        &[written],
    );
    let make_heritage = |id, name, edict| {
        record(
            "heritages",
            json!({
                "_id": id,
                "name": name,
                "type": "heritage",
                "system": {
                    "ancestry": {"name": "Yaksha", "slug": "yaksha",
                        "uuid": "Compendium.pf2e.ancestries.Item.k3zyr6du4gV0Ftuh"},
                    "description": {"value": edict}
                }
            }),
        )
    };
    let fey_edict = "<p><strong>Additional Edict</strong> confront cruel fey you encounter (as long as you have a reasonable chance of success)</p>";
    let fey = make_heritage("AWLcCe69nzxZzWQc", "Deny the Firstborn Pursuit", fey_edict);
    let decoy = make_heritage("UnrelatedFeat001", "Deny the Firstborn Pursuit", fey_edict);
    let revised = make_heritage(
        "AWLcCe69nzxZzWQc",
        "Deny the Firstborn Pursuit",
        "<p>Others confront cruel fey</p><p><strong>Additional Edict</strong> shelter lost travelers</p>",
    );
    let conflicting_markup =
        format!("{fey_edict}<p><strong>Additional Edict</strong> shelter lost travelers</p>");
    let conflicting = make_heritage(
        "AWLcCe69nzxZzWQc",
        "Deny the Firstborn Pursuit",
        &conflicting_markup,
    );
    let traitor = make_heritage(
        "YoDvQ5fvpbgcoG3V",
        "Deny the Traitor's Rebirth",
        "<p><strong>Additional Edict</strong> confront rakshasas and asuras you come across (as long as you have a reasonable chance of success); in the unlikely event you find a benevolent rakshasa or asura, you don't have to confront them</p>",
    );
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&decoy, "decoy.json");
    index.insert(&revised, "firstborn.json");
    assert_eq!(
        requirements(&owner, &index).requirements[0].expression,
        source_text(written)
    );
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&conflicting, "firstborn.json");
    assert_eq!(
        requirements(&owner, &index).requirements[0].expression,
        source_text(written)
    );
    index.insert(&traitor, "traitor.json");
    let one_route = requirements(&owner, &index);
    let PrerequisiteExpression::AnyOf { children } = &one_route.requirements[0].expression else {
        panic!("Traitor's Rebirth is still a verified option");
    };
    assert_eq!(children.len(), 2);
    assert_eq!(children[0].linked_record(), Some((traitor.key(), None)));
    assert_eq!(children[1], source_text(written));
    let mut index = ProgressionIndex::new().unwrap();
    index.insert(&fey, "firstborn.json");
    index.insert(&traitor, "traitor.json");
    let both_routes = requirements(&owner, &index);
    let PrerequisiteExpression::AnyOf { children } = &both_routes.requirements[0].expression else {
        panic!("both current confrontation edicts are verified options");
    };
    assert_eq!(children.len(), 3);
    assert_eq!(children[0].linked_record(), Some((fey.key(), None)));
    assert_eq!(children[1].linked_record(), Some((traitor.key(), None)));
    assert_eq!(children[2], source_text(written));
}
