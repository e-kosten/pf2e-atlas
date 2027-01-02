use super::*;

const ATTUNEMENT: &str = "classfeatures:AHMjKkIx21AoMc9W";
const STEWARD: &str = "classfeatures:ILGq8LQBnwsAz2jK";
const SPEAKER: &str = "classfeatures:2XlUg9JXtwnSbWOY";
const VESSEL: &str = "spells-srd:PrlR2sLWeiuTcPF2";

fn index() -> String {
    format!(
        "--index={}",
        std::env::var("ATLAS_PROGRESSION_CORPUS").unwrap()
    )
}

fn overview(key: &str) -> Value {
    successful_data(
        &command()
            .args([
                "record",
                "progression",
                key,
                "--path-mode=repo",
                &index(),
                "--json",
            ])
            .output()
            .unwrap(),
    )
}

fn replay(args: &Value) -> Vec<String> {
    let args = serde_json::from_value::<Vec<String>>(args.clone()).unwrap();
    assert_eq!(args[0], "atlas");
    assert!(args.contains(&index()));
    assert!(args.iter().any(|s| s == "--path-mode=repo"));
    args[1..].to_vec()
}

fn run(args: &Value) -> Value {
    successful_data(&command().args(replay(args)).output().unwrap())
}

fn by_key<'a>(values: &'a Value, key: &str) -> &'a Value {
    values
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["key"] == key)
        .unwrap()
}

fn control<'a>(view: &'a Value, key: &str) -> &'a Value {
    by_key(&view["path"]["controls"], key)
}

fn choose(view: &Value, input: &str, key: &str) -> Value {
    run(&by_key(&control(view, input)["options"], key)["open_args"])
}

fn members(view: &Value) -> &[Value] {
    view["result"]["page"]["decisions"]["direct_options"]["entries"]
        .as_array()
        .unwrap()
}

fn steward(view: &Value) -> &Value {
    &members(view)
        .iter()
        .find(|e| e["navigation"]["record_key"] == STEWARD)
        .unwrap()["open_args"]
}

