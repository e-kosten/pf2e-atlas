use serde_json::Value;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};
struct Fixture {
    _directory: tempfile::TempDir,
    root: PathBuf,
    index: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        // Keep the fixture on the checkout volume for the local model hard links.
        let scratch = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scratch/cli-tests");
        fs::create_dir_all(&scratch).unwrap();
        let directory = tempfile::Builder::new()
            .prefix("case-")
            .tempdir_in(scratch)
            .unwrap();
        let root = directory.path().to_owned();
        fs::create_dir_all(root.join("packs/actions")).unwrap();
        fs::create_dir_all(root.join("packs/macros")).unwrap();
        fs::create_dir_all(root.join("static/lang")).unwrap();
        fs::write(root.join("static/lang/en.json"), "{}").unwrap();
        fs::write(root.join("module.json"),r#"{"packs":[{"name":"actions","label":"Actions","type":"Item","path":"packs/actions"},{"name":"macros","label":"Macros","type":"Macro","path":"packs/macros"}]}"#).unwrap();
        fs::write(root.join("packs/actions/heal.json"),r#"{"_id":"aaaaaaaaaaaaaaaa","name":"Treat Wounds","type":"action","system":{"description":{"value":"<h2>Defined Fever</h2><p>A unique explanatory prose phrase. @Check[type:fortitude|dc:23]</p>"},"traits":{"value":["healing"]}}}"#).unwrap();
        fs::write(root.join("packs/macros/tool.json"),r#"{"_id":"bbbbbbbbbbbbbbbb","name":"Treat Wounds","type":"script","command":"console.log(1)"}"#).unwrap();
        let index = root.join("index.sqlite");
        let f = Self {
            _directory: directory,
            root,
            index,
        };
        let o = f.command(&["index", "build", "--no-embeddings", "--json"], true);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        f
    }
    fn command(&self, args: &[&str], build: bool) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_atlas"));
        c.args(args)
            .arg(if build { "--output" } else { "--index" })
            .arg(&self.index);
        if build {
            c.arg("--source").arg(&self.root);
        }
        for name in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_PREFIX",
            "ATLAS_LOG",
        ] {
            c.env_remove(name);
        }
        c.output().unwrap()
    }
    fn isolated_repo_command(&self) -> Command {
        if !self.root.join(".git").exists() {
            fs::create_dir_all(self.root.join("crates/atlas-cli")).unwrap();
            fs::write(self.root.join("Cargo.toml"), "[workspace]\n").unwrap();
            fs::write(self.root.join("crates/atlas-cli/Cargo.toml"), "").unwrap();
            let mut git = Command::new("git");
            git.args(["init", "--quiet"]).arg(&self.root);
            for name in [
                "GIT_DIR",
                "GIT_WORK_TREE",
                "GIT_INDEX_FILE",
                "GIT_PREFIX",
                "GIT_COMMON_DIR",
            ] {
                git.env_remove(name);
            }
            let initialized = git.output().unwrap();
            assert!(initialized.status.success(), "{initialized:?}");
        }
        let mut command = Command::new(env!("CARGO_BIN_EXE_atlas"));
        command.current_dir(&self.root);
        for name in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_PREFIX",
            "GIT_COMMON_DIR",
            "ATLAS_LOG",
        ] {
            command.env_remove(name);
        }
        command
    }
    fn data(&self, args: &[&str]) -> Value {
        let o = self.command(args, false);
        assert!(
            o.status.success(),
            "{args:?}: {} {}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        let v: Value = serde_json::from_slice(&o.stdout).unwrap();
        assert_eq!(v["status"], "ok");
        v["data"].clone()
    }
}
#[test]
fn rules_sections_retain_ranked_effect_and_embedded_consumable_spell_links() {
    let f = Fixture::new();
    let heal = "Compendium.pf2e.actions.Item.heal000000000001";
    let effect_id = "gQnDKDeBTtjwOWAk";
    let mut effect: Value = serde_json::from_str(include_str!(
        "../../../atlas-app-service/tests/fixtures/spell-effect-animal-form-bear.json"
    ))
    .unwrap();
    effect["system"]["description"]["value"] = format!("<p>Granted by @UUID[{heal}].</p>").into();
    let wand = serde_json::json!({"_id":"customwand000001","name":"Custom Healing Wand","type":"consumable","system":{"category":"wand",
        "spell":{"_id":"localheal0000001","type":"spell","name":"Local Heal","flags":{"core":{"sourceId":heal}},
            "system":{"level":{"value":1},"location":{"heightenedLevel":2},"description":{"value":"Customized healing"}}},
        "description":{"value":format!("<p>Cast @UUID[{heal}].</p>")}}});
    let spell = serde_json::json!({"_id":"heal000000000001","type":"spell","name":"Heal","system":{"level":{"value":1},
        "description":{"value":format!("<p>Applies @UUID[Compendium.pf2e.actions.Item.{effect_id}].</p>")}}});
    for (name, source) in [("wand", wand), ("spell", spell), ("effect", effect)] {
        fs::write(
            f.root.join(format!("packs/actions/{name}.json")),
            source.to_string(),
        )
        .unwrap();
    }
    let built = f.command(&["index", "build", "--no-embeddings", "--json"], true);
    assert!(built.status.success(), "{built:?}");
    for (key, rank, target, target_rank, depth) in [
        (
            "actions:customwand000001",
            None,
            "actions:customwand000001",
            2,
            1,
        ),
        (
            "actions:gQnDKDeBTtjwOWAk",
            Some("4"),
            "actions:heal000000000001",
            4,
            0,
        ),
        (
            "actions:heal000000000001",
            Some("4"),
            "actions:gQnDKDeBTtjwOWAk",
            4,
            0,
        ),
    ] {
        let mut args = vec!["record", "get", key, "--json"];
        if let Some(rank) = rank {
            args.extend(["--rank", rank]);
        }
        let read = |args: &[&str]| f.data(args)["results"][0]["value"].clone();
        let ordinary = read(&args);
        let contextual = &ordinary["rules"][0]["links"][0]["contextual_target"];
        assert_eq!(contextual["record_key"], target, "{key}: {ordinary}");
        assert_eq!(contextual["spell_rank"], target_rank);
        assert_eq!(contextual["embedded_path"].as_array().unwrap().len(), depth);
        if rank.is_some() {
            assert_eq!(ordinary["identity"]["level_label"], "Rank 4");
        }
        if key == "actions:gQnDKDeBTtjwOWAk" {
            for section in ["abilities", "defenses"] {
                let mut focused = args.clone();
                focused.extend(["--section", section]);
                let focused = read(&focused);
                assert_eq!(focused["identity"], ordinary["identity"]);
                if section == "abilities" {
                    assert_eq!(focused["sections"][section]["rules"], ordinary["rules"]);
                }
            }
        }
        for other in [
            None,
            Some("defenses"),
            Some("abilities"),
            Some("strikes"),
            Some("spellcasting"),
        ] {
            let mut scoped = args.clone();
            scoped.extend(["--section", "rules"]);
            if let Some(other) = other {
                scoped.extend(["--section", other]);
            }
            let selected = read(&scoped);
            assert_eq!(
                selected["identity"], ordinary["identity"],
                "{key} {other:?}"
            );
            assert_eq!(
                selected["selected"], ordinary["selected"],
                "{key} {other:?}"
            );
            assert_eq!(
                selected["sections"]["rules"], ordinary["rules"],
                "{key} {other:?}"
            );
        }
    }
}

#[test]
fn collection_discovery_lists_members_and_suggests_the_collection_path() {
    let f = Fixture::new();
    let groups = f.data(&["filters", "fields", "--json"]);
    let full = f.data(&["filters", "fields", "--detail", "full", "--json"]);
    let full_groups = full["groups"].as_array().unwrap();
    let fields: std::collections::BTreeMap<_, _> = full_groups
        .iter()
        .flat_map(|group| group["fields"].as_array().unwrap())
        .map(|field| (field["definition"]["id"].as_str().unwrap(), field))
        .collect();
    assert!(
        fields
            .values()
            .all(|field| field.get("placement").is_none())
    );
    assert_eq!(fields["spell.duration_text"]["existing_only"], true);
    assert_eq!(
        fields["skills.athletics.rank"]["actor_metric"]["measure"],
        "rank"
    );
    assert_eq!(
        fields["campaign_feature.category"]["contextual_label"]["row"],
        "Feature category"
    );
    let directory: Vec<_> = full_groups
        .iter()
        .map(|group| {
            serde_json::json!({
                "id": group["id"], "label": group["label"]
            })
        })
        .collect();
    assert_eq!(groups, serde_json::json!({"groups": directory}));
    let mut expected = full.clone();
    expected["groups"]
        .as_array_mut()
        .unwrap()
        .retain(|group| group["id"] == "movement");
    let group = f.data(&["filters", "fields", "--group", "movement", "--json"]);
    assert_eq!(group, expected);
    for args in [
        vec!["--all", "--detail", "full"],
        vec!["--detail", "full", "--group", "movement"],
        vec!["--field", "kind", "--text", "traits"],
        vec!["--all", "--text", "movement"],
    ] {
        let mut command = vec!["filters", "fields", "--json"];
        command.extend(args);
        let invalid = f.command(&command, false);
        assert_eq!(invalid.status.code(), Some(2));
        let error: Value = serde_json::from_slice(&invalid.stdout).unwrap();
        assert_eq!(error["error"]["code"], "invalid_input");
    }
    assert!(
        group["groups"][0]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|field| field["definition"]["id"] == "movement.speeds")
    );
    let output = f.command(&["filters", "fields", "--field", "movement.speeds"], false);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("movement.speeds[].type"), "{text}");
    assert!(text.contains("movement.speeds[].feet"), "{text}");
    assert!(!text.contains("senses[].type"), "{text}");
    let json = f.data(&["filters", "fields", "--field", "movement.speeds", "--json"]);
    assert_eq!(json["fields"].as_array().unwrap().len(), 1);
    let invalid = f.command(
        &["filters", "fields", "--field", "movement.speeds[]"],
        false,
    );
    assert!(!invalid.status.success());
    assert!(
        String::from_utf8(invalid.stderr)
            .unwrap()
            .contains("--field movement.speeds")
    );
    let unknown = f.command(&["filters", "fields", "--field", "missing[]"], false);
    assert!(!unknown.status.success());
    assert!(
        String::from_utf8(unknown.stderr)
            .unwrap()
            .contains("Unknown field")
    );
    let absent = f.root.join("absent.sqlite");
    for (args, ok) in [
        (vec!["fields", "--json"], true),
        (vec!["fields", "--text", "speed"], true),
        (vec!["fields", "--group", "movement"], true),
        (vec!["fields", "--group", "movement", "--json"], false),
        (vec!["values", "--field", "traits", "--json"], false),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .arg("filters")
            .args(args)
            .arg("--index")
            .arg(&absent)
            .output()
            .unwrap();
        assert_eq!(output.status.success(), ok, "{output:?}");
        if !ok {
            let response: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(response["error"]["code"], "setup_required");
        }
    }
    assert!(!absent.exists());
    // Group browsing and unknown-group diagnostics don't require rich sense metadata.
    let db = rusqlite::Connection::open(&f.index).unwrap();
    db.execute("DROP TABLE actor_senses", []).unwrap();
    drop(db);
    assert_eq!(f.data(&["filters", "fields", "--json"]), groups);
    let unknown = f.command(
        &["filters", "fields", "--group", "no-such-group", "--json"],
        false,
    );
    assert_eq!(unknown.status.code(), Some(2));
    let error: Value = serde_json::from_slice(&unknown.stdout).unwrap();
    assert_eq!(error["error"]["code"], "invalid_input");
    assert!(
        error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no-such-group")
    );
}

#[test]
fn filter_value_pages_distinguish_pagination_from_count_coverage() {
    let f = Fixture::new();
    let args = ["filters", "values", "--field", "rarity", "--limit", "2"];
    let output = f.command(&args, false);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Next page: repeat with --offset 2"), "{text}");
    assert!(text.contains("Source availability (root):"), "{text}");
    let json = f.data(&[
        "filters", "values", "--field", "rarity", "--limit", "2", "--json",
    ]);
    assert_eq!(json["values"]["exhaustive"], true);
    assert_eq!(json["values"]["options"].as_array().unwrap().len(), 2);
    let names = f.data(&[
        "filters", "values", "--field", "rarity", "--text", "rare", "--json",
    ]);
    assert_eq!(names["values"]["options"].as_array().unwrap().len(), 1);
    assert_eq!(names["values"]["options"][0]["value"], "rare");
    assert_eq!(names["values"]["exhaustive"], true);
    let last = f.command(
        &[
            "filters", "values", "--field", "rarity", "--limit", "2", "--offset", "2",
        ],
        false,
    );
    assert!(last.status.success());
    assert!(
        !String::from_utf8(last.stdout)
            .unwrap()
            .contains("Next page:")
    );
}

#[test]
fn index_diagnostics_detect_missing_stored_vectors_in_a_declared_profile() {
    let f = Fixture::new();
    let workspace = atlas_runtime::initialize_workspace(&f.index).unwrap();
    let record = atlas_search::test_support::record(
        "items",
        "Item",
        serde_json::json!({
            "_id":"aaaaaaaaaaaaaaaa","name":"One","type":"effect"
        }),
    );
    let input = atlas_search::test_support::input_with_both_profiles(vec![record]);
    atlas_index::test_support::publish_input_in(
        &workspace,
        atlas_runtime::WORKSPACE_SCHEMA_VERSION,
        &input,
    )
    .unwrap();
    for sub in ["check", "validate"] {
        assert_eq!(f.data(&["index", sub, "--json"])["valid"], true);
    }
    let db = rusqlite::Connection::open(&f.index).unwrap();
    let table: String = db.query_row(
        "SELECT name FROM sqlite_master WHERE type='table' AND sql LIKE 'CREATE VIRTUAL TABLE%USING vec0%' ORDER BY name LIMIT 1",
        [], |row| row.get(0)
    ).unwrap();
    db.execute(&format!("DELETE FROM {table}"), []).unwrap();
    drop(db);
    for sub in ["check", "validate"] {
        let output = f.command(&["index", sub, "--json"], false);
        assert_eq!(output.status.code(), Some(3));
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(response["status"], "ok");
        assert_eq!(response["data"]["valid"], false);
        assert_eq!(response["data"]["reason"]["code"], "vectors_unavailable");
    }
}
#[test]
fn index_diagnostics_distinguish_invalid_artifacts_from_checks_that_cannot_run() {
    let f = Fixture::new();
    let checked = |output: Output, exit: i32| -> Value {
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.code(), Some(exit), "{response}");
        response
    };
    let failure = |response: Value, code: &str| {
        assert_eq!(response["status"], "error");
        assert_eq!(response["error"]["code"], code);
        assert!(!response["error"]["message"].as_str().unwrap().is_empty());
        assert!(response.get("data").is_none());
    };
    let invalid = |response: Value, code: &str| {
        assert_eq!(response["status"], "ok");
        assert_eq!(response["data"]["valid"], false);
        assert_eq!(response["data"]["reason"]["code"], code);
        assert!(
            !response["data"]["reason"]["message"]
                .as_str()
                .unwrap()
                .is_empty()
        );
        assert_eq!(response["data"].as_object().unwrap().len(), 2);
    };
    let unreadable = f.root.join("directory-not-a-database");
    fs::create_dir(&unreadable).unwrap();
    for sub in ["check", "validate"] {
        invalid(
            checked(f.command(&["index", sub, "--json"], false), 3),
            "vectors_unavailable",
        );
        failure(
            checked(f.command(&["index", sub, "--bogus", "--json"], false), 2),
            "invalid_input",
        );
        for path in [
            f.root.join("never-created/index.sqlite"),
            unreadable.clone(),
        ] {
            let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
                .args(["index", sub, "--json", "--index"])
                .arg(path)
                .output()
                .unwrap();
            failure(checked(output, 3), "index_unavailable");
        }
    }
    assert!(!f.root.join("never-created").exists());
    let db = rusqlite::Connection::open(&f.index).unwrap();
    let (id, seed, end): (i64,i64,i64) = db.query_row(
        "DELETE FROM projection_allocations WHERE record_id=(SELECT min(record_id) FROM records) RETURNING record_id,seed,end_id", [],
        |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?)),
    ).unwrap();
    invalid(
        checked(
            f.command(&["index", "validate", "--json", "--no-embeddings"], false),
            3,
        ),
        "artifact_invalid",
    );
    db.execute(
        "INSERT INTO projection_allocations(record_id,seed,end_id) VALUES(?1,?2,?3)",
        (id, seed, end),
    )
    .unwrap();
    db.execute("UPDATE records SET source_path='/bad/path'", [])
        .unwrap();
    drop(db);
    assert_eq!(
        f.data(&["index", "check", "--json", "--no-embeddings"])["valid"],
        true
    );
    invalid(
        checked(
            f.command(&["index", "validate", "--json", "--no-embeddings"], false),
            3,
        ),
        "artifact_invalid",
    );

    let lock = fs::File::open(f.index.with_added_extension("access.lock")).unwrap();
    lock.lock().unwrap();
    for sub in ["check", "validate"] {
        failure(
            checked(
                f.command(&["index", sub, "--json", "--no-embeddings"], false),
                3,
            ),
            "service_busy",
        );
    }
    drop(lock);
    let db = rusqlite::Connection::open(&f.index).unwrap();
    db.execute("DROP TABLE workspace", []).unwrap();
    drop(db);
    for sub in ["check", "validate"] {
        failure(
            checked(
                f.command(&["index", sub, "--json", "--no-embeddings"], false),
                3,
            ),
            "artifact_invalid",
        );
    }
    let absent = f.root.join("absent.sqlite");
    let rebuild = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args(["index", "rebuild", "--json", "--index"])
        .arg(absent)
        .output()
        .unwrap();
    failure(checked(rebuild, 3), "index_rebuild_failed");
}

