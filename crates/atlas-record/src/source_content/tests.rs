use atlas_domain::{OwnedContentIdentity, OwnedContentLocator};
use std::collections::BTreeMap;

use atlas_domain::{PackName, RecordId, RecordKey};

use super::*;

fn locator() -> SourceContentLocator {
    SourceContentLocator {
        record: RecordKey::new(
            PackName::new("spells-srd").unwrap(),
            RecordId::new("abcdefghijklmnop").unwrap(),
        ),
        owners: Vec::new(),
        field: "/system/description/value".into(),
    }
}

#[test]
fn reference_labels_retain_source_intent_and_nearest_structural_block() {
    let content = prepare(
        "<div><p>@UUID[one] <strong>@UUID[two]{Effect}</strong></p><p>@UUID[three]</p><ul><li>@UUID[four]</li><li>@UUID[five]</li></ul><h2>@UUID[six]{Air Elemental}</h2><a data-uuid='seven'>immune</a></div>",
    );
    let labels: Vec<_> = content.references.iter().map(|r| &r.label).collect();
    assert!(!labels[0].explicit);
    assert!(
        labels[1].explicit,
        "Even a label equal to Effect remains explicit"
    );
    assert_eq!(
        labels[0].block, labels[1].block,
        "Inline formatting does not split a block"
    );
    assert_ne!(labels[1].block, labels[2].block);
    assert_ne!(labels[3].block, labels[4].block);
    assert!(labels[5].explicit);
    assert!(
        labels[6].explicit,
        "Authored HTML anchor children are explicit"
    );
    assert_eq!(
        labels[6].block, "/0",
        "Nested blocks restore their outer context"
    );
}

fn audience() -> ContentAudience {
    ContentAudience {
        include_gm: true,
        include_owner: true,
        implicit_check_dc: ContentVisibilityRule::All,
    }
}

fn prepare(markup: &str) -> PreparedSourceContent {
    let content = prepare_source_content(
        locator(),
        markup,
        audience(),
        ContentVisibilityRule::All,
        None,
        None,
        &crate::source_content::FormulaContext::default(),
    )
    .unwrap();
    validate_prepared_reference_bindings(
        &content.html,
        &content.locator,
        &content.authored_markup_sha256,
        &content.references,
    )
    .unwrap();
    content
}

#[test]
fn journal_tag_lists_retain_rarity_and_trait_presentation_without_marking_prose() {
    let page = SourceContentLocator {
        owners: vec![OwnedContentLocator {
            collection: "/pages".into(),
            identity: OwnedContentIdentity::Stable("abcdef0123456789".into()),
        }],
        field: "/text/content".into(),
        ..locator()
    };
    let source = concat!(
        "<ul class='tags paizo-style'><li class='tag rarity uncommon'>Uncommon</li></ul>",
        "<h2>Change of Face</h2><ul class='paizo-style tags'>",
        "<li class='tag traits'><p>archetype</p></li><li class='tag traits'>skill</li><li><p></p></li></ul>",
        "<ul data-atlas-rule-tags><li data-atlas-rarity='rare'>A bullet</li></ul>",
        "<ul class='tags paizo-style'><li class='tag traits'>mixed</li><li>ordinary</li></ul>",
    );
    let content = prepare_source_content(
        page,
        source,
        audience(),
        ContentVisibilityRule::All,
        None,
        None,
        &FormulaContext::default(),
    )
    .unwrap();
    assert_eq!(content.html.matches("data-atlas-rule-tags").count(), 2);
    assert!(content.html.contains("data-atlas-rarity=\"uncommon\""));
    assert!(content.html.contains("<li><p>archetype</p></li>"));
    assert_eq!(content.html.matches("data-atlas-tag-spacer").count(), 1);
    assert!(content.html.contains("<ul><li>A bullet</li></ul>"));
    assert!(
        content
            .html
            .contains("<ul><li>mixed</li><li>ordinary</li></ul>")
    );
    assert_eq!(content.text, prepare(source).text);
}

#[test]
fn unavailable_reference_labels_preserve_authored_names_and_diagnostic_identity() {
    let target = "Compendium.pf2e.bestiary-family-ability-glossary.Item.(Harrowkin) Harrowkin Suit";
    let named = prepare(&format!("@UUID[{target}]"));
    assert!(named.html.contains(">(Harrowkin) Harrowkin Suit</span>"));
    assert!(!named.html.contains(">Compendium."));
    assert_eq!(named.references[0].authored_target, target);
    assert_eq!(
        named.references[0].resolution,
        ContentReferenceResolution::Unresolved
    );
    let opaque = prepare("@UUID[Compendium.pf2e.spells-srd.Item.abcdefghijklmnop]");
    assert!(opaque.html.contains(">Reference unavailable</span>"));
    let explicit = prepare("@UUID[missing]{Authored label}");
    assert!(explicit.html.contains(">Authored label</span>"));
    let single = prepare("@UUID[Compendium.pf2e.conditionitems.Item.Invisible]");
    assert!(single.html.contains(">Invisible</span>"));
    assert_eq!(
        single.references[0].resolution,
        ContentReferenceResolution::Unresolved
    );
}

#[test]
fn intact_prepared_text_requires_readable_words_but_no_link() {
    let explicit = prepare("@UUID[missing]{Authored label}");
    assert_eq!(
        explicit.references[0].resolution,
        ContentReferenceResolution::Unresolved
    );
    assert!(is_intact_prepared_text(&explicit.text));
    for raw in [
        "<img src='systems/pf2e/missing.webp'>",
        "a member of <img src='systems/pf2e/missing.webp' alt='Order'>",
        "use <span class='action-glyph'>unknown</span>",
    ] {
        let prepared = prepare(raw);
        assert!(!prepared.text.is_empty());
        assert!(!is_intact_prepared_text(&prepared.text), "{raw}");
    }
    assert!(is_intact_prepared_text(
        &prepare("use <span class='action-glyph'>R</span>").text
    ));
    let missing = prepare("a member of @UUID[Compendium.pf2e.feats-srd.Item.abcdefghijklmnop]");
    assert!(missing.text.contains("Reference unavailable"));
    for text in [
        missing.text.as_str(),
        " ",
        "@UUID[missing]",
        "one @Check[skill",
        "[[/r 1d6]]",
    ] {
        assert!(!is_intact_prepared_text(text), "{text}");
    }
}

