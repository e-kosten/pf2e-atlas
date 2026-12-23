//! Qualifications for the reviewed literal choices. Membership requires the
//! exact provider and target digests in the preparation declarations. An
//! ordinary visit to the target never inherits one of these conditions.
use super::*;

pub(super) fn qualifications(
    catalog: &BuildCatalog,
    route: &BuildRoute,
    target: &RecordKey,
) -> Vec<String> {
    let mut result = vec![];
    let provider = &route.provider;
    if let Some(skill) = catalog
        .paired
        .get(provider)
        .and_then(|pairs| pairs.get(target))
    {
        result.push(format!("With training in {skill}."));
    }
    let target = target.to_string();
    let terms = match route.decision.mode {
        Terms::Armor => match target.as_str() {
            "classfeatures:OkxoJWrOXhM25mhi" => "Requires a power suit.",
            "classfeatures:X3TtVdNhrydeQ3SX" => "Requires a subterfuge suit.",
            _ => "",
        },
        Terms::Literal => match (provider.to_string().as_str(), target.as_str()) {
            ("feats-srd:Ekk2iEYMAXYT3EK2", "spells-srd:E3zIZ4pjlOuWeGRz")
            | ("feats-srd:Ekk2iEYMAXYT3EK2", "spells-srd:aSDfGcUOUVGU5m1g")
            | ("feats-srd:Ekk2iEYMAXYT3EK2", "spells-srd:dKbv80rlAWVpz83C")
            | ("feats-srd:Ekk2iEYMAXYT3EK2", "spells-srd:dR53f0p15EW7D0xC") => {
                "Faithspeaker only. Cast as a divine spell."
            }
            ("feats-srd:Ekk2iEYMAXYT3EK2", "spells-srd:1K6AYGisvo9gqdhs")
            | ("feats-srd:Ekk2iEYMAXYT3EK2", "spells-srd:zCcfPS4y5SrZzU2x") => {
                "Greenspeaker only. Cast as a primal spell."
            }
            ("feats-srd:Dq4JSejEdCzGNeTc", "spells-srd:TVKNbcgTee19PXZR") => "Abjuration",
            ("feats-srd:Dq4JSejEdCzGNeTc", "spells-srd:uZK2BYzPnxUBnDjr") => "Conjuration",
            ("feats-srd:Dq4JSejEdCzGNeTc", "spells-srd:4gBIw4IDrSfFHik4") => "Enchantment",
            ("feats-srd:Dq4JSejEdCzGNeTc", "spells-srd:kBhaPuzLUSwS6vVf") => "Evocation",
            ("feats-srd:Dq4JSejEdCzGNeTc", "spells-srd:atlgGNI1E1Ox3O3a") => "Illusion",
            ("feats-srd:Dq4JSejEdCzGNeTc", "spells-srd:mAMEt4FFbdqoRnkN") => "Necromancy",
            ("feats-srd:Dq4JSejEdCzGNeTc", "spells-srd:AUctDF2fqPZN2w4W") => "Transmutation",
            ("feats-srd:t6GBBIwX7hvvxYyV", "spells-srd:Uqj344bezBq3ESdq") => "Cuckoo hag",
            ("feats-srd:t6GBBIwX7hvvxYyV", "spells-srd:8Umt1AzYfFbC4fui") => "Iron hag",
            ("feats-srd:t6GBBIwX7hvvxYyV", "spells-srd:gPvtmKMRpg9I9D7H")
            | ("feats-srd:t6GBBIwX7hvvxYyV", "spells-srd:2qGqa33E4GPUCbMV") => "Sea hag",
            ("feats-srd:t6GBBIwX7hvvxYyV", "spells-srd:z2mfh3oPnfYqXflY")
            | ("feats-srd:t6GBBIwX7hvvxYyV", "spells-srd:Seaah9amXg70RKw2") => "Sweet hag",
            ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:d2pi7laQkzlr3wrS")
            | ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:J5KrjQKCg2PrF1vz") => "Ancestors mystery",
            ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:NtzNCW32UlPdY2xS")
            | ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:OTd17oXwJH9qb1cS") => "Ashes mystery",
            ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:RpGB961b8FjXbGHi")
            | ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:2jWVNdVlbJq84dfT") => "Battle mystery",
            ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:DnVTBGCsai6zqMwL")
            | ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:CBPcGH1FFDG9vf4Z") => "Blight mystery",
            ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:D6T17BdazhNy3KPm")
            | ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:pSNLufPPsReKQtJR") => "Bones mystery",
            ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:mlNYROcFrUF8nFgk")
            | ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:L37RTc7K79OUpZ7X") => "Cosmos mystery",
            ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:AspA30tzKCHFWRf0")
            | ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:Wi2HcreCfujKiCvW") => "Flames mystery",
            ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:2gQYrCPwBmwau26O")
            | ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:ziHDISWkFSwz3pmn") => "Life mystery",
            ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:k2QrUk7jWMAWozMh")
            | ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:LbPLNWlLCxKCo5gF") => "Lore mystery",
            ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:EzB9i7R6aBRAtJCh")
            | ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:LFSwMtQVP05EzlZe") => "Tempest mystery",
            ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:UbHK19RYbxRXWgWX")
            | ("feats-srd:2HeRmbcHcsRMccir", "spells-srd:LbqunTurwXB3u9Vp") => "Time mystery",
            ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:pwzdSlJgYqN7bs2w")
            | ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:60sgbuMWN0268dB7")
            | ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:yyz029C9eqfY38PT") => "The Distant Grasp",
            ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:gpzpAAAJ1Lza2JVl")
            | ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:izcxFQFwf3woCnFs")
            | ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:cNnHV97gPqxJ3Rrr") => "The Infinite Eye",
            ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:IxhGEKl63R4QBvkj")
            | ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:6DfLZBl8wKIV03Iq")
            | ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:dhpXpzt7TCm8TbHM") => {
                "The Oscillating Wave"
            }
            ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:4gBIw4IDrSfFHik4")
            | ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:vLzFcIaSXs7YTIqJ")
            | ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:lpoWfblSMLcJfxsZ") => "The Silent Whisper",
            ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:0zU8CPejjQFnhZFI")
            | ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:TVKNbcgTee19PXZR")
            | ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:sUr5KCpeE6AXfvPp") => "The Tangible Dream",
            ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:5gophZ4AOKW4VW27")
            | ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:sX2g6WFSQPNW9jzx")
            | ("feats-srd:KgD26HpSrKyciB8f", "spells-srd:WOM9alxiTdp0HEVD") => "The Unbound Step",
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:svGLZdD4PF7miAKA")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:dsy2w4LfjMIWgy5D")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:xndlv9T3JgYYUtf8")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:jHE4fPwU0sSIAjMo")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:5Xj38QeMKcFdrzqH")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:sTWY6PLqr1X7icgZ")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:svGLZdD4PF7miAKA")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:dsy2w4LfjMIWgy5D")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:xndlv9T3JgYYUtf8")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:jHE4fPwU0sSIAjMo")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:5Xj38QeMKcFdrzqH")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:ySkTxnoNuDluk6Cb")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:hwqaS9m2RwGe0kJk")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:SRS8102DGTzJ4NmC")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:dsy2w4LfjMIWgy5D")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:xndlv9T3JgYYUtf8")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:jHE4fPwU0sSIAjMo")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:5Xj38QeMKcFdrzqH")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:sTWY6PLqr1X7icgZ") => {
                "Requires Armor Innovation. You cannot already have this modification."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:OkxoJWrOXhM25mhi")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:OkxoJWrOXhM25mhi")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:OkxoJWrOXhM25mhi") => {
                "Requires a power suit. You cannot already have this modification."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:X3TtVdNhrydeQ3SX")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:X3TtVdNhrydeQ3SX")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:X3TtVdNhrydeQ3SX") => {
                "Requires a subterfuge suit. You cannot already have this modification."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:ySkTxnoNuDluk6Cb")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:hwqaS9m2RwGe0kJk")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:SRS8102DGTzJ4NmC")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:HC99e4WoM36W3lrL") => {
                "Requires Armor Innovation."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:hxjdHBJHaB47mBUT") => {
                "Requires a subterfuge suit."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:T3742fu7oIM3W6Gz") => {
                "Requires Harmonic Oscillator or Metallic Reactance or Otherworldly Protection or Phlogistonic Regulator."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:yEfHCwsbsbP6K13Q") => {
                "Requires a power suit."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:V5qmKLmI3RL68RGb") => {
                "Requires Armor Innovation and Speed Boosters."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:P1GbGEePC8zDi8K4")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:ptBLVvRqn1fA3A4l") => {
                "Requires a ranged weapon. Incompatible with a thrown weapon."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:7Zw83ysONrNhJMr8")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:h1hNr4jABip2ERDd") => {
                "Requires a melee weapon."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:tPL4lrGLCB5XbgeV") => {
                "Requires a one-handed weapon. Incompatible with two-handed."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:WxkZMlETXo165XnC") => {
                "Requires a thrown weapon."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:O3r84Uv6HytaSIbX") => {
                "Requires a ranged weapon. Incompatible with Blunt Shot or a thrown weapon."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:qIOKqT93h6CX6V4k")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:qIOKqT93h6CX6V4k") => {
                "Requires a simple weapon. You cannot already have this modification."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:O9wpXEKtKYJOMIlK") => {
                "Requires a one-handed melee weapon. Incompatible with Dynamic Weighting, agile, attached, or free-hand."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:Z1au5zxYcjZvdQpd")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:R8cfRNPdaCkd2bud")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:Nbg4ZllDI9uCowZL")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:pSXlZggdCCbkQqNr")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:fOulT6iKVqIK4jJX")
            | ("classfeatures:78HIjRbGoONMpF31", "classfeatures:ZCfPjOn6JJ8Zrgvg")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:Z1au5zxYcjZvdQpd")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:R8cfRNPdaCkd2bud")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:Nbg4ZllDI9uCowZL")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:pSXlZggdCCbkQqNr")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:fOulT6iKVqIK4jJX") => {
                "Requires a melee weapon. You cannot already have this modification."
            }
            ("classfeatures:78HIjRbGoONMpF31", "classfeatures:qwhfPgE2tTW0hvPe") => {
                "You cannot already have this modification."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:sTWY6PLqr1X7icgZ") => {
                "Requires Armor Innovation. The source lists two alternatives, one excluding Speed Boosters and one excluding Hyper Boosters."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:hxjdHBJHaB47mBUT") => {
                "Requires Armor Innovation and a subterfuge suit. You cannot already have this modification."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:T3742fu7oIM3W6Gz") => {
                "Requires Armor Innovation and Harmonic Oscillator or Metallic Reactance or Otherworldly Protection or Phlogistonic Regulator. You cannot already have this modification."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:yEfHCwsbsbP6K13Q") => {
                "Requires a power suit and Armor Innovation. You cannot already have this modification."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:vUt71oX9QNLAUmZn") => {
                "Requires Armor Innovation and Harmonic Oscillator or Metallic Reactance or Phlogistonic Regulator."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:82rxCGBb5qf9fwbp")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:8jELNQUBMAXUj3zR") => {
                "Requires Armor Innovation and Dense Plating or Layered Mesh or Tensile Absorption."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:ZrkyPG41iFicYsdX") => {
                "Requires Armor Innovation and a subterfuge suit."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:Q172fARBaNDR8Gqx") => {
                "Requires Armor Innovation and a power suit."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:rYfmpMBy7wd1VHeO") => {
                "Requires Weapon Innovation or Armor Innovation."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:P1GbGEePC8zDi8K4") => {
                "Requires Weapon Innovation and a ranged weapon. Incompatible with Advanced Rangefinder or a thrown weapon."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:7Zw83ysONrNhJMr8")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:h1hNr4jABip2ERDd")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:Z1au5zxYcjZvdQpd")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:R8cfRNPdaCkd2bud")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:Nbg4ZllDI9uCowZL")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:pSXlZggdCCbkQqNr")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:fOulT6iKVqIK4jJX")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:ZCfPjOn6JJ8Zrgvg") => {
                "Requires Weapon Innovation and a melee weapon. You cannot already have this modification."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:tPL4lrGLCB5XbgeV") => {
                "Requires Weapon Innovation and a one-handed weapon. Incompatible with two-handed."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:y62b9R6RUBbkZECA")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:qwhfPgE2tTW0hvPe")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:qwhfPgE2tTW0hvPe")
            | ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:ZCfPjOn6JJ8Zrgvg") => {
                "Requires Weapon Innovation. You cannot already have this modification."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:ptBLVvRqn1fA3A4l") => {
                "Requires Weapon Innovation and a ranged weapon. Incompatible with Rope Shot or a thrown weapon."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:WxkZMlETXo165XnC") => {
                "Requires Weapon Innovation, a thrown weapon, and Tangle Line."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:O3r84Uv6HytaSIbX") => {
                "Requires Weapon Innovation and a ranged weapon. Incompatible with Blunt Shot or a thrown weapon."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:qIOKqT93h6CX6V4k") => {
                "Requires Weapon Innovation and a simple weapon. You cannot already have this modification."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:O9wpXEKtKYJOMIlK") => {
                "Requires Weapon Innovation, a one-handed weapon, and a melee weapon. Incompatible with Dynamic Weighting, agile, attached, or free-hand."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:ZcoOMwEY8FX7UzMo")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:KcK3d8zw0bCEoaEG")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:KmFz27FVNXYWwgIc")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:2xVLO3JDe4gYlqv4")
            | ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:g9UMdKV1TxNdhpDO") => {
                "Requires Weapon Innovation."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:YQs4G9YK3VskY2F6") => {
                "Requires Weapon Innovation and a melee weapon."
            }
            ("classfeatures:tXbadIT3LzwuSR19", "classfeatures:GoMoEtTu9uP7nxkg") => {
                "Requires Weapon Innovation and a ranged weapon."
            }
            ("classfeatures:bok3P78CMchFibxC", "classfeatures:O3r84Uv6HytaSIbX") => {
                "Requires a ranged weapon. Incompatible with a thrown weapon or an advanced weapon."
            }
            ("classfeatures:bok3P78CMchFibxC", "classfeatures:qIOKqT93h6CX6V4k") => {
                "Requires a simple weapon."
            }
            ("classfeatures:bok3P78CMchFibxC", "classfeatures:O9wpXEKtKYJOMIlK") => {
                "Requires a one-handed melee weapon. Incompatible with agile, attached, free-hand, or an advanced weapon."
            }
            ("classfeatures:bok3P78CMchFibxC", "classfeatures:Z1au5zxYcjZvdQpd")
            | ("classfeatures:bok3P78CMchFibxC", "classfeatures:R8cfRNPdaCkd2bud")
            | ("classfeatures:bok3P78CMchFibxC", "classfeatures:Nbg4ZllDI9uCowZL")
            | ("classfeatures:bok3P78CMchFibxC", "classfeatures:pSXlZggdCCbkQqNr")
            | ("classfeatures:bok3P78CMchFibxC", "classfeatures:fOulT6iKVqIK4jJX") => {
                "Requires a melee weapon. Incompatible with an advanced weapon."
            }
            ("classfeatures:bok3P78CMchFibxC", "classfeatures:qwhfPgE2tTW0hvPe")
            | ("classfeatures:bok3P78CMchFibxC", "classfeatures:ZCfPjOn6JJ8Zrgvg") => {
                "Incompatible with an advanced weapon."
            }
            ("feats-srd:OqGNcUTqaZTp2YND", "feats-srd:B6HbYsLBWb1RR6Fx") => {
                "With Deception training. If already trained in either skill, choose either feat."
            }
            ("feats-srd:OqGNcUTqaZTp2YND", "feats-srd:KpFetnUqTiweypZk") => {
                "With Diplomacy training. If already trained in either skill, choose either feat."
            }
            ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:O3r84Uv6HytaSIbX") => {
                "Requires a ranged weapon. Incompatible with a thrown weapon or Blunt Shot."
            }
            ("feats-srd:4osf0dNeZ19KBoTb", "classfeatures:O9wpXEKtKYJOMIlK") => {
                "Requires a one-handed melee weapon. Incompatible with agile, attached, free-hand, or Dynamic Weighting."
            }
            _ => "",
        },
        _ => "",
    };
    if !terms.is_empty() {
        result.push(terms.to_owned())
    }
    result
}