#[test]
fn source_artifact_search_catalog_detail_and_graph_use_the_product_contract() {
    let f = Fixture::new();
    let check = f.data(&["index", "check", "--no-embeddings", "--json"]);
    assert_eq!(check["valid"], true);
    assert_eq!(check["product_records"], 1);
    assert!(check.get("snapshot_bytes").is_none());
    let statistics = f.data(&[
        "index",
        "check",
        "--no-embeddings",
        "--detail",
        "full",
        "--json",
    ]);
    assert_eq!(statistics["records"], check["records"]);
    assert!(statistics["snapshot_bytes"].as_u64().unwrap() > 0);
    let validation = f.data(&["index", "validate", "--no-embeddings", "--json"]);
    assert_eq!(validation["valid"], true);
    assert_eq!(validation["checked_snapshots"], 2);
    let fields = f.data(&["filters", "fields", "--all", "--json"]);
    assert!(
        fields["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["path"] == "defenses.hp.maximum")
    );
    let values = f.data(&["filters", "values", "--field", "traits", "--json"]);
    assert_eq!(values["values"]["options"][0]["value"], "healing");
    let results = f.data(&[
        "search",
        "Defined Fever",
        "--detail",
        "full",
        "--retrieval",
        "fts",
        "--where",
        "'healing' in traits",
        "--json",
    ]);
    assert_eq!(results["rows"].as_array().unwrap().len(), 1);
    let record = &results["rows"][0]["record"];
    assert!(record.get("source_path").is_none());
    assert!(record.get("content_hash").is_none());
    assert!(record.get("source_json").is_none());
    let witness = &results["rows"][0]["matches"][0];
    assert!(witness["navigation"]["field"].is_string());
    assert_eq!(results["coverage"]["exhaustive"], true);
    let navigation = &witness["navigation"];
    let owners = serde_json::to_string(&navigation["embedded_path"]).unwrap();
    let passage = serde_json::to_string(&navigation["passage"]).unwrap();
    let selected = f.data(&[
        "record",
        "get",
        "actions:aaaaaaaaaaaaaaaa",
        "--embedded-path",
        &owners,
        "--field",
        navigation["field"].as_str().unwrap(),
        "--passage",
        &passage,
        "--json",
    ]);
    assert_eq!(
        navigation["artifact_generation"],
        results["artifact_generation"]
    );
    for (key, value) in navigation.as_object().unwrap() {
        assert_eq!(&selected["results"][0]["value"]["selected"][key], value);
    }
    let direct = f.data(&[
        "record",
        "get",
        "--navigation",
        &navigation.to_string(),
        "--detail",
        "full",
        "--json",
    ]);
    let focused = &direct["results"][0]["value"];
    assert!(focused["rules"][0]["text"].is_string());
    assert!(focused.get("content").is_none());
    assert!(focused.get("facts").is_none());
    let selected_text = f.command(
        &[
            "record",
            "get",
            "actions:aaaaaaaaaaaaaaaa",
            "--field",
            navigation["field"].as_str().unwrap(),
            "--passage",
            &passage,
            "--detail",
            "full",
        ],
        false,
    );
    assert!(selected_text.status.success());
    let selected_text = String::from_utf8(selected_text.stdout).unwrap();
    assert!(selected_text.contains("Defined Fever"));
    assert!(!selected_text.contains("Action cost:"));
    let mut stale = navigation["passage"].clone();
    stale["canonical_text_sha256"] = Value::String("0".repeat(64));
    let stale = serde_json::to_string(&stale).unwrap();
    let stale = f.command(
        &[
            "record",
            "get",
            "actions:aaaaaaaaaaaaaaaa",
            "--field",
            navigation["field"].as_str().unwrap(),
            "--passage",
            &stale,
            "--json",
        ],
        false,
    );
    assert!(!stale.status.success());
    let stale: Value = serde_json::from_slice(&stale.stdout).unwrap();
    assert_eq!(stale["status"], "error");
    let detail = f.data(&["record", "get", "actions:aaaaaaaaaaaaaaaa", "--json"]);
    let detailtext = serde_json::to_string(&detail).unwrap();
    assert!(detailtext.contains("DC 23"));
    assert!(!detailtext.contains("data-atlas-interaction"));
    assert!(!detailtext.contains("source_json"));
    let resolved = f.data(&["record", "resolve", "Treat Wounds", "--json"]);
    assert_eq!(resolved["results"][0]["value"]["total"], 1);
    let key = "actions:aaaaaaaaaaaaaaaa";
    let graph = f.data(&["graph", "links", key, "--json"]);
    assert_eq!(graph["seed"]["record_key"], key);
    assert_eq!(graph["outgoing"]["enabled"], true);
    assert_eq!(graph["backlinks"]["enabled"], false);
    let backlinks = f.data(&[
        "graph",
        "links",
        key,
        "--outgoing",
        "0",
        "--backlinks",
        "5",
        "--json",
    ]);
    assert_eq!(backlinks["outgoing"]["enabled"], false);
    assert_eq!(backlinks["backlinks"]["enabled"], true);
    let variants = f.data(&["record", "variants", key, "--json"]);
    assert_eq!(variants["label"], "Suggested variants");
    assert!(
        detail["results"][0]["value"]
            .get("remaster_relationships")
            .is_some()
    );
    let macroget = f.command(
        &["record", "get", "macros:bbbbbbbbbbbbbbbb", "--json"],
        false,
    );
    assert!(!macroget.status.success());
}
#[test]
fn root_terminal_summary_does_not_read_source_bodies() {
    let f = Fixture::new();
    let db = rusqlite::Connection::open(&f.index).unwrap();
    db.execute("UPDATE record_bodies SET snapshot = X'00'", [])
        .unwrap();
    drop(db);
    let summary = f.command(
        &[
            "record",
            "get",
            "actions:aaaaaaaaaaaaaaaa",
            "--detail",
            "summary",
        ],
        false,
    );
    assert!(
        summary.status.success(),
        "{}",
        String::from_utf8_lossy(&summary.stderr)
    );
    let text = String::from_utf8(summary.stdout).unwrap();
    assert!(text.contains("Treat Wounds"));
    assert!(!text.contains("Defined Fever"));
    let summary_json = f.data(&[
        "record",
        "get",
        "actions:aaaaaaaaaaaaaaaa",
        "--detail",
        "summary",
        "--json",
    ]);
    let locator = &summary_json["results"][0]["value"]["selected"];
    assert!(locator["artifact_generation"].is_string());
    let replay = f.data(&[
        "record",
        "get",
        "--navigation",
        &locator.to_string(),
        "--detail",
        "summary",
        "--json",
    ]);
    assert_eq!(summary_json, replay);
    let detail = f.command(&["record", "get", "actions:aaaaaaaaaaaaaaaa"], false);
    assert!(!detail.status.success());
    let json = f.command(
        &["record", "get", "actions:aaaaaaaaaaaaaaaa", "--json"],
        false,
    );
    assert!(
        !json.status.success(),
        "JSON still requests the selected detail DTO"
    );
}

#[test]
fn creature_and_customized_owned_spell_terminal_and_json_preserve_semantic_facts() {
    let f = Fixture::new();
    fs::create_dir_all(f.root.join("packs/creatures")).unwrap();
    fs::write(f.root.join("module.json"), r#"{"packs":[{"name":"actions","label":"Actions","type":"Item","path":"packs/actions"},{"name":"macros","label":"Macros","type":"Macro","path":"packs/macros"},{"name":"creatures","label":"Creatures","type":"Actor","path":"packs/creatures"}]}"#).unwrap();
    fs::write(f.root.join("packs/creatures/caster.json"), r#"{
      "_id":"dddddddddddddddd","name":"Local Caster","type":"npc",
      "system":{
        "details":{"level":{"value":7},"languages":{"value":["common"]},"publicNotes":"<p>Flavor before mechanics.</p>"},
        "traits":{"value":["humanoid"],"rarity":"uncommon"},
        "attributes":{"ac":{"value":25},"hp":{"max":80,"value":80},"speed":{"value":25},
          "resistances":[{"type":"all-damage","value":10,"exceptions":["force","ghost-touch","vitality"],"doubleVs":["non-magical"]}]},
        "perception":{"mod":12},"saves":{"fortitude":{"value":0},"reflex":{"value":-2},"will":{"value":10}}
      },
      "items":[{
        "_id":"eeeeeeeeeeeeeeee","name":"Local Fireball","type":"spell",
        "system":{
          "level":{"value":2},"time":{"value":"2"},"range":{"value":"120 feet"},
          "traits":{"rarity":"uncommon","traditions":["arcane"],"value":["fire"]},
          "area":{"type":"burst","value":20},"defense":{"save":{"statistic":"reflex","basic":true}},
          "duration":{"value":"1 minute","sustained":false},
          "damage":{"local":{"formula":"2d6+1","type":"fire","kinds":["damage"],"materials":[],"applyMod":false}},
          "heightening":{"type":"interval","interval":1,"damage":{"local":"1d6"}},
          "location":{"value":"ffffffffffffffff"},
          "overlays":{"living":{"name":"Local healing option","overlayType":"override","sort":1,"system":{"time":{"value":"2"},"defense":null,"damage":{"local":{"kinds":["healing"]}},"heightening":{"damage":{"local":"1d8+8"}}}}},
          "description":{"value":"<p>This customized spell uses local damage. @UUID[Compendium.pf2e.actions.Item.aaaaaaaaaaaaaaaa] @Unknown[do not execute]</p>"}
        }
      },{
        "_id":"ffffffffffffffff","name":"Arcane Prepared Spells","type":"spellcastingEntry",
        "system":{"spelldc":{"dc":33,"value":23},"prepared":{"value":"prepared"},"tradition":{"value":"arcane"},
          "slots":{"slot2":{"max":1,"prepared":[{"id":"eeeeeeeeeeeeeeee"}]},"slot4":{"max":1,"prepared":[{"id":"eeeeeeeeeeeeeeee"}]}}}
      },{
        "_id":"hhhhhhhhhhhhhhhh","name":"Local Ability","type":"action",
        "system":{"actionType":{"value":"reaction"},"description":{"value":"<p>Embedded ability prose stays with its caster.</p><p><strong>Trigger</strong> The bell rings.</p>"}}
      },{
        "_id":"gggggggggggggggg","name":"River Lore","type":"lore","system":{"mod":{"value":8}}
      }]
    }"#).unwrap();
    let built = f.command(&["index", "build", "--no-embeddings", "--json"], true);
    assert!(
        built.status.success(),
        "{} {}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
    let actor = f.command(&["record", "get", "creatures:dddddddddddddddd"], false);
    assert!(
        actor.status.success(),
        "{}",
        String::from_utf8_lossy(&actor.stderr)
    );
    let actor = String::from_utf8(actor.stdout).unwrap();
    let normalized = actor.split_whitespace().collect::<Vec<_>>().join(" ");
    for expected in [
        "Flavor before mechanics.",
        "Embedded ability prose stays with its caster.",
        "Rank 2: Local Fireball",
        "Rank 4: Local Fireball",
        "Perception: +12",
        "Fortitude: +0",
        "Reflex: -2",
        "Speed: 25 feet",
        "all-damage 10 (except force, ghost-touch, vitality) (double against non-magical)",
        "Spell attack: +23",
        "DC: 33",
        "Tradition: arcane",
        "Preparation: prepared",
        "Lore modifier: +8",
    ] {
        assert!(
            normalized.contains(expected),
            "missing {expected:?} in {actor}"
        );
    }
    assert!(actor.find("Flavor before mechanics.").unwrap() > actor.find("Perception:").unwrap());
    for internal in [
        "atlas record get",
        "Association:",
        "--embedded-path",
        "Authored",
        "Damage [",
    ] {
        assert!(!actor.contains(internal), "{internal}: {actor}");
    }
    let key = "creatures:dddddddddddddddd";
    let focused_ability = f.command(&["record", "get", key, "--section", "abilities"], false);
    assert!(focused_ability.status.success());
    let ability_text = String::from_utf8(focused_ability.stdout).unwrap();
    assert!(ability_text.contains("The bell rings."));
    assert!(ability_text.contains("Navigation:"));
    assert!(!ability_text.contains("Flavor before mechanics."));
    assert!(!ability_text.contains("Local Fireball"));
    let focused_ability = f.data(&["record", "get", key, "--section", "abilities", "--json"]);
    let ability = &focused_ability["results"][0]["value"]["sections"]["abilities"]["entries"][0];
    assert!(
        ability["rules"][0]["text"]
            .as_str()
            .unwrap()
            .contains("The bell rings.")
    );
    let action = f.data(&[
        "record",
        "get",
        "--navigation",
        &ability["navigation"].to_string(),
        "--json",
    ]);
    assert_eq!(
        action["results"][0]["value"]["identity"]["title"],
        "Local Ability"
    );
    let focused = f.data(&[
        "record",
        "get",
        "creatures:dddddddddddddddd",
        "--section",
        "defenses",
        "--section",
        "spellcasting",
        "--json",
    ]);
    let sections = &focused["results"][0]["value"]["sections"];
    assert_eq!(sections["defenses"]["saves"]["fortitude"]["value"], 0);
    let prepared_spell = sections["spellcasting"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["title"] == "Local Fireball")
        .unwrap();
    assert_eq!(
        prepared_spell["facts"]["casting_ranks"],
        serde_json::json!([2, 4])
    );
    assert!(sections.get("strikes").is_none());
    let root = f.data(&[
        "record",
        "get",
        "creatures:dddddddddddddddd",
        "--detail",
        "full",
        "--json",
    ]);
    let root_value = &root["results"][0]["value"];
    assert_eq!(root_value["identity"]["title"], "Local Caster");
    assert!(root_value.get("parent").is_none());
    assert!(root_value.get("record").is_none());
    assert!(root_value.get("presentation").is_none());
    assert!(root_value["content"].get("identity").is_none());
    let expanded = f.command(
        &[
            "record",
            "get",
            "creatures:dddddddddddddddd",
            "--detail",
            "full",
        ],
        false,
    );
    assert!(
        expanded.status.success(),
        "{}",
        String::from_utf8_lossy(&expanded.stderr)
    );
    let expanded = String::from_utf8(expanded.stdout).unwrap();
    assert!(expanded.contains("This customized spell uses local damage"));
    assert!(expanded.contains("Range: 120 feet"));
    assert!(expanded.contains("From Local Caster"));
    assert_eq!(
        expanded
            .matches("Embedded ability prose stays with its caster.")
            .count(),
        1
    );
    assert!(!actor.contains("This customized spell uses local damage"));
    let spell = root["results"][0]["value"]["content"]["body"]["value"]["activities"]["value"]
        .as_array()
        .unwrap()
        .iter()
        .find(|activity| activity["title"] == "Local Fireball")
        .unwrap();
    let navigation = &spell["navigation"];
    let from_full = f.data(&[
        "record",
        "get",
        "--navigation",
        &navigation.to_string(),
        "--detail",
        "summary",
        "--json",
    ]);
    assert_eq!(
        from_full["results"][0]["value"]["identity"]["title"],
        "Local Fireball"
    );
    assert_eq!(navigation["embedded_path"][0]["collection"], "/items");
    assert_eq!(
        navigation["embedded_path"][0]["identity"]["Stable"],
        "eeeeeeeeeeeeeeee"
    );
    let owners = serde_json::to_string(&navigation["embedded_path"]).unwrap();
    let selected = f.command(
        &[
            "record",
            "get",
            "creatures:dddddddddddddddd",
            "--embedded-path",
            &owners,
            "--rank",
            "2",
        ],
        false,
    );
    assert!(
        selected.status.success(),
        "{}",
        String::from_utf8_lossy(&selected.stderr)
    );
    let selected = String::from_utf8(selected.stdout).unwrap();
    for expected in [
        "Local Fireball",
        "From Local Caster",
        "Traditions: arcane",
        "Range: 120 feet",
        "Area: 20 feet burst",
        "2d6+1; fire",
        "Heightening (+1)",
        "Damage increase: 1d6",
        "This customized spell uses local damage",
        "Casting: 2 actions",
        "Changes to base",
        "Defense: cleared (null)",
        "Damage component changes: 2d6+1; fire; kinds: healing",
    ] {
        assert!(
            selected.contains(expected),
            "missing {expected:?} in {selected}"
        );
    }
    assert!(!selected.contains("data-atlas"));
    let json = f.data(&[
        "record",
        "get",
        "creatures:dddddddddddddddd",
        "--embedded-path",
        &owners,
        "--json",
    ]);
    assert_eq!(
        json["results"][0]["value"]["parent"]["title"],
        "Local Caster"
    );
    assert_eq!(
        json["results"][0]["value"]["identity"]["title"],
        "Local Fireball"
    );
    let rules = &json["results"][0]["value"]["rules"][0];
    let link = &rules["links"][0];
    let target = &link["target"]["target"];
    assert_eq!(target["record_key"], "actions:aaaaaaaaaaaaaaaa");
    let linked = f.data(&[
        "record",
        "get",
        "--navigation",
        &target.to_string(),
        "--detail",
        "summary",
        "--json",
    ]);
    assert_eq!(
        linked["results"][0]["value"]["identity"]["record_key"],
        "actions:aaaaaaaaaaaaaaaa"
    );
    for mode in ["summary", "full"] {
        let focused = f.command(
            &[
                "record",
                "get",
                "--navigation",
                &rules["navigation"].to_string(),
                "--detail",
                mode,
            ],
            false,
        );
        assert!(focused.status.success());
        let text = String::from_utf8(focused.stdout).unwrap();
        assert!(text.contains("From Local Caster"));
        assert!(text.contains("This customized spell uses local damage"));
        assert!(!text.contains("Range: 120 feet"));
    }
    assert!(
        json["results"][0]["value"]["facts"]["rank_note"]
            .as_str()
            .unwrap()
            .contains("multiple ranks")
    );
    assert_eq!(json["results"][0]["value"]["facts"]["rank"]["value"], 2);
    assert!(json["results"][0]["value"].get("surface").is_none());
    assert!(json["results"][0]["value"].get("source_json").is_none());
    let heightened = f.data(&[
        "record",
        "get",
        "creatures:dddddddddddddddd",
        "--embedded-path",
        &owners,
        "--rank",
        "5",
        "--json",
    ]);
    let heightened = &heightened["results"][0]["value"];
    assert_eq!(heightened["identity"]["title"], "Local Fireball");
    assert_eq!(heightened["identity"]["level_label"], "Rank 5");
    assert_eq!(heightened["parent"]["title"], "Local Caster");
    assert_eq!(heightened["selected"]["spell_rank"], 5);
    assert_eq!(heightened["facts"]["rank"]["value"], 5);
    let healing = heightened["facts"]["forms"]["value"]
        .as_array()
        .unwrap()
        .iter()
        .find(|form| form["id"] == "living")
        .unwrap();
    assert_eq!(healing["effective_rank"], 5);
    let healing_damage = &healing["changes"]["value"]["damage"]["value"][0];
    assert_eq!(healing_damage["formula"]["value"], "(2d6+1) + 3 × (1d8+8)");
    assert_eq!(
        healing_damage["kinds"]["value"],
        serde_json::json!(["healing"])
    );
    let entry = root["results"][0]["value"]["content"]["body"]["value"]["activities"]["value"]
        .as_array()
        .unwrap()
        .iter()
        .find(|activity| activity["title"] == "Arcane Prepared Spells")
        .unwrap();
    let entry_owners = serde_json::to_string(&entry["navigation"]["embedded_path"]).unwrap();
    let output = f.command(
        &[
            "record",
            "get",
            "creatures:dddddddddddddddd",
            "--embedded-path",
            &entry_owners,
        ],
        false,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    for expected in [
        "Arcane Prepared Spells",
        "Spell attack: +23",
        "DC: 33",
        "Tradition: arcane",
        "Preparation: prepared",
        "From Local Caster",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in {text}");
    }
}
#[test]
fn source_dump_retains_unpresented_data_and_works_without_the_clone() {
    let f = Fixture::new();
    let path = f.root.join("packs/actions/heal.json");
    let authored = fs::read_to_string(&path).unwrap().replace(
        "\"system\":{",
        "\"futureField\":{\"oneOff\":42},\"system\":{",
    );
    fs::write(&path, &authored).unwrap();
    let built = f.command(&["index", "build", "--no-embeddings", "--json"], true);
    assert!(built.status.success());
    // A source dump uses the checked artifact, even after the original file is gone.
    fs::remove_file(&path).unwrap();
    let source = f.data(&["record", "source", "actions:aaaaaaaaaaaaaaaa", "--json"]);
    assert_eq!(source["key"], "actions:aaaaaaaaaaaaaaaa");
    assert!(
        source["provenance"]["path"]
            .as_str()
            .unwrap()
            .ends_with("heal.json")
    );
    assert_eq!(source["provenance"]["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(source["checked_snapshot"]["version"], 1);
    assert!(source["checked_snapshot"]["source_contract"].is_string());
    let snapshot = serde_json::to_string(&source["checked_snapshot"]).unwrap();
    assert!(snapshot.contains("futureField"));
    assert!(snapshot.contains("oneOff"));
    assert!(snapshot.contains("@Check[type:fortitude|dc:23]"));
    assert!(!snapshot.contains("data-atlas-interaction"));
    let reference = f.data(&["record", "get", "actions:aaaaaaaaaaaaaaaa", "--json"]);
    assert!(
        !serde_json::to_string(&reference)
            .unwrap()
            .contains("futureField")
    );
    let human = f.command(&["record", "source", "actions:aaaaaaaaaaaaaaaa"], false);
    assert!(human.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&human.stdout).unwrap(),
        source
    );
    for (key, exit, code) in [
        ("not-a-key", 2, "invalid_record_key"),
        ("actions:absent", 1, "record_not_found"),
        ("macros:bbbbbbbbbbbbbbbb", 1, "record_not_found"),
        ("actions:missing000000001", 1, "record_not_found"),
    ] {
        for json in [false, true] {
            let mut args = vec!["record", "source", key];
            if json {
                args.push("--json");
            }
            let output = f.command(&args, false);
            assert_eq!(output.status.code(), Some(exit), "{key}: {output:?}");
            if json {
                let response: Value = serde_json::from_slice(&output.stdout).unwrap();
                assert_eq!(response["status"], "error");
                assert_eq!(response["error"]["code"], code, "{key}");
            }
        }
    }
}
#[test]
fn ambiguous_names_require_keys_and_graph_errors_keep_candidate_details() {
    let f = Fixture::new();
    let source = fs::read_to_string(f.root.join("packs/actions/heal.json")).unwrap();
    fs::write(
        f.root.join("packs/actions/other.json"),
        source.replace("aaaaaaaaaaaaaaaa", "cccccccccccccccc"),
    )
    .unwrap();
    assert!(
        f.command(&["index", "build", "--no-embeddings", "--json"], true)
            .status
            .success()
    );
    let resolve = f.command(&["record", "resolve", "Treat Wounds", "--json"], false);
    assert!(!resolve.status.success());
    let resolve: Value = serde_json::from_slice(&resolve.stdout).unwrap();
    assert_eq!(resolve["status"], "error");
    assert_eq!(
        resolve["data"]["results"][0]["error"]["code"],
        "record_resolution_ambiguous"
    );
    assert_eq!(
        resolve["data"]["results"][0]["error"]["details"]["total"],
        2
    );
    let graph = f.command(&["graph", "links", "Treat Wounds", "--json"], false);
    assert!(!graph.status.success());
    let graph: Value = serde_json::from_slice(&graph.stdout).unwrap();
    assert_eq!(graph["error"]["code"], "record_resolution_ambiguous");
    let mut candidates = graph["error"]["details"]["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["record_key"].as_str().unwrap())
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    assert_eq!(
        candidates,
        ["actions:aaaaaaaaaaaaaaaa", "actions:cccccccccccccccc"]
    );
    f.data(&["record", "get", "actions:aaaaaaaaaaaaaaaa", "--json"]);
}
#[test]
fn saved_lists_retain_unresolved_snapshots_across_an_artifact_rebuild() {
    let f = Fixture::new();
    f.data(&[
        "lists", "create", "Research", "--slug", "research", "--json",
    ]);
    f.data(&["lists", "add", "research", "Treat Wounds", "--json"]);
    let v = f.data(&["lists", "show", "research", "--json"]);
    assert_eq!(v["items"][0]["status"], "active");
    fs::remove_file(f.root.join("packs/actions/heal.json")).unwrap();
    let o = f.command(&["index", "build", "--no-embeddings", "--json"], true);
    assert!(o.status.success());
    let v = f.data(&["lists", "show", "research", "--json"]);
    assert_eq!(v["items"][0]["status"], "unresolved");
    assert_eq!(v["items"][0]["snapshot"]["title"], "Treat Wounds");
    assert!(v["items"][0].get("record").is_none());
}
#[test]
fn setup_path_modes_preserve_explicit_overrides_and_global_default() {
    let f = Fixture::new();
    let models = f.root.join("models");
    for (arguments, expected_mode) in [
        (vec![], "global"),
        (vec!["--path-mode", "global"], "global"),
        (vec!["--path-mode", "repo"], "repo"),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args(["setup", "--check", "--offline", "--no-embeddings", "--json"])
            .args(arguments)
            .arg("--source")
            .arg(&f.root)
            .arg("--index")
            .arg(&f.index)
            .arg("--embedding-cache-path")
            .arg(&models)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(envelope["status"], "ok");
        let data = &envelope["data"];
        assert_eq!(data["path_mode"], expected_mode);
        assert_eq!(data["paths"]["source"], f.root.to_string_lossy().as_ref());
        assert_eq!(data["paths"]["index"], f.index.to_string_lossy().as_ref());
        assert_eq!(
            data["paths"]["embedding_cache"],
            models.to_string_lossy().as_ref()
        );
    }
}

#[test]
fn setup_check_distinguishes_input_drift_from_force_and_first_build() {
    let fixture = Fixture::new();
    let before = fs::read(&fixture.index).unwrap();
    let check = |index: &std::path::Path, extra: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .args(["setup", "--check", "--offline", "--no-embeddings", "--json"])
            .args(extra)
            .arg("--source")
            .arg(&fixture.root)
            .arg("--index")
            .arg(index)
            .arg("--embedding-cache-path")
            .arg(fixture.root.join("models"))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["status"], "ok");
        let reasons = result["data"]["not_ready_reasons"].as_array().unwrap();
        let build = reasons
            .iter()
            .find(|r| r["action"] == "build_index")
            .unwrap();
        assert_eq!(build["status"], "planned");
        build["code"].as_str().unwrap().to_string()
    };
    fs::write(
        fixture.root.join("packs/actions/heal.json"),
        r#"{"_id":"aaaaaaaaaaaaaaaa","name":"New name","type":"action","system":{}}"#,
    )
    .unwrap();
    assert_eq!(
        check(&fixture.index, &[]),
        "artifact_stale_source_signature"
    );
    assert_eq!(
        check(&fixture.index, &["--force"]),
        "force_rebuild_requested"
    );
    let missing = fixture.root.join("new.sqlite");
    assert_eq!(check(&missing, &[]), "action_planned");
    assert!(!missing.exists());
    assert!(fs::read(&fixture.index).unwrap() == before);
}

#[test]
fn setup_check_and_cache_cleanup_preserve_workspace_and_saved_state() {
    let f = Fixture::new();
    f.data(&["lists", "create", "Keep", "--slug", "keep", "--json"]);
    let before = fs::read(&f.index).unwrap();
    let check = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args([
            "setup",
            "--check",
            "--offline",
            "--no-embeddings",
            "--json",
            "--source",
        ])
        .arg(&f.root)
        .arg("--index")
        .arg(&f.index)
        .arg("--embedding-cache-path")
        .arg(f.root.join("models"))
        .output()
        .unwrap();
    let check: Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(check["status"], "ok");
    assert_eq!(check["data"]["check"], true);
    assert!(
        fs::read(&f.index).unwrap() == before,
        "check changed workspace bytes"
    );
    let models = f.root.join("models");
    fs::create_dir_all(&models).unwrap();
    fs::write(models.join("cached-model"), "cache").unwrap();
    let rejected = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args([
            "setup",
            "--build-embeddings-locally",
            "--embedding-cache-path",
        ])
        .arg(&models)
        .args(["clean", "--embeddings", "--json"])
        .output()
        .unwrap();
    assert_eq!(rejected.status.code(), Some(2));
    assert!(models.join("cached-model").is_file());
    for preview in [true, false] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_atlas"));
        command
            .args(["setup", "--index"])
            .arg(&f.index)
            .arg("--source")
            .arg(&f.root)
            .arg("--embedding-cache-path")
            .arg(&models)
            .args(["clean", "--embeddings", "--json"]);
        if preview {
            command.arg("--check");
        }
        let clean = command.output().unwrap();
        assert!(
            clean.status.success(),
            "{} {}",
            String::from_utf8_lossy(&clean.stdout),
            String::from_utf8_lossy(&clean.stderr)
        );
        let clean: Value = serde_json::from_slice(&clean.stdout).unwrap();
        assert_eq!(
            clean["data"]["targets"][0]["status"],
            if preview { "planned" } else { "removed" }
        );
        assert_eq!(models.exists(), preview);
        assert!(
            fs::read(&f.index).unwrap() == before,
            "cache cleanup changed workspace bytes"
        );
    }
    // A source checkout containing the workspace must never be removed, even
    // when the caller explicitly confirms all-target cleanup.
    for preview in [true, false] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_atlas"));
        command
            .args(["setup", "--index"])
            .arg(&f.index)
            .arg("--source")
            .arg(&f.root)
            .arg("--embedding-cache-path")
            .arg(&models)
            .args(["clean", "--all", "--yes", "--json"]);
        if preview {
            command.arg("--check");
        }
        let clean = command.output().unwrap();
        assert!(!clean.status.success());
        let clean: Value = serde_json::from_slice(&clean.stdout).unwrap();
        assert_eq!(clean["data"]["targets"][0]["status"], "failed");
        assert!(
            clean["data"]["targets"][0]["reason"]
                .as_str()
                .unwrap()
                .contains("workspace")
        );
        assert!(f.index.exists());
        assert!(f.root.join("packs/actions/heal.json").exists());
        assert_eq!(
            f.data(&["lists", "show", "keep", "--json"])["list"]["name"],
            "Keep"
        );
    }
}
#[test]
fn keyword_only_cli_defaults_to_fts_and_rejects_explicit_semantic_requests() {
    let fixture = Fixture::new();
    let search = fixture.data(&["search", "Treat Wounds", "--json"]);
    assert_eq!(search["mode"]["mode"], "lexical");
    assert_eq!(search["result_detail"], "records");
    let preview = fixture.data(&["search", "Treat Wounds", "--detail", "preview", "--json"]);
    let full = fixture.data(&["search", "Treat Wounds", "--detail", "full", "--json"]);
    assert_eq!(preview["result_detail"], "compact");
    assert_eq!(full["result_detail"], "evidence");
    assert_eq!(search["page"], full["page"]);
    assert_eq!(preview["page"], full["page"]);
    for page in [&search, &preview, &full] {
        assert_eq!(page["rows"].as_array().unwrap().len(), 1);
        let row = &page["rows"][0];
        assert!(row.get("navigation").is_none());
        assert!(row.get("open_args").is_none());
        assert_eq!(row["record"]["record_key"], "actions:aaaaaaaaaaaaaaaa");
    }
    let row = &search["rows"][0];
    assert!(row.get("best_match").is_none());
    assert!(row.get("relationship_evidence").is_none());
    let preview = &preview["rows"][0];
    let full = &full["rows"][0];
    let witnesses = full["matches"].as_array().unwrap();
    let best = witnesses
        .iter()
        .find(|witness| !witness["preview"].is_null())
        .or_else(|| witnesses.first())
        .unwrap();
    for field in ["label", "preview", "lane", "navigation"] {
        assert_eq!(preview["best_match"].get(field), best.get(field));
    }
    let text = fixture.command(&["search", "Defined Fever"], false);
    assert!(text.status.success());
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.contains("Treat Wounds"));
    assert!(!text.contains("Defined Fever"));
    assert!(!text.contains("atlas record get"));
    for args in [
        vec!["search", "--detail", "standard", "--json"],
        vec!["search", "--retrieval", "fts", "--json"],
    ] {
        assert_eq!(fixture.command(&args, false).status.code(), Some(2));
    }
    for blank in ["", "   "] {
        let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .args(["search", "--retrieval", "fts", "--json", "--index"])
            .arg(fixture.index.join("unusable"))
            .args(["--", blank])
            .output()
            .unwrap();
        let response: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.code(), Some(2), "{response}");
        assert_eq!(response["error"]["code"], "invalid_input");
    }
    for options in [["--retrieval", "hybrid"], ["--search-profile", "bge-base"]] {
        let result = fixture.command(
            &["search", "Treat Wounds", "--json", options[0], options[1]],
            false,
        );
        assert!(!result.status.success());
        let envelope: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(
            envelope["error"]["code"], "vector_readiness_required",
            "{envelope}"
        );
    }
}