fn has_spell(view: &Value, key: &str) -> bool {
    view["result"]["page"]["record_routes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["navigation"]["record_key"] == key)
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS"]
fn cantrip_commands_keep_both_damage_filters_and_the_separate_harm_condition() {
    for (owner, damage) in [
        ("feats-srd:tY9OothqtV3vMQUe", true),
        ("heritages:By1y7HCfVPgX2GmI", false),
    ] {
        let offer = &overview(owner)["result"]["choices"][0];
        let args = replay(&offer["open_args"]);
        let out = command()
            .args(args.iter().filter(|a| *a != "--json"))
            .output()
            .unwrap();
        assert!(out.status.success());
        let human = String::from_utf8(out.stdout).unwrap();
        let search = human
            .lines()
            .map(str::trim)
            .find(|line| line.starts_with("atlas search "))
            .unwrap();
        assert!(search.contains(&format!("spell.deals_damage == {damage}")));
        assert!(search.ends_with("--path-mode=repo"));
        assert_eq!(human.contains("other direct harm"), !damage);
    }
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS"]
fn attunement_replays_primary_changes_and_withdrawal_before_opening_vessel_spells() {
    let before = overview("Apparition Attunement");
    assert_eq!(control(&before, "attuned")["max_selections"], 2);
    let one = choose(&before, "attuned", STEWARD);
    let two = choose(&one, "attuned", SPEAKER);
    let mut full = choose(&two, "attunement-stage", "classfeatures:avLo2Jl3mNWssp0W");
    for _ in 0..2 {
        let key = control(&full, "attuned")["options"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| {
                v["open_args"].is_array()
                    && !control(&full, "attuned")["selected"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|s| s["key"] == v["key"])
            })
            .unwrap();
        full = run(&key["open_args"]);
    }
    let medium = choose(&full, "primary-limit", "classfeatures:k6c2gesVQ8QuEWGm");
    let first = choose(&medium, "primary-apparition", STEWARD);
    let both = choose(&first, "primary-apparition", SPEAKER);
    assert_eq!(
        control(&both, "primary-apparition")["selected"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let reduced = run(&by_key(&control(&both, "attuned")["selected"], STEWARD)["remove_args"]);
    assert_eq!(
        control(&reduced, "attuned")["selected"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    let primary = choose(&two, "primary-apparition", STEWARD);
    assert_eq!(members(&primary).len(), 2);
    let args = steward(&primary);
    assert_eq!(args.as_array().unwrap().last().unwrap(), ATTUNEMENT);
    let spells = run(args);
    assert_eq!(spells["record"]["navigation"]["record_key"], STEWARD);
    assert!(has_spell(&spells, VESSEL));
    let text = command()
        .args(replay(args).iter().filter(|s| *s != "--json"))
        .output()
        .unwrap();
    assert!(text.status.success());
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(
        text.contains("Bile") && text.contains("Primary apparition") && text.contains("--follow="),
        "{text}"
    );
    let changed = choose(&primary, "primary-apparition", SPEAKER);
    let other = run(steward(&changed));
    assert!(!has_spell(&other, VESSEL));
    assert!(has_spell(&other, "spells-srd:sxQZ6yqTn0czJxVd"));
    let removed = run(&by_key(&control(&primary, "attuned")["selected"], STEWARD)["remove_args"]);
    assert_eq!(
        control(&removed, "primary-apparition")["selected"],
        json!([])
    );
    assert_eq!(members(&removed).len(), 1);
    assert_eq!(members(&removed)[0]["navigation"]["record_key"], SPEAKER);
    let again = choose(&removed, "attuned", STEWARD);
    assert_eq!(control(&again, "primary-apparition")["selected"], json!([]));
    let reject = |args: Vec<String>, code: &str| {
        let output = command().args(args).output().unwrap();
        assert!(!output.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&output.stdout).unwrap()["error"]["code"],
            code
        );
    };
    for (from, to) in [
        (
            r#""primary-apparition","set","classfeatures:ILGq8LQBnwsAz2jK""#,
            r#""primary-apparition","set","classfeatures:95maDg6AsCTLPAmS""#,
        ),
        (
            r#""member":"classfeatures:ILGq8LQBnwsAz2jK""#,
            r#""member":"classfeatures:95maDg6AsCTLPAmS""#,
        ),
        // Both values are valid individually. A member continuation cannot
        // carry an extra edit changing the current primary apparition.
        (
            r#""primary-apparition","set","classfeatures:ILGq8LQBnwsAz2jK""#,
            r#""primary-apparition","set","classfeatures:2XlUg9JXtwnSbWOY"],["primary-apparition","set","classfeatures:ILGq8LQBnwsAz2jK""#,
        ),
        (SPEAKER, STEWARD),
        ("v3/", "v3/other/"),
        ("v3/", &format!("v3/{}", "x".repeat(2048))),
    ] {
        let malformed = replay(args).into_iter().map(|arg| arg.replace(from, to));
        reject(malformed.collect(), "invalid_request");
    }
    let mut wrong_record = replay(args);
    *wrong_record.last_mut().unwrap() = "feats-srd:hT4INKGtly4QY8KN".into();
    reject(wrong_record, "invalid_request");
    let mut stale = replay(args);
    *stale
        .iter_mut()
        .find(|arg| arg.starts_with("--artifact-generation="))
        .unwrap() = "--artifact-generation=stale".into();
    reject(stale, "artifact_generation_changed");
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS"]
fn domain_control_continues_to_later_deities_and_filters_their_spells() {
    let mut page = overview("feats-srd:hT4INKGtly4QY8KN");
    let mut pages = 1;
    let deity = "deities:g1VxllMjs2YRIJAm";
    loop {
        let deities = control(&page, "domain-deity");
        if deities["options"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["key"] == deity)
        {
            break;
        }
        page = run(&deities["next_args"]);
        pages += 1;
        assert!(pages < 20);
    }
    assert!(pages > 1);
    let spells = choose(&page, "domain-deity", deity);
    assert!(has_spell(&spells, "spells-srd:oJKZi8OQgmVXHOc0"));
    assert_eq!(
        spells["result"]["page"]["record_routes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|route| route["navigation"]["record_key"]
                .as_str()
                .unwrap()
                .starts_with("spells-srd:"))
            .count(),
        4
    );
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS"]
fn eidolon_answers_bind_the_spell_offer_through_later_pages_and_filters() {
    let summoner = overview("Summoner Spellcasting");
    let dragon = choose(&summoner, "eidolon", "classfeatures:JttI3raKFGG4C8up");
    let cleared = run(&control(&dragon, "eidolon")["selected"][0]["remove_args"]);
    let unbound = &cleared["result"]["page"]["decisions"]["choices"][0];
    let page = run(&unbound["open_args"]);
    assert_eq!(page["offer"]["witness"], unbound["witness"]);
    let arcane = choose(&dragon, "eidolon-tradition", "arcane");
    let offers = arcane["result"]["page"]["decisions"]["choices"]
        .as_array()
        .unwrap();
    assert!(
        offers
            .iter()
            .all(|o| o["step"]["spell"]["source"]["tradition"] == "arcane")
    );
    let offer = offers
        .iter()
        .find(|o| o["step"]["spell"]["source"]["effect"]["study"]["kind"] == "first_rank")
        .unwrap();
    let first = run(&offer["open_args"]);
    let next = run(&first["next_args"]);
    assert_eq!(first["offer"]["witness"], offer["witness"]);
    assert_eq!(next["offer"], first["offer"]);
    assert_eq!(next["path"], arcane["path"]);
    let total = first["result"]["options"]["entries"]
        .as_array()
        .unwrap()
        .len()
        + next["result"]["page"]["entries"].as_array().unwrap().len();
    assert_eq!(total, 134);
    let mut ranked = replay(&offer["open_args"]);
    ranked.insert(2, "--spell-rank=1".into());
    let narrowed = successful_data(&command().args(&ranked).output().unwrap());
    assert!(replay(&narrowed["next_args"]).contains(&"--spell-rank=1".into()));
    let continued = run(&narrowed["next_args"]);
    assert_eq!(continued["offer"], first["offer"]);
    assert_eq!(continued["path"], arcane["path"]);
    assert_eq!(
        continued["result"]["page"]["entries"]
            .as_array()
            .unwrap()
            .len(),
        next["result"]["page"]["entries"].as_array().unwrap().len()
    );

    let mut args = replay(&offer["open_args"]);
    args.splice(
        2..2,
        [
            "--spell-name=force barrage".into(),
            "--spell-rank=1".into(),
            "--spell-trait=force".into(),
            "--spell-rarity=common".into(),
        ],
    );
    let filtered = successful_data(&command().args(&args).output().unwrap());
    assert_eq!(filtered["path"], arcane["path"]);
    let entries = filtered["result"]["options"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["title"], "Force Barrage");
    args[5] = "--spell-rarity=no-such-rarity".into();
    let invalid = command().args(&args).output().unwrap();
    assert!(!invalid.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&invalid.stdout).unwrap()["error"]["code"],
        "invalid_request"
    );
    args[5] = "--spell-rarity=common".into();
    args[2] = "--spell-name=zzzzzzzz".into();
    let empty = successful_data(&command().args(&args).output().unwrap());
    assert_eq!(empty["result"]["options"]["entries"], json!([]));
    assert_eq!(empty["path"], arcane["path"]);
    // Replacing the tradition with another valid answer cannot reuse the offer.
    let swapped = args.iter().map(|s| s.replace("\"arcane\"", "\"divine\""));
    let output = command().args(swapped).output().unwrap();
    assert!(!output.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["error"]["code"],
        "invalid_request"
    );
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS"]
fn hag_magic_switches_and_clears_the_local_spell_restriction() {
    let input = "mother-hag";
    let initial = overview("Hag Magic");
    let sea = choose(&initial, input, "sea");
    let storm = choose(&sea, input, "storm");
    let cleared = run(&by_key(&control(&storm, input)["selected"], "storm")["remove_args"]);
    let sea_spell = "spells-srd:Seaah9amXg70RKw2";
    let storm_spell = "spells-srd:Y3G6Y6EDgCY0s3fq";
    for (view, count, with_sea, with_storm) in [
        (&sea, 8, true, false),
        (&storm, 7, false, true),
        (&cleared, 13, true, true),
    ] {
        let rows = members(view);
        assert_eq!(rows.len(), count);
        let contains = |key: &str| {
            rows.iter()
                .any(|row| row["navigation"]["record_key"] == key)
        };
        assert_eq!(contains(sea_spell), with_sea);
        assert_eq!(contains(storm_spell), with_storm);
    }
    assert_eq!(cleared["path"], initial["path"]);
}

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS"]
fn merge_with_the_source_switches_and_clears_the_prior_speaker_choice() {
    let input = "centaur-speaker";
    let initial = overview("Merge with the Source");
    let green = choose(&initial, input, "greenspeaker");
    let faith = choose(&green, input, "faithspeaker");
    let cleared = run(&by_key(&control(&faith, input)["selected"], "faithspeaker")["remove_args"]);
    let green_spell = "spells-srd:1K6AYGisvo9gqdhs";
    let faith_spell = "spells-srd:E3zIZ4pjlOuWeGRz";
    for (view, count, with_green, with_faith) in [
        (&green, 2, true, false),
        (&faith, 4, false, true),
        (&cleared, 6, true, true),
    ] {
        assert_eq!(view["path"]["option_count"], count);
        assert_eq!(has_spell(view, green_spell), with_green);
        assert_eq!(has_spell(view, faith_spell), with_faith);
    }
    assert_eq!(cleared["path"], initial["path"]);
}