/// Source instructions apply to the whole pick in either direction.
pub(super) fn local_instruction(provider: &RecordKey) -> &'static str {
    match provider.to_string().as_str() {
        "feats-srd:Ekk2iEYMAXYT3EK2" => "Choose one 7th-rank innate spell to cast once per day.",
        "feats-srd:Dq4JSejEdCzGNeTc" => {
            "Choose a school and gain its cantrip as an innate arcane spell at will."
        }
        "feats-srd:UsJtnrqWOs7puRZa" => "Choose one innate arcane cantrip to cast at will.",
        "feats-srd:t6GBBIwX7hvvxYyV" => {
            "Choose one common coven spell of 4th rank or lower. Additional spells depend on your mother’s hag type."
        }
        "feats-srd:esKk5XrnlqRayDPG"
        | "feats-srd:UKYO5kiOnCY1hgCD"
        | "feats-srd:IJa7dQvH3HLCBUhC" => {
            "Choose two 2nd-rank divine innate spells. You can cast each once per day."
        }
        "feats-srd:2HeRmbcHcsRMccir" => {
            "Choose an initial or advanced revelation spell from a mystery other than your own."
        }
        "feats-srd:KgD26HpSrKyciB8f" => {
            "Choose a standard or surface 1st-rank psi cantrip from a conscious mind other than your own."
        }
        "heritages:e6ykfotynKPzR2PT" => "Choose one innate divine cantrip to cast at will.",
        "heritages:RXn2y7QVHVB0XHr8" => {
            "Choose one innate primal cantrip to cast at will in yaoguai form."
        }
        _ => "",
    }
}