#[test]
fn reference_bindings_check_all_visible_facts_without_inventing_hidden_markers() {
    let content=prepare_source_content(locator(),"<p data-visibility='gm'>@UUID[secret]</p><p>@UUID[public]{Public} <a href='javascript:alert(1)'>Blocked</a> <a href='https://example.com'>External</a></p>",ContentAudience {include_gm:false,include_owner:false,implicit_check_dc:ContentVisibilityRule::None},ContentVisibilityRule::All,None,None,
&crate::source_content::FormulaContext::default(),).unwrap();
    assert!(!content.references[0].visible);
    assert!(content.references[1].visible);
    let check = |html: &str,
                 loc: &SourceContentLocator,
                 hash: &str,
                 refs: &[ContentReferenceOccurrence]| {
        validate_prepared_reference_bindings(html, loc, hash, refs)
    };
    assert!(
        check(
            &content.html,
            &content.locator,
            &content.authored_markup_sha256,
            &content.references
        )
        .is_ok()
    );
    let visible = content
        .references
        .iter()
        .filter(|r| r.visible)
        .cloned()
        .collect::<Vec<_>>();
    assert!(
        check(
            &content.html,
            &content.locator,
            &content.authored_markup_sha256,
            &visible
        )
        .is_ok()
    );
    assert!(
        check(
            &content.html,
            &content.locator,
            &content.authored_markup_sha256,
            &visible[1..]
        )
        .is_err()
    );
    let mut changed_locator = content.locator.clone();
    changed_locator.field = "/other".into();
    assert!(
        check(
            &content.html,
            &changed_locator,
            &content.authored_markup_sha256,
            &visible
        )
        .is_err()
    );
    changed_locator = content.locator.clone();
    changed_locator.owners.push(OwnedContentLocator {
        collection: "/items".into(),
        identity: OwnedContentIdentity::SnapshotLocal { index: 0 },
    });
    assert!(
        check(
            &content.html,
            &changed_locator,
            &content.authored_markup_sha256,
            &visible
        )
        .is_err()
    );
    assert!(check(&content.html, &content.locator, &"0".repeat(64), &visible).is_err());
    for mutate in 0..11 {
        let mut refs = visible.clone();
        match mutate {
            0 => refs[0].ordinal += 100,
            1 => refs[0].path.push_str("/other"),
            2 => refs[0].authored_target.push_str("other"),
            3 => refs[0].kind = ContentReferenceKind::Compendium,
            4 => refs[0].resolution = ContentReferenceResolution::Blocked,
            5 => refs[0].audiences.push("gm".into()),
            6 => refs[0].visible = false,
            7 => refs[0].label.explicit = !refs[0].label.explicit,
            8 => refs[0].label.block.push_str("/other"),
            9 => refs[0].label.target_name = Some("Different title".into()),
            _ => refs[0].label.item_family = Some("effect".into()),
        }
        assert!(
            check(
                &content.html,
                &content.locator,
                &content.authored_markup_sha256,
                &refs
            )
            .is_err(),
            "mutation {mutate}"
        );
    }
    let mut duplicated = visible.clone();
    duplicated.push(visible[0].clone());
    assert!(
        check(
            &content.html,
            &content.locator,
            &content.authored_markup_sha256,
            &duplicated
        )
        .is_err()
    );
    assert!(
        check(
            &format!("{}{}", content.html, content.html),
            &content.locator,
            &content.authored_markup_sha256,
            &visible
        )
        .is_err()
    );
}

#[test]
fn present_reference_hrefs_must_match_sidecar_destinations() {
    let content = prepare("<p>@UUID[unresolved] <a href='https://example.com'>External</a></p>");
    let check = |html: &str| {
        validate_prepared_reference_bindings(
            html,
            &content.locator,
            &content.authored_markup_sha256,
            &content.references,
        )
    };
    let changed = content
        .html
        .replace("https://example.com", "https://different.example");
    assert_ne!(changed, content.html);
    assert!(check(&changed).is_err());
    let added = content.html.replace(
        "data-atlas-reference=\"0\"",
        "href=\"https://example.com\" data-atlas-reference=\"0\"",
    );
    assert_ne!(added, content.html);
    assert!(check(&added).is_err());
    let inert = content.html.replace("href=\"https://example.com\"", "");
    assert!(check(&inert).is_ok());
}

struct Context(BTreeMap<String, String>);
impl LocalizationResolver for Context {
    fn localized_value(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }
}
impl ContentReferenceResolver for Context {
    fn resolve_reference(
        &self,
        _source: &SourceContentLocator,
        _kind: &crate::source_content::ContentReferenceKind,
        target: &str,
    ) -> Option<ResolvedContentReference> {
        (target == "Compendium.pf2e.spells-srd.Item.abcdefghijklmnop").then(|| {
            ResolvedContentReference {
                target: ContentReferenceTarget::Record {
                    key: locator().record,
                },
                display_name: Some("Heal".into()),
                item_family: Some("spell".into()),
            }
        })
    }
}

