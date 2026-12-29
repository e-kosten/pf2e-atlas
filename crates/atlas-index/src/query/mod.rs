//! Validated typed filters, catalog policy and parameterized compilation.
mod actions;
pub(crate) mod catalog;
mod cel;
pub(crate) mod compiler;
pub use compiler::{AwardProof, has_award_filter};
mod labels;
mod membership;
mod prerequisites;
pub mod root_kind;
pub(crate) mod validation;
pub use catalog::{
    ActorFilterMetric, QUERY_CAPABILITY_VERSION, actor_filter_metrics, field_definitions,
    query_capabilities,
};
pub use cel::parse_where;
pub(crate) use membership::{RootScope, compile_root_membership, grouped_root_counts};
pub(crate) use prerequisites::prerequisite_members;
pub use validation::{ValidatedQuery, validate_query};
#[cfg(test)]
mod cel_semantics;
#[cfg(test)]
mod corpus_tests;
#[cfg(test)]
mod kind_tests;
#[cfg(test)]
mod membership_tests;
#[cfg(test)]
mod tests;

mod cel_relationship;
