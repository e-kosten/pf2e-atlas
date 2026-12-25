//! Read the same input and restrictions on provider, contributor and result visits.
use super::*;
use atlas_app_model::{ProgressionContributionView, ProgressionGrantView};
use atlas_domain::{ContributionMember, DeferredGrantScope as Scope, Receipt};

/// Which verified input was selected on the current path? A general
/// record has no binding and keeps every conditional use.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::progression) enum Input {
    ClassMind,
    DedicationMind,
    EarlierImplement,
    ThirdImplement,
    DedicationImplement,
    ClassWay,
    DedicationWay,
}

impl Input {
    pub(in crate::progression) fn selected(route: &atlas_search::BuildRoute) -> Option<Self> {
        use atlas_domain::BuildChoice;
        use atlas_record::progression::decisions::Terms;
        Some(match (route.decision.choice?, route.decision.mode) {
            (BuildChoice::ConsciousMind, Terms::Reduced) => Self::DedicationMind,
            (BuildChoice::ConsciousMind, Terms::Standard) => Self::ClassMind,
            (BuildChoice::Way, Terms::Reduced) => Self::DedicationWay,
            (BuildChoice::Way, Terms::Standard) => Self::ClassWay,
            (BuildChoice::Implement, Terms::Reduced) => Self::DedicationImplement,
            // Both later slots say "another". Only this reviewed provider
            // supplies the third slot consumed by Intense Implement.
            (BuildChoice::Implement, Terms::Another)
                if route.provider.to_string() == "classfeatures:zxZzjN2T53wnH4vU" =>
            {
                Self::ThirdImplement
            }
            (BuildChoice::Implement, Terms::Standard | Terms::Another) => Self::EarlierImplement,
            _ => return None,
        })
    }

    pub(super) fn permits(self, path: &atlas_search::OutcomePath) -> bool {
        let Effect::Receive(receipt) = &path.outcome else {
            return true;
        };
        let Some(input) = &receipt.contributor else {
            return true;
        };
        self.permits_input(input)
    }

    pub(in crate::progression) fn permits_input(self, input: &atlas_domain::Contributor) -> bool {
        match input.scope {
            Scope::DifferentMind => false,
            Scope::PsychicFirstCantrip | Scope::PsychicDedication => self == Self::DedicationMind,
            Scope::ThaumaturgeDedication => self == Self::DedicationImplement,
            Scope::ThirdImplement => self == Self::ThirdImplement,
            Scope::RemainingImplement | Scope::ThaumaturgeImplement => {
                self == Self::EarlierImplement
            }
            Scope::GunslingerWay => match input.option.as_str() {
                "flags.system.gunslinger.slingersReload"
                | "flags.system.gunslinger.initialDeed" => self == Self::DedicationWay,
                _ => self == Self::ClassWay,
            },
            Scope::ResearchField | Scope::Doctrine | Scope::AdeptBenefit => true,
        }
    }
}

struct Labels {
    instruction: &'static str,
    junction: &'static str,
    input: &'static str,
    guidance: &'static str,
}

fn labels(scope: Scope) -> Labels {
    use Scope::*;
    let (instruction, junction, input, guidance) = match scope {
        PsychicFirstCantrip => (
            "Choose a psi cantrip",
            "First psi cantrip",
            "Conscious mind",
            "Choose one standard psi cantrip from the mind you select at dedication.",
        ),
        DifferentMind => (
            "Choose a psi cantrip",
            "Psi cantrip",
            "Different conscious mind",
            "Choose one standard or surface psi cantrip from a conscious mind other than your own.",
        ),
        PsychicDedication => (
            "Choose a second psi cantrip",
            "Second psi cantrip",
            "Mind chosen at Psychic Dedication",
            "Choose one from the mind selected at Psychic Dedication.",
        ),
        ThaumaturgeImplement => (
            "Choose one adept benefit",
            "Adept benefit",
            "Previously gained implement",
            "Choose one of your implements to upgrade.",
        ),
        RemainingImplement => (
            "Gain the adept benefit of the implement that doesn't yet have one.",
            "Adept benefit",
            "Implement without an adept benefit",
            "",
        ),
        ThirdImplement => (
            "Gain the adept benefit of your third implement.",
            "Adept benefit",
            "Third implement",
            "",
        ),
        AdeptBenefit => (
            "Choose one paragon benefit",
            "Paragon benefit",
            "Previously gained adept benefit",
            "Choose one implement that already has its adept benefit.",
        ),
        ThaumaturgeDedication => (
            "Gain your implement’s initiate benefit",
            "Initiate benefit",
            "Selected at Thaumaturge Dedication",
            "",
        ),
        ResearchField => (
            "Gain the benefit for your research field",
            "Research field benefit",
            "Selected research field",
            "",
        ),
        Doctrine => (
            "Gain the benefit for your doctrine",
            "Doctrine benefit",
            "Selected doctrine",
            "",
        ),
        GunslingerWay => (
            "Gain the benefit for your way",
            "Way benefit",
            "Selected way",
            "",
        ),
    };
    Labels {
        instruction,
        junction,
        input,
        guidance,
    }
}

