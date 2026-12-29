#![deny(unsafe_code)]
mod characters;

#[cfg(feature = "embedded-ui")]
mod assets;
#[cfg(feature = "embedded-ui")]
pub use assets::embedded_index_digest;
mod compatibility;
mod error;
mod handlers;
mod parties;
mod pc_reference;
mod router;
mod schema_directions;
mod service;

/// The generated wire contract expected by a native Atlas client.
pub const API_CONTRACT: &str = compatibility::CONTRACT;

pub use router::{openapi, router};

#[cfg(test)]
mod tests;
