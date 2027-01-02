//! Exact class source identities and reviewed chapter links.
mod annotations;
pub(super) use annotations::casting_sources;
mod casting;
pub(super) use casting::casting_mode;
mod reading;
#[cfg(test)]
mod spell_list_tests;
pub(crate) use reading::checked_slots;

pub use annotations::{
    Chapter, ClassChoice, ClassChoiceKind, ClassPreparation, JOURNAL_KEY, JOURNAL_SHA256,
    SpellLists, Tradition, TraditionSource, casting_class,
};
pub use casting::{
    CastingRule, ClassCasting, ClassCastingEvidence, DIVINE_FONT, DailyCasting, DailyTotal,
};
pub use reading::{ClassFeature, ClassFeatureRole, ClassField, ClassSchedule};

pub struct ClassSource {
    pub id: &'static str,
    pub slug: &'static str,
    pub page: &'static str,
    pub sha256: &'static str,
}

#[rustfmt::skip]
pub const CLASSES: &[ClassSource] = &[
    ClassSource { id: "XwfcJuskrhI9GIjX", slug: "alchemist", page: "Om4e4tsgNWrComie", sha256: "79813584ae23f943a8f9c42bdbdb681449c52772bf7399f9d3c8d40b3c2e0305" },
    ClassSource { id: "9KiqZVG9r5g8mC4V", slug: "animist", page: "ThFPVuxGiZ2Asgyr", sha256: "519a8f950106a27567b83a0bf5de763cde431cf9146769436270f840095ae190" },
    ClassSource { id: "YDRiP7uVvr9WRhOI", slug: "barbarian", page: "lvuutBI9BSCU6cWe", sha256: "0b2b1561c9676da8a4858cbc8b18c527b2f9ef7c24ec083b1cf189d54e3df2e6" },
    ClassSource { id: "3gweRQ5gn7szIWAv", slug: "bard", page: "Tz0NWVqhZyt8EyUV", sha256: "3ecc76d9ea64f4504142e1517aa84d37ea1412234188ea9532924e44971d2fbf" },
    ClassSource { id: "x8iwnpdLbfcoZkHA", slug: "champion", page: "rebppVgBVi8J6TT2", sha256: "f43db88876264bc10dbae406c819b5f40518be64fba295bc664bdecf85f64e19" },
    ClassSource { id: "EizrWvUPMS67Pahd", slug: "cleric", page: "N4ABcd6CcCbqmw3x", sha256: "352075f15f436dd82f35e9a94072018452ae2bb97e45381799b12196ee4666dd" },
    ClassSource { id: "Oyee5Ds9uwYLEkD0", slug: "commander", page: "BhnMSPWXfCshRvR0", sha256: "999489d76c2e6daad2570d7085dd9959aedcba583eb40688e0bcebae60736b7d" },
    ClassSource { id: "7s57JDCaiYYCAdFx", slug: "druid", page: "8ElntNAGahQka70r", sha256: "0e5fb740eeb1b96b6f979b4c57381232b16df651f89705346ad5fad4a2d5315a" },
    ClassSource { id: "vZ0jL7pwthV2pm4A", slug: "exemplar", page: "CIQggvnSfmuLa7eH", sha256: "938272b05bc6b7ee04cc4df4b4945b00dc46e1813a0a9c0523bc557305881387" },
    ClassSource { id: "8zn3cD6GSmoo1LW4", slug: "fighter", page: "HZbrRRVzW7w17L2W", sha256: "1475c904bd72e834af0e70994f8bbd3f1bdebec268e038f474bc96e3fc3f0baa" },
    ClassSource { id: "1L7geK3aoosye3Xj", slug: "guardian", page: "SUwUvef7khs2ZlrK", sha256: "8ddfe3b0403f9ea8dd95846c7d7f5d32bea085926f2f2f9d10a7d8c2ec6e2c93" },
    ClassSource { id: "Z9li154CPNmun29Q", slug: "gunslinger", page: "88K0xjShkhkckbhv", sha256: "3189a8ddb1915747a2820724f2483aa0cb7334bbdc60f81cd18544c60f1aa348" },
    ClassSource { id: "30qVs46dVNflgQNx", slug: "inventor", page: "gcRmL4Id1ggKDhvg", sha256: "93a440fbc6fdf8add837ab5f720047c4946f393d13e4144ba8ad628c15f609e5" },
    ClassSource { id: "4wrSCyX6akmyo7Wj", slug: "investigator", page: "omDi7otL3UWLVgct", sha256: "78172c67538d4cb21018be875e48f503e8bbb149e5d93b78e311e117b27cbf79" },
    ClassSource { id: "RggQN3bX5SEcsffR", slug: "kineticist", page: "lNWQPwgT4vhYCOT7", sha256: "f53697b917ebbe1019279a96f98255ab4192583a49ed46d205e4d57fc7094e4b" },
    ClassSource { id: "HQBA9Yx2s8ycvz3C", slug: "magus", page: "YVoyzV9v4QyP2UIC", sha256: "ac6a519759a2082a638f273b6db666ad948270ffd6cfc6b45fb127c28943697c" },
    ClassSource { id: "YPxpk9JbMnKjbNLc", slug: "monk", page: "hGKd722Kn4ZxIOJs", sha256: "79b1ab51250de2e4b26526c353a0b93668c17704d6b502a74e8459ef6f1d74db" },
    ClassSource { id: "x0vpqoK830wozKMH", slug: "necromancer", page: "bzVZ4XoO8FcxKXEj", sha256: "3f72c84eff7512352d6bdb58a5dbb336b1f72b0eb8d37d22f77df98d2e251588" },
    ClassSource { id: "pWHx4SXcft9O2udP", slug: "oracle", page: "bqaqOx3naiwTozBX", sha256: "414f5ddd35a548fb4754b025e7cc88dc9c2a7e56a33f26ee6570fd97995db11a" },
    ClassSource { id: "Inq4gH3P5PYjSQbD", slug: "psychic", page: "KVoEUJBAbAFUJTqw", sha256: "a46087c7347a27525c863b8250722d988e087050433e5df33da3fec492c4bacc" },
    ClassSource { id: "Yix76sfxrIlltSTJ", slug: "ranger", page: "gdEmPPRYhRai7I1N", sha256: "ca75cf84872f5402ee46479b0093369ebf4562ec274de36672776cd7d7a75c9c" },
    ClassSource { id: "LO9STvskJemPkiAI", slug: "rogue", page: "u4qPrDRBagxG9wj8", sha256: "9e38bc18c5ca8b652b4c280b1e99085cd8925c70f41084318d816373aa3eb2a4" },
    ClassSource { id: "5RK0O6eiijmC7NmA", slug: "runesmith", page: "4dcrafOOsm3ZxakY", sha256: "0778b0a29a55ecf98f0b6beaae9a0c1e0807489de662259b4910091e2c18a6a0" },
    ClassSource { id: "15Yc1r6s9CEhSTMe", slug: "sorcerer", page: "ixBx2wZpnf4qUoEv", sha256: "2cc1c50a4c55dc7616bb67b10875736ef74a2dd8e86bcc4ae62dba145b46dccc" },
    ClassSource { id: "YtOm245r8GFSFYeD", slug: "summoner", page: "gA4Ud8oSUGkkLwAi", sha256: "53391b43b62bae4eb7aeabc099ac49884e1dcb1b2e3f0be7a940369644b2b8e6" },
    ClassSource { id: "uJ5aCzlw34GGdWjp", slug: "swashbuckler", page: "rsDTKu4HUuKft7fk", sha256: "f772503326e2ef43f00cbe9e64d7c5d3d51581a8bcdbb2f271849fe38cc7c7f1" },
    ClassSource { id: "Y5GsHqzCzJlKka6x", slug: "thaumaturge", page: "qigU4oNH2KDVvhjX", sha256: "9facd8de0ff602298f5f26f9fd51caed6582460251c4fe1369f56d10fcc900c5" },
    ClassSource { id: "bYDXk9HUMKOuym9h", slug: "witch", page: "fYJruhQfzs4dj0mp", sha256: "c493bfb6a535f189882532bcd85fdb838faaf558c34082422f406d6903d2c7cd" },
    ClassSource { id: "RwjIZzIxzPpUglnK", slug: "wizard", page: "wDukeO3euLEGn6FA", sha256: "e3aa77c2325950e9a9325abdb2f16bb6795afe36074017b1e26e08500124c273" },
];

/// Navigation by trait applies only when a class feature has one class scope.
pub fn feature_trait(record: &crate::source_record::SourceBackedRecord) -> Option<String> {
    use crate::source_record::{ItemSourceView, SourceNodeView};
    use atlas_foundry_model::generated::FeatSystemSourceCategory::Classfeature;
    let SourceNodeView::Item(item @ ItemSourceView::FeatSource(_)) =
        SourceNodeView::from(record.source())
    else {
        return None;
    };
    if item.feat_category().value() != Some(&Classfeature) {
        return None;
    }
    let traits = item.traits().value()?;
    if traits.iter().any(|value| value == "archetype") {
        return None;
    }
    let mut classes = traits.iter().filter(|value| {
        atlas_foundry_model::generated::trait_definition(value)
            .is_some_and(|definition| definition.catalogs.contains(&"classTraits"))
    });
    classes.next().filter(|_| classes.next().is_none()).cloned()
}
