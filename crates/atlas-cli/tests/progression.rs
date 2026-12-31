#[path = "progression/substitution.rs"]
mod substitution;

use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

const BATTLE_MEDICINE: &str = "feats:battlemedicine01";
const EMERGENCY_MEDIC: &str = "feats:emergencymedic01";

struct Fixture {
    _directory: tempfile::TempDir,
    index: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::Builder::new()
            .prefix("GM's progression ")
            .tempdir()
            .unwrap();
        let root = directory.path().join("source");
        fs::create_dir_all(root.join("packs/feats")).unwrap();
        fs::create_dir_all(root.join("static/lang")).unwrap();
        fs::write(root.join("static/lang/en.json"), "{}").unwrap();
        fs::write(
            root.join("module.json"),
            json!({
                "id": "pf2e",
                "version": atlas_maintenance::desktop_reference_baseline().1,
                "packs": [{"name":"feats","label":"Feats","type":"Item","system":"pf2e","path":"packs/feats"}]
            }).to_string(),
        ).unwrap();
        let write_feat = |key: &str, name: &str, level: u8, requirements: &[&str]| {
            let prerequisites = requirements
                .iter()
                .map(|text| json!({"value": text}))
                .collect::<Vec<_>>();
            let source = json!({
                "_id": key, "name": name, "type":"feat",
                "system": {
                    "category": "general",
                    "level": {"value": level},
                    "description": {"value":"<p>Fixture feat.</p>"},
                    "prerequisites": {"value": prerequisites}
                }
            });
            fs::write(
                root.join(format!("packs/feats/{key}.json")),
                source.to_string(),
            )
            .unwrap();
        };
        write_feat("battlemedicine01", "Battle Medicine", 1, &[]);
        write_feat("steadyhands00001", "Steady Hands", 1, &[]);
        write_feat(
            "emergencymedic01",
            "Emergency Medic",
            2,
            &[
                "Battle Medicine or Steady Hands",
                "trained in Medicine",
                "at least 100 years old",
            ],
        );
        write_feat("duplicate0000001", "Duplicate Feat", 1, &[]);
        write_feat("duplicate0000002", "Duplicate Feat", 1, &[]);
        for n in 0..13 {
            let key = format!("dependent{n:07}");
            let name = format!("Dependent {n:02}");
            write_feat(&key, &name, 4, &["Battle Medicine"]);
        }
        // One record is both a named prerequisite and a source of a grant.
        fs::write(root.join("packs/feats/mentor.json"), json!({
            "_id":"mentor0000000001", "name":"Mentor", "type":"feat",
            "system": {
                "category":"general", "level":{"value":1},
                "rules":[{"key":"GrantItem","uuid":"Compendium.pf2e.feats.Item.apprentice000001"}]
            }
        }).to_string()).unwrap();
        write_feat(
            "apprentice000001",
            "Apprentice",
            2,
            &["Mentor", "trained in Religion"],
        );
        write_feat("journeyman000001", "Journeyman", 4, &["Mentor"]);
        write_feat("master0000000001", "Master Artisan", 6, &["Mentor"]);
        write_feat("teacher000000001", "Teacher", 8, &["Mentor"]);
        let index = directory.path().join("workspace.sqlite");
        let output = command()
            .args(["index", "build", "--no-embeddings", "--json", "--source"])
            .arg(root)
            .arg("--output")
            .arg(&index)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        Self {
            _directory: directory,
            index,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        command()
            .args(args)
            .arg("--index")
            .arg(&self.index)
            .output()
            .unwrap()
    }
}

fn command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_atlas"));
    for name in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_PREFIX",
        "ATLAS_LOG",
    ] {
        command.env_remove(name);
    }
    command.env("NO_COLOR", "1").env("COLUMNS", "40");
    command
}

fn successful_data(output: &Output) -> Value {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(envelope["status"], "ok");
    envelope["data"].clone()
}