fn input_condition(scope: Scope, name: &str) -> String {
    use Scope::*;
    match scope {
        PsychicFirstCantrip => {
            format!("Choose one standard psi cantrip if you select {name} at dedication.")
        }
        DifferentMind => format!(
            "Choose one of these cantrips only if your conscious mind is different from {name}."
        ),
        PsychicDedication => {
            format!("These options apply if you chose {name} at Psychic Dedication.")
        }
        ThaumaturgeImplement => {
            format!("You can choose this benefit if you already have {name}.")
        }
        RemainingImplement => {
            format!("You gain this benefit if {name} is the implement you didn’t upgrade.")
        }
        ThirdImplement => format!("You gain this benefit if {name} is your third implement."),
        AdeptBenefit => format!("You can choose this benefit if you already have {name}."),
        ThaumaturgeDedication => {
            format!("You gain this benefit if you chose {name} at Thaumaturge Dedication.")
        }
        ResearchField => format!("You gain this benefit if your research field is {name}."),
        Doctrine => format!("You gain this benefit if your doctrine is {name}."),
        GunslingerWay => format!("You gain this benefit if your way is {name}."),
    }
}

pub(super) fn context(
    retrieval: &AtlasRetrievalService,
    records: &BTreeMap<RecordKey, SourceRecordSummary>,
    provider: &RecordKey,
    r: &Receipt,
    picks: Option<u8>,
) -> AppServiceResult<Option<ProgressionContributionView>> {
    let Some(input) = &r.contributor else {
        return Ok(None);
    };
    let lookup = |key: &RecordKey| {
        records
            .get(key)
            .ok_or_else(|| invalid_artifact(format!("Missing contribution record {key}")))
    };
    let target = lookup(&r.target)?;
    let rank = if target.level_basis == Some(atlas_domain::SourceLevelBasis::SpellRank) {
        Some(
            target
                .level
                .as_value()
                .and_then(serde_json::Number::as_u64)
                .and_then(|n| u8::try_from(n).ok())
                .ok_or_else(|| invalid_artifact("missing spell rank"))?,
        )
    } else {
        None
    };
    let labels = labels(input.scope);
    let decision_id = format!("{provider}:{}", r.field);
    let group_id = format!(
        "{decision_id}:{}:{:?}:{}",
        input.producer, input.scope, input.option
    );
    let (member_label, restriction) = match input.member {
        Some(ContributionMember::Standard) => (
            Some("Standard".into()),
            (input.scope == Scope::PsychicDedication)
                .then(|| "Exclude the cantrip you chose at dedication".into()),
        ),
        Some(ContributionMember::Surface) => (Some("Surface".into()), None),
        None => (None, None),
    };
    let role = r
        .role
        .contribution_role()
        .ok_or_else(|| invalid_artifact("unsupported contribution role"))?;
    let contributor = record_node(retrieval, lookup(&input.producer)?);
    Ok(Some(ProgressionContributionView {
        role,
        decision_id,
        group_id,
        provider: record_node(retrieval, lookup(provider)?),
        input_condition: input_condition(input.scope, &contributor.label),
        input: contributor,
        instruction: labels.instruction.into(),
        junction: labels.junction.into(),
        input_label: labels.input.into(),
        guidance: labels.guidance.into(),
        picks,
        member_label,
        restriction,
        rank,
    }))
}

pub(super) fn block(
    owner: &RecordKey,
    part: usize,
    grant: atlas_domain::Grant,
    paths: &[atlas_search::OutcomePath],
    routes: &BTreeMap<atlas_domain::EffectAddress, usize>,
) -> AppServiceResult<ProgressionGrantView> {
    let mut destinations = vec![];
    let mut title = None;
    let mut heading = None;
    for group in grant.contributions() {
        for ((s, e), _, receipt) in group.members {
            if receipt.lane != atlas_domain::ReceiptLane::Outcome {
                continue;
            }
            let path = routes
                .get(&atlas_domain::EffectAddress(part, s, e))
                .and_then(|i| paths.get(*i))
                .ok_or_else(|| invalid_artifact("missing receipt route"))?;
            let id = outcome_id(path);
            title.get_or_insert(labels(group.input.scope).instruction.to_owned());
            heading.get_or_insert_with(|| super::super::outcomes::presentation(path, &id).heading);
            destinations.push(id);
        }
    }
    Ok(ProgressionGrantView {
        id: format!("{owner}:{}", grant.key),
        grant,
        inheritance: None,
        heading: heading.ok_or_else(|| invalid_artifact("empty contribution block"))?,
        browse_skills: false,
        notes: vec![],
        destinations,
        summary: title,
        table: None,
    })
}

pub(in crate::progression) fn contribution_links(
    retrieval: &AtlasRetrievalService,
    mut paths: Vec<atlas_search::OutcomePath>,
    prompts: &mut BTreeMap<String, Vec<atlas_domain::Prompt>>,
) -> AppServiceResult<Vec<ProgressionGraphLinkView>> {
    if paths.is_empty() {
        return Ok(vec![]);
    }
    let mut keys = BTreeSet::new();
    for p in &mut paths {
        let Effect::Receive(r) = &p.outcome else {
            return Err(invalid_artifact("expected contributed award").into());
        };
        keys.insert(p.record.clone());
        keys.insert(r.target.clone());
        keys.extend(r.contributor.iter().map(|c| c.producer.clone()));
        super::super::page::include_prompts(prompts, &p.record, std::mem::take(&mut p.prompts));
    }
    let records = record_summaries(retrieval, keys.iter())?;
    paths
        .into_iter()
        .map(|p| {
            let target = RecordKey::parse(&p.subject).map_err(invalid_artifact)?;
            let neighbor = record_node(
                retrieval,
                records
                    .get(&target)
                    .ok_or_else(|| invalid_artifact("missing contributed award"))?,
            );
            outcome_link(neighbor, p, &records, retrieval, &BTreeSet::new())
        })
        .collect()
}
