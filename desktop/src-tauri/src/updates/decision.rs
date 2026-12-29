//! Release and workspace policy. Callers perform signature verification,
//! read preferences and acquire the actual workspace reservation.
use super::{Build, Channel, Config, Role, Switch, Version, Waiting, tag_version};

pub(super) fn newer(installed: &Version, candidate: &Version) -> bool {
    match (
        Channel::from_version(installed),
        Channel::from_version(candidate),
    ) {
        (Some(Channel::Stable), Some(Channel::Stable)) => candidate > installed,
        (
            Some(Channel::Nightly {
                timestamp: before, ..
            }),
            Some(Channel::Nightly {
                timestamp: after, ..
            }),
        ) => after > before,
        _ => false,
    }
}

impl Switch {
    pub(super) fn validate_destination(&self) -> Result<(), String> {
        if self
            .seed_source
            .as_ref()
            .unwrap_or(&self.admission)
            .schema
            .is_some_and(|actual| actual > self.descriptor.compatibility.workspace_schema)
        {
            return Err("This release can’t open the selected data yet.".into());
        }
        let initializing_pending = self.config.pending.as_ref().is_some_and(|pending| {
            pending.initialization_key.is_some()
                && pending.target == self.descriptor.build()
                && pending.admission == self.admission
                && pending.returning_to_stable == self.returning_to_stable
        });
        if self.admission.key.is_some() || self.seed_source.is_some() || initializing_pending {
            Ok(())
        } else {
            Err(
                "The selected data is missing. Choose an available copy before switching releases."
                    .into(),
            )
        }
    }
}

pub(super) fn newer_tag(
    installed: &Version,
    tag: Option<String>,
) -> Result<Option<String>, String> {
    let tag = tag.ok_or("Atlas couldn’t retrieve update information for this release channel.")?;
    let candidate = tag_version(&tag).ok_or("Atlas couldn’t verify the release channel.")?;
    Ok(newer(installed, &candidate).then_some(tag))
}

pub(super) fn discovery_blocked(config: &Config) -> Option<&'static str> {
    if config.pending.is_some() {
        Some("Finish the pending installation before checking for updates.")
    } else if config
        .returning
        .as_ref()
        .is_some_and(|choice| choice.updates == Waiting::Hold)
    {
        Some("Nightly updates are paused while waiting for Stable.")
    } else {
        None
    }
}

pub(super) fn needs_descriptor(config: &Config) -> bool {
    config.active != Role::Original || config.returning.is_some()
}

/// Reapply the reviewed policy immediately before dispatch and handoff. A
/// resumed installation authorizes only its exact build and destination.
pub(super) fn validate_review(
    installed: Option<&Build>,
    current: &Config,
    candidate: &str,
    reviewed: Option<&Switch>,
) -> Result<(), String> {
    const CHANGED: &str = "The workspace or update preference changed. Review the update again.";
    let Some(reviewed) = reviewed else {
        return if needs_descriptor(current) || current.pending.is_some() {
            Err(CHANGED.into())
        } else {
            Ok(())
        };
    };
    if &reviewed.config != current {
        return Err(CHANGED.into());
    }
    let descriptor = &reviewed.descriptor;
    let target = Version::parse(candidate).map_err(|_| "Invalid Atlas update version.")?;
    if descriptor.version != candidate
        || Channel::from_version(&target)
            .is_none_or(|channel| channel.tag(&target) != descriptor.tag)
    {
        return Err("A different update is available. Review the update again.".into());
    }
    if let Some(pending) = &current.pending
        && (!pending.previous_resumed
            || installed != Some(&pending.before)
            || descriptor.build() != pending.target
            || reviewed.admission != pending.admission
            || reviewed.returning_to_stable != pending.returning_to_stable
            || reviewed.seed_source.is_some())
    {
        return Err("A different Atlas install is already pending.".into());
    }
    reviewed.validate_destination()
}
