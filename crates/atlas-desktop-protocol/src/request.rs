//! Private operations sent by the matching bundled host. The ledger stays
//! opaque to the host. The CLI deserializes it into storage's checked type.
use crate::{
    ModelSelection, SetupStage,
    workspace_selection::{Config, Observation, Role},
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request<T> {
    protocol: u32,
    intent: T,
}

impl<T> Request<T> {
    pub fn new(intent: T) -> Self {
        Self {
            protocol: crate::VERSION,
            intent,
        }
    }

    pub fn checked(self) -> Result<T, &'static str> {
        if self.protocol != crate::VERSION {
            return Err("The app and bundled Atlas command use different desktop protocols.");
        }
        Ok(self.intent)
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Probe<L> {
    Readiness {
        index: Option<PathBuf>,
    },
    WaitForUpgrade {
        index: PathBuf,
    },
    Reference {
        index: PathBuf,
    },
    Descriptor {},
    Active {},
    Selection {},
    Inventory {},
    Observe {},
    RecoverOriginal {
        reviewed: Observation,
    },
    Save {
        config: Box<Config>,
    },
    Transition {
        role: Role,
        ledger: L,
        action: TransitionAction,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransitionAction {
    Inspect {},
    Reserve {},
    Seed {
        workspace: PathBuf,
        key: String,
        schema: u32,
        file_id: (u64, u64),
    },
    Claim {
        workspace: PathBuf,
        key: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Setup {
    Check {},
    Prepare {
        local: bool,
    },
    Stage {
        stage: SetupStage,
        local: bool,
    },
    Refresh {
        offer: String,
        local: bool,
    },
    Models {
        offer: String,
        selection: ModelSelection,
        local: bool,
    },
    SetDefault {
        offer: String,
        selection: ModelSelection,
    },
    Upgrade {},
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case", deny_unknown_fields)]
pub enum Completion {
    Ready {},
    Busy { message: String },
    Cancelled {},
    SeedUnavailable { message: String },
    Failed { message: String },
    Unknown {},
}
