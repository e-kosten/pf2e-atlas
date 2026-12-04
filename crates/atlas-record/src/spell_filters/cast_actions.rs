use atlas_foundry_model::{SourcePresence, generated::PhysicalEquipmentFieldsUsage};

use super::{merge, replace};

#[derive(Clone, Copy)]
pub enum CastAction {
    OneAction,
    TwoActions,
    ThreeActions,
    Free,
    Reaction,
    Longer,
}

impl CastAction {
    pub const VALUES: [Self; 6] = [
        Self::OneAction,
        Self::TwoActions,
        Self::ThreeActions,
        Self::Free,
        Self::Reaction,
        Self::Longer,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::OneAction => "one_action",
            Self::TwoActions => "two_actions",
            Self::ThreeActions => "three_actions",
            Self::Free => "free",
            Self::Reaction => "reaction",
            Self::Longer => "longer",
        }
    }
}

#[derive(Clone, Copy)]
pub enum CastActions {
    Actions { first: u8, last: u8, range: bool },
    Free,
    Reaction,
    Longer,
    Missing,
    Null,
    Invalid,
}

pub fn merge_casting_time(
    target: &mut SourcePresence<PhysicalEquipmentFieldsUsage>,
    patch: &SourcePresence<PhysicalEquipmentFieldsUsage>,
) {
    merge(target, patch, |target, patch| {
        replace(&mut target.value, &patch.value)
    });
}

impl CastActions {
    pub(super) fn from_time(
        base: &SourcePresence<PhysicalEquipmentFieldsUsage>,
        patch: Option<&SourcePresence<PhysicalEquipmentFieldsUsage>>,
    ) -> Self {
        let merged;
        let time = if let Some(patch) = patch {
            let mut time = base.clone();
            merge_casting_time(&mut time, patch);
            merged = time;
            &merged
        } else {
            base
        };

        match time {
            SourcePresence::Value(time) => match &time.value {
                SourcePresence::Value(value) => Self::parse(value),
                SourcePresence::Missing => Self::Missing,
                SourcePresence::Null => Self::Null,
                SourcePresence::Invalid(_) => Self::Invalid,
            },
            SourcePresence::Missing => Self::Missing,
            SourcePresence::Null => Self::Null,
            SourcePresence::Invalid(_) => Self::Invalid,
        }
    }

    fn parse(text: &str) -> Self {
        let text = text.to_ascii_lowercase();
        let mut words = text.split_whitespace();
        match (
            words.next(),
            words.next(),
            words.next(),
            words.next(),
            words.next(),
        ) {
            (Some("free" | "0"), None, None, None, None) => Self::Free,
            (Some("reaction"), None, None, None, None) => Self::Reaction,
            (Some(count), None, None, None, None) => {
                action_count(count).map_or(Self::Invalid, |count| Self::Actions {
                    first: count,
                    last: count,
                    range: false,
                })
            }
            (Some(first), Some(operator @ ("or" | "to")), Some(last), None, None) => {
                match (action_count(first), action_count(last)) {
                    (Some(first), Some(last)) if operator == "or" || first <= last => {
                        Self::Actions {
                            first,
                            last,
                            range: operator == "to",
                        }
                    }
                    _ => Self::Invalid,
                }
            }
            (Some(amount), Some(unit), None, None, None)
                if positive(amount).is_some() && time_unit(unit) =>
            {
                Self::Longer
            }
            (Some(first), Some("to"), Some(last), Some(unit), None) if time_unit(unit) => {
                match (positive(first), positive(last)) {
                    (Some(first), Some(last)) if first <= last => Self::Longer,
                    _ => Self::Invalid,
                }
            }
            _ => Self::Invalid,
        }
    }

    pub fn is_known(self) -> bool {
        !matches!(self, Self::Missing | Self::Null | Self::Invalid)
    }

    pub fn matches(self, action: CastAction) -> Option<bool> {
        let count = match action {
            CastAction::OneAction => Some(1),
            CastAction::TwoActions => Some(2),
            CastAction::ThreeActions => Some(3),
            _ => None,
        };
        match self {
            Self::Actions { first, last, range } => Some(count.is_some_and(|count| {
                count == first || count == last || (range && (first..=last).contains(&count))
            })),
            Self::Free => Some(matches!(action, CastAction::Free)),
            Self::Reaction => Some(matches!(action, CastAction::Reaction)),
            Self::Longer => Some(matches!(action, CastAction::Longer)),
            Self::Missing | Self::Null | Self::Invalid => None,
        }
    }
}

fn action_count(text: &str) -> Option<u8> {
    match text {
        "1" => Some(1),
        "2" => Some(2),
        "3" => Some(3),
        _ => None,
    }
}

fn positive(text: &str) -> Option<u64> {
    text.parse().ok().filter(|&value| value > 0)
}

fn time_unit(text: &str) -> bool {
    let singular = text.strip_suffix('s').unwrap_or(text);
    super::elapsed_seconds(singular).is_some() || matches!(singular, "month" | "year")
}
