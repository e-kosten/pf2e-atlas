use atlas_domain::{
    Attribute, BuildCondition, CastingRequirement, CompanionCapability, DistinctSkillSet,
    ProficiencyRank, ProficiencySubject,
};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProgressionRequirementBody {
    AllOf {
        #[cfg_attr(feature = "openapi", schema(no_recursion))]
        children: Vec<super::ProgressionRequirementView>,
    },
    AnyOf {
        #[cfg_attr(feature = "openapi", schema(no_recursion))]
        children: Vec<super::ProgressionRequirementView>,
    },
    AuthoredText {},
    Unavailable {},
    Record {
        record_key: String,
        qualification: super::ProgressionRecordQualification,
    },
    Proficiency {
        subject: ProficiencySubject,
        minimum: ProficiencyRank,
        rank_label: String,
    },
    DistinctSkills {
        skills: DistinctSkillSet,
        #[cfg_attr(feature = "openapi", schema(min_items = 2, max_items = 2))]
        minimums: [ProficiencyRank; 2],
    },
    AttributeMinimum {
        attribute: Attribute,
        minimum: i8,
    },
    Casting {
        requirement: CastingRequirement,
    },
    Companion {
        capability: CompanionCapability,
    },
    Condition {
        condition: BuildCondition,
    },
    ClassIs {
        class: String,
    },
}
