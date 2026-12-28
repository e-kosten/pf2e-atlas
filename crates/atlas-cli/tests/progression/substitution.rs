//! Resolve the complete award against the same corpus used by Search.
use super::{command, successful_data};
use serde_json::Value;
use std::{fs, path::PathBuf};

#[test]
#[ignore = "requires ATLAS_PF2E_SOURCE"]
fn substitution_tracks_resolution_even_when_only_a_target_changes() {
    const OWNER: &str = "heritages:PQuJEYI0UFl8W7fH";
    const ORIGINAL: &str = "feats-srd:BStw1cANwx5baL6d";
    const REPLACEMENT: &str = "feats-srd:Lc4dJZivRwU3QEmT";
    let pin = PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let (dir, root) = fixture();
    let feats = root.join("packs/feats");
    let load =
        |file: &str| serde_json::from_slice::<Value>(&fs::read(pin.join(file)).unwrap()).unwrap();
    let mut owner = load("heritages/fleshwarp/cataphract-fleshwarp.json");
    let original = load("feats/general/level-1/armor-proficiency.json");
    let mut other = load("feats/skill/level-1/armor-assist.json");
    let provider = root.join("packs/heritages/provider.json");
    fs::write(&provider, owner.to_string()).unwrap();
    let feat = feats.join("original.json");
    fs::write(&feat, original.to_string()).unwrap();
    fs::write(feats.join("replacement.json"), other.to_string()).unwrap();
    let check = |workspace: &str, target: &str, admitted: bool| {
        let index = dir.path().join(workspace).join("workspace.sqlite");
        fs::create_dir_all(index.parent().unwrap()).unwrap();
        successful_data(
            &command()
                .args(["index", "build", "--no-embeddings", "--json", "--source"])
                .arg(&root)
                .arg("--output")
                .arg(&index)
                .output()
                .unwrap(),
        );
        let run = |args: &[&str]| {
            command()
                .args(args)
                .arg("--index")
                .arg(&index)
                .env("COLUMNS", "180")
                .output()
                .unwrap()
        };
        assert_eq!(
            successful_data(&run(&["index", "validate", "--no-embeddings", "--json"]))["valid"],
            true
        );
        let found = successful_data(&run(&[
            "search",
            "--where",
            r#"proficiency_grants.exists(g, g.subject == "athletics" && g.rank == "trained")"#,
            "--json",
        ]));
        assert_eq!(
            found["rows"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["record"]["record_key"] == OWNER),
            admitted
        );
        {
            let workspace = atlas_runtime::Workspace::at(&index).unwrap();
            let reader = atlas_index::SqliteIndexReader::from_session(
                workspace
                    .read(atlas_runtime::WORKSPACE_SCHEMA_VERSION)
                    .unwrap(),
            )
            .unwrap();
            let [owner, original, replacement] =
                [OWNER, target, REPLACEMENT].map(|s| atlas_domain::RecordKey::parse(s).unwrap());
            // Start at the actual incoming target, even on an ID change.
            let keys = [original.clone(), replacement.clone(), owner.clone()];
            let scoped = keys
                .iter()
                .map(|key| reader.record_has_progression(key).unwrap())
                .collect::<Vec<_>>();
            let batch = reader.progression_record_keys(&keys).unwrap();
            assert_eq!(scoped, keys.each_ref().map(|key| batch.contains(key)));
            assert_eq!(batch.contains(&owner), admitted);
            // Both feats retain independent progression.
            assert!(batch.contains(&original) && batch.contains(&replacement));
        }
        for (key, dir, label) in [
            (OWNER, "outgoing-connections", "Armor Proficiency"),
            (target, "incoming-connections", "Cataphract Fleshwarp"),
            (REPLACEMENT, "incoming-connections", "Cataphract Fleshwarp"),
        ] {
            let out = run(&["record", "progression", key, "--direction", dir]);
            assert!(out.status.success(), "{out:?}");
            let text = String::from_utf8(out.stdout).unwrap();
            let neighbor = if key == OWNER { target } else { OWNER };
            let heading = text
                .lines()
                .find(|line| line.trim().split(" · ").next() == Some(label));
            assert_eq!(heading.is_some(), admitted, "{text}");
            if let Some(heading) = heading {
                assert!(heading.ends_with(&format!("[{neighbor}]")), "{text}");
            }
            assert_eq!(
                text.contains("your class makes you trained"),
                admitted,
                "{text}"
            );
        }
    };
    check("updated", ORIGINAL, true);
    check("fresh", ORIGINAL, true);
    let mut guarded = owner.clone();
    guarded["system"]["rules"][0]["predicate"] = serde_json::json!(["class:rogue"]);
    fs::write(&provider, guarded.to_string()).unwrap();
    check("updated", ORIGINAL, false);
    let mut direct = owner.clone();
    direct["system"]["rules"][0]["uuid"] = "Compendium.pf2e.feats-srd.Item.BStw1cANwx5baL6d".into();
    fs::write(&provider, direct.to_string()).unwrap();
    check("updated", ORIGINAL, false);
    fs::write(&provider, owner.to_string()).unwrap();
    check("updated", ORIGINAL, true);
    other["_id"] = "NewId00000000002".into();
    let collision = feats.join("collision.json");
    fs::write(&collision, other.to_string()).unwrap();
    check("updated", ORIGINAL, false);
    check("fresh-collision", ORIGINAL, false);
    // Restoring a single stale outcome must fail a deep validation even
    // though every source record and raw relationship is unchanged.
    let index = dir.path().join("fresh-collision/workspace.sqlite");
    let conn = rusqlite::Connection::open(&index).unwrap();
    conn.execute(
        "ATTACH DATABASE ?1 AS healthy",
        [dir.path().join("fresh/workspace.sqlite").to_str().unwrap()],
    )
    .unwrap();
    assert_eq!(conn.execute("INSERT INTO main.progression_outcomes(owner_record_id,ordinal,field_path,producer,option_index,target_subject,operation,subject,rank,selection,duration,level,timing,earliest_level,grant_part,step_index,effect_index,member_index)
        SELECT (SELECT record_id FROM main.records WHERE key=?1),ordinal,field_path,producer,option_index,target_subject,operation,subject,rank,selection,duration,level,timing,earliest_level,grant_part,step_index,effect_index,member_index
        FROM healthy.progression_outcomes WHERE owner_record_id=(SELECT record_id FROM healthy.records WHERE key=?1) LIMIT 1",[OWNER]).unwrap(),1);
    drop(conn);
    let invalid = command()
        .args(["index", "validate", "--no-embeddings", "--json", "--index"])
        .arg(&index)
        .output()
        .unwrap();
    assert!(!invalid.status.success(), "{invalid:?}");
    fs::remove_file(collision).unwrap();
    check("updated", ORIGINAL, true);
    let mut moved = original.clone();
    moved["_id"] = "NewId00000000001".into();
    fs::write(&feat, moved.to_string()).unwrap();
    check("updated", "feats-srd:NewId00000000001", false);
    check("fresh-id", "feats-srd:NewId00000000001", false);
    fs::write(&feat, original.to_string()).unwrap();
    owner["system"]["rules"]
        .as_array_mut()
        .unwrap()
        .insert(0, serde_json::json!({"key":"RollOption","option":"extra"}));
    fs::write(&provider, owner.to_string()).unwrap();
    check("updated", ORIGINAL, true);
}

fn fixture() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("source");
    let feats = root.join("packs/feats");
    for path in [
        &feats,
        &root.join("packs/heritages"),
        &root.join("packs/backgrounds"),
        &root.join("static/lang"),
    ] {
        fs::create_dir_all(path).unwrap();
    }
    fs::write(root.join("static/lang/en.json"), "{}").unwrap();
    fs::write(root.join("module.json"),serde_json::json!({
        "id":"pf2e","version":atlas_maintenance::desktop_reference_baseline().1,
        "packs":[{"name":"feats-srd","label":"Feats","path":"packs/feats","type":"Item","system":"pf2e"},
        {"name":"backgrounds","label":"Backgrounds","path":"packs/backgrounds","type":"Item","system":"pf2e"},
        {"name":"heritages","label":"Heritages","path":"packs/heritages","type":"Item","system":"pf2e"}]
    }).to_string()).unwrap();

    (dir, root)
}

#[test]
#[ignore = "requires ATLAS_PF2E_SOURCE"]
fn inherited_awards_follow_written_and_structured_resolutions_on_refresh() {
    let (dir, root) = fixture();
    let pin = PathBuf::from(std::env::var_os("ATLAS_PF2E_SOURCE").unwrap()).join("packs/pf2e");
    let load =
        |file: &str| serde_json::from_slice::<Value>(&fs::read(pin.join(file)).unwrap()).unwrap();
    let mut target = load("feats/skill/level-1/additional-lore.json");
    fs::write(root.join("packs/feats/lore.json"), target.to_string()).unwrap();
    let mut providers = vec![];
    for (pack, path) in [
        (
            "feats",
            "feats/archetype/wild-hunter/level-8/wild-hunter-dedication.json",
        ),
        ("backgrounds", "backgrounds/library-dweller.json"),
        (
            "heritages",
            "heritages/automaton/newly-minted-automaton.json",
        ),
        (
            "feats",
            "feats/archetype/gladiator/gladiator-dedication.json",
        ),
    ] {
        let doc = load(path);
        let id = doc["_id"].as_str().unwrap();
        fs::write(
            root.join(format!("packs/{pack}/{id}.json")),
            doc.to_string(),
        )
        .unwrap();
        let key = if pack == "feats" { "feats-srd" } else { pack };
        providers.push(format!("{key}:{id}"));
    }
    let check = |name: &str, resolves: bool| {
        let index = dir.path().join(name).join("workspace.sqlite");
        fs::create_dir_all(index.parent().unwrap()).unwrap();
        successful_data(
            &command()
                .args(["index", "build", "--no-embeddings", "--json", "--source"])
                .arg(&root)
                .arg("--output")
                .arg(&index)
                .output()
                .unwrap(),
        );
        let run = |args: &[&str]| {
            successful_data(
                &command()
                    .args(args)
                    .arg("--index")
                    .arg(&index)
                    .arg("--json")
                    .output()
                    .unwrap(),
            )
        };
        assert_eq!(
            run(&["index", "validate", "--no-embeddings"])["valid"],
            true
        );
        for (position, owner) in providers.iter().enumerate() {
            let page = run(&[
                "record",
                "progression",
                owner,
                "--direction=outgoing-connections",
            ]);
            let inherited = page["result"]["page"]["grants"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|entry| entry["grant"]["inherited_from"] == "feats-srd:BocFD2KV0qgUC76x");
            // Gladiator names the feat in prose without an authored link.
            assert_eq!(inherited, resolves || position == 3, "{owner}: {page}");
        }
    };
    check("update", true);
    target["_id"] = "OtherLoreId00001".into();
    let collision = root.join("packs/feats/other.json");
    fs::write(&collision, target.to_string()).unwrap();
    check("update", false);
    check("fresh", false);
    fs::remove_file(collision).unwrap();
    check("update", true);
}