#[test]
fn preserves_html_unicode_and_mechanics_without_a_persisted_tree() {
    let markup = "<h2>Élan — 力</h2><p>↔ @Check[type:reflex|basic|dc:21] @Template[type:cone|distance:30|width:5] @Damage[2d6[fire]] [[/r 1d20+4]]</p>";
    let content = prepare(markup);
    assert!(content.html.contains("<h2>Élan — 力</h2>"));
    assert!(content.text.contains("DC 21 basic Reflex save"));
    assert!(content.text.contains("30-foot cone (5 feet wide)"));
    assert!(content.text.contains("2d6 fire"));
    assert!(content.text.contains("1d20+4"));
    assert_eq!(content.interactions.len(), 4);
    assert_eq!(content.locator, locator());
    let ContentInteractionKind::Check { statistic, options } = &content.interactions[0].kind else {
        panic!("check expected");
    };
    assert_eq!(statistic.as_deref(), Some("reflex"));
    assert!(options.contains_key("basic"));
    assert!(!options.contains_key("reflex"));
    let value = serde_json::to_value(&content).unwrap();
    assert!(value.get("nodes").is_none());
    assert!(value.get("document").is_none());
    assert_eq!(
        serde_json::from_value::<PreparedSourceContent>(value).unwrap(),
        content
    );
}

#[test]
fn labels_remain_authored_while_mechanics_are_available_to_controls() {
    let content = prepare("@Check[fortitude|dc:21]{Resist the poison} @Damage[2d6[fire]]{Burn}");
    assert_eq!(content.text, "Resist the poison Burn");
    assert_eq!(content.interactions.len(), 2);
    assert!(matches!(&content.interactions[0].kind,
        ContentInteractionKind::Check { options, .. } if options["dc"] == "21"));
}

#[test]
fn localization_uses_the_localized_body_and_retains_ignored_label_references() {
    let context = Context(BTreeMap::from([
        (
            "Outer".into(),
            "<p>@Localize[Inner] @UUID[Compendium.pf2e.spells-srd.Item.abcdefghijklmnop]</p>"
                .into(),
        ),
        ("Inner".into(), "Heals you.".into()),
    ]));
    let content = prepare_source_content(
        locator(),
        "@Localize[Outer]{@UUID[ignored]{Label}}",
        audience(),
        ContentVisibilityRule::All,
        Some(&context),
        Some(&context),
        &crate::source_content::FormulaContext::default(),
    )
    .unwrap();
    assert_eq!(content.text, "Heals you. Heal");
    assert_eq!(content.references.len(), 2);
    assert!(!content.references[0].visible);
    assert_eq!(content.references[0].authored_target, "ignored");
    assert!(content.references[1].visible);
    assert!(matches!(
        content.references[1].resolution,
        ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { .. })
    ));
    assert!(
        content
            .diagnostics
            .iter()
            .any(|issue| issue.code == ContentDiagnosticCode::IgnoredLocalizationLabel)
    );
    assert!(!content.html.contains("/record/"));
}

#[test]
fn missing_recursive_localization_remains_literal_and_diagnosed() {
    let context = Context(BTreeMap::from([("Loop".into(), "@Localize[Loop]".into())]));
    let content = prepare_source_content(
        locator(),
        "@Localize[Loop] @Localize[Missing]",
        audience(),
        ContentVisibilityRule::All,
        Some(&context),
        None,
        &crate::source_content::FormulaContext::default(),
    )
    .unwrap();
    assert_eq!(content.text, "@Localize[Loop] @Localize[Missing]");
    assert_eq!(
        content
            .diagnostics
            .iter()
            .filter(|issue| issue.code == ContentDiagnosticCode::UnresolvedLocalization)
            .count(),
        2
    );
}

#[test]
fn occurrences_are_complete_before_visibility_and_interactions_are_projected() {
    let markup = "<p>@UUID[public]{Public}</p><p data-visibility='gm'>@UUID[secret]{Secret} @Check[reflex|dc:99]</p><p data-visibility='owner'>@UUID[owner]</p><p data-visibility='none'>@UUID[never]</p><p>@Check[fortitude|dc:20|showDC:gm]</p>";
    let public = ContentAudience {
        include_gm: false,
        include_owner: false,
        implicit_check_dc: ContentVisibilityRule::None,
    };
    let content = prepare_source_content(
        locator(),
        markup,
        public,
        ContentVisibilityRule::All,
        None,
        None,
        &crate::source_content::FormulaContext::default(),
    )
    .unwrap();
    assert_eq!(content.references.len(), 4);
    assert_eq!(
        content
            .references
            .iter()
            .filter(|reference| reference.visible)
            .count(),
        1
    );
    assert!(!content.html.contains("Secret"));
    assert!(!content.text.contains("20"));
    assert!(!content.text.contains("99"));
    assert_eq!(content.interactions.len(), 1);
    assert!(
        matches!(&content.interactions[0].kind, ContentInteractionKind::Check { options, .. } if !options.contains_key("dc"))
    );
    let inspection = prepare_source_content(
        locator(),
        markup,
        audience(),
        ContentVisibilityRule::All,
        None,
        None,
        &crate::source_content::FormulaContext::default(),
    )
    .unwrap();
    assert_eq!(
        inspection
            .references
            .iter()
            .filter(|reference| reference.visible)
            .count(),
        3
    );
    assert_eq!(
        inspection
            .references
            .iter()
            .map(|r| (&r.path, &r.authored_target))
            .collect::<Vec<_>>(),
        content
            .references
            .iter()
            .map(|r| (&r.path, &r.authored_target))
            .collect::<Vec<_>>()
    );
    assert!(!inspection.text.contains("never"));
}

#[test]
fn sanitizer_and_facts_agree_on_blocked_links_and_ignore_forged_markers() {
    let content = prepare(
        "<p data-atlas-interaction='999' onclick='evil()'>safe <a href='java&#x73;cript:evil()'>bad</a> <a href='https://example.com'>okay</a></p><script>evil()</script>",
    );
    assert!(!content.html.contains("onclick"));
    assert!(!content.html.contains("javascript"));
    assert!(!content.html.contains("999"));
    assert!(!content.html.contains("<script"));
    assert_eq!(content.references.len(), 2);
    assert_eq!(
        content.references[0].resolution,
        ContentReferenceResolution::Blocked
    );
    assert!(matches!(
        content.references[1].resolution,
        ContentReferenceResolution::UnverifiedUrl { .. }
    ));
    assert!(!content.text.contains("evil()"));
}