#[test]
fn detailed_search_reopens_secondary_passages_and_rejects_a_stale_address() {
    let f = Fixture::new();
    let path = f.root.join("packs/actions/heal.json");
    let mut source: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    source["system"]["description"]["value"] =
        "<h2>Fever Signs</h2><p>Chills and aches.</p><h2>Fever Duration</h2><p>Two days.</p>"
            .into();
    fs::write(path, serde_json::to_vec(&source).unwrap()).unwrap();
    assert!(
        f.command(&["index", "build", "--no-embeddings", "--json"], true)
            .status
            .success()
    );
    let page = f.data(&["search", "fever", "--detail", "full", "--json"]);
    let row = &page["rows"][0];
    for group in ["matches", "matching_sections"] {
        let mut navigation = row[group][1]["navigation"].clone();
        assert_ne!(
            navigation["passage"], row[group][0]["navigation"]["passage"],
            "{group}"
        );
        assert_eq!(
            navigation["artifact_generation"],
            page["artifact_generation"]
        );
        let selected = f.data(&[
            "record",
            "get",
            "--navigation",
            &navigation.to_string(),
            "--json",
        ]);
        assert_eq!(
            selected["results"][0]["value"]["selected"]["passage"],
            navigation["passage"]
        );
        navigation["artifact_generation"] = "stale".into();
        let failed = f.command(
            &[
                "record",
                "get",
                "--navigation",
                &navigation.to_string(),
                "--json",
            ],
            false,
        );
        assert!(!failed.status.success());
        let body: Value = serde_json::from_slice(&failed.stdout).unwrap();
        assert_eq!(
            body["data"]["results"][0]["error"]["code"],
            "artifact_generation_changed"
        );
    }
}

