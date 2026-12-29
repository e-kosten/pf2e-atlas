#[cfg(feature = "embedded-ui")]
use super::assets::WebAssets;
use super::router::router_with_state;
use super::service::{AtlasWebState, call_service};
use atlas_app_model::{AppError, AppErrorCode};
use atlas_app_service::AppServiceError;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use tower::ServiceExt;
mod character_sheet;
mod definitions;
mod encounter_character;
mod encounter_review;
mod fixture;
mod read_abandonment_tests;
mod saved_order;
mod search_tables;
mod similarity_documents;
mod wire_conversion;
use fixture::{ACTION, ACTOR, Fixture, SECOND_ACTION, TABLE};

#[path = "../build_contract.rs"]
mod build_contract;

mod encounters;
mod progression;
mod records;
mod saved;
mod schema;
mod search;
mod transport;

fn participant_edit(participant: &atlas_app_model::EncounterParticipantView, name: &str) -> Value {
    json!({"expected_revision":participant.revision,"display_name":name})
}

async fn response_json(response: Response) -> (StatusCode, Value) {
    let (parts, body) = response.into_parts();
    let body = to_bytes(body, usize::MAX).await.unwrap();
    (parts.status, serde_json::from_slice(&body).unwrap())
}