#[test]
fn references_in_nested_labels_keep_separate_identity_without_nested_anchors() {
    let content =
        prepare("@UUID[outer]{Use @UUID[inner]{Inner}} @Embed[target inline hr=false]{Target}");
    assert_eq!(content.references.len(), 3);
    assert_eq!(content.references[0].ordinal, 0);
    assert_eq!(content.references[1].ordinal, 1);
    assert!(content.references[1].path.ends_with("/label/1"));
    assert!(
        matches!(&content.references[2].kind, ContentReferenceKind::Embed { options } if options["inline"] == "true" && options["hr"] == "false")
    );
    assert!(
        content
            .diagnostics
            .iter()
            .any(|issue| issue.code == ContentDiagnosticCode::EmbedNotExpanded)
    );
    assert!(content.html.contains("data-atlas-reference=\"1\""));
}

#[test]
fn legacy_action_font_letters_use_the_same_accessible_glyphs_as_numeric_actions() {
    let content = prepare(
        "<span class='action-glyph'>A</span> <span class='pf2-icon'>D</span> <span class='action-glyph'>T</span> <span class='action-glyph'>unknown</span>",
    );
    for (glyph, label) in [
        ("one_action", "one action"),
        ("two_actions", "two actions"),
        ("three_actions", "three actions"),
    ] {
        assert!(
            content
                .html
                .contains(&format!("data-atlas-action-glyph=\"{glyph}\""))
        );
        assert!(content.text.contains(label));
    }
    assert!(content.text.contains("[action glyph: unknown]"));
    assert_eq!(
        content
            .diagnostics
            .iter()
            .filter(|d| d.code == ContentDiagnosticCode::UnknownActionGlyph)
            .count(),
        1
    );
}

#[test]
fn lowercase_free_and_reaction_font_letters_have_the_same_accessible_output() {
    // PF2e 8.6.1's pinned Pathfinder action font maps each pair to the same glyph.
    for class in ["action-glyph", "pf2-icon"] {
        for (lower, upper, glyph, label) in [
            ("f", "F", "free_action", "free action"),
            ("r", "R", "reaction", "reaction"),
        ] {
            let lower = prepare(&format!("<span class='{class}'> {lower} </span>"));
            let upper = prepare(&format!("<span class='{class}'>{upper}</span>"));
            assert_eq!(lower.html, upper.html);
            assert_eq!(lower.text, label);
            assert!(
                lower
                    .html
                    .contains(&format!("data-atlas-action-glyph=\"{glyph}\""))
            );
            assert!(lower.diagnostics.is_empty());
        }
    }
}

#[test]
fn unknown_and_dynamic_content_survives_without_runtime_evaluation() {
    let content = prepare(
        "@Mystery[odd]{Label} @Damage[(@actor.level+2)d6[fire]] @Check[type:reflex|dc:resolve(@actor.level)] <span class='action-glyph'>unknown</span> @Template[cone|distance:resolve(@actor.level)] <span class='pf2-icon'>R</span>",
    );
    assert!(content.text.contains("@Mystery[odd]{Label}"));
    assert!(content.text.contains("the creature’s level"));
    assert!(
        matches!(&content.interactions[0].kind,ContentInteractionKind::Damage{formula,..} if formula=="(@actor.level+2)d6[fire]")
    );
    assert!(content.text.contains("resolve(@actor.level)"));
    assert!(content.text.contains("[action glyph: unknown]"));
    assert!(content.text.contains("reaction"));
    for code in [
        ContentDiagnosticCode::UnknownMacro,
        ContentDiagnosticCode::RuntimeContextRequired,
        ContentDiagnosticCode::UnknownActionGlyph,
        ContentDiagnosticCode::InvalidTemplate,
    ] {
        assert!(
            content.diagnostics.iter().any(|issue| issue.code == code),
            "{code:?}"
        );
    }
}

#[test]
fn stable_locator_is_independent_of_display_output_and_snapshot_local_identity_is_explicit() {
    let mut owned = locator();
    owned.owners.push(OwnedContentLocator {
        collection: "/items".into(),
        identity: OwnedContentIdentity::Stable("abcdefghijklmnop".into()),
    });
    let first = prepare_source_content(
        owned.clone(),
        "<p>Old name</p>",
        audience(),
        ContentVisibilityRule::All,
        None,
        None,
        &crate::source_content::FormulaContext::default(),
    )
    .unwrap();
    let second = prepare_source_content(
        owned.clone(),
        "<p>New name</p>",
        audience(),
        ContentVisibilityRule::All,
        None,
        None,
        &crate::source_content::FormulaContext::default(),
    )
    .unwrap();
    assert_eq!(first.locator, second.locator);
    assert_ne!(first.text, second.text);
    owned.owners[0].identity = OwnedContentIdentity::SnapshotLocal { index: 0 };
    assert_ne!(owned, first.locator);
}