#[test]
fn text_and_json_keep_alternative_requirements_and_record_get_handoffs() {
    let fixture = Fixture::new();
    let args = [
        "record",
        "progression",
        "Emergency Medic",
        "--direction",
        "prerequisites",
    ];
    let output = fixture.run(&args);
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    for line in text.lines() {
        assert!(unicode_width::UnicodeWidthStr::width(line) <= 40, "{line}");
    }
    for expected in [
        "Any of",
        "Battle Medicine",
        "Steady Hands",
        "Trained in Medicine",
        "at least 100 years old",
    ] {
        assert!(text.contains(expected), "{expected} in {text}");
    }

    let data = successful_data(&fixture.run(&[&args[..], &["--json"]].concat()));
    let requirements = &data["result"]["prerequisites"][0]["body"]["children"];
    assert!(!text.contains("[unresolved]"), "{text}");
    let prose = &requirements[2];
    assert_eq!(prose["body"]["kind"], "authored_text");
    assert_eq!(prose["label"], "at least 100 years old");
    assert!(prose.get("fact").is_none());
    assert_eq!(prose["source_location"]["record"], EMERGENCY_MEDIC);
    assert_eq!(
        prose["source_location"]["field"],
        "/system/prerequisites/value/2/value"
    );
    assert_eq!(prose["path"], "/requirements/2/expression");
    assert!(prose.get("navigation").is_none() && prose.get("subject_key").is_none());
    assert_eq!(requirements[0]["body"]["kind"], "any_of");
    assert_eq!(requirements[1]["label"], "Trained in Medicine");
    assert_eq!(
        requirements[1]["body"],
        json!({
            "kind": "proficiency",
            "subject": { "kind": "skill", "name": "Medicine" },
            "minimum": "trained",
            "rank_label": "Trained"
        })
    );
    assert!(requirements[1].get("subject_key").is_none());
    assert_eq!(
        requirements[0]["body"]["children"][0]["body"]["record_key"],
        BATTLE_MEDICINE
    );
    assert_eq!(
        requirements[0]["body"]["children"][1]["body"]["record_key"],
        "feats:steadyhands00001"
    );
    let link = &requirements[0]["body"]["children"][0]["navigation"];
    assert_eq!(link["record_key"], BATTLE_MEDICINE);
    let navigation = link.to_string();
    let linked =
        successful_data(&fixture.run(&["record", "get", "--navigation", &navigation, "--json"]));
    assert_eq!(
        linked["results"][0]["value"]["identity"]["record_key"],
        BATTLE_MEDICINE
    );

    let get = successful_data(&fixture.run(&["record", "get", EMERGENCY_MEDIC, "--json"]));
    let handoff = get["results"][0]["value"]["progression"]["open_args"]
        .as_array()
        .unwrap();
    assert_eq!(handoff[2], "progression");
    assert_eq!(
        handoff.last().and_then(Value::as_str),
        Some(EMERGENCY_MEDIC)
    );
    assert!(handoff.iter().any(|value| {
        value
            .as_str()
            .is_some_and(|arg| arg == format!("--index={}", fixture.index.display()))
    }));
}

