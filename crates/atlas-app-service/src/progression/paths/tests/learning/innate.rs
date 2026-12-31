//! Ancestral Mage consumes one earlier, qualified choice. Editing that
//! choice must revalidate even an identical spell in the replacement pool.
use super::*;

const MAGE: &str = "feats-srd:YNk0BekymS3bBvCT";
const CORE: &str = "feats-srd:AYXqqeLSqCYhgUY7";
const FEAR: &str = "spells-srd:4koZzrnMXhhosn0D";
const DISINTEGRATE: &str = "spells-srd:r7ihOgKv19eJQnik";
const WATER_WALK: &str = "spells-srd:Seaah9amXg70RKw2";

fn select(
    atlas: &Atlas,
    scope: Option<&str>,
    input: &str,
    value: &str,
) -> AppServiceResult<Box<ProgressionPathContextView>> {
    atlas.context(MAGE, scope, Some((input, Set, value)))
}
fn control<'a>(view: &'a ProgressionPathContextView, key: &str) -> &'a ProgressionInputView {
    view.controls.iter().find(|q| q.key == key).unwrap()
}

#[test]
#[ignore = "requires pinned full index"]
fn named_heritage_and_hag_options_require_their_own_prior_decisions() {
    let atlas = Atlas::open();
    let makari = select(&atlas, None, "innate-source", "heritages:e6ykfotynKPzR2PT").unwrap();
    let choices = control(&makari, "innate-spell");
    assert_eq!(
        choices
            .options
            .iter()
            .map(|v| v.title.as_str())
            .collect::<Vec<_>>(),
        ["Divine Lance", "Forbidding Ward"]
    );
    let picked = select(
        &atlas,
        makari.visit_scope.as_deref(),
        "innate-spell",
        "spells-srd:qwZBXN6zBoB9BHXE",
    )
    .unwrap();
    assert!(
        notes(&atlas, MAGE, picked.visit_scope.as_deref())
            .iter()
            .any(|s| s.contains("Divine Lance from Makari Lizardfolk"))
    );
    let hag = select(
        &atlas,
        picked.visit_scope.as_deref(),
        "innate-source",
        "feats-srd:t6GBBIwX7hvvxYyV",
    )
    .unwrap();
    assert_eq!(hag.cleared, ["Divine Lance"]);
    assert_eq!(control(&hag, "innate-spell").total, 6);
    assert!(
        select(
            &atlas,
            hag.visit_scope.as_deref(),
            "innate-spell",
            WATER_WALK
        )
        .is_err()
    );
    let sea = select(&atlas, hag.visit_scope.as_deref(), "mother-hag", "sea").unwrap();
    assert_eq!(control(&sea, "innate-spell").total, 8);
    let water = select(
        &atlas,
        sea.visit_scope.as_deref(),
        "innate-spell",
        WATER_WALK,
    )
    .unwrap();
    assert!(
        notes(&atlas, MAGE, water.visit_scope.as_deref())
            .iter()
            .any(|n| n.contains("Sea hag") && n.contains("rank-4 occult innate spell"))
    );
    let bound = rules(&atlas, MAGE, water.visit_scope.as_deref());
    assert!(
        matches!(bound.as_slice(), [(_, Some(ProgressionSpellInputView::AncestryInnate { condition:Some(test), .. }))] if
        matches!(test.as_ref(), atlas_domain::ActivationCondition::Test(atlas_domain::GuardTest::PriorSelection {value,..}) if value == "sea"))
    );
    let scope = water.visit_scope.unwrap();
    let changed = select(&atlas, Some(&scope), "mother-hag", "iron").unwrap();
    assert_eq!(changed.cleared, ["Water Walk"]);
    assert_eq!(control(&changed, "innate-spell").total, 7);
    assert_eq!(
        rules(&atlas, MAGE, changed.visit_scope.as_deref()),
        [(SpellChange::Repertoire, None)]
    );
    assert!(
        atlas
            .context(MAGE, Some(&scope.replace("\"sea\"", "\"iron\"")), None)
            .is_err()
    );
}

#[test]
#[ignore = "requires pinned full index"]
fn core_attunement_preserves_distinct_offers_and_enhancement_guards() {
    let atlas = Atlas::open();
    let start = select(&atlas, None, "innate-source", CORE).unwrap();
    assert!(select(&atlas, start.visit_scope.as_deref(), "innate-spell", FEAR).is_err());
    let offers = &control(&start, "innate-offer").options;
    assert_eq!(offers.len(), 4);
    let offer = |rank| {
        offers
            .iter()
            .find(|v| v.title.contains(&format!("rank {rank}")))
            .unwrap()
            .key
            .as_str()
    };
    let mut scope = start.visit_scope.clone();
    for rank in [1, 2, 5, 6] {
        let pick = select(&atlas, scope.as_deref(), "innate-offer", offer(rank)).unwrap();
        if rank != 1 {
            assert_eq!(pick.cleared, ["Fear"]);
        }
        let chosen = select(&atlas, pick.visit_scope.as_deref(), "innate-spell", FEAR).unwrap();
        let details = notes(&atlas, MAGE, chosen.visit_scope.as_deref()).join(" ");
        assert!(details.contains("Fear from Core Attunement"), "{details}");
        assert!(details.contains(&format!("rank {rank}")), "{details}");
        assert_eq!(details.contains("enhancement"), rank >= 5, "{details}");
        if rank < 6 {
            assert!(
                select(
                    &atlas,
                    pick.visit_scope.as_deref(),
                    "innate-spell",
                    DISINTEGRATE
                )
                .is_err()
            );
        }
        scope = chosen.visit_scope;
    }
    let high = select(&atlas, scope.as_deref(), "innate-spell", DISINTEGRATE).unwrap();
    let wrong = high.visit_scope.unwrap().replace(offer(6), offer(2));
    assert!(atlas.context(MAGE, Some(&wrong), None).is_err());
}