#[test]
fn typed_partial_source_and_owned_item_are_callable_without_ingest() {
    use atlas_foundry_model::{
        ActorSourcePF2e, ItemSourcePF2e, SourceContext, SourcePresence, admit_actor_source_pf2e,
    };
    let raw = br#"{"_id":"abcdefghijklmnop","name":"Fixture","type":"npc","system":{"details":{"level":{"value":"broken"}}},"items":[{"_id":"ponmlkjihgfedcba","name":"Owned spell","type":"spell","system":{"description":{"value":"<p>@Check[type:reflex|basic|dc:21]</p>"}}}]}"#;
    let admission =
        admit_actor_source_pf2e(SourceContext::new("test", "fixture", "$"), raw).unwrap();
    assert!(!admission.diagnostics.is_empty());
    let ActorSourcePF2e::NPCSource(actor) = admission.model.unwrap() else {
        panic!("NPC");
    };
    let system = actor.system.as_value().unwrap();
    assert!(matches!(
        system
            .details
            .as_value()
            .unwrap()
            .level
            .as_value()
            .unwrap()
            .value,
        SourcePresence::Invalid { .. }
    ));
    let items = actor.items.as_value().unwrap();
    let ItemSourcePF2e::SpellSource(spell) = &items[0] else {
        panic!("Spell");
    };
    let markup = spell
        .system
        .as_value()
        .unwrap()
        .description
        .as_value()
        .unwrap()
        .value
        .as_value()
        .unwrap();
    let mut owned = locator();
    owned.owners.push(OwnedContentLocator {
        collection: "/items".into(),
        identity: OwnedContentIdentity::Stable(spell._id.as_value().unwrap().clone()),
    });
    let content = prepare_source_content(
        owned,
        markup,
        audience(),
        ContentVisibilityRule::All,
        None,
        None,
        &crate::source_content::FormulaContext::default(),
    )
    .unwrap();
    assert_eq!(content.text, "DC 21 basic Reflex save");
    assert_eq!(content.interactions.len(), 1);
}

#[test]
fn meaningful_captions_and_list_words_survive_undecorated_projection() {
    let content = prepare(
        "<h2>Costs</h2><ol start='4'><li>First</li><li value='7'>Next</li><li>Last</li></ol><table><caption>Targets @Damage[1d6[fire]]</caption><tr><th colspan='2'>Type</th></tr><tr><td rowspan='2'>Creature</td><td>Two</td></tr><tr><td>Three</td></tr></table>",
    );
    for text in [
        "Costs",
        "First",
        "Next",
        "Last",
        "Targets 1d6 fire",
        "Creature",
        "Two",
        "Three",
    ] {
        assert!(
            content.text.contains(text),
            "{text:?} absent from {:?}",
            content.text
        );
    }
    for html in [
        "<caption>",
        "start=\"4\"",
        "value=\"7\"",
        "colspan=\"2\"",
        "rowspan=\"2\"",
    ] {
        assert!(content.html.contains(html), "{html:?}");
    }
    assert_eq!(content.interactions.len(), 1);
}

#[test]
fn typed_damage_suffixes_do_not_consume_the_inline_roll_terminator() {
    let content = prepare("[[/r 2d6[fire]]]{Flames} @Damage[formula:3d6[cold]|name:Frost]");
    assert_eq!(content.text, "Flames 3d6 cold");
    assert!(
        matches!(&content.interactions[0].kind, ContentInteractionKind::Command { arguments, .. } if arguments == "2d6[fire]")
    );
    assert!(
        matches!(&content.interactions[1].kind, ContentInteractionKind::Damage { formula, options } if formula == "3d6[cold]" && options["name"] == "Frost")
    );
}

#[test]
fn unusual_glyph_contents_do_not_drop_nested_reference_or_interaction_markers() {
    let content = prepare(
        "<span class='action-glyph'>@UUID[target]{Label} @Damage[1d6[fire]] <a href='https://example.com'>Source</a></span>",
    );
    assert_eq!(content.text, "Label 1d6 fire Source");
    assert!(content.html.contains("data-atlas-reference=\"0\""));
    assert!(content.html.contains("data-atlas-reference=\"1\""));
    assert!(content.html.contains("data-atlas-interaction=\"0\""));
}

#[test]
fn prepared_action_glyphs_keep_readable_words_and_cannot_be_spoofed() {
    let content = prepare(
        "<pf2-action glyph='1'></pf2-action> <span class='action-glyph'>2</span> <span class='pf2-icon'>3</span> <span class='pf2-icon'>R</span> <span class='pf2-icon'>F</span> <span data-atlas-action-glyph='reaction'>spoof</span>",
    );
    assert_eq!(
        content.interpretation_version,
        CONTENT_INTERPRETATION_VERSION
    );
    assert_eq!(
        content.text,
        "one action two actions three actions reaction free action spoof"
    );
    for glyph in [
        "one_action",
        "two_actions",
        "three_actions",
        "reaction",
        "free_action",
    ] {
        assert!(
            content
                .html
                .contains(&format!("data-atlas-action-glyph=\"{glyph}\""))
        );
    }
    assert_eq!(content.html.matches("data-atlas-action-glyph=").count(), 5);
    assert!(content.html.ends_with("<span>spoof</span>"));
    let variable =
        prepare("<pf2-action glyph='1/2'></pf2-action> <span class='pf2-icon'>3,3</span>");
    assert_eq!(variable.text, "one or two actions two rounds");
    assert!(!variable.html.contains("data-atlas-action-glyph"));
}

#[test]
fn malformed_enrichments_remain_literal_and_are_reported() {
    let content = prepare("<p>Before @Check[will|dc:21 and [[/r 2d6[fire] after</p>");
    assert!(content.text.contains("@Check[will|dc:21"));
    assert!(content.text.contains("[[/r 2d6[fire]"));
    assert!(content.interactions.is_empty());
    assert!(
        content
            .diagnostics
            .iter()
            .any(|issue| issue.code == ContentDiagnosticCode::MalformedSyntax)
    );
}

#[test]
fn unsupported_macro_meaning_is_not_invented_and_label_references_remain_evidence() {
    let content = prepare("@Action[R]{@UUID[target]{Trigger}} @Trait[fire]");
    assert_eq!(content.references.len(), 1);
    assert!(!content.references[0].visible);
    assert!(content.text.contains("@Action[R]{@UUID[target]{Trigger}}"));
    assert!(content.text.contains("@Trait[fire]"));
    assert_eq!(
        content
            .diagnostics
            .iter()
            .filter(|issue| issue.code == ContentDiagnosticCode::UnknownMacro)
            .count(),
        2
    );
}

