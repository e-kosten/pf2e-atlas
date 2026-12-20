use crate::test_support::open_reader;
use std::collections::BTreeMap;

/// Compare the paged reader to one ordered scan. Group the rows here without
/// the reader's neighbor CTE so an early LIMIT or lost witness is observable.
#[test]
#[ignore = "requires a prepared private index via ATLAS_AUDIT_INDEX"]
fn reverse_pages_resolve_every_witness_in_provider_order() {
    let path = std::env::var("ATLAS_AUDIT_INDEX").unwrap();
    let reader = open_reader(path).unwrap();
    let db = reader.native().unwrap();
    let mut inventory = BTreeMap::<String, Vec<_>>::new();
    let mut scan=db.prepare(
        "SELECT o.target_subject,r.key,o.ordinal,o.timing,o.earliest_level,
                min(o.selection='open' AND o.rank IS NOT NULL) OVER (PARTITION BY o.target_subject,r.key) AS broad
           FROM progression_outcomes o
           JOIN records r ON r.record_id=o.owner_record_id
           LEFT JOIN progression_edges a ON a.kind='award' AND a.owner_record_id=o.owner_record_id
             AND a.grant_part=o.grant_part AND a.step_index=o.step_index AND a.effect_index=o.effect_index
             AND a.member_index=o.member_index
           WHERE a.lane IS NULL OR a.lane='outcome'
           ORDER BY o.target_subject,broad,r.level IS NULL,r.level,r.name_lookup_key,r.key,o.ordinal"
    ).unwrap();
    let mut rows = scan.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        inventory.entry(row.get(0).unwrap()).or_default().push((
            row.get::<_, String>(1).unwrap(),
            row.get::<_, usize>(2).unwrap(),
            super::read_timing(row, 3).unwrap(),
            row.get::<_, bool>(5).unwrap(),
        ));
    }
    assert!(!inventory.is_empty());
    let start = std::time::Instant::now();
    let mut page_count = 0;
    let mut witness_count = 0;
    let mut with_lookahead = 0;
    for (subject, witnesses) in &inventory {
        let providers = witnesses.chunk_by(|a, b| a.0 == b.0).collect::<Vec<_>>();
        for width in [25, 7] {
            for offset in (0..providers.len())
                .step_by(width)
                .chain([providers.len() + 1])
            {
                reader.reset_read_metrics();
                let page = reader
                    .read_outcome_paths(None, Some(subject), offset, width)
                    .unwrap();
                let metrics = reader.read_metrics();
                assert_eq!(metrics.source_body_decodes, 0);
                assert!(metrics.sql_statements <= 3, "{metrics:?}");
                let expected = providers
                    .iter()
                    .skip(offset)
                    .take(width)
                    .flat_map(|g| g.iter())
                    .cloned()
                    .collect::<Vec<_>>();
                assert_eq!(page.has_more, offset + width < providers.len());
                let actual = page
                    .entries
                    .iter()
                    .map(|row| {
                        assert_eq!(&row.subject, subject);
                        (
                            row.record.to_string(),
                            row.ordinal,
                            row.timing,
                            row.broad_only,
                        )
                    })
                    .collect::<Vec<_>>();
                assert_eq!(actual, expected, "{subject} at {offset}");
                if width == 25 && !expected.is_empty() {
                    page_count += 1;
                    witness_count += expected.len();
                    with_lookahead +=
                        expected.len() + providers.get(offset + width).map_or(0, |v| v.len());
                }
            }
        }
    }
    eprintln!(
        "{} subjects, {page_count} pages of 25, {witness_count} visible witnesses, {with_lookahead} with lookahead. Both widths and empty pages took {:?}",
        inventory.len(),
        start.elapsed()
    );
}