#[test]
fn lexical_input_errors_allow_correction_and_preserve_collection_errors() {
    let f = Fixture::new();
    let boundary = "é".repeat(8192);
    let too_long = format!("{boundary}a");
    for mode in ["fts", "hybrid"] {
        for (query, reason) in [
            ("\"Treat", "unclosed_phrase"),
            (too_long.as_str(), "lexical_text_too_long"),
        ] {
            let output = f.command(&["search", query, "--retrieval", mode, "--json"], false);
            assert_eq!(output.status.code(), Some(2));
            let response: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(response["error"]["code"], "invalid_request");
            assert_eq!(response["error"]["details"]["reason"], reason);
        }
    }
    assert_eq!(
        f.data(&["search", &boundary, "--retrieval", "fts", "--json"])["page"]["total"],
        0
    );
    assert_eq!(
        f.data(&["search", "\"Treat Wounds\"", "--retrieval", "fts", "--json"])["page"]["total"],
        1
    );

    // A real incompatible workspace still needs a compatible release.
    let db = rusqlite::Connection::open(&f.index).unwrap();
    db.pragma_update(None, "user_version", 9999).unwrap();
    drop(db);
    let output = f.command(&["search", "Treat", "--retrieval", "fts", "--json"], false);
    assert_eq!(output.status.code(), Some(3));
    let failure: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(failure["error"]["code"], "artifact_incompatible");
}

#[test]
fn unsupported_cel_and_inconsistent_workspace_schema_fail_closed() {
    let f = Fixture::new();
    let o = f.command(
        &["search", "--where", "defenses.hp.maximum + 1 > 2", "--json"],
        false,
    );
    assert!(!o.status.success());
    let error: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(error["error"]["code"], "filter_invalid");
    let db = rusqlite::Connection::open(&f.index).unwrap();
    let migration_count: u64 = db
        .query_row("SELECT count(*) FROM schema_migrations", [], |row| {
            row.get(0)
        })
        .unwrap();
    db.pragma_update(None, "user_version", 0).unwrap();
    drop(db);
    let o = f.command(&["index", "check", "--no-embeddings", "--json"], false);
    assert_eq!(o.status.code(), Some(3));
    let response: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(response["error"]["code"], "artifact_incompatible");
    let output = format!(
        "{} {}",
        String::from_utf8_lossy(&o.stderr),
        String::from_utf8_lossy(&o.stdout)
    );
    assert!(output.contains("schema"), "{output}");
    assert!(
        !output.contains("rebuild"),
        "corruption must not suggest destructive rebuild: {output}"
    );
    let db = rusqlite::Connection::open(&f.index).unwrap();
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
            .unwrap(),
        0
    );
    assert!(
        db.query_row("SELECT count(*) FROM records", [], |r| r.get::<_, u64>(0))
            .unwrap()
            > 0
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM schema_migrations", [], |r| r
            .get::<_, u64>(0))
            .unwrap(),
        migration_count
    );
}

#[test]
#[ignore = "requires pinned local Base/Gemma assets; bounded normal CLI setup/search/progress"]
fn actual_profile_setup_preserves_manifest_defaults_and_reports_cache_heavy_progress() {
    use atlas_embedding_contract::{EmbeddingModelId, EmbeddingRuntimeConfig};
    let cache = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .map(|p| p.join(".cache/hf-models"))
        .find(|p| {
            EmbeddingRuntimeConfig::new(EmbeddingModelId::EmbeddingGemma300M, p)
                .model_dir()
                .join("onnx/model.onnx_data")
                .is_file()
        })
        .unwrap();
    let f = Fixture::new();
    let isolated_root = f.root.join("gemma-only-cache");
    let gemma = EmbeddingRuntimeConfig::new(EmbeddingModelId::EmbeddingGemma300M, &isolated_root);
    let original = EmbeddingRuntimeConfig::new(EmbeddingModelId::EmbeddingGemma300M, &cache);
    for file in atlas_embedding_contract::required_embedding_model_cache_files(&gemma) {
        fs::create_dir_all(file.local_path.parent().unwrap()).unwrap();
        fs::hard_link(original.model_dir().join(file.source_path), file.local_path).unwrap();
    }
    let baseline = atlas_embedding_contract::baseline_tokenizer_cache_file(&isolated_root);
    fs::create_dir_all(baseline.local_path.parent().unwrap()).unwrap();
    fs::copy(
        atlas_embedding_contract::baseline_tokenizer_cache_file(&cache).local_path,
        baseline.local_path,
    )
    .unwrap();
    assert!(
        !EmbeddingRuntimeConfig::new(EmbeddingModelId::BgeBaseEnV15, &isolated_root)
            .model_dir()
            .join("onnx/model.onnx")
            .exists()
    );
    let fingerprint = atlas_ingest::compute_source_fingerprint(&f.root, None)
        .unwrap()
        .value;
    let setup = |model_cache: &std::path::Path, profiles: &[&str], mode: &str| {
        let mut command = f.isolated_repo_command();
        command
            .args([
                "--progress",
                mode,
                "setup",
                "--path-mode",
                "repo",
                "--offline",
                "--json",
            ])
            .arg("--source")
            .arg(&f.root)
            .arg("--index")
            .arg(&f.index)
            .arg("--embedding-cache-path")
            .arg(model_cache);
        for profile in profiles {
            command.args(["--search-profile", profile]);
        }
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let json: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(json["status"], "ok");
        (
            json["data"].clone(),
            String::from_utf8(output.stderr).unwrap(),
        )
    };
    let (first, progress) = setup(&isolated_root, &["embeddinggemma"], "always");
    assert!(!f.root.join(".cache/reference-supplements").exists());
    assert_eq!(first["path_mode"], "repo");
    assert_eq!(first["build"]["source_fingerprint"], fingerprint);
    assert_eq!(first["search_profiles"].as_array().unwrap().len(), 1);
    assert_eq!(first["search_profiles"][0]["profile_id"], "embeddinggemma");
    let inferred = first["build"]["inferred_inputs"].as_u64().unwrap();
    assert!(inferred > 0);
    eprintln!("Gemma-only normal setup: {}", first["build"]["profiles"]);
    assert!(progress.contains("Generating EmbeddingGemma embeddings"));
    let generation = progress
        .lines()
        .filter(|line| line.contains("Generating EmbeddingGemma embeddings"))
        .collect::<Vec<_>>();
    assert!(
        generation
            .iter()
            .any(|line| line.ends_with(&format!(" · {inferred} unique passages"))),
        "generation reports its final checkpoint count: {generation:?}"
    );
    assert!(
        generation
            .iter()
            .all(|line| !line.contains('/') && !line.contains("ETA")),
        "streamed generation has no invented total or ETA"
    );
    assert!(!progress.contains("occurrences"));
    assert!(
        progress.lines().count() < 100,
        "tiny build progress must be bounded"
    );
    let cache_text = isolated_root.to_str().unwrap();
    let result = f.data(&[
        "search",
        "Defined Fever",
        "--retrieval",
        "vector",
        "--embedding-cache-path",
        cache_text,
        "--json",
    ]);
    assert_eq!(result["search_profile"], "embeddinggemma");
    eprintln!("Gemma-only omitted search selection resolved embeddinggemma");
    let missing = f.command(
        &[
            "search",
            "Defined Fever",
            "--retrieval",
            "vector",
            "--search-profile",
            "bge-base",
            "--embedding-cache-path",
            cache_text,
            "--json",
        ],
        false,
    );
    assert!(
        !missing.status.success(),
        "explicit absent profile cannot fall back"
    );
    assert!(String::from_utf8_lossy(&missing.stdout).contains("bge-base"));
    let (preserved, _) = setup(&isolated_root, &[], "always");
    assert_eq!(
        preserved["search_profiles"][0]["profile_id"],
        "embeddinggemma"
    );
    assert!(preserved["build"].is_null());
    let silent = f.command(
        &["--progress", "never", "index", "validate", "--json"],
        false,
    );
    assert!(silent.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&silent.stdout).unwrap()["status"],
        "ok"
    );
    let silent = String::from_utf8(silent.stderr).unwrap();
    assert!(
        silent.trim().is_empty(),
        "disabled progress must stay off stderr"
    );
    let (both, progress) = setup(&cache, &["bge-base", "embeddinggemma"], "always");
    assert_eq!(both["search_profiles"].as_array().unwrap().len(), 2);
    let reused = both["build"]["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["profile_id"] == "embeddinggemma")
        .unwrap();
    assert_eq!(reused["inferred_inputs"], 0);
    assert!(reused["reused_inputs"].as_u64().unwrap() > 0);
    assert!(
        progress.contains("Checking saved EmbeddingGemma embeddings")
            && !progress.contains("Generating EmbeddingGemma embeddings")
            && !progress.contains("0/0"),
        "{progress}"
    );
    eprintln!(
        "Both-profile setup with Gemma zero-inference reuse: {}",
        both["build"]["profiles"]
    );
    let source = f.root.join("packs/actions/heal.json");
    let before = fs::read_to_string(&source).unwrap();
    fs::write(
        source,
        before.replace(
            "unique explanatory prose phrase",
            "changed source prose with additional mechanics",
        ),
    )
    .unwrap();
    let (updated, _) = setup(&cache, &[], "always");
    assert_eq!(updated["search_profiles"].as_array().unwrap().len(), 2);
    assert_eq!(updated["build"]["profiles"].as_array().unwrap().len(), 2);
    assert!(
        updated["build"]["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["inferred_inputs"].as_u64().unwrap() > 0)
    );
    eprintln!(
        "Omitted-profile source update preserved both: {}",
        updated["build"]["profiles"]
    );
    let implicit = f.data(&[
        "search",
        "additional mechanics",
        "--retrieval",
        "vector",
        "--embedding-cache-path",
        cache.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(implicit["search_profile"], "bge-base");
}

#[test]
fn cli_batch_contract_preserves_inputs_and_classifies_failures() {
    let f = Fixture::new();
    let output = f.command(
        &[
            "record",
            "get",
            "actions:aaaaaaaaaaaaaaaa",
            "actions:missing000000001",
            "not-a-key",
            "actions:aaaaaaaaaaaaaaaa",
            "--json",
        ],
        false,
    );
    assert_eq!(output.status.code(), Some(2));
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    let data = &envelope["data"];
    assert_eq!(envelope["status"], "partial");
    assert!(data.get("counts").is_none());
    assert!(data.get("partial").is_none());
    assert_eq!(data["results"].as_array().unwrap().len(), 4);
    assert_eq!(data["results"][0]["status"], "ok");
    assert_eq!(data["results"][1]["error"]["code"], "record_not_found");
    assert_eq!(data["results"][2]["error"]["code"], "invalid_record_key");
    assert_eq!(data["results"][0], data["results"][3]);
    let misses = f.command(
        &[
            "record",
            "get",
            "actions:missing000000001",
            "actions:missing000000002",
            "--json",
        ],
        false,
    );
    assert_eq!(misses.status.code(), Some(1));
    let misses: Value = serde_json::from_slice(&misses.stdout).unwrap();
    assert_eq!(misses["status"], "error");
    assert_eq!(misses["data"]["results"].as_array().unwrap().len(), 2);
    assert!(
        misses["data"]["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["error"]["code"] == "record_not_found")
    );
    for json in [false, true] {
        let mut args = vec!["graph", "links", "No Such Record"];
        if json {
            args.push("--json");
        }
        assert_eq!(f.command(&args, false).status.code(), Some(1));
    }
}

#[test]
fn record_batch_success_and_resolution_misses_have_honest_envelopes() {
    let f = Fixture::new();
    let success = f.data(&["record", "get", "actions:aaaaaaaaaaaaaaaa", "--json"]);
    assert_eq!(success["results"][0]["input"], "actions:aaaaaaaaaaaaaaaa");
    assert_eq!(
        success["results"][0]["value"]["identity"]["title"],
        "Treat Wounds"
    );
    let value = &success["results"][0]["value"];
    assert!(value.get("record").is_none());
    assert!(value.get("presentation").is_none());
    assert!(value.get("parent").is_none());
    assert!(value["content"].get("identity").is_none());
    assert!(
        value["rules"][0]["text"]
            .as_str()
            .unwrap()
            .contains("unique explanatory prose")
    );
    let output = f.command(
        &[
            "record",
            "resolve",
            "Treat Wounds",
            "No Such Record",
            "Treat Wounds",
            "--json",
        ],
        false,
    );
    assert_eq!(output.status.code(), Some(1));
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["status"], "partial");
    let results = response["data"]["results"].as_array().unwrap();
    assert_eq!(results.len(), 3);
    assert_eq!(results[0], results[2]);
    assert_eq!(results[1]["error"]["code"], "record_resolution_miss");
    assert_eq!(results[1]["error"]["details"]["total"], 0);
}

#[test]
fn record_batch_terminal_continues_after_misses_and_invalid_inputs() {
    let f = Fixture::new();
    for detail in ["summary", "standard", "full"] {
        let output = f.command(
            &[
                "record",
                "get",
                "actions:missing000000001",
                "not-a-key",
                "actions:aaaaaaaaaaaaaaaa",
                "--detail",
                detail,
            ],
            false,
        );
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stdout).contains("Treat Wounds"));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("actions:missing000000001"));
        assert!(stderr.contains("not-a-key"));
        let hints: Vec<_> = stderr
            .lines()
            .filter(|line| line.starts_with("Resolve by name:"))
            .collect();
        assert_eq!(hints.len(), 1, "{stderr}");
        assert!(hints[0].ends_with("-- not-a-key"));
    }
}

#[test]
fn record_get_name_hint_preserves_a_quoted_workspace_and_option_like_name() {
    let mut f = Fixture::new();
    let renamed = f.root.join("my workspace.sqlite");
    fs::rename(&f.index, &renamed).unwrap();
    f.index = renamed;
    let name = "-Tovin's Blade";
    let output = f
        .isolated_repo_command()
        .args(["record", "get", "--path-mode", "repo", "--index"])
        .arg(&f.index)
        .args(["--", name])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    let hint = stderr
        .lines()
        .find_map(|line| line.strip_prefix("Resolve by name: "))
        .unwrap();
    let quoted_name = if cfg!(windows) {
        "'-Tovin''s Blade'"
    } else {
        "'-Tovin'\"'\"'s Blade'"
    };
    assert!(
        hint.ends_with(&format!("--path-mode=repo -- {quoted_name}")),
        "{hint}"
    );
    assert!(hint.contains("my workspace.sqlite'"), "{hint}");
}