#[test]
fn trait_definitions_share_localization_sanitization_and_explicit_reference_evidence() {
    struct Terms;
    impl LocalizationResolver for Terms {
        fn localized_value(&self, key: &str) -> Option<&str> {
            (key == "definition").then_some("<strong>Localized definition</strong> @UUID[Compendium.pf2e.spells-srd.Item.abc]{Spell}")
        }
    }
    let resolve = |_: &ContentReferenceKind, _: &str| {
        Some(ResolvedContentReference {
            target: ContentReferenceTarget::Record {
                key: "spells-srd:abc".parse().unwrap(),
            },
            display_name: Some("Spell".into()),
            item_family: Some("spell".into()),
        })
    };
    let markup = "<p>@Localize[definition]</p><script>bad()</script><a href='javascript:bad()'>unsafe</a><p data-visibility='gm'>secret</p>";
    let audience = ContentAudience {
        include_gm: false,
        include_owner: false,
        implicit_check_dc: ContentVisibilityRule::All,
    };
    let prepared = prepare_reference_definition(
        atlas_domain::TraitKey::new("agile").unwrap().into(),
        markup,
        audience,
        Some(&Terms),
        Some(&resolve),
    )
    .unwrap();
    assert!(
        prepared
            .html
            .contains("<strong>Localized definition</strong>")
    );
    assert!(!prepared.html.contains("javascript:"));
    assert!(!prepared.html.contains("<script"));
    assert!(!prepared.text.contains("secret"));
    assert!(!prepared.text.contains("bad()"));
    assert!(prepared.references.iter().any(|reference| matches!(
        reference.resolution,
        ContentReferenceResolution::Resolved(ContentReferenceTarget::Record { .. })
    )));
    let variant = prepare_reference_definition(
        atlas_domain::TraitKey::new("other").unwrap().into(),
        markup,
        audience,
        Some(&Terms),
        Some(&resolve),
    )
    .unwrap();
    assert_ne!(
        prepared.html, variant.html,
        "reference markers bind to exact trait identity"
    );
    assert_eq!(prepared.text, variant.text);
}

#[test]
fn trait_reference_markers_validate_only_against_exact_trait_identity() {
    let key = "trait:throneglass"
        .parse::<atlas_domain::DefinitionKey>()
        .unwrap();
    let prepared = prepare_reference_definition(
        key.clone(),
        "@UUID[Compendium.pf2e.conditionitems.Item.e1XGnhKNSQIm5IXg]{Stupefied}",
        audience(),
        None,
        None,
    )
    .unwrap();
    validate_prepared_markers(&prepared.html, &prepared.interactions).unwrap();
    validate_prepared_definition_reference_bindings(
        &prepared.html,
        &key,
        &prepared.authored_markup_sha256,
        &prepared.references,
    )
    .unwrap();
    assert!(
        validate_prepared_definition_reference_bindings(
            &prepared.html,
            &"trait:agile".parse().unwrap(),
            &prepared.authored_markup_sha256,
            &prepared.references
        )
        .is_err()
    );
}

#[test]
fn literal_damage_reading_keeps_authored_evidence_and_custom_labels() {
    let content = prepare(
        "<p>@Damage[1[fire]]; @Damage[(4d8+10)[bludgeoning]]; @Damage[2d6[cold],1d6[persistent,fire]]; @Damage[3d6[fire]]{Flames}</p>",
    );
    assert!(content.text.contains("1 fire"));
    assert!(content.text.contains("4d8+10 bludgeoning"));
    assert!(content.text.contains("2d6 cold + 1d6 persistent fire"));
    assert!(content.text.ends_with("Flames"));
    assert!(
        matches!(&content.interactions[1].kind, ContentInteractionKind::Damage { formula, .. } if formula == "(4d8+10)[bludgeoning]")
    );
    let contextual = prepare("@Damage[(2d6+@actor.level)[fire]]");
    assert!(contextual.text.contains("the creature’s level"));
    assert!(
        matches!(&contextual.interactions[0].kind,ContentInteractionKind::Damage{formula,..} if formula=="(2d6+@actor.level)[fire]")
    );
    assert!(
        contextual
            .diagnostics
            .iter()
            .any(|d| d.code == ContentDiagnosticCode::RuntimeContextRequired)
    );
}

#[test]
fn literal_damage_respects_an_authored_noun_and_short_label() {
    let content = prepare(
        "<p>Deals @Damage[(4d8+10)[bludgeoning]] damage, and @Damage[1[fire]] damage.</p><p>@Damage[2d6[fire]|shortLabel] fire damage.</p>",
    );
    assert!(
        content
            .text
            .contains("Deals 4d8+10 bludgeoning damage, and 1 fire damage.")
    );
    assert!(content.text.contains("2d6 fire damage."));
    assert!(!content.text.contains("damage damage"));
    assert_eq!(
        prepare("@Damage[1[fire]] damageable").text,
        "1 fire damageable"
    );
}

#[test]
fn literal_damage_marks_the_formula_boundary_without_accepting_authored_markers() {
    let content = prepare("@Damage[(4d8+10)[bludgeoning]] damage");
    assert!(
        content
            .html
            .contains("data-atlas-roll-formula=\"\">4d8+10</span> bludgeoning")
    );
    assert_eq!(content.text, "4d8+10 bludgeoning damage");
    let labeled = prepare("@Damage[4d8[bludgeoning]]{Impact}");
    assert!(!labeled.html.contains("data-atlas-roll-formula"));
    assert_eq!(labeled.text, "Impact");
    let spoofed = prepare("<span data-atlas-roll-formula=''>Fake</span>");
    assert!(!spoofed.html.contains("data-atlas-roll-formula"));
}