#[test]
fn progression_continuations_keep_the_exact_key_workspace_and_generation() {
    let fixture = Fixture::new();
    let data =
        successful_data(&fixture.run(&["record", "progression", "Battle Medicine", "--json"]));
    let generation = data["artifact_generation"].as_str().unwrap();
    let first = &data["result"]["required_by"];
    assert_eq!(first["entries"].as_array().unwrap().len(), 12);
    assert_eq!(
        first["entries"][0]["navigation"]["record_key"],
        EMERGENCY_MEDIC
    );
    assert_eq!(first["entries"][0]["witnesses"][0]["alternative"], true);

    let next_args = first["next_args"].as_array().unwrap();
    let args = next_args
        .iter()
        .skip(1)
        .map(|arg| arg.as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(args.last().copied(), Some(BATTLE_MEDICINE));
    let next = successful_data(&command().args(&args).output().unwrap());
    assert_eq!(next["artifact_generation"], generation);
    assert_eq!(next["result"]["kind"], "required_by");
    let rows = next["result"]["page"]["entries"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| row["title"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Dependent 11", "Dependent 12"]
    );
    assert!(next["result"]["page"].get("next_args").is_none());

    let stale_args = args.iter().map(|arg| {
        if arg.starts_with("--artifact-generation=") {
            "--artifact-generation=stale"
        } else {
            *arg
        }
    });
    let output = command().args(stale_args).output().unwrap();
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let failure: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(failure["error"]["code"], "artifact_generation_changed");
}

#[test]
fn progression_reports_resolution_and_flag_errors() {
    let fixture = Fixture::new();
    for (record, code) in [
        ("Duplicate Feat", "record_resolution_ambiguous"),
        ("Missing Exact Name", "record_resolution_miss"),
    ] {
        let output = fixture.run(&["record", "progression", record, "--json"]);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        let failure: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(failure["error"]["code"], code);
        if record == "Duplicate Feat" {
            assert_eq!(
                failure["error"]["details"]["candidates"]
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
        }
    }

    for (subject, controls) in [
        (BATTLE_MEDICINE, &["--pool", "archetype-feats"][..]),
        (BATTLE_MEDICINE, &["--direction", "pool"]),
        (BATTLE_MEDICINE, &["--access-section", "providers"]),
        (
            BATTLE_MEDICINE,
            &[
                "--direction",
                "available-through",
                "--offset",
                "12",
                "--artifact-generation",
                "old",
            ],
        ),
        (
            "Battle Medicine",
            &[
                "--direction",
                "required-by",
                "--offset",
                "12",
                "--artifact-generation",
                "old",
            ],
        ),
    ] {
        let output = command()
            .args(["record", "progression", subject, "--json", "--index"])
            .arg(fixture.index.with_file_name("missing.sqlite"))
            .args(controls)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        let failure: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(failure["error"]["code"], "invalid_request");
    }
}

#[test]
fn focused_connections_continue_their_own_witness_pages() {
    let fixture = Fixture::new();
    let overview =
        successful_data(&fixture.run(&["record", "progression", "Battle Medicine", "--json"]));
    let opens = overview["result"]["outgoing"]["open_args"]
        .as_array()
        .unwrap();
    let args = opens
        .iter()
        .skip(1)
        .map(|arg| arg.as_str().unwrap())
        .collect::<Vec<_>>();
    assert!(args.contains(&"--direction=outgoing-connections"));
    assert!(!args.iter().any(|arg| arg.starts_with("--offset")));
    let first = successful_data(&command().args(&args).output().unwrap());
    let first_page = &first["result"]["page"];
    let moves = first_page["next_args"].as_array().unwrap();
    let args = moves
        .iter()
        .skip(1)
        .map(|arg| arg.as_str().unwrap())
        .collect::<Vec<_>>();
    let second = successful_data(&command().args(&args).output().unwrap());
    let keys = |result: &Value| {
        result["result"]["page"]["record_routes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["navigation"]["record_key"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let mut all = keys(&first);
    assert_eq!(all.len(), 12);
    let remaining = keys(&second);
    assert_eq!(remaining.len(), 2);
    all.extend(remaining);
    assert_eq!(
        all.into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        14
    );
    assert!(second["result"]["page"]["next_args"].is_null());
    assert_eq!(first["artifact_generation"], second["artifact_generation"]);

    let incoming = successful_data(&fixture.run(&[
        "record",
        "progression",
        "Emergency Medic",
        "--direction",
        "incoming-connections",
        "--json",
    ]));
    assert_eq!(incoming["result"]["direction"], "incoming");
    let mut sources = keys(&incoming);
    sources.sort_unstable();
    assert_eq!(sources, [BATTLE_MEDICINE, "feats:steadyhands00001"]);
    let stale = fixture.run(&[
        "record",
        "progression",
        BATTLE_MEDICINE,
        "--direction",
        "outgoing-connections",
        "--offset=12",
        "--artifact-generation=old",
        "--json",
    ]);
    assert_eq!(stale.status.code(), Some(3));
    let error: Value = serde_json::from_slice(&stale.stdout).unwrap();
    assert_eq!(error["error"]["code"], "artifact_generation_changed");
}

#[test]
fn entry_evidence_is_an_explicit_access_json_option() {
    let fixture = Fixture::new();
    let base = [
        "record",
        "progression",
        BATTLE_MEDICINE,
        "--include-entry-requirements",
    ];
    let plain = fixture.run(&base);
    assert_eq!(plain.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&plain.stderr).contains("--json"));
    let invalid = fixture.run(&[&base[..], &["--json", "--direction", "prerequisites"]].concat());
    assert_eq!(invalid.status.code(), Some(2));
    let error: Value = serde_json::from_slice(&invalid.stdout).unwrap();
    assert_eq!(error["error"]["code"], "invalid_request");
    assert!(
        error["error"]["message"]
            .as_str()
            .unwrap()
            .contains("--include-entry-requirements")
    );
    let view = successful_data(&fixture.run(&[&base[..], &["--json"]].concat()));
    let continuation = view["result"]["required_by"]["next_args"]
        .as_array()
        .unwrap();
    assert!(!continuation.contains(&json!("--include-entry-requirements")));
}

#[test]
fn text_counts_each_neighbor_once_across_grants_and_named_prerequisites() {
    let fixture = Fixture::new();
    let read = |record: &str, direction: &str| {
        let output = fixture.run(&["record", "progression", record, "--direction", direction]);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    for direction in ["overview", "outgoing-connections"] {
        let rendered = read("Mentor", direction);
        let (_, rows) = rendered.split_once("Outgoing connections").unwrap();
        assert_eq!(
            rows.matches("[feats:apprentice000001]").count(),
            1,
            "{rows}"
        );
        assert!(rows.contains("Apprentice · General Feat"), "{rows}");
        assert!(!rows.contains("Apprentice · Level 2"), "{rows}");
        assert_eq!(rows.matches("Printed level 2").count(), 1, "{rows}");
        assert!(rows.contains("Declared grant"), "{rows}");
        assert!(rows.contains("Trained in Religion"), "{rows}");
        assert!(
            rows.contains("Journeyman") && rows.contains("Master Artisan"),
            "{rows}"
        );
        assert_eq!(
            rows.contains("Teacher"),
            direction == "outgoing-connections",
            "{rows}"
        );
    }
    let incoming = read("Apprentice", "incoming-connections");
    assert_eq!(
        incoming.matches("[feats:mentor0000000001]").count(),
        1,
        "{incoming}"
    );
    assert!(
        incoming.contains("Mentor · Level 1 · General Feat"),
        "{incoming}"
    );
    assert!(
        incoming.contains("Declared grant") && incoming.contains("Named prerequisite"),
        "{incoming}"
    );
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS with pinned progression records"]
fn progression_search_proofs_continue_in_the_original_workspace() {
    let index = std::env::var("ATLAS_PROGRESSION_CORPUS").unwrap();
    let filter = r#"progression_effects.exists(e, e.target in ["spells-srd:sUr5KCpeE6AXfvPp","spells-srd:TVKNbcgTee19PXZR","spells-srd:0zU8CPejjQFnhZFI","spells-srd:pwzdSlJgYqN7bs2w"])"#;
    let search = |detail: &str| {
        let mut cmd = command();
        cmd.args([
            "search", "--where", filter, "--index", &index, "--detail", detail, "--limit", "100",
        ]);
        cmd
    };
    for detail in ["preview", "full"] {
        let output = search(detail).arg("--json").output().unwrap();
        let data = successful_data(&output);
        let result = data["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["record"]["record_key"] == "feats-srd:HkbP5zbN2meRiP7w")
            .unwrap();
        let paths = &result["progression_matches"];
        assert_eq!(paths["page"]["total"], 4);
        assert_eq!(paths["actions"].as_array().unwrap().len(), 3);
        let mut args = paths["next_args"]
            .as_array()
            .unwrap()
            .iter()
            .skip(1)
            .map(|arg| arg.as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        let next = successful_data(&command().args(&args).output().unwrap());
        assert_eq!(next["artifact_generation"], data["artifact_generation"]);
        assert_eq!(next["page"]["number"], 2);
        assert_eq!(next["actions"].as_array().unwrap().len(), 1);
        assert!(next["next_args"].is_null());
        assert!(
            !paths["actions"]
                .as_array()
                .unwrap()
                .contains(&next["actions"][0])
        );
        *args
            .iter_mut()
            .find(|arg| arg.starts_with("--artifact-generation="))
            .unwrap() = "--artifact-generation=stale".into();
        assert!(!command().args(&args).output().unwrap().status.success());
    }
    let output = search("preview").output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Psi Development with The Tangible Dream offers"));
    assert!(text.contains("--progression"));
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS"]
fn spell_continuations_replay_each_prior_answer_and_the_scoped_grants() {
    let index = std::env::var("ATLAS_PROGRESSION_CORPUS").unwrap();
    let run = |args: &[String]| {
        let out = command().args(args).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["data"].take()
    };
    let open = |item: &Value| {
        let args = serde_json::from_value::<Vec<String>>(item["open_args"].clone()).unwrap();
        assert_eq!(args[0], "atlas");
        assert!(args.contains(&format!("--index={index}")));
        args[1..].to_vec()
    };
    let root = run(&[
        "record".into(),
        "progression".into(),
        "classfeatures:iwAzV1IlQ2pMHQoB".into(),
        format!("--index={index}"),
        "--json".into(),
    ]);
    let mut page = run(&open(&root["result"]["choices"][0]));
    let mut terminal = vec![];
    for title in ["Flames", "Moloch"] {
        let entry = page["result"]["options"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["title"] == title)
            .unwrap();
        terminal = open(entry);
        page = run(&terminal);
    }
    let links = page["result"]["page"]["links"].as_array().unwrap();
    assert_eq!(links.len(), 3);
    for (link, (name, note)) in links.iter().zip([
        ("Breathe Fire", "Already granted"),
        ("Acid Storm", "level 11"),
        ("Fiery Body", "level 13"),
    ]) {
        assert_eq!(link["neighbor"]["label"], name);
        assert!(link["route"].to_string().contains(note));
    }
    let text = command()
        .args(terminal.iter().filter(|arg| *arg != "--json"))
        .output()
        .unwrap();
    assert!(text.status.success());
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(
        text.contains("Fiery Body") && text.contains("level 13"),
        "{text}"
    );
    for wrong in [
        "#deities:g1VxllMjs2YRIJAm#deities:g1VxllMjs2YRIJAm",
        "#classfeatures:iwAzV1IlQ2pMHQoB",
        "#",
    ] {
        let malformed = terminal
            .iter()
            .map(|arg| arg.replace("#deities:g1VxllMjs2YRIJAm", wrong));
        let output = command().args(malformed).output().unwrap();
        assert!(!output.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&output.stdout).unwrap()["error"]["code"],
            "invalid_request"
        );
    }
}

#[path = "progression/spell_inputs.rs"]
mod spell_inputs;

#[path = "progression/spell_timing.rs"]
mod spell_timing;