#[test]
fn unavailable_workspace_is_one_whole_command_error() {
    let mut f = Fixture::new();
    f.index = f.root.join("unavailable.sqlite");
    for args in [
        vec![
            "record",
            "get",
            "actions:aaaaaaaaaaaaaaaa",
            "actions:bbbbbbbbbbbbbbbb",
        ],
        vec!["record", "resolve", "Treat Wounds", "Other"],
        vec!["graph", "links", "Treat Wounds"],
    ] {
        for json in [false, true] {
            let mut args = args.clone();
            if json {
                args.push("--json");
            }
            let output = f.command(&args, false);
            assert_eq!(output.status.code(), Some(3));
            if json {
                let response: Value = serde_json::from_slice(&output.stdout).unwrap();
                assert_eq!(response["status"], "error");
                assert_eq!(response["error"]["code"], "setup_required");
                assert!(response.get("data").is_none());
            }
        }
    }
}

#[test]
fn index_build_classifies_configuration_and_workspace_errors() {
    let fixture = Fixture::new();
    let invalid = fixture.command(
        &[
            "index",
            "build",
            "--locale",
            " ",
            "--no-embeddings",
            "--json",
        ],
        true,
    );
    assert_eq!(invalid.status.code(), Some(2));
    let error: Value = serde_json::from_slice(&invalid.stdout).unwrap();
    assert_eq!(error["error"]["code"], "invalid_input");

    let unusable = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args(["index", "build", "--no-embeddings", "--json", "--output"])
        .arg(fixture.index.join("nested.sqlite"))
        .arg("--source")
        .arg(&fixture.root)
        .output()
        .unwrap();
    assert_eq!(unusable.status.code(), Some(3));
    let error: Value = serde_json::from_slice(&unusable.stdout).unwrap();
    assert_eq!(error["error"]["code"], "index_build_failed");
}

#[test]
fn lists_create_batch_preserves_input_outcomes_and_rejects_existing_slug() {
    let f = Fixture::new();
    let out = f.command(
        &[
            "lists",
            "create",
            "Research",
            "--slug",
            "research",
            "--record",
            "actions:aaaaaaaaaaaaaaaa",
            "--record",
            "Treat Wounds",
            "--record",
            "No such action",
            "--json",
        ],
        false,
    );
    assert_eq!(out.status.code(), Some(1));
    let result: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["status"], "partial");
    let data = &result["data"];
    assert_eq!(data["created"], true);
    assert_eq!(data["retry_inputs"], serde_json::json!(["No such action"]));
    assert_eq!(data["added_count"], 1);
    assert_eq!(data["already_present_count"], 1);
    assert_eq!(data["failed_count"], 1);
    assert_eq!(data["items"][2]["input"], "No such action");
    let before = f.data(&["lists", "show", "research", "--json"]);
    let duplicate = f.command(
        &[
            "lists",
            "create",
            "Replacement",
            "--slug",
            "research",
            "--record",
            "actions:aaaaaaaaaaaaaaaa",
            "--json",
        ],
        false,
    );
    assert_eq!(duplicate.status.code(), Some(2));
    assert_eq!(f.data(&["lists", "show", "research", "--json"]), before);
}

