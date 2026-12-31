use super::*;

#[test]
fn only_printed_native_offers_can_use_class_training() {
    let mut route = Occurrence {
        section_heading: None,
        kind: ProgressionAccessRole::Offer,
        provider: "classes:RwjIZzIxzPpUglnK".into(),
        target: "feats-srd:N7dTFxpjXGn4ddq8".into(),
        mechanism: Mechanism::ClassFeat {},
        route_level: Some(Level::Printed {}),
        printed_level: Some(2),
        id: "offer".into(),
        label: String::new(),
        notes: vec![],
        award: None,
        evidence: vec![],
        qualification: None,
    };
    assert_eq!(native_level(&route), Some(2));
    for level in [
        None,
        Some(Level::Granted { level: 2 }),
        Some(Level::Offered { level: 2 }),
    ] {
        route.route_level = level;
        assert_eq!(native_level(&route), None);
    }
    route.route_level = Some(Level::Printed {});
    for level in [Some(0), None] {
        route.printed_level = level;
        assert_eq!(native_level(&route), None);
    }
    route.printed_level = Some(2);
    route.kind = ProgressionAccessRole::Grant;
    assert_eq!(native_level(&route), None);
    route.kind = ProgressionAccessRole::Offer;
    route.mechanism = Mechanism::FixedGrant {};
    assert_eq!(native_level(&route), None);
}