#[test]
fn action_commands_use_registry_labels_glyphs_variants_and_checked_references() {
    struct English;
    impl LocalizationResolver for English {
        fn localized_value(&self, key: &str) -> Option<&str> {
            match key {
                "PF2E.Actions.Seek.Title" => Some("Seek"),
                "PF2E.Actions.AdministerFirstAid.Title" => Some("Administer First Aid"),
                "PF2E.Actions.AdministerFirstAid.StopBleeding.Title" => Some("Stop Bleeding"),
                _ => None,
            }
        }
    }
    struct References;
    impl ContentReferenceResolver for References {
        fn resolve_reference(
            &self,
            _: &SourceContentLocator,
            _kind: &crate::source_content::ContentReferenceKind,
            target: &str,
        ) -> Option<ResolvedContentReference> {
            (target == "Compendium.pf2e.actionspf2e.Item.Seek").then(|| ResolvedContentReference {
                target: ContentReferenceTarget::Record {
                    key: "actionspf2e:BlAOM2X92SI6HMtJ".parse().unwrap(),
                },
                display_name: Some("Seek".into()),
                item_family: Some("action".into()),
            })
        }
    }
    let content = prepare_source_content(locator(),
        "<p>uses [[/act seek]]; [[/act seek dc=20]]{Perception}; [[/act administer-first-aid variant=stop-bleeding]]; [[/act seek variant=made-up]]; [[/act unknown]]. [[/br 1d4 #rounds]] [[/r @actor.level+1d6]]</p>",
        audience(), ContentVisibilityRule::All, Some(&English), Some(&References),
&crate::source_content::FormulaContext::default(),).unwrap();
    let html = scraper::Html::parse_fragment(&content.html);
    let selector = scraper::Selector::parse("[data-atlas-reference]").unwrap();
    let references: Vec<_> = html.select(&selector).collect();
    assert_eq!(references.len(), 3);
    for (reference, expected) in references.iter().zip(["Seek", "Perception"]) {
        assert_eq!(reference.text().collect::<String>(), expected);
        let glyph = reference
            .next_siblings()
            .find_map(scraper::ElementRef::wrap)
            .unwrap();
        assert_eq!(
            glyph.value().attr("data-atlas-action-glyph"),
            Some("one_action")
        );
    }
    assert!(content.text.contains("Seek one action"));
    assert!(content.text.contains("Perception one action (DC 20)"));
    assert!(
        content
            .text
            .contains("Administer First Aid - Stop Bleeding two actions")
    );
    assert!(content.text.contains("/act seek variant=made-up"));
    assert!(content.text.contains("/act unknown"));
    assert!(content.text.contains("1d4 rounds"));
    assert!(content.text.contains("the creature’s level + 1d6"));
    assert!(matches!(
        content.references[0].resolution,
        ContentReferenceResolution::Resolved(_)
    ));
    assert!(matches!(
        content.references[2].resolution,
        ContentReferenceResolution::Unresolved
    ));
    assert_eq!(
        content.references[0].kind,
        ContentReferenceKind::Action {
            slug: "seek".into()
        }
    );
    assert!(
        matches!(&content.interactions[2].kind, ContentInteractionKind::Command { command, arguments, options } if command=="act" && arguments=="administer-first-aid variant=stop-bleeding" && options["variant"]=="stop-bleeding")
    );
    validate_prepared_reference_bindings(
        &content.html,
        &content.locator,
        &content.authored_markup_sha256,
        &content.references,
    )
    .unwrap();
}

#[test]
fn literal_roll_labels_keep_authored_text_and_mark_only_an_exact_formula_prefix() {
    let content = prepare(
        "<p>[[/r 1d4 #rounds]]{1d4 rounds}; [[/gmr 1d4]]{Recharge}; [[/br 1d4]]{1d40 rounds}</p>",
    );
    assert_eq!(content.text, "1d4 rounds; Recharge; 1d40 rounds");
    assert_eq!(content.html.matches("data-atlas-roll-formula").count(), 1);
    assert!(
        content
            .html
            .contains("data-atlas-roll-formula=\"\">1d4</span> rounds")
    );
    assert_eq!(content.interactions.len(), 3);
}

#[test]
fn checks_read_as_complete_sentences_with_choices_and_defenses() {
    for (markup, expected) in [
        (
            "Affected creatures attempt a @Check[reflex|dc:28|basic] save.",
            "Affected creatures attempt a DC 28 basic Reflex save.",
        ),
        (
            "Attempt a @Check[morale|defense:morale|roller:self] check against a target army.",
            "Attempt a Morale check vs Morale DC against a target army.",
        ),
        ("@Check[flat|dc:5|showDC:all].", "DC 5 flat check."),
        (
            "@Check[will|dc:20] saving throw.",
            "DC 20 Will saving throw.",
        ),
        (
            "@Check[religion,society|dc:28]",
            "DC 28 Religion check or DC 28 Society check",
        ),
        (
            "@Check[acrobatics|against:ac] check",
            "Acrobatics check vs AC",
        ),
        (
            "@Check[reflex|against:class-spell|basic] save",
            "basic Reflex save vs class or spell DC",
        ),
        (
            "@Check[athletics|dc:20|adjustment:2]",
            "DC 22 Athletics check",
        ),
        (
            "@Check[arcana,nature|dc:20|adjustment:2,-2]",
            "DC 22 Arcana check or DC 18 Nature check",
        ),
        (
            "@Check[perception|dc:20|traits:secret]",
            "DC 20 secret Perception check",
        ),
        (
            "a secret @Check[flat|dc:6|traits:secret]",
            "a secret DC 6 flat check",
        ),
        (
            "@Check[flat|dc:resolve(5+@item.badge.value)]",
            "flat check with a DC equal to 5 + the effect’s counter value",
        ),
        (
            "@Check[crafting|dc:@self.level|adjustment:2] check",
            "Crafting check against a level-based DC + 2",
        ),
        (
            "@Check[fortitude|dc:21]{Resist the poison} check",
            "Resist the poison check",
        ),
    ] {
        let content = prepare(markup);
        assert_eq!(content.text, expected, "{markup}");
        assert_eq!(content.interactions.len(), 1);
    }
}

