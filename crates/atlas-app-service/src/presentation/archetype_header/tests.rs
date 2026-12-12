use super::{ARCHETYPES_JOURNAL, description};
use atlas_app_model::{PreparedFieldBodyView, RecordAddress, RecordSelection};
use atlas_domain::{OwnedContentIdentity, SourcePassageAddress};
use atlas_search::test_support::{open_source_fixture, record};
use serde_json::json;

#[test]
fn whole_dedication_promotes_only_the_verified_terminal_journal_occurrence() {
    let (_, journal) = ARCHETYPES_JOURNAL.split_once(':').unwrap();
    let page = "ArchetypePage001";
    let other = "ArchetypePage002";
    let wrong_journal = "WrongJournal0001";
    let uuid = |journal, page| {
        format!("Compendium.pf2e.journals.JournalEntry.{journal}.JournalEntryPage.{page}")
    };
    let earlier = format!("@UUID[{}]{{A separate rule}}", uuid(journal, other));
    let link = format!(
        "@UUID[{}]{{Original &amp; distinct label}}",
        uuid(journal, page)
    );
    let fragment = format!("@UUID[{}#section]{{A section}}", uuid(journal, page));
    let unresolved = format!(
        "@UUID[{}]{{Unavailable}}",
        uuid(journal, "MissingPage00001")
    );
    let wrong = format!("@UUID[{}]{{Other journal}}", uuid(wrong_journal, page));
    let root = format!("@UUID[Compendium.pf2e.journals.JournalEntry.{journal}]{{Journal}}");
    let cases = [
        (
            "dedication",
            format!("<p>See {earlier} for another rule.</p><p>{link}</p>"),
        ),
        ("dedication", format!("<p>{link} explains the rules.</p>")),
        ("dedication", format!("<p>{link}</p><p>Following text.</p>")),
        ("dedication", format!("<p>{earlier}</p><p>{link}</p>")),
        ("dedication", format!("<p>{unresolved}</p><p>{link}</p>")),
        ("dedication", format!("<p>{fragment}</p>")),
        ("dedication", format!("<p>{unresolved}</p>")),
        ("dedication", format!("<p>{wrong}</p>")),
        ("dedication", format!("<p>{root}</p>")),
        ("archetype", format!("<p>{link}</p>")),
        (
            "dedication",
            format!("<blockquote><p>{link}</p></blockquote>"),
        ),
    ];
    let make_journal = |id| {
        record(
            "journals",
            "JournalEntry",
            json!({
                "_id": id, "name":"Archetypes","pages":[
                    {"_id":page,"name":"Page title","type":"text","text":{"format":1,"content":"<p>Archetype overview.</p>"}},
                    {"_id":other,"name":"Another page","type":"text","text":{"format":1,"content":"<p>Other rules.</p>"}}
                ]
            }),
        )
    };
    let (retrieval, _artifact) = open_source_fixture(
        [make_journal(journal), make_journal(wrong_journal)]
            .into_iter()
            .chain(cases.iter().enumerate().map(|(i, (trait_key, body))| {
                record(
                    "feats-srd",
                    "Item",
                    json!({
                        "_id":format!("{i:016}"),"name":format!("Fixture {i}"),"type":"feat",
                        "system":{"category":"class","level":{"value":2},
                            "traits":{"value":[trait_key]},"description":{"value":body}}
                    }),
                )
            }))
            .collect(),
        false,
    )
    .unwrap();
    let selection = |i, fields| RecordSelection {
        address: RecordAddress {
            record_key: format!("feats-srd:{i:016}"),
            owners: vec![],
            source_fingerprint: None,
        },
        spell_rank: None,
        fields,
        passage: None,
    };
    let detail = |i, fields| {
        crate::records::read_record_detail(&retrieval, selection(i, fields), true)
            .unwrap()
            .1
    };

    let verified = detail(0, vec![]);
    let promoted = verified.presentation.archetype_link.as_ref().unwrap();
    assert_eq!(promoted.label, "Original & distinct label");
    assert_eq!(promoted.navigation.record_key, ARCHETYPES_JOURNAL);
    assert_eq!(promoted.navigation.owners[0].collection, "/pages");
    assert_eq!(
        promoted.navigation.owners[0].identity,
        OwnedContentIdentity::Stable(page.into())
    );
    let source = verified
        .presentation
        .content
        .iter()
        .find(|field| field.locator == promoted.source)
        .unwrap();
    let PreparedFieldBodyView::Html { html, .. } = &source.body else {
        panic!("Expected the authored HTML");
    };
    assert!(html.contains("Original &amp; distinct label"));
    assert!(html.contains("A separate rule"));
    assert!(verified.relationships.iter().any(|occurrence| {
        occurrence.source == promoted.source
            && occurrence.ordinal == promoted.ordinal
            && occurrence.destination.record_target() == Some(&promoted.navigation)
    }));

    for i in 1..cases.len() {
        assert!(
            detail(i, vec![]).presentation.archetype_link.is_none(),
            "Nonqualifying source fixture {i}"
        );
    }
    let focused = detail(0, vec![description().into()]);
    assert!(focused.presentation.archetype_link.is_none());
    assert_eq!(focused.presentation.content[0].body, source.body);

    let mut identity_passage = selection(0, vec![]);
    identity_passage.passage = Some(SourcePassageAddress::Identity {});
    let (_, focused) =
        crate::records::read_record_detail(&retrieval, identity_passage, true).unwrap();
    assert!(focused.presentation.archetype_link.is_none());
}
