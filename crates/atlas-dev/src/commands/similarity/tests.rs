use super::{
    args::{Phase, SimilarityArgs, SimilarityCommand},
    execution::recall,
    performance::percentile,
};
use atlas_domain::RecordKey;
use clap::Parser;
use std::collections::BTreeSet;
#[derive(Parser)]
struct Command {
    #[command(flatten)]
    args: SimilarityArgs,
}
#[test]
fn requires_explicit_scenarios_and_preserves_subset_flags() {
    let base = [
        "atlas-dev",
        "evaluate",
        "--manifest",
        "manifest.json",
        "--corpus",
        "corpus.json",
        "--output-dir",
        "out",
        "--build-revision",
        "0000000000000000000000000000000000000000",
    ];
    let error_kind = |args: Vec<&str>| Command::try_parse_from(args).err().unwrap().kind();
    assert_eq!(
        error_kind(base.to_vec()),
        clap::error::ErrorKind::MissingRequiredArgument
    );
    let mut both = base.to_vec();
    both.extend(["--all-scenarios", "--scenario", "dev-h01"]);
    assert_eq!(error_kind(both), clap::error::ErrorKind::ArgumentConflict);
    let mut input = base.to_vec();
    input.extend([
        "--scenario",
        "dev-h01",
        "--profile",
        "bge-base",
        "--variant",
        "baseline",
        "--phase",
        "oracle",
        "--json",
    ]);
    let parsed = Command::try_parse_from(input).unwrap();
    let SimilarityCommand::Evaluate(options) = parsed.args.command;
    assert_eq!(options.scenarios, ["dev-h01"]);
    assert_eq!(options.profiles, ["bge-base"]);
    assert_eq!(options.variants, ["baseline"]);
    assert!(!options.all_scenarios);
    assert_eq!(options.phase, Phase::Oracle);
    assert!(options.json);
}
#[test]
fn separates_admission_recall_from_returned_overlap_and_unknown_denominators() {
    let a = RecordKey::parse("test:a").unwrap();
    let b = RecordKey::parse("test:b").unwrap();
    let admitted = BTreeSet::from([a.clone(), b.clone()]);
    let value = recall(
        &[a.clone(), b.clone()],
        Some(&admitted),
        std::slice::from_ref(&a),
        true,
    );
    assert_eq!(value["candidate_admission_recall_at10"], 1.0);
    assert_eq!(value["returned_top10_agreement"], 0.5);
    let no_pool = recall(std::slice::from_ref(&a), None, &[b], true);
    assert_eq!(
        no_pool.get("candidate_admission_recall_at10"),
        Some(&serde_json::Value::Null)
    );
    assert_eq!(no_pool["returned_top10_agreement"], 0.0);
    for invalid in [
        recall(&[], Some(&admitted), &[], true),
        recall(&[a], Some(&admitted), &[], false),
    ] {
        assert_eq!(invalid["valid"], false);
        for key in [
            "candidate_admission_recall_at10",
            "returned_top10_agreement",
        ] {
            assert_eq!(invalid.get(key), Some(&serde_json::Value::Null));
        }
    }
}
#[test]
fn reports_nearest_rank_percentiles_and_no_empty_latency() {
    let samples = (1..=20).rev().map(f64::from).collect::<Vec<_>>();
    assert_eq!(percentile(&samples, 0.95), Some(19.0));
    assert_eq!(percentile(&samples, 0.5), Some(10.0));
    assert_eq!(percentile(&samples[..19], 0.95), Some(20.0));
    assert_eq!(percentile(&[], 0.95), None);
}

#[test]
fn rejects_changed_frozen_input_before_opening_a_workspace() {
    let temporary = tempfile::tempdir().unwrap();
    let manifest = serde_json::json!({
        "version": 1,
        "experiment_id": "synthetic",
        "artifact_generation": "synthetic:1",
        "source_revision": "synthetic",
        "profiles": ["bge-base"],
        "repetitions": 1,
        "variants": [{"id": "baseline", "options": {"method": "baseline"}}],
        "scenarios": [{
            "id": "dev-h01", "split": "development", "stratum": "whole-record",
            "seed": {"kind": "record", "record_key": "test:seed"},
            "selection": {"kind": "all"}, "quality_eligible": true
        }],
        "performance": {
            "scenario_ids": ["dev-h01"], "profiles": ["bge-base"],
            "variant_ids": ["baseline"], "warm_repetitions": 1,
            "additional_cases": []
        }
    });
    let corpus = serde_json::json!({
        "version": 1, "artifact_generation": "synthetic:1", "source_revision": "synthetic",
        "records": [{"record_key": "test:candidate"}]
    });
    let mut digests = serde_json::Map::new();
    for (name, input) in [("manifest.json", manifest), ("corpus.json", corpus)] {
        let bytes = serde_json::to_vec(&input).unwrap();
        digests.insert(name.into(), super::model::hash(&bytes).into());
        std::fs::write(temporary.path().join(name), bytes).unwrap();
    }
    std::fs::write(
        temporary.path().join("freeze.json"),
        serde_json::to_vec(&serde_json::json!({
            "state": "frozen-before-ranked-results", "experiment_id": "synthetic",
            "files": digests
        }))
        .unwrap(),
    )
    .unwrap();
    let command = Command::try_parse_from([
        "atlas-dev",
        "evaluate",
        "--manifest",
        temporary.path().join("manifest.json").to_str().unwrap(),
        "--corpus",
        temporary.path().join("corpus.json").to_str().unwrap(),
        "--output-dir",
        temporary.path().join("out").to_str().unwrap(),
        "--build-revision",
        "0000000000000000000000000000000000000000",
        "--scenario",
        "dev-h01",
    ])
    .unwrap();
    let SimilarityCommand::Evaluate(options) = command.args.command;
    assert!(super::model::load(&options).is_ok());
    for (path, name) in [
        (&options.manifest, "manifest.json"),
        (&options.corpus, "corpus.json"),
    ] {
        let original = std::fs::read(path).unwrap();
        let mut changed = original.clone();
        changed.push(b'\n');
        std::fs::write(path, changed).unwrap();
        assert_eq!(
            super::model::load(&options).err().unwrap(),
            format!("frozen input changed: {name}")
        );
        std::fs::write(path, original).unwrap();
    }
}