#[test]
fn area_text_preserves_shapes_widths_labels_and_runtime_fallbacks() {
    for (markup, expected) in [
        ("@Template[cone|distance:30]", "30-foot cone"),
        (
            "a 10-foot-wide, @Template[line|distance:60|width:10]",
            "a 10-foot-wide, 60-foot line",
        ),
        (
            "a 5-foot-wide @Template[line|distance:60|width:10]",
            "a 5-foot-wide 60-foot line (10 feet wide)",
        ),
        ("@Template[type:burst|distance:10]", "10-foot burst"),
        (
            "@Template[line|distance:120|width:10]",
            "120-foot line (10 feet wide)",
        ),
        (
            "@Template[line|distance:30|width:1]",
            "30-foot line (1 foot wide)",
        ),
        (
            "@Template[line|distance:120|width:10]{10 feet wide and 120 feet long}",
            "10 feet wide and 120 feet long",
        ),
        ("@Template[cube|distance:20]", "20-foot cube"),
        ("@Template[cylinder|distance:10]", "10-foot cylinder"),
        ("@Template[square|distance:10]", "10-foot square"),
        ("@Template[emanation|distance:20]", "20-foot emanation"),
        (
            "@Template[cone|distance:resolve(@actor.level)]",
            "[template: cone; distance=resolve(@actor.level)]",
        ),
    ] {
        let content = prepare(markup);
        assert_eq!(content.text, expected, "{markup}");
        assert_eq!(content.interactions.len(), 1);
    }
}

#[test]
fn inline_damage_labels_follow_foundry_while_retaining_roll_annotations() {
    for (formula, expected) in [
        ("2d4[healing]", "2d4"),
        ("2d4[untyped]", "2d4"),
        ("2d4[fire]", "2d4 fire"),
        ("2d4[vitality,healing]", "2d4 vitality"),
        ("2d4[void,damage,healing]", "2d4 void"),
        ("2d4[fire,persistent]", "2d4 persistent fire"),
        ("2d4[bleed]", "2d4 bleed"),
        ("2d4[bleed,persistent]", "2d4 bleed"),
        ("2d4[piercing,precision]", "2d4 piercing"),
        ("2d4[slashing,silver]", "2d4 slashing"),
        ("2d4[fire,splash]", "2d4 fire"),
        ("2d4[healing],1d6[fire]", "2d4 + 1d6 fire"),
    ] {
        let content = prepare(&format!("@Damage[{formula}]"));
        assert_eq!(content.text, expected, "{formula}");
        let ContentInteractionKind::Damage {
            formula: retained, ..
        } = &content.interactions[0].kind
        else {
            panic!("damage interaction")
        };
        assert_eq!(retained, formula);
        let updated = render_contextual_interactions(
            &content.html,
            &content.interactions,
            &FormulaContext::default(),
            None,
        );
        assert_eq!(prepared_plain_text(&updated).unwrap(), expected);
    }
    assert_eq!(prepare("area @Damage[2d4[healing]] HP").text, "area 2d4 HP");
    assert_eq!(prepare("@Damage[2d4[fire]|shortLabel]").text, "2d4");
    let short = prepare("@Damage[2d4[fire]|shortLabel]{Flames}");
    assert_eq!(short.text, "2d4");
    assert_eq!(
        prepared_plain_text(&render_contextual_interactions(
            &short.html,
            &short.interactions,
            &FormulaContext::default(),
            None,
        ))
        .unwrap(),
        "2d4",
    );
    assert_eq!(prepare("@Damage[2d4[healing]]{Mending}").text, "Mending");
    assert_eq!(
        literal_damage("2d4[healing]").unwrap()[0].kind,
        LiteralDamageKind::Healing
    );
    assert_eq!(literal_damage("2d4[healing]").unwrap()[0].label, "healing");
}

#[test]
fn prepared_record_validation_checks_safety_before_reference_bindings() {
    let prepared = prepare(
        "<p><a href='https://example.com'>External</a> @Check[fortitude|dc:21]</p>\
         <p data-visibility='none'>@UUID[secret]{Secret}</p>",
    );
    assert!(!prepared.interactions.is_empty());
    assert!(
        prepared
            .references
            .iter()
            .any(|reference| reference.visible)
    );
    assert!(
        prepared
            .references
            .iter()
            .any(|reference| !reference.visible)
    );
    validate_prepared_record_content(&prepared).unwrap();

    let mut changed = prepared.clone();
    changed.references.clear();
    assert_eq!(
        validate_prepared_record_content(&changed).unwrap_err().0,
        "reference marker has no visible sidecar occurrence"
    );
    changed.html.push_str("<script>alert(1)</script>");
    assert_eq!(
        validate_prepared_record_content(&changed).unwrap_err().0,
        "prepared HTML violates the sanitizer policy"
    );

    let mut changed = prepared.clone();
    changed.html.push_str(&prepared.html);
    assert_eq!(
        validate_prepared_record_content(&changed).unwrap_err().0,
        "reference ordinal is duplicated"
    );

    let mut changed = prepared.clone();
    changed.html = changed
        .html
        .replace("https://example.com", "https://example.org");
    assert_eq!(
        validate_prepared_record_content(&changed).unwrap_err().0,
        "reference href disagrees with sidecar destination"
    );

    let mut changed = prepared;
    changed.authored_markup_sha256 = "0".repeat(64);
    assert_eq!(
        validate_prepared_record_content(&changed).unwrap_err().0,
        "reference marker and visible sidecar binding disagree"
    );
}
