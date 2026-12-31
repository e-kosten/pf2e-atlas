use std::process::Command;
fn help(args: &[&str]) -> String {
    let o = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args(args)
        .arg("--help")
        .output()
        .unwrap();
    assert!(o.status.success());
    String::from_utf8(o.stdout).unwrap()
}
#[test]
fn help_and_version_remain_successful_with_json() {
    for args in [
        &["search", "--help", "--json"][..],
        &["--version", "--json"][..],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(!output.stdout.is_empty());
        assert!(output.stderr.is_empty());
    }
}
#[test]
fn command_surface_uses_catalog_cel_and_retires_normalized_flags() {
    let root = help(&[]);
    for name in [
        "setup",
        "index",
        "record",
        "search",
        "similar",
        "graph",
        "filters",
        "lists",
        "agent",
        "completions",
        "encounters",
        "characters",
        "parties",
    ] {
        assert!(
            root.lines()
                .any(|line| line.split_whitespace().next() == Some(name)),
            "{name}"
        );
    }
    for name in ["trait", "tags", "build-info"] {
        assert!(
            !root
                .lines()
                .any(|line| line.split_whitespace().next() == Some(name))
        );
    }
    let record = help(&["record"]);
    assert!(record.contains("definition"));
    assert!(record.contains("roll-table"));
    assert!(record.contains("variants"));
    assert!(record.contains("progression"));
    let graph = help(&["graph"]);
    for name in ["uses", "variants", "remaster"] {
        assert!(
            !graph
                .lines()
                .any(|line| line.split_whitespace().next() == Some(name))
        );
    }
    let search = help(&["search"]);
    assert!(search.contains("progression_with("));
    for flag in [
        "--where",
        "--kind",
        "--trait",
        "--pack-name",
        "--rarity",
        "--retrieval",
        "--search-content",
        "--sort",
        "--seed",
        "--links-to",
        "--linked-from",
        "--links-to-main-entry",
        "--linked-from-main-entry",
    ] {
        assert!(search.contains(flag));
    }
    assert!(help(&["index", "build"]).contains("--locale"));
    assert!(help(&["setup"]).contains("--locale"));
    assert!(help(&["record", "get"]).contains("--passage"));
    assert!(help(&["record", "get"]).contains("record source"));
    assert!(help(&["record", "source"]).contains("embedded documents"));
    assert!(help(&["filters", "fields"]).contains("operators"));
    assert!(!help(&["similar"]).contains("--weight"));
}

