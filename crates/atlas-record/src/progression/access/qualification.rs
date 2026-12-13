//! Reviewed rules for when a specific route changes a feat's usual prerequisites.
use super::DESCRIPTION;
use crate::{source_content::SourceContentLocator, source_record::SourceBackedRecord};
use atlas_domain::RecordKey;

pub const LOREMASTER: &str = "feats-srd:lyD6eXl4wc7Pq61q";
const ENIGMA: &str = "classfeatures:4ripp6EfdVpS0d60";
const INVENTOR_DEDICATION: &str = "feats-srd:JIpjpZ8VneQomkZw";
const PEERLESS_INVENTOR: &str = "classfeatures:JH6um0St37UrjLNG";
const THREE_CLEAR_BREATHS: &str = "feats-srd:FFHNGhVapUycx3f5";
const RAGING_INTIMIDATION: &str = "feats-srd:XseJI9XhKNtZN8pv";

#[derive(Debug, PartialEq, Eq)]
pub enum AuthoredPrerequisiteRule {
    Applies,
    Waived,
    WaiveMuse(&'static str),
}

pub fn describes_grant_prerequisites(provider: &str) -> bool {
    matches!(
        provider,
        INVENTOR_DEDICATION | PEERLESS_INVENTOR | THREE_CLEAR_BREATHS | RAGING_INTIMIDATION
    )
}

/// Only interpret reviewed wording on the reviewed provider and target or exact journal scope.
pub fn authored_prerequisite_rule(
    record: &SourceBackedRecord,
    target: &RecordKey,
    additional_loremaster_feat: bool,
) -> Option<(AuthoredPrerequisiteRule, SourceContentLocator)> {
    let locator = SourceContentLocator {
        record: record.key().clone(),
        owners: Vec::new(),
        field: DESCRIPTION.into(),
    };
    let description = record.authored_content_at(&locator);
    let text = description.value()?;
    let rule = match (record.key().to_string().as_str(), target.to_string().as_str()) {
        (INVENTOR_DEDICATION, "feats-srd:XR95taODq1sq82Du")
            if text.contains("You gain the @UUID[Compendium.pf2e.feats-srd.Item.Inventor] skill feat, even if you don't meet the skill feat's requirements.") =>
        {
            AuthoredPrerequisiteRule::Waived
        }
        (PEERLESS_INVENTOR, "feats-srd:XR95taODq1sq82Du")
            if text.contains("You gain the @UUID[Compendium.pf2e.feats-srd.Item.Inventor] skill feat, even if you don't meet its prerequisites.") =>
        {
            AuthoredPrerequisiteRule::Waived
        }
        (THREE_CLEAR_BREATHS, "feats-srd:aJUXbe9HJVvv0Mxa" | "feats-srd:I0BhPWqYf1bbzEYg" | "feats-srd:N8Xz5fuW6o7GW124")
            if text.contains("You gain the @UUID[Compendium.pf2e.feats-srd.Item.Breath Control], @UUID[Compendium.pf2e.feats-srd.Item.Diehard], and @UUID[Compendium.pf2e.feats-srd.Item.Fast Recovery] feats. You must meet the prerequisites for these feats as normal.") =>
        {
            AuthoredPrerequisiteRule::Applies
        }
        (RAGING_INTIMIDATION, "feats-srd:xQMz6eDgX75WX2ce" | "feats-srd:mZttsiWl1ql5NvrH")
            if text.contains("As soon as you meet the prerequisites for the skill feats @UUID[Compendium.pf2e.feats-srd.Item.Intimidating Glare] and Scare to Death, you gain these feats.") =>
        {
            AuthoredPrerequisiteRule::Applies
        }
        (LOREMASTER, _)
            if additional_loremaster_feat
                && text.contains("You can take feats in the loremaster's additional feats entry even if you don't meet the @UUID[Compendium.pf2e.classfeatures.Item.Enigma]{Enigma Muse} prerequisite.") =>
        {
            AuthoredPrerequisiteRule::WaiveMuse(ENIGMA)
        }
        _ => return None,
    };
    Some((rule, locator))
}
