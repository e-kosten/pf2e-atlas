use super::*;

#[test]
#[ignore = "requires ATLAS_PROGRESSION_CORPUS"]
fn delayed_rank_two_offer_keeps_its_provider_timing_when_replayed() {
    let index = std::env::var("ATLAS_PROGRESSION_CORPUS").unwrap();
    let beast_gunner = successful_data(
        &command()
            .args([
                "record",
                "progression",
                "feats-srd:gtHTr77BkK4CckEH",
                "--path-mode=repo",
                &format!("--index={index}"),
                "--json",
            ])
            .output()
            .unwrap(),
    );
    let rank_two = beast_gunner["result"]["choices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["step"]["spell"]["trigger"]["level"] == 6)
        .unwrap();
    assert_eq!(rank_two["step"]["spell"]["scheduled_level"], 8);
    let args = serde_json::from_value::<Vec<String>>(rank_two["open_args"].clone()).unwrap();
    let output = command()
        .args(args[1..].iter().filter(|arg| *arg != "--json"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout)
        .unwrap()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(text.contains("rank-2 slot at level 8"), "{text}");
    assert!(text.contains("earlier milestones"), "{text}");
    assert!(text.contains("Level 8 · Browse options"), "{text}");
    assert!(!text.contains("at level 6"), "{text}");
}