#[test]
fn record_progression_help_and_prerequisite_search_examples_are_supported() {
    let progression = help(&["record", "progression"]);
    for option in [
        "--direction",
        "--pool",
        "--access-section",
        "--follow",
        "open_args",
        "remove_args",
        "next_args",
        "--offset",
        "--artifact-generation",
    ] {
        assert!(progression.contains(option), "{option}");
    }
    for expression in [
        r#"progression_effects.exists(e, e.target == "darkvision" && e.operation == "grant")"#,
        r#"proficiency_grants.exists(g, g.subject == "deception" && g.rank == "expert")"#,
        r#"feat.skill_prerequisites.exists(p, p.skill == "medicine" && p.rank == "trained")"#,
        r#"feat.attribute_prerequisites.exists(p, p.attribute == "charisma" && p.minimum == 2)"#,
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .args(["search", "--where", expression, "--print-filter", "--json"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let envelope: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(envelope["status"], "ok");
    }
}
#[test]
fn character_details_are_one_section_selecting_read_command() {
    let commands = help(&["characters"]);
    let names = commands
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect::<Vec<_>>();
    assert!(names.contains(&"show"));
    for separate in ["sheet", "equipment", "abilities", "source"] {
        assert!(!names.contains(&separate));
    }
    let show = help(&["characters", "show"]);
    for flag in [
        "--section",
        "--needs-review",
        "--ability-kind",
        "--query",
        "--output",
        "--json",
    ] {
        assert!(show.contains(flag));
    }
    for section in ["equipment", "money", "spellcasting", "source"] {
        assert!(show.contains(section));
    }
    assert!(help(&["encounters", "add-party"]).contains("--member"));
    assert!(help(&["encounters", "add-character"]).contains("--expected-character-revision"));
}

#[test]
fn profile_flags_support_both_builtins_and_reject_retired_or_conflicting_options() {
    for command in [
        &["index", "build"][..],
        &["setup"][..],
        &["search"][..],
        &["similar"][..],
        #[cfg(feature = "web")]
        &["web"][..],
    ] {
        let text = help(command);
        assert!(text.contains("--search-profile"));
        assert!(!text.contains("--embedding-model"));
    }
    let home = tempfile::tempdir().unwrap();
    let unused = home.path();
    for (args, diagnostic) in [
        (
            &[
                "setup",
                "--check",
                "--offline",
                "--no-embeddings",
                "--search-profile",
                "bge-base",
            ][..],
            "--no-embeddings",
        ),
        (
            &[
                "index",
                "build",
                "--no-embeddings",
                "--search-profile",
                "embeddinggemma",
            ],
            "--no-embeddings",
        ),
        (&["search", "--search-profile", "bge-small"], "bge-small"),
        (
            &["search", "--embedding-model", "bge-base-en-v1.5"],
            "--embedding-model",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .env("HOME", unused)
            .env("LOCALAPPDATA", unused)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(diagnostic), "{args:?}: {stderr}");
        assert!(!stderr.contains("panicked"));
    }
    // Check mode avoids setup writes or source fetching while parsing repeated flags.
    let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args([
            "setup",
            "--check",
            "--offline",
            "--search-profile",
            "bge-base",
            "--search-profile",
            "embeddinggemma",
            "--json",
        ])
        .arg("--source")
        .arg(unused.join("source"))
        .arg("--index")
        .arg(unused.join("artifact.sqlite"))
        .arg("--embedding-cache-path")
        .arg(unused.join("models"))
        .output()
        .unwrap();
    let response: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let profiles = response["data"]["search_profiles"].as_array().unwrap();
    assert_eq!(profiles.len(), 2);
    for id in ["bge-base", "embeddinggemma"] {
        assert!(
            profiles.iter().any(|profile| profile["profile_id"] == id),
            "{profiles:?}"
        );
    }
}

#[test]
fn conflicting_record_navigation_is_rejected_before_reading_an_artifact() {
    let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args([
            "record",
            "get",
            "actions:aaaaaaaaaaaaaaaa",
            "--field",
            "/name",
            "--section",
            "rules",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let error: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(error["error"]["code"], "invalid_input");
    assert!(
        error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("--section")
    );
}
#[test]
fn retired_flags_fail_instead_of_becoming_a_broader_query() {
    let search = help(&["search"]);
    for flag in [
        "--metric",
        "--references",
        "--referenced-by",
        "--filter-json",
        "--include-raw",
        "--fusion",
        "--min-price",
    ] {
        assert!(!search.contains(flag), "retired flag is advertised: {flag}");
        let o = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .args(["search", flag, "x", "--json"])
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(2), "{flag}");
        let json: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
        assert_eq!(json["status"], "error");
        assert_eq!(json["error"]["code"], "invalid_input", "{flag}");
        assert!(
            json["error"]["message"].as_str().unwrap().contains(flag),
            "{json}"
        );
    }
}

#[test]
fn relationship_filters_and_occurrence_paging_are_discoverable_in_help() {
    let search = help(&["search"]);
    assert!(search.contains("links_to("));
    assert!(search.contains("linked_from("));
    for command in [
        &["similar"][..],
        &["filters", "values"][..],
        &["record", "resolve"][..],
    ] {
        let text = help(command);
        assert!(text.contains("--links-to"), "{command:?}");
        assert!(text.contains("--linked-from-main-entry"), "{command:?}");
    }
    let occurrences = help(&["graph", "occurrences"]);
    for flag in ["--artifact-generation", "--clause-id", "--page", "--limit"] {
        assert!(occurrences.contains(flag));
    }
    let discovery = help(&["filters", "values"]);
    for flag in ["--text", "--list", "--clause-id", "--artifact-generation"] {
        assert!(discovery.contains(flag));
    }
}

#[test]
fn similar_help_exposes_record_parts_and_methods_without_new_ranking_flags() {
    let text = help(&["similar"]);
    for flag in [
        "--method",
        "--decay",
        "--part",
        "--candidate-parts",
        "--sections",
        "--search-content",
        "--list-parts",
        "--artifact-generation",
        "--explain",
    ] {
        assert!(text.contains(flag), "missing Similar control: {flag}");
    }
    assert!(!text.contains("trait:fire"));
    assert!(text.contains("content-average"));
    assert!(!text.contains("--ranking"));
}

#[test]
fn invalid_similarity_controls_fail_before_workspace_access_with_clean_json() {
    let unused = tempfile::tempdir().unwrap();
    let index = unused.path().join("missing");
    for (flags, expected_code) in [
        (
            vec!["--method", "baseline", "--decay", "0.5"],
            "invalid_request",
        ),
        (
            vec!["--method", "content-average", "--decay", "0.5"],
            "invalid_request",
        ),
        (
            vec!["--method", "baseline", "--candidate-parts", "any"],
            "invalid_request",
        ),
        (vec!["--part", "opaque-selector"], "invalid_input"),
        (
            vec!["--method", "baseline", "--sections", "core"],
            "invalid_request",
        ),
        (
            vec!["--sections", "core", "--part", "opaque-selector"],
            "invalid_input",
        ),
        (
            vec!["--list-parts", "--search-content", "core"],
            "invalid_input",
        ),
        (vec!["--list-parts", "--kind", "hazard"], "invalid_request"),
        (vec!["--list-parts", "--page", "2"], "invalid_input"),
        (vec!["--decay", "NaN"], "invalid_input"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .args(["similar", "No workspace should be opened"])
            .arg("--index")
            .arg(&index)
            .args(&flags)
            .arg("--json")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{flags:?}");
        let envelope: serde_json::Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|err| panic!("{flags:?}: {err}, {output:?}"));
        assert_eq!(
            envelope["error"]["code"], expected_code,
            "{flags:?}: {envelope}"
        );
        assert!(
            !String::from_utf8_lossy(&output.stderr).contains("panicked"),
            "{flags:?}"
        );
        assert!(!index.exists(), "{flags:?}");
    }
}

#[test]
fn filter_discovery_rejects_record_query_flags_before_opening_a_workspace() {
    for (flag, value) in [
        ("--query", "fire"),
        ("--retrieval", "hybrid"),
        ("--search-profile", "bge-base"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .args([
                "filters", "values", "--field", "rarity", flag, value, "--json",
            ])
            .output()
            .unwrap();
        assert!(!output.status.success(), "{flag}");
        let body: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(body["status"], "error");
        assert!(body.to_string().contains("unexpected argument"), "{body}");
        assert!(body.to_string().contains(flag), "{body}");
    }
}