#[test]
fn list_batch_failure_keeps_created_list_and_exports_never_clobber() {
    let f = Fixture::new();
    let create = f.command(
        &[
            "lists",
            "create",
            "Unfilled",
            "--record",
            "Missing item",
            "--json",
        ],
        false,
    );
    assert_eq!(create.status.code(), Some(1));
    let reply: Value = serde_json::from_slice(&create.stdout).unwrap();
    assert_eq!(reply["status"], "error");
    assert_eq!(reply["data"]["created"], true);
    let key = reply["data"]["list_key"].as_str().unwrap();
    let added = f.data(&["lists", "add", key, "Treat Wounds", "--json"]);
    assert_eq!(added["created"], false);
    let path = f.root.join("competing-export.json");
    std::thread::scope(|scope| {
        let export = || {
            f.command(
                &[
                    "lists",
                    "export",
                    "unfilled",
                    "--output",
                    path.to_str().unwrap(),
                ],
                false,
            )
        };
        let first = scope.spawn(export);
        let second = export();
        assert_ne!(
            first.join().unwrap().status.success(),
            second.status.success()
        );
    });
    let original = fs::read(&path).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&original).unwrap()["items"][0]["record_key"],
        "actions:aaaaaaaaaaaaaaaa"
    );
    f.data(&["lists", "remove", key, "Treat Wounds", "--json"]);
    assert!(
        !f.command(
            &[
                "lists",
                "export",
                "unfilled",
                "--output",
                path.to_str().unwrap()
            ],
            false
        )
        .status
        .success()
    );
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn lists_create_rolls_back_list_when_item_storage_fails() {
    let f = Fixture::new();
    rusqlite::Connection::open(&f.index).unwrap().execute_batch(
        "CREATE TRIGGER reject_saved_item BEFORE INSERT ON saved_list_items BEGIN SELECT RAISE(ABORT, 'injected item failure'); END;"
    ).unwrap();
    let out = f.command(
        &[
            "lists",
            "create",
            "Research",
            "--slug",
            "research",
            "--record",
            "actions:aaaaaaaaaaaaaaaa",
            "--json",
        ],
        false,
    );
    assert_eq!(out.status.code(), Some(3));
    assert!(
        f.data(&["lists", "ls", "--json"])["lists"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn blank_names_reject_cli_writes_and_portable_replacements_atomically() {
    let f = Fixture::new();
    let rejected = |args: &[&str]| {
        let output = f.command(args, false);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        let body: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(body["error"]["code"], "invalid_request", "{body}");
    };
    rejected(&[
        "lists",
        "create",
        " ",
        "--record",
        "actions:aaaaaaaaaaaaaaaa",
        "--json",
    ]);
    f.data(&[
        "lists",
        "create",
        "Patrol",
        "--record",
        "actions:aaaaaaaaaaaaaaaa",
        "--json",
    ]);
    f.data(&["encounters", "create", "Patrol", "--json"]);
    for (collection, name_path, import_flag) in [
        ("lists", "/list/name", "--id"),
        ("encounters", "/snapshot/encounter/name", "--slug"),
    ] {
        rejected(&[collection, "create", "\t", "--json"]);
        rejected(&[collection, "edit", "patrol", "--name", "  ", "--json"]);
        let export = |slug: &str| {
            let output = f.command(&[collection, "export", slug], false);
            assert!(output.status.success(), "{output:?}");
            serde_json::from_slice::<Value>(&output.stdout).unwrap()
        };
        let mut document = export("patrol");
        assert_eq!(document.pointer(name_path).unwrap(), "Patrol");
        let file = f.root.join(format!("{collection}.json"));
        let input = file.to_str().unwrap();
        *document.pointer_mut(name_path).unwrap() = " \t".into();
        if collection == "lists" {
            document["items"] = serde_json::json!([]);
        }
        fs::write(&file, serde_json::to_vec(&document).unwrap()).unwrap();
        rejected(&[collection, "import", input, import_flag, "copy", "--json"]);
        if collection == "lists" {
            rejected(&[collection, "import", input, "--replace", "--json"]);
            let original = export("patrol");
            assert_eq!(original["list"]["name"], "Patrol");
            assert_eq!(
                original["items"][0]["record_key"],
                "actions:aaaaaaaaaaaaaaaa"
            );
        }
        *document.pointer_mut(name_path).unwrap() = "Repaired title".into();
        fs::write(&file, serde_json::to_vec(&document).unwrap()).unwrap();
        f.data(&[collection, "import", input, import_flag, "copy", "--json"]);
        assert_eq!(export("copy").pointer(name_path).unwrap(), "Repaired title");
    }
}

#[test]
fn list_edit_flags_preserve_omitted_metadata_and_support_explicit_clears() {
    let f = Fixture::new();
    let original = f.data(&[
        "lists",
        "create",
        "Research",
        "--slug",
        "research",
        "--description",
        "Prepared notes",
        "--tag",
        "Planning",
        "--json",
    ]);
    let key = original["list_key"].as_str().unwrap();
    let renamed = f.data(&[
        "lists",
        "edit",
        key,
        "--id",
        "new-research",
        "--name",
        "Updated research",
        "--json",
    ]);
    assert_eq!(renamed["list"]["list_key"], key);
    assert_eq!(renamed["list"]["slug"], "new-research");
    assert_eq!(renamed["list"]["description"], "Prepared notes");
    assert_eq!(renamed["list"]["tags"], serde_json::json!(["Planning"]));

    let cleared = f.data(&[
        "lists",
        "edit",
        "new-research",
        "--clear-description",
        "--clear-tags",
        "--json",
    ]);
    assert_eq!(cleared["list"]["name"], "Updated research");
    assert!(cleared["list"].get("description").is_none());
    assert_eq!(cleared["list"]["tags"], serde_json::json!([]));
    assert_eq!(
        f.data(&["lists", "edit", key, "--json"]),
        cleared,
        "an edit with no flags does not touch saved metadata or its timestamp"
    );
}

#[test]
fn list_notes_edit_clear_and_preserve_unavailable_entries_and_exports() {
    let f = Fixture::new();
    f.data(&[
        "lists",
        "create",
        "Research",
        "--slug",
        "research",
        "--record",
        "Treat Wounds",
        "--json",
    ]);
    let saved = f.data(&[
        "lists",
        "note",
        "research",
        "actions:aaaaaaaaaaaaaaaa",
        "--text",
        "Useful for recovery",
        "--json",
    ]);
    assert_eq!(saved["note"], "Useful for recovery");
    let sorted_snapshot = || {
        f.data(&[
            "lists",
            "show",
            "research",
            "--sort",
            "random",
            "--seed",
            "4",
            "--no-records",
            "--json",
        ])
    };
    let keys = f.data(&[
        "lists",
        "show",
        "research",
        "--sort",
        "random",
        "--seed",
        "4",
        "--keys-only",
        "--json",
    ]);
    let active = sorted_snapshot();
    assert_eq!(
        keys["record_keys"],
        serde_json::json!(["actions:aaaaaaaaaaaaaaaa"])
    );
    assert_eq!(keys["sort"], active["sort"]);
    assert_eq!(active["items"][0]["status"], "active");
    assert!(active["items"][0].get("record").is_none());
    let saved_order = f.data(&["lists", "show", "research", "--no-records", "--json"]);
    assert_eq!(saved_order["items"][0]["status"], "unchecked");
    let before = f.data(&["lists", "show", "research", "--json"]);
    fs::remove_file(f.root.join("packs/actions/heal.json")).unwrap();
    assert!(
        f.command(&["index", "build", "--no-embeddings", "--json"], true)
            .status
            .success()
    );
    f.data(&[
        "lists",
        "note",
        "research",
        "actions:aaaaaaaaaaaaaaaa",
        "--text",
        "Still useful context",
        "--json",
    ]);
    let after = f.data(&["lists", "show", "research", "--json"]);
    assert_eq!(
        after["items"][0]["record_key"],
        before["items"][0]["record_key"]
    );
    assert!(after["items"][0].get("position").is_none());
    assert_eq!(after["items"][0]["status"], "unresolved");
    assert_eq!(after["items"][0]["note"], "Still useful context");
    assert_eq!(sorted_snapshot()["items"], after["items"]);
    let exported = f.command(&["lists", "export", "research"], false);
    let document: Value = serde_json::from_slice(&exported.stdout).unwrap();
    assert_eq!(document["items"][0]["note"], "Still useful context");
    f.data(&[
        "lists",
        "note",
        "research",
        "actions:aaaaaaaaaaaaaaaa",
        "--clear",
        "--json",
    ]);
    assert!(
        f.data(&["lists", "show", "research", "--json"])["items"][0]
            .get("note")
            .is_none()
    );
}

#[test]
fn saved_list_v1_import_is_rejected_before_replacement() {
    let f = Fixture::new();
    f.data(&[
        "lists",
        "create",
        "Portable",
        "--slug",
        "portable",
        "--record",
        "Treat Wounds",
        "--json",
    ]);
    f.data(&[
        "lists",
        "note",
        "portable",
        "actions:aaaaaaaaaaaaaaaa",
        "--text",
        "Keep this note",
        "--json",
    ]);
    let before = f.command(&["lists", "export", "portable"], false);
    let original: Value = serde_json::from_slice(&before.stdout).unwrap();
    assert_eq!(original["version"], 2);
    let obsolete = f.root.join("obsolete.json");
    fs::write(&obsolete, r#"{"format":"pf2e-atlas.saved-list","version":1,"exported_at":"2026-11-07T00:00:00Z","list":{"id":"portable","name":"Wrong list"},"items":[]}"#).unwrap();
    let rejected = f.command(
        &[
            "lists",
            "import",
            obsolete.to_str().unwrap(),
            "--replace",
            "--json",
        ],
        false,
    );
    assert_eq!(rejected.status.code(), Some(2));
    let error: Value = serde_json::from_slice(&rejected.stdout).unwrap();
    assert_eq!(error["error"]["code"], "invalid_request");
    assert!(
        error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("unsupported saved-list import version")
    );
    let after = f.command(&["lists", "export", "portable"], false);
    let after: Value = serde_json::from_slice(&after.stdout).unwrap();
    assert_eq!(after["list"], original["list"]);
    assert_eq!(after["items"], original["items"]);
}

#[test]
fn inaccessible_workspace_lock_does_not_report_setup_required() {
    let f = Fixture::new();
    let lock = f.index.with_extension("sqlite.access.lock");
    fs::remove_file(&lock).unwrap();
    fs::create_dir(&lock).unwrap();
    let output = f.command(&["lists", "ls", "--json"], false);
    assert_eq!(output.status.code(), Some(3));
    let error: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(error["error"]["code"], "workspace_access_failed");
}

#[test]
fn dynamic_completion_uses_the_explicit_workspace_and_excludes_macros() {
    let f = Fixture::new();
    let workspace = atlas_runtime::initialize_workspace(&f.index).unwrap();
    let write = workspace
        .write(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
        .unwrap();
    write
        .connection()
        .execute_batch(
            "UPDATE principals SET id = 7 WHERE principal_key = 'local';
         INSERT INTO principals VALUES (1, 'other', 'Other');
         INSERT INTO saved_lists(owner_id,list_key,slug,name,created_at,updated_at)
         VALUES (1,'foreign-list','restricted','Other list','now','now');",
        )
        .unwrap();
    write.commit().unwrap();
    let list = f.data(&[
        "lists", "create", "Research", "--slug", "research", "--json",
    ]);
    let encounter = f.data(&["encounters", "create", "Test patrol", "--json"]);
    let complete = |words: &[&str], index: &str| {
        let out = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .env("ATLAS_COMPLETE", "zsh")
            .env("_CLAP_COMPLETE_INDEX", index)
            .args(["--", "atlas"])
            .args(words)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    let path = f.index.to_str().unwrap();
    for (domain, key) in [
        ("lists", list["list_key"].as_str().unwrap()),
        (
            "encounters",
            encounter["encounter"]["encounter_key"].as_str().unwrap(),
        ),
    ] {
        let values = complete(&[domain, "delete", "--index", path, &key[..6]], "5");
        assert!(values.contains(key), "{values}");
        assert!(complete(&[domain, "delete", "--index", path, "foreign"], "5").is_empty());
    }
    let lists = complete(&["lists", "show", "--index", path, "res"], "5");
    assert!(lists.contains("research"));
    assert!(!lists.contains("restricted"));
    let keys = complete(
        &[
            "lists", "add", "research", "--index", path, "--record", "actions:",
        ],
        "7",
    );
    assert!(keys.contains("aaaaaaaaaaaaaaaa"));
    assert!(
        !complete(
            &[
                "lists", "add", "research", "--index", path, "--record", "macros:"
            ],
            "7"
        )
        .contains("bbbbbbbbbbbbbbbb")
    );
    let missing = f.root.join("missing.sqlite");
    assert!(
        complete(
            &["lists", "show", "--index", missing.to_str().unwrap(), "res"],
            "5"
        )
        .is_empty()
    );
    assert!(!missing.exists());
}

#[test]
fn similar_discovers_exact_record_parts_without_stored_vectors() {
    let fixture = Fixture::new();
    let record = fixture.data(&["similar", "Treat Wounds", "--list-parts", "--json"]);
    assert_eq!(record["seed"]["kind"], "record");
    assert!(record["artifact_generation"].as_str().is_some());
    let parts = record["parts"].as_array().unwrap();
    assert!(!parts.is_empty());
    assert!(parts.iter().all(|part| part["has_vectors"] == false));
    assert!(
        parts
            .iter()
            .filter(|part| part["kind"] == "section")
            .all(|part| part["selector"].as_str().unwrap().starts_with("part:"))
    );
    assert_eq!(
        parts
            .iter()
            .filter(|part| part["kind"] == "identity")
            .count(),
        1
    );
    let all = fixture.data(&[
        "similar",
        "Treat Wounds",
        "--list-parts",
        "--sections",
        "all",
        "--json",
    ]);
    assert_eq!(
        all["parts"], record["parts"],
        "All discovery includes every source component, including identity"
    );
    assert!(parts.iter().any(|part| part["role_label"] == "Ability"));
    let section = parts.iter().find(|part| part["kind"] == "section").unwrap();
    let navigation = &section["navigation"];
    assert_eq!(
        navigation["artifact_generation"],
        record["artifact_generation"]
    );
    let reopened = fixture.data(&[
        "record",
        "get",
        "--navigation",
        &navigation.to_string(),
        "--json",
    ]);
    assert_eq!(reopened["results"][0]["status"], "ok");
    assert_eq!(
        reopened["results"][0]["value"]["selected"]["field"],
        navigation["field"]
    );

    let output = fixture.command(&["similar", "trait:fire", "--list-parts", "--json"], false);
    assert!(!output.status.success());
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(envelope["error"]["code"], "invalid_request");
}

#[test]
fn similar_pairs_reopen_the_seed_and_candidate_in_the_reported_generation() {
    let f = Fixture::new();
    let make = |id, title| {
        atlas_search::test_support::record(
            "items",
            "Item",
            serde_json::json!({
                "_id":id, "name":title, "type":"effect",
                "system":{"description":{"value":format!("<h2>{title}</h2><p>Shared remedy.</p>")}}
            }),
        )
    };
    let mut input = atlas_search::test_support::input(
        vec![
            make("aaaaaaaaaaaaaaaa", "First Remedy"),
            make("bbbbbbbbbbbbbbbb", "Second Remedy"),
        ],
        true,
    );
    // The fixture assigns orthogonal root vectors; give the candidate a positive comparison.
    for unit in &mut input.semantic_units {
        unit.vector.fill(0.0);
        unit.vector[0] = 1.0;
    }
    let workspace = atlas_runtime::initialize_workspace(&f.index).unwrap();
    atlas_index::test_support::publish_input_in(
        &workspace,
        atlas_runtime::WORKSPACE_SCHEMA_VERSION,
        &input,
    )
    .unwrap();
    let seed = "items:aaaaaaaaaaaaaaaa";
    let parts = f.data(&["similar", seed, "--list-parts", "--json"]);
    let part = parts["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|part| part["kind"] == "section")
        .unwrap();
    for explain in [false, true] {
        let mut args = vec![
            "similar",
            seed,
            "--part",
            part["selector"].as_str().unwrap(),
            "--artifact-generation",
            parts["artifact_generation"].as_str().unwrap(),
            "--json",
        ];
        if explain {
            args.push("--explain");
        }
        let page = f.data(&args);
        let row = &page["rows"][0];
        let pair = &row["similarity"]["pairs"][0];
        let candidate = "items:bbbbbbbbbbbbbbbb";
        assert_eq!(row["record"]["record_key"], candidate);
        for (side, key) in [("seed", seed), ("candidate", candidate)] {
            let address = &pair[side]["navigation"];
            assert_eq!(address["artifact_generation"], page["artifact_generation"]);
            let selected = f.data(&[
                "record",
                "get",
                "--navigation",
                &address.to_string(),
                "--json",
            ]);
            assert_eq!(
                selected["results"][0]["value"]["selected"]["record_key"],
                key
            );
        }
    }
}

#[test]
fn similar_guard_errors_keep_json_pure_and_include_copyable_rediscovery() {
    let fixture = Fixture::new();
    let stale = [
        "--part",
        "part:unavailable",
        "--artifact-generation",
        "retired-generation",
    ];
    for (seed, extra, expected_code, expected_seed) in [
        (
            "Treat Wounds",
            &["--part", "part:unavailable"][..],
            "invalid_input",
            "'Treat Wounds'",
        ),
        (
            "Treat Wounds",
            &stale[..],
            "artifact_generation_changed",
            "'Treat Wounds'",
        ),
        (
            "actions:aaaaaaaaaaaaaaaa",
            &stale[..],
            "artifact_generation_changed",
            "actions:aaaaaaaaaaaaaaaa",
        ),
    ] {
        let mut arguments = vec!["similar", seed, "--path-mode", "repo", "--json"];
        arguments.extend_from_slice(extra);
        let output = fixture.command(&arguments, false);
        assert!(!output.status.success());
        let envelope: Value =
            serde_json::from_slice(&output.stdout).expect("one JSON envelope, no text prefix");
        assert_eq!(envelope["status"], "error");
        assert_eq!(envelope["error"]["code"], expected_code);
        let message = envelope["error"]["message"].as_str().unwrap();
        assert!(
            message.contains(&format!(
                "atlas similar {expected_seed} --list-parts --path-mode repo --index "
            )),
            "{message}"
        );
        assert!(
            message.contains(fixture.index.to_str().unwrap()),
            "{message}"
        );
        assert!(message.ends_with(" --json"), "{message}");
    }
}

#[test]
fn setup_logs_failed_source_capture_without_a_success_message() {
    let fixture = Fixture::new();
    fs::write(fixture.root.join("module.json"), "{invalid").unwrap();
    let output = fixture
        .isolated_repo_command()
        .env("ATLAS_LOG", "info")
        .env_remove("ATLAS_PROGRESS")
        .args([
            "--progress",
            "always",
            "setup",
            "--path-mode",
            "repo",
            "--no-embeddings",
            "--offline",
            "--check",
            "--json",
            "--source",
        ])
        .arg(&fixture.root)
        .arg("--index")
        .arg(&fixture.index)
        .arg("--embedding-cache-path")
        .arg(fixture.root.join("models"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    let progress = String::from_utf8(output.stderr).unwrap();
    assert!(progress.contains("Capturing source inputs"), "{progress}");
    assert!(
        progress.contains("Source input capture failed"),
        "{progress}"
    );
    assert!(!progress.contains("Captured source inputs"), "{progress}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["data"]["ready"], false);
}

#[test]
fn setup_reports_admission_counts_and_missing_pack_failure_without_losing_search_or_saved_state() {
    let fixture = Fixture::new();
    fixture.data(&["lists", "create", "Keep", "--slug", "keep", "--json"]);
    fs::write(fixture.root.join("packs/actions/bad.json"), "{bad").unwrap();
    let fingerprint = atlas_ingest::compute_source_fingerprint(&fixture.root, None)
        .unwrap()
        .value;
    let setup = |json: bool, check: bool| {
        let mut command = fixture.isolated_repo_command();
        command
            .args([
                "setup",
                "--path-mode",
                "repo",
                "--no-embeddings",
                "--offline",
                "--source",
            ])
            .arg(&fixture.root)
            .arg("--index")
            .arg(&fixture.index)
            .arg("--embedding-cache-path")
            .arg(fixture.root.join("models"))
            .arg(if check { "--check" } else { "--force" });
        if json {
            command.arg("--json");
        }
        command.output().unwrap()
    };
    let first = setup(true, false);
    assert!(
        first.status.success(),
        "{} {}",
        String::from_utf8_lossy(&first.stdout),
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(!fixture.root.join(".cache/reference-supplements").exists());
    let first: Value = serde_json::from_slice(&first.stdout).unwrap();
    assert_eq!(first["data"]["path_mode"], "repo");
    assert_eq!(first["data"]["build"]["source_fingerprint"], fingerprint);
    let admission = &first["data"]["build"]["admission"];
    assert_eq!(admission["discovered_files"], 3);
    assert_eq!(admission["admitted_records"], 2);
    assert_eq!(admission["quarantined_files"], 1);
    assert_eq!(admission["exclusions"][0]["path"], "packs/actions/bad.json");
    let checked = setup(true, true);
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    let checked: Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert_eq!(checked["data"]["ready"], true);
    assert!(checked["data"].get("build").is_none());
    assert!(!fixture.root.join(".cache/reference-supplements").exists());
    let text = setup(false, false);
    assert!(text.status.success());
    assert!(
        String::from_utf8_lossy(&text.stdout)
            .contains("3 discovered, 2 admitted, 0 partial, 1 quarantined, 0 excluded")
    );
    let before = fixture.data(&["record", "get", "actions:aaaaaaaaaaaaaaaa", "--json"]);
    fs::rename(
        fixture.root.join("packs/macros"),
        fixture.root.join("held-macros"),
    )
    .unwrap();
    let failed = setup(true, false);
    assert!(!failed.status.success());
    let failed: Value = serde_json::from_slice(&failed.stdout).unwrap();
    assert!(
        failed["data"]["actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["reason"]
                .as_str()
                .is_some_and(|s| s.contains("packs/macros"))),
        "{failed}"
    );
    assert_eq!(
        fixture.data(&["record", "get", "actions:aaaaaaaaaaaaaaaa", "--json"]),
        before
    );
    assert_eq!(
        fixture.data(&["lists", "show", "keep", "--json"])["list"]["name"],
        "Keep"
    );
    fs::rename(
        fixture.root.join("held-macros"),
        fixture.root.join("packs/macros"),
    )
    .unwrap();
    for path in ["packs/actions/heal.json", "packs/macros/tool.json"] {
        fs::write(fixture.root.join(path), "{broken").unwrap();
    }
    let failed = setup(true, false);
    assert!(!failed.status.success());
    let failed: Value = serde_json::from_slice(&failed.stdout).unwrap();
    assert!(
        failed["data"]["actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["reason"]
                .as_str()
                .is_some_and(|s| s.contains("no loadable Foundry records"))),
        "{failed}"
    );
    let text = setup(false, false);
    assert!(!text.status.success());
    assert!(String::from_utf8_lossy(&text.stdout).contains("no loadable Foundry records"));
    assert_eq!(
        fixture.data(&["record", "get", "actions:aaaaaaaaaaaaaaaa", "--json"]),
        before
    );
    assert_eq!(
        fixture.data(&["lists", "show", "keep", "--json"])["list"]["name"],
        "Keep"
    );
}

#[test]
fn index_rebuild_repairs_generated_data_and_keeps_saved_state() {
    for (damage, maintenance) in [
        (Some("UPDATE artifact_context SET context_json='{}'"), false),
        (Some("DELETE FROM artifact_context"), false),
        (Some("UPDATE artifact_context SET context_json='{}'"), true),
        (None, true),
    ] {
        let fixture = Fixture::new();
        let connection = rusqlite::Connection::open(&fixture.index).unwrap();
        connection.execute_batch(
            "INSERT INTO saved_lists(id,owner_id,list_key,slug,name,created_at,updated_at)
             VALUES(1,1,'kept','kept','Saved list','now','now');
             INSERT INTO record_identity(key,last_known_name,availability)
             VALUES('actions:cccccccccccccccc','Removed record','available');
             INSERT INTO saved_list_items(list_id,record_key,position,note,record_title_snapshot,added_at,updated_at)
             VALUES(1,'actions:cccccccccccccccc',0,'Keep this note','Removed record','now','now');
             INSERT INTO encounters(id,owner_id,encounter_key,slug,name,archived,note,created_at,updated_at)
             VALUES(1,1,'fight','fight','Saved encounter',0,'Keep encounter note','now','now');
             INSERT INTO saved_list_tags VALUES(1,'keep','now');
             INSERT INTO parties(party_key,owner_id,name) VALUES('kept-party',1,'Kept party');
             INSERT INTO characters(character_key,owner_id,name) VALUES('kept-member',1,'Kept member');
             INSERT INTO party_character_memberships(party_key,character_key,position) VALUES('kept-party','kept-member',0);"
        ).unwrap();
        if let Some(damage) = damage {
            connection
                .execute_batch(
                    "INSERT INTO lexical_fts(lexical_fts) VALUES('delete-all');
                 UPDATE record_bodies SET snapshot=zeroblob(8);
                 UPDATE records SET name='Broken';",
                )
                .unwrap();
            connection.execute(damage, []).unwrap();
        }
        if maintenance {
            connection
                .execute(
                    "UPDATE workspace SET maintenance='reclaiming database space'",
                    [],
                )
                .unwrap();
        }
        let header = || {
            connection
                .query_row(
                    "SELECT workspace_key,reference_revision FROM workspace",
                    [],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, u64>(1)?)),
                )
                .unwrap()
        };
        let identities = || {
            connection
                .prepare("SELECT id,key FROM record_identity ORDER BY id")
                .unwrap()
                .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        let config = || {
            connection
                .query_row(
                    "SELECT config_json FROM requested_reference_config",
                    [],
                    |r| r.get::<_, String>(0),
                )
                .unwrap()
        };
        let before = (header(), identities(), config());
        assert!(
            !fixture
                .command(&["index", "validate", "--no-embeddings"], false)
                .status
                .success()
        );

        let data = fixture.data(&["index", "rebuild", "--json"]);
        assert_eq!(data["record_count"], 2);
        assert_eq!(data["semantic_unit_count"], 0);
        fixture.data(&["index", "validate", "--no-embeddings", "--json"]);
        assert_eq!(header(), (before.0.0, before.0.1 + 1));
        assert_eq!(identities(), before.1);
        assert_eq!(config(), before.2);
        let retained: (Option<String>, String, String) = connection
            .query_row(
                "SELECT maintenance,tag,characters.name FROM workspace CROSS JOIN saved_list_tags
             CROSS JOIN characters JOIN party_character_memberships USING(character_key)
             JOIN parties USING(party_key)
             WHERE parties.party_key='kept-party' AND characters.character_key='kept-member'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(retained, (None, "keep".into(), "Kept member".into()));
        let saved: (String, String, String, String) = connection
            .query_row(
                "SELECT i.note,e.note,r.last_known_name,r.availability
             FROM saved_list_items i JOIN record_identity r ON i.record_key=r.key
             CROSS JOIN encounters e",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            saved,
            (
                "Keep this note".into(),
                "Keep encounter note".into(),
                "Removed record".into(),
                "unavailable".into()
            )
        );
    }
}

#[test]
fn index_rebuild_rolls_back_reference_reset_when_deep_audit_fails() {
    let fixture = Fixture::new();
    let connection = rusqlite::Connection::open(&fixture.index).unwrap();
    connection.execute_batch(
        "PRAGMA foreign_keys=OFF;
         INSERT INTO saved_lists(id,owner_id,list_key,slug,name,created_at,updated_at)
         VALUES(1,1,'kept','kept','Saved list','now','now');
         INSERT INTO saved_list_items(list_id,record_key,position,note,record_title_snapshot,added_at,updated_at)
         VALUES(1,'actions:dddddddddddddddd',0,'Keep broken saved row','Unknown','now','now');
         UPDATE artifact_context SET context_json='{}';
         UPDATE workspace SET maintenance='interrupted repair';
         UPDATE records SET name='Prior committed data';"
    ).unwrap();
    let output = fixture.command(&["index", "rebuild", "--json"], false);
    assert!(!output.status.success());
    let diagnostic = String::from_utf8_lossy(&output.stdout);
    assert!(diagnostic.contains("foreign key violation"), "{diagnostic}");
    let retained: (u64, String, String, String, String) = connection
        .query_row(
            "SELECT reference_revision,context_json,name,note,maintenance FROM workspace
         CROSS JOIN artifact_context CROSS JOIN records CROSS JOIN saved_list_items LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(
        retained,
        (
            1,
            "{}".into(),
            "Prior committed data".into(),
            "Keep broken saved row".into(),
            "interrupted repair".into()
        )
    );
}

#[test]
fn index_rebuild_refuses_missing_old_and_unauthenticated_workspaces() {
    let fixture = Fixture::new();
    let missing = fixture.root.join("absent");
    let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
        .args(["index", "rebuild", "--index"])
        .arg(missing.join("workspace.sqlite"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert!(!missing.exists());

    let connection = rusqlite::Connection::open(&fixture.index).unwrap();
    let schema = atlas_runtime::WORKSPACE_SCHEMA_VERSION;
    for (mutation, expected) in [
        (format!("PRAGMA user_version={}", schema - 1), "schema"),
        (
            format!(
                "PRAGMA user_version={schema}; UPDATE workspace SET maintenance='fixture'; UPDATE schema_migrations SET checksum='tampered' WHERE version={schema}"
            ),
            "differs from executable",
        ),
    ] {
        connection.execute_batch(&mutation).unwrap();
        connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
            .unwrap();
        let before = fs::read(&fixture.index).unwrap();
        let output = fixture.command(&["index", "rebuild", "--json"], false);
        assert!(!output.status.success());
        let diagnostic = String::from_utf8_lossy(&output.stdout);
        assert!(diagnostic.contains(expected), "{diagnostic}");
        assert_eq!(fs::read(&fixture.index).unwrap(), before);
    }
}

#[test]
fn index_rebuild_persists_corrected_source_and_manifest_only_after_success() {
    let fixture = Fixture::new();
    let connection = rusqlite::Connection::open(&fixture.index).unwrap();
    let missing = fixture.root.join("source-typo");
    let manifest = fixture.root.join("repair-module.json");
    fs::copy(fixture.root.join("module.json"), &manifest).unwrap();
    connection.execute(
        "UPDATE requested_reference_config SET config_json=json_set(config_json,'$.config.source_root',?1)",
        [missing.to_str().unwrap()],
    ).unwrap();
    let read_config = || {
        connection
            .query_row(
                "SELECT config_json FROM requested_reference_config",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap()
    };
    let before = read_config();
    let output = fixture.command(&["index", "rebuild", "--json"], false);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("--source"));
    let output = fixture.command(
        &[
            "index",
            "rebuild",
            "--source",
            fixture.root.to_str().unwrap(),
            "--manifest",
            missing.to_str().unwrap(),
            "--json",
        ],
        false,
    );
    assert!(!output.status.success());
    assert_eq!(read_config(), before);
    fixture.data(&[
        "index",
        "rebuild",
        "--source",
        fixture.root.to_str().unwrap(),
        "--manifest",
        manifest.to_str().unwrap(),
        "--json",
    ]);
    let stored: Value = serde_json::from_str(&read_config()).unwrap();
    for (key, expected) in [("source_root", &fixture.root), ("manifest_path", &manifest)] {
        let saved = PathBuf::from(stored["config"][key].as_str().unwrap());
        assert_eq!(
            saved.canonicalize().unwrap(),
            expected.canonicalize().unwrap()
        );
    }
    fixture.data(&["index", "rebuild", "--json"]);
}

#[test]
fn definition_lookup_uses_the_exact_key_exposed_by_filter_discovery() {
    let f = Fixture::new();
    fs::write(
        f.root.join("static/lang/en.json"),
        r#"{"PF2E.TraitDescriptionHealing":"<p>Restores vitality.</p>"}"#,
    )
    .unwrap();
    let rebuilt = f.command(&["index", "build", "--no-embeddings", "--json"], true);
    assert!(rebuilt.status.success(), "{rebuilt:?}");
    let values = f.data(&[
        "filters", "values", "--field", "traits", "--text", "healing", "--json",
    ]);
    let value = &values["values"]["options"][0];
    assert_eq!(value["value"], "healing");
    assert_eq!(value["distinct_roots"], 1);
    let key = value["help"]["definition_key"].as_str().unwrap();
    assert_eq!(key, "trait:healing");
    let detail = f.data(&["record", "definition", key, "--json"]);
    assert_eq!(detail["definition_key"], key);
    assert!(
        detail["content"]["body"]["html"]
            .as_str()
            .unwrap()
            .contains("Restores vitality")
    );
    let unavailable = f.data(&["record", "definition", "trait:unknown-fixture", "--json"]);
    assert_eq!(unavailable.get("content"), Some(&Value::Null));
    let invalid = f.command(&["record", "definition", "healing", "--json"], false);
    assert_eq!(invalid.status.code(), Some(2));
}

#[test]
fn saved_deletes_require_the_original_key_across_slug_reuse() {
    let f = Fixture::new();
    for (collection, kind, field, miss) in [
        ("lists", "list", "list_key", "saved_list_not_found"),
        (
            "encounters",
            "encounter",
            "encounter_key",
            "encounter_not_found",
        ),
    ] {
        let create = || {
            let created = f.data(&[collection, "create", "Reusable", "--json"]);
            created[field]
                .as_str()
                .or_else(|| created[kind][field].as_str())
                .unwrap()
                .to_owned()
        };
        let reject = |reference: &str| {
            let output = f.command(&[collection, "delete", reference, "--json"], false);
            assert!(!output.status.success());
            let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(envelope["error"]["code"], miss);
        };
        let first = create();
        reject("reusable");
        reject("never-created");
        assert_eq!(
            f.data(&[collection, "delete", &first, "--json"])[field],
            first
        );
        let replacement = create();
        assert_ne!(replacement, first);
        reject("reusable");
        reject(&first);
        assert_eq!(
            f.data(&[collection, "show", "reusable", "--json"])[kind][field],
            replacement
        );
    }
}

#[test]
fn create_with_records_rejects_duplicate_names_and_suffixes_distinct_names_with_the_same_slug() {
    let f = Fixture::new();
    let original = f.data(&["lists", "create", "Garden Sentries", "--json"]);
    assert_eq!(original["slug"], "garden-sentries");
    assert_eq!(original["created"], true);
    assert_eq!(original["items"], serde_json::json!([]));
    assert_eq!(original["requested_count"], 0);
    assert!(original["list_key"].is_string());
    assert!(original.get("retry_inputs").is_none());
    let conflict = f.command(
        &[
            "lists",
            "create",
            " garden sentries ",
            "--record",
            "Treat Wounds",
            "--json",
        ],
        false,
    );
    assert_eq!(conflict.status.code(), Some(2));
    let body: Value = serde_json::from_slice(&conflict.stdout).unwrap();
    assert_eq!(body["error"]["code"], "saved_list_name_conflict");
    assert_eq!(body["error"]["details"]["list_key"], original["list_key"]);
    let distinct = f.data(&[
        "lists",
        "create",
        "Garden  Sentries",
        "--record",
        "Treat Wounds",
        "--json",
    ]);
    assert_eq!(distinct["slug"], "garden-sentries-2");
    assert_eq!(distinct["added_count"], 1);
    let original = f.data(&["lists", "show", "garden-sentries", "--json"]);
    assert_eq!(original["items"].as_array().unwrap().len(), 0);
}

fn install_encounter_guard(f: &Fixture) {
    fs::create_dir_all(f.root.join("packs/creatures")).unwrap();
    fs::write(f.root.join("module.json"), r#"{"packs":[{"name":"actions","label":"Actions","type":"Item","path":"packs/actions"},{"name":"macros","label":"Macros","type":"Macro","path":"packs/macros"},{"name":"creatures","label":"Creatures","type":"Actor","path":"packs/creatures"}]}"#).unwrap();
    fs::write(f.root.join("packs/creatures/guard.json"), r#"{"_id":"dddddddddddddddd","name":"Local Guard","type":"npc","system":{"details":{"level":{"value":1}},"traits":{"value":["humanoid"],"rarity":"common"},"attributes":{"hp":{"max":20,"value":20},"ac":{"value":16}}}}"#).unwrap();
    let rebuilt = f.command(&["index", "build", "--no-embeddings", "--json"], true);
    assert!(rebuilt.status.success(), "{rebuilt:?}");
}

#[test]
fn encounter_tags_support_creation_replacement_and_clear() {
    let f = Fixture::new();
    let created = f.data(&[
        "encounters",
        "create",
        "Temple",
        "--tag",
        " Ruins ",
        "--tag",
        "ruins",
        "--tag",
        "Gate",
        "--json",
    ]);
    let key = created["encounter"]["encounter_key"].as_str().unwrap();
    assert_eq!(
        created["encounter"]["tags"],
        serde_json::json!(["Gate", "Ruins"])
    );
    for args in [&["encounters", "list"][..], &["encounters", "show", key]] {
        let output = f.command(args, false);
        assert!(output.status.success());
        assert!(
            String::from_utf8(output.stdout)
                .unwrap()
                .contains("Tags: Gate, Ruins")
        );
    }
    f.data(&["encounters", "edit", key, "--tag", "River", "--json"]);
    f.data(&["encounters", "edit", key, "--name", "New Temple", "--json"]);
    let index = f.data(&["encounters", "list", "--json"]);
    assert_eq!(index["encounters"][0]["tags"], serde_json::json!(["River"]));
    assert!(
        !f.command(
            &["encounters", "edit", key, "--tag", "X", "--clear-tags"],
            false
        )
        .status
        .success()
    );
    f.data(&["encounters", "edit", key, "--clear-tags", "--json"]);
    let detail = f.data(&["encounters", "show", key, "--json"]);
    assert_eq!(detail["encounter"]["tags"], serde_json::json!([]));
}

#[test]
fn encounter_management_edits_metadata_and_removes_only_the_selected_copy() {
    let f = Fixture::new();
    install_encounter_guard(&f);

    let created = f.data(&[
        "encounters",
        "create",
        "Garden Sentries",
        "--description",
        "Keep this",
        "--note",
        "Clear this",
        "--json",
    ]);
    let key = created["encounter"]["encounter_key"].as_str().unwrap();
    let receipt = f.data(&[
        "encounters",
        "add",
        key,
        "--record",
        "Local Guard",
        "--quantity",
        "2",
        "--initiative",
        "17",
        "--json",
    ]);
    let before = f.data(&["encounters", "show", key, "--json"]);
    let participants = before["participants"].as_array().unwrap();
    assert_eq!(participants.len(), 2);
    let first = participants[0]["participant_key"].as_str().unwrap();
    let second = participants[1]["participant_key"].as_str().unwrap();
    assert_eq!(
        receipt["participant_keys"],
        serde_json::json!([first, second])
    );
    assert_eq!(receipt["outcome"], "added");
    assert!(participants[0].get("presentation").is_none());
    let focused = f.data(&["encounters", "show", key, "--participant", second, "--json"]);
    assert_eq!(focused["participants"].as_array().unwrap().len(), 1);
    assert_eq!(focused["participants"][0]["participant_key"], second);
    assert!(focused["participants"][0]["presentation"].is_object());
    let recall = &focused["participants"][0]["presentation"]["body"]["value"]["recall_knowledge"];
    assert_eq!(recall["skills"][0]["value"], "society");
    assert_eq!(recall["skills"][0]["label"], "Society");
    assert_eq!(recall["dc"]["value"], 15);
    let guard_key = focused["participants"][0]["record_key"].as_str().unwrap();
    let records = f.data(&[
        "record",
        "get",
        guard_key,
        "actions:aaaaaaaaaaaaaaaa",
        "--detail",
        "full",
        "--json",
    ]);
    assert_eq!(
        records["results"][0]["value"]["content"]["body"]["value"]["recall_knowledge"],
        *recall
    );
    let action = &records["results"][1]["value"]["content"]["body"];
    assert_eq!(action["kind"], "activity");
    assert!(action["value"].get("recall_knowledge").is_none());
    let human = f.command(&["encounters", "show", key], false);
    let text = String::from_utf8(human.stdout).unwrap();
    assert!(
        text.contains(first)
            && text.contains("Clear this")
            && text.contains("revision")
            && text.contains("Initiative 17")
    );
    let preview = f.data(&[
        "encounters",
        "preview",
        key,
        "--record",
        "Local Guard",
        "--party-level",
        "4",
        "--party-size",
        "4",
        "--json",
    ]);
    assert_eq!(preview["revision"], before["revision"]);
    assert_eq!(preview["projected"]["party_level_source"], "preview");
    assert!(
        preview["current"]["basis"]
            .as_str()
            .unwrap()
            .contains("level 4")
    );
    assert!(preview["current"].get("roster_suggestion").is_none());
    assert_eq!(preview["current"]["party_size_source"], "preview");
    assert_eq!(
        preview["projected"]["opposition"].as_array().unwrap().len(),
        3
    );
    assert!(
        preview["projected"]["total_xp"].as_u64().unwrap()
            > preview["current"]["total_xp"].as_u64().unwrap()
    );
    assert_eq!(f.data(&["encounters", "show", key, "--json"]), before);
    let stale = f.command(
        &[
            "encounters",
            "preview",
            key,
            "--record",
            "Local Guard",
            "--expected-revision",
            "0",
            "--json",
        ],
        false,
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&stale.stdout).unwrap()["error"]["code"],
        "encounter_turn_conflict"
    );

    f.data(&[
        "encounters",
        "edit",
        key,
        "--name",
        "Garden Patrol",
        "--clear-note",
        "--json",
    ]);
    f.data(&[
        "encounters",
        "remove",
        key,
        "--participant",
        first,
        "--json",
    ]);
    let after = f.data(&["encounters", "show", "garden-sentries", "--json"]);
    assert_eq!(after["encounter"]["name"], "Garden Patrol");
    assert_eq!(after["encounter"]["description"], "Keep this");
    assert_eq!(after.get("note"), Some(&Value::Null));
    assert_eq!(after["participants"].as_array().unwrap().len(), 1);
    assert_eq!(after["participants"][0]["participant_key"], second);
    f.data(&["encounters", "delete", key, "--json"]);
    assert!(
        f.data(&["encounters", "list", "--json"])["encounters"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn encounter_add_reuses_a_script_id_but_generates_a_fresh_id_for_each_ordinary_call() {
    let f = Fixture::new();
    install_encounter_guard(&f);
    let created = f.data(&["encounters", "create", "Garden", "--json"]);
    let key = created["encounter"]["encounter_key"].as_str().unwrap();
    for fresh in [true, false] {
        let receipt = f.data(&[
            "encounters",
            "add",
            key,
            "--record",
            "Local Guard",
            "--quantity",
            "3",
            "--request-id",
            "script-batch",
            "--json",
        ]);
        assert_eq!(receipt["request_id"], "script-batch");
        if fresh {
            assert_eq!(receipt["outcome"], "added");
            assert_eq!(receipt["participant_keys"].as_array().unwrap().len(), 3);
        } else {
            assert_eq!(receipt["outcome"], "already_committed");
            assert_eq!(receipt.get("participant_keys"), Some(&Value::Null));
        }
        f.data(&[
            "encounters",
            "add",
            "garden",
            "--record",
            "Local Guard",
            "--json",
        ]);
    }
    assert_eq!(
        f.data(&["encounters", "show", key, "--json"])["participants"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
}

#[test]
fn reviewed_encounter_commands_run_in_the_original_workspace_and_recover_from_conflicts() {
    let f = Fixture::new();
    install_encounter_guard(&f);
    f.data(&["encounters", "create", "Garden", "--json"]);
    let preview = f.data(&[
        "encounters",
        "preview",
        "garden",
        "--record",
        "Local Guard",
        "--adjustment",
        "weak",
        "--quantity",
        "2",
        "--party-size",
        "5",
        "--party-level",
        "2",
        "--json",
    ]);
    let follow = |args: &Value, expected_exit| {
        let args: Vec<_> = args
            .as_array()
            .unwrap()
            .iter()
            .map(|arg| arg.as_str().unwrap())
            .collect();
        assert_eq!(args[0], "atlas");
        let output = Command::new(env!("CARGO_BIN_EXE_atlas"))
            .args(&args[1..])
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(expected_exit),
            "{args:?}: {output:?}"
        );
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let add = &preview["add_args"];
    assert!(
        add.as_array()
            .unwrap()
            .iter()
            .any(|arg| arg == "--record=creatures:dddddddddddddddd")
    );
    let repeated = follow(&preview["repeat_preview_args"], 0);
    assert_eq!(repeated["data"]["projected"], preview["projected"]);
    assert_ne!(repeated["data"]["add_args"], *add);
    let added = follow(add, 0);
    assert_eq!(
        added["data"]["participant_keys"].as_array().unwrap().len(),
        2
    );
    assert_eq!(follow(add, 0)["data"]["outcome"], "already_committed");

    let stale = follow(&repeated["data"]["add_args"], 2);
    assert_eq!(stale["error"]["code"], "encounter_turn_conflict");
    let fresh = follow(&stale["error"]["details"]["preview_args"], 0);
    assert!(fresh["data"]["revision"].as_i64().unwrap() > preview["revision"].as_i64().unwrap());
    assert!(fresh["data"].get("repeat_preview_args").is_none());
    let after = f.data(&["encounters", "show", "garden", "--json"]);
    assert_eq!(after["participants"].as_array().unwrap().len(), 2);
    assert!(after["participants"].as_array().unwrap().iter().all(|row| {
        row["display_name"]
            .as_str()
            .unwrap()
            .contains("Weak Local Guard")
    }));

    // Publish a new reference generation without changing the encounter revision.
    fs::write(
        f.root.join("packs/actions/extra.json"),
        r#"{"_id":"eeeeeeeeeeeeeeee","name":"New Action","type":"action","system":{}}"#,
    )
    .unwrap();
    let rebuild = f.command(&["index", "build", "--no-embeddings", "--json"], true);
    assert!(rebuild.status.success(), "{rebuild:?}");
    let changed = follow(&fresh["data"]["add_args"], 3);
    assert_eq!(changed["error"]["code"], "artifact_generation_changed");
    assert_ne!(
        follow(&changed["error"]["details"]["preview_args"], 0)["data"]["artifact_generation"],
        fresh["data"]["artifact_generation"]
    );
    assert_eq!(follow(add, 0)["data"]["outcome"], "already_committed");
}

#[test]
fn encounter_exchange_handles_collisions_without_overwriting() {
    let source = Fixture::new();
    let note = "# Route\n\n[Lost shrine](record:locations:lostshrine) and [guard](record:creatures:dddddddddddddddd)";
    let created = source.data(&[
        "encounters",
        "create",
        "Traveling encounter",
        "--note",
        note,
        "--json",
    ]);
    let original = created["encounter"]["encounter_key"].as_str().unwrap();
    install_encounter_guard(&source);
    source.data(&[
        "encounters",
        "add",
        original,
        "--record",
        "Local Guard",
        "--json",
    ]);
    let file = source.root.join("portable.json");
    let export = source.command(
        &[
            "encounters",
            "export",
            original,
            "--output",
            file.to_str().unwrap(),
        ],
        false,
    );
    assert!(export.status.success(), "{export:?}");
    let bytes = fs::read(&file).unwrap();
    let mut document: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(document["version"], 4);
    assert_eq!(document["snapshot"]["encounter"]["archived"], false);
    assert!(document.get("status").is_none());
    let collision = source.command(
        &[
            "encounters",
            "export",
            original,
            "--output",
            file.to_str().unwrap(),
        ],
        false,
    );
    assert!(!collision.status.success());
    assert_eq!(fs::read(&file).unwrap(), bytes);
    let collision = source.command(
        &["encounters", "import", file.to_str().unwrap(), "--json"],
        false,
    );
    assert!(!collision.status.success());

    let copy = source.data(&[
        "encounters",
        "import",
        file.to_str().unwrap(),
        "--slug",
        "traveling-copy",
        "--json",
    ]);
    assert_ne!(copy["encounter_key"], original);
    assert_eq!(copy["slug"], "traveling-copy");

    let destination = Fixture::new();
    let imported = destination.data(&["encounters", "import", file.to_str().unwrap(), "--json"]);
    assert_eq!(
        imported["missing_records"],
        serde_json::json!(["creatures:dddddddddddddddd", "locations:lostshrine"])
    );
    let restored = destination.data(&["encounters", "show", "traveling-encounter", "--json"]);
    assert_eq!(restored["note"], note);
    assert_eq!(restored["participants"][0]["display_name"], "Local Guard");
    assert_eq!(restored["participants"][0]["current_hp"], 20);

    document["version"] = 99.into();
    let unsupported = source.root.join("unsupported.json");
    fs::write(&unsupported, serde_json::to_vec(&document).unwrap()).unwrap();
    let rejected = source.command(
        &[
            "encounters",
            "import",
            unsupported.to_str().unwrap(),
            "--slug",
            "rejected",
            "--json",
        ],
        false,
    );
    assert!(!rejected.status.success());
    assert!(
        String::from_utf8_lossy(&rejected.stdout).contains("unsupported encounter file version")
    );
    let list = source.data(&["encounters", "list", "--json"]);
    assert_eq!(list["encounters"].as_array().unwrap().len(), 2);
}

#[test]
fn encounter_exchange_identifies_changed_note_only_records() {
    let f = Fixture::new();
    let action = "actions:aaaaaaaaaaaaaaaa";
    let missing = "locations:lostshrine";
    let note = format!(
        "[Treat Wounds](record:{action}), [again](record:{action}), [shrine](record:{missing})"
    );
    f.data(&["encounters", "create", "Aid", "--note", &note, "--json"]);
    let file = f.root.join("aid.json");
    let path = file.to_str().unwrap();
    let export = f.command(&["encounters", "export", "aid", "--output", path], false);
    assert!(export.status.success(), "{export:?}");
    let mut document: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(document["version"], 4);
    let hashes = document["record_sources"].as_array().unwrap();
    assert_eq!(hashes.len(), 1);
    assert_eq!(hashes[0]["record_key"], action);

    let import = |slug: &str| f.data(&["encounters", "import", path, "--slug", slug, "--json"]);
    let same = import("unchanged");
    assert_eq!(same["reference_checked"], true);
    assert_eq!(same["changed_records"], serde_json::json!([]));
    assert_eq!(same["missing_records"], serde_json::json!([missing]));

    let source = f.root.join("packs/actions/heal.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&source).unwrap()).unwrap();
    record["system"]["description"]["value"] = "Updated treatment".into();
    fs::write(source, serde_json::to_vec(&record).unwrap()).unwrap();
    let rebuild = f.command(&["index", "build", "--no-embeddings", "--json"], true);
    assert!(rebuild.status.success(), "{rebuild:?}");
    let changed = import("changed");
    assert_eq!(changed["changed_records"], serde_json::json!([action]));
    assert_eq!(changed["missing_records"], serde_json::json!([missing]));

    document["version"] = 3.into();
    document["record_sources"] = serde_json::json!([]);
    fs::write(&file, serde_json::to_vec(&document).unwrap()).unwrap();
    let historical = import("historical");
    assert_eq!(historical["changed_records"], serde_json::json!([]));
    assert_eq!(historical["missing_records"], serde_json::json!([missing]));
}

#[test]
fn unique_resolution_and_table_rolls_preserve_exact_addresses() {
    let f = Fixture::new();
    fs::create_dir_all(f.root.join("packs/tables")).unwrap();
    let manifest = f.root.join("module.json");
    let mut m: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    m["packs"].as_array_mut().unwrap().push(serde_json::json!({"name":"tables","label":"Tables","type":"RollTable","path":"packs/tables"}));
    fs::write(manifest, m.to_string()).unwrap();
    let table = serde_json::json!({"_id":"table00000000000","name":"Road events","formula":"1d2","results":[
        {"type":"text","range":[1,2],"description":"<p>A rider arrives.</p>"},
        {"type":"text","range":[1,2],"description":"<p>A warning bell rings.</p>"},
        {"type":"text","description":"Unnumbered row"}]});
    fs::write(f.root.join("packs/tables/events.json"), table.to_string()).unwrap();
    let built = f.command(&["index", "build", "--no-embeddings", "--json"], true);
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stdout)
    );
    let resolved = f.data(&[
        "record",
        "resolve",
        "Road events",
        "--alternatives",
        "0",
        "--json",
    ]);
    let unique = &resolved["results"][0]["value"];
    assert_eq!(unique["selected"]["record_key"], "tables:table00000000000");
    let locator = &unique["navigation"];
    for args in [
        vec!["Road events".to_owned()],
        vec!["--navigation".into(), locator.to_string()],
    ] {
        let mut command = vec!["record", "roll-table"];
        command.extend(args.iter().map(String::as_str));
        command.push("--json");
        let roll = f.data(&command);
        assert_eq!(roll["table"]["selected"], *locator);
        assert!(matches!(roll["outcome"]["total"].as_i64(), Some(1 | 2)));
        assert_eq!(roll["outcome"]["formula"], "1d2");
        assert_eq!(roll["matches"].as_array().unwrap().len(), 2);
        assert_eq!(roll["invalid_ranges"].as_array().unwrap().len(), 1);
        let row = &roll["matches"][0];
        let other = &roll["matches"][1];
        assert!(
            other["rules"][0]["text"]
                .as_str()
                .unwrap()
                .contains("warning bell")
        );
        assert_ne!(row["selected"], other["selected"]);
        assert!(row["rules"][0]["text"].as_str().unwrap().contains("rider"));
        let reopened = f.data(&[
            "record",
            "get",
            "--navigation",
            &row["selected"].to_string(),
            "--json",
        ]);
        assert_eq!(&reopened["results"][0]["value"], row);
    }
    let mut stale = locator.clone();
    stale["artifact_generation"] = "stale".into();
    for command in ["get", "roll-table"] {
        let output = f.command(
            &[
                "record",
                command,
                "--navigation",
                &stale.to_string(),
                "--json",
            ],
            false,
        );
        assert_eq!(output.status.code(), Some(3));
        assert!(String::from_utf8_lossy(&output.stdout).contains("artifact_generation_changed"));
    }
}

#[test]
fn hazard_defenses_hide_legacy_sentinels_and_preserve_applicable_zeroes() {
    let f = Fixture::new();
    fs::create_dir_all(f.root.join("packs/hazards")).unwrap();
    let manifest = f.root.join("module.json");
    let mut packs: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    packs["packs"].as_array_mut().unwrap().push(serde_json::json!({"name":"hazards","label":"Hazards","type":"Actor","path":"packs/hazards"}));
    fs::write(manifest, packs.to_string()).unwrap();
    for (id, ac) in [("aaaaaaaaaaaaaaaa", 0), ("bbbbbbbbbbbbbbbb", 15)] {
        let source = serde_json::json!({"_id":id,"name":"Haunt","type":"hazard","system":{
            "attributes":{"hp":{"max":0},"ac":{"value":ac},"hardness":0},
            "saves":{"fortitude":{"value":0,"saveDetail":""},"reflex":{"value":0,"saveDetail":""},"will":{"value":0,"saveDetail":""}}}});
        fs::write(
            f.root.join(format!("packs/hazards/{id}.json")),
            source.to_string(),
        )
        .unwrap();
    }
    let built = f.command(&["index", "build", "--no-embeddings", "--json"], true);
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stdout)
    );
    for (key, applicable) in [
        ("hazards:aaaaaaaaaaaaaaaa", false),
        ("hazards:bbbbbbbbbbbbbbbb", true),
    ] {
        for selection in [vec![], vec!["--section", "defenses"]] {
            let mut argv = vec!["record", "get", key];
            argv.extend(selection);
            let text = f.command(&argv, false);
            assert!(text.status.success());
            let text = String::from_utf8(text.stdout).unwrap();
            assert_eq!(text.contains("HP: 0"), applicable, "{text}");
            assert_eq!(text.contains("Fortitude: +0"), applicable, "{text}");
            argv.push("--json");
            let json = f.data(&argv);
            let defenses = &json["results"][0]["value"]["sections"]["defenses"];
            assert_eq!(defenses["defense_block"]["value"], applicable);
            assert_eq!(defenses["show_saves"], applicable);
            for field in [
                "maximum_hp",
                "armor_class",
                "saves",
                "hardness",
                "broken_threshold",
            ] {
                assert_eq!(defenses.get(field).is_some(), applicable, "{defenses}");
            }
            if applicable {
                assert_eq!(defenses["maximum_hp"]["value"], 0);
                assert_eq!(defenses["saves"]["fortitude"]["value"], 0);
            }
        }
        let full = f.data(&["record", "get", key, "--detail", "full", "--json"]);
        assert_eq!(
            full["results"][0]["value"]["content"]["body"]["value"]["actor"]["saves"]["fortitude"]
                ["value"],
            0
        );
    }
}

#[test]
fn journal_reader_preserves_page_ownership_and_expands_each_page_once() {
    let f = Fixture::new();
    let dir = f.root.join("packs/journals");
    fs::create_dir_all(&dir).unwrap();
    let manifest = f.root.join("module.json");
    let mut packs: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    packs["packs"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "name":"journals", "label":"Journals", "type":"JournalEntry", "path":"packs/journals"
        }));
    fs::write(manifest, packs.to_string()).unwrap();
    let page = |id, name, sort, level, text| {
        serde_json::json!({
            "_id":id, "name":name, "sort":sort, "type":"text",
            "title":{"show":true, "level":level}, "text":{"format":1,"content":text},
        })
    };
    let card = serde_json::json!({"_id":"card000000000018","name":"Card 18","pages":[
        page("page000000000018", "Card 18", 0, 1,
             "<p>Aching Back. @UUID[Compendium.pf2e.actions.Item.aaaaaaaaaaaaaaaa]{Treat Wounds}</p>")
    ]});
    let journal = serde_json::json!({"_id":"ancestries000001","name":"Ancestries","pages":[
        page("dwarf00000000001", "Dwarf", 2, 2, "<p>Stone lore.</p>"),
        page("common0000000001", "Common", 1, 1, "")
    ]});
    for (file, source) in [("card.json", card), ("ancestries.json", journal)] {
        fs::write(dir.join(file), source.to_string()).unwrap();
    }
    let built = f.command(&["index", "build", "--no-embeddings", "--json"], true);
    assert!(built.status.success(), "{built:?}");

    let text = |key, mode| {
        let output = f.command(&["record", "get", key, "--detail", mode], false);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let key = "journals:card000000000018";
    for mode in ["standard", "full"] {
        let rendered = text(key, mode);
        assert_eq!(rendered.matches("Aching Back.").count(), 1, "{rendered}");
        assert_eq!(rendered.matches("Card 18").count(), 1, "{rendered}");
        assert!(
            rendered.contains("Treat Wounds · actions:aaaaaaaaaaaaaaaa"),
            "{rendered}"
        );
        assert!(!rendered.contains("Contents"), "{rendered}");

        let grouped = text("journals:ancestries000001", mode);
        assert!(grouped.contains("Contents\nCommon\n  Dwarf"), "{grouped}");
        assert_eq!(grouped.matches("Common").count(), 1, "{grouped}");
        assert_eq!(
            grouped.matches("Stone lore.").count(),
            usize::from(mode == "full"),
            "{grouped}"
        );
    }
    let ordinary = &f.data(&["record", "get", key, "--json"])["results"][0]["value"];
    assert_eq!(ordinary["selected"]["embedded_path"], serde_json::json!([]));
    let inline = &ordinary["facts"]["value"]["inline_page"]["rules"][0];
    assert!(inline["text"].as_str().unwrap().contains("Aching Back."));
    assert_eq!(
        inline["links"][0]["target"]["target"]["record_key"],
        "actions:aaaaaaaaaaaaaaaa"
    );
    let exact = &inline["navigation"];
    assert_eq!(
        exact["embedded_path"][0]["identity"]["Stable"],
        "page000000000018"
    );
    assert_eq!(exact["field"], "/text/content");
    let read = f.data(&[
        "record",
        "get",
        "--navigation",
        &exact.to_string(),
        "--json",
    ]);
    assert_eq!(read["results"][0]["value"]["rules"][0], *inline);
}

#[test]
fn cleanup_rejects_install_flags_and_protects_both_managed_copies_with_custom_index() {
    let home = tempfile::tempdir().unwrap();
    let command = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_atlas"));
        for var in [
            "HOME",
            "USERPROFILE",
            "LOCALAPPDATA",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
        ] {
            command.env(var, home.path());
        }
        command
            .args(["setup", "--json", "--index"])
            .arg(home.path().join("custom/index.sqlite"));
        command
    };
    let data = if cfg!(target_os = "macos") {
        home.path().join("Library/Application Support")
    } else {
        home.path().to_owned()
    }
    .join("pf2e-atlas");
    let cache = home.path().join("cache");
    fs::create_dir_all(&cache).unwrap();
    let checked = command()
        .args(["--check", "--offline", "--no-embeddings"])
        .output()
        .unwrap();
    assert!(!checked.status.success());
    assert!(
        !home.path().join("custom").exists(),
        "setup check must not create a directory or lock"
    );
    let sentinel = cache.join("preserved");
    fs::write(&sentinel, "cached").unwrap();
    for flags in [
        &["--locale", "en", "clean", "--embeddings"][..],
        &["--embedding-batch-size=32", "clean", "--embeddings"],
        &[
            "--embedding-batch-size",
            "64",
            "clean",
            "--check",
            "--embeddings",
        ],
        &["clean", "--embeddings", "--locale", "en"],
        &["clean", "--embeddings", "--embedding-batch-size=32"],
        &["--check", "clean", "--embeddings"],
        &["--force", "clean", "--embeddings"],
        &["--desktop-progress", "clean", "--embeddings"],
    ] {
        let output = command()
            .arg("--embedding-cache-path")
            .arg(&cache)
            .args(flags)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{flags:?} {output:?}");
        assert!(sentinel.is_file());
        assert!(!home.path().join("custom").exists());
    }
    for name in [
        "workspace.sqlite",
        "separate-workspace.sqlite",
        "workspace.sqlite-wal",
        "separate-workspace.sqlite.setup.lock",
    ] {
        fs::create_dir_all(&data).unwrap();
        let protected = data.join(name);
        fs::write(&protected, "saved").unwrap();
        for check in [true, false] {
            let mut cleanup = command();
            cleanup
                .args(["clean", "--all", "--yes", "--source"])
                .arg(&data)
                .arg("--embedding-cache-path")
                .arg(&cache);
            if check {
                cleanup.arg("--check");
            }
            let output = cleanup.output().unwrap();
            assert!(!output.status.success(), "{output:?}");
            let result: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(result["data"]["targets"][0]["status"], "failed");
            assert_eq!(
                result["data"]["targets"][1]["status"],
                if check { "planned" } else { "removed" }
            );
            assert_eq!(fs::read_to_string(&protected).unwrap(), "saved");
        }
        fs::remove_file(protected).unwrap();
        fs::create_dir_all(&cache).unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        // Canonicalizing either complete path would skip the intermediate
        // link in the cache and leave the configured workspace dangling.
        let actual = home.path().join("other.sqlite");
        fs::write(&actual, "saved").unwrap();
        let alias = cache.join("alias.sqlite");
        symlink("../other.sqlite", &alias).unwrap();
        let configured = data.join("separate-workspace.sqlite");
        symlink(&alias, &configured).unwrap();
        for check in [true, false] {
            let mut cleanup = command();
            cleanup
                .args(["clean", "--embeddings", "--yes", "--embedding-cache-path"])
                .arg(&cache);
            if check {
                cleanup.arg("--check");
            }
            let output = cleanup.output().unwrap();
            let result: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(
                result["data"]["targets"][0]["status"], "failed",
                "{output:?}"
            );
            assert!(!output.status.success());
            assert_eq!(fs::read_to_string(&configured).unwrap(), "saved");
        }
    }
}
