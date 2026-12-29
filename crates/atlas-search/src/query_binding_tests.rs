use super::*;
use crate::{
    SearchErrorKind,
    test_support::{prepare_source_fixture, record},
};
use atlas_embedding_contract::EmbeddingError;
use atlas_index::SourceSearchProfileIdentity;
use serde_json::json;

struct Output(Vec<f32>);
impl QueryInference for Output {
    fn embed_query(
        &self,
        profile: &SearchProfileId,
        text: &str,
    ) -> Result<Vec<f32>, EmbeddingError> {
        assert_eq!(profile.as_str(), "bge-base");
        assert_eq!(text, "Ember");
        Ok(self.0.clone())
    }
    fn preload(&self, _: &SearchProfileId) -> Result<(), EmbeddingError> {
        panic!("preparation must not preload")
    }
    fn loaded_profiles(&self) -> Vec<SearchProfileId> {
        vec![]
    }
}

#[test]
fn query_binding_requires_compatible_profile_and_valid_provider_output() {
    let mut profile =
        SourceSearchProfileIdentity::from_spec(atlas_embedding_contract::SEARCH_PROFILES[0]);
    for invalid in [
        vec![1.0],
        vec![0.0; profile.dimensions],
        vec![f32::NAN; profile.dimensions],
    ] {
        let result = PreparedQueryEmbedding::prepare(&Output(invalid), profile.clone(), "Ember");
        assert_eq!(
            result.err().unwrap().kind(),
            SearchErrorKind::EmbeddingUnavailable
        );
    }
    profile.query_prefix.push('!');
    let result = PreparedQueryEmbedding::prepare(&Output(vec![]), profile, "Ember");
    assert_eq!(
        result.err().unwrap().kind(),
        SearchErrorKind::VectorReadinessRequired
    );
}

#[test]
fn consumer_checks_full_profile_even_for_compatible_vectors_and_requires_exact_text() {
    let artifact = prepare_source_fixture(
        vec![record(
            "items",
            "Item",
            json!({"_id":"aaaaaaaaaaaaaaaa","name":"Ember","type":"effect"}),
        )],
        true,
    )
    .unwrap();
    let open = || atlas_index::test_support::open_reader(artifact.path()).unwrap();
    let profile = open().context().search_profiles[0].clone();
    let id = profile.profile_id.clone();
    let mut vector = vec![0.0; profile.dimensions];
    vector[0] = 1.0;
    let output = Output(vector.clone());
    let mut previous = profile.clone();
    previous.input_recipe.push_str("-previous");
    assert!(previous.vector_compatible_with(&profile));
    let prepared = PreparedQueryEmbedding::prepare(&output, previous, "Ember").unwrap();
    let rejected = AtlasRetrievalService::from_index(open(), id.clone()).bind_query(prepared);
    assert_eq!(
        rejected.err().unwrap().kind(),
        SearchErrorKind::VectorReadinessRequired
    );

    let prepared = PreparedQueryEmbedding::prepare(&output, profile, "Ember").unwrap();
    let mut accepted = AtlasRetrievalService::from_index(open(), id.clone());
    accepted.bind_query(prepared).unwrap();
    assert_eq!(accepted.embed_query(&id, "Ember").unwrap(), vector);
    for (profile, text) in [
        (id, "ember"),
        (SearchProfileId::new("embeddinggemma"), "Ember"),
    ] {
        assert_eq!(
            accepted.embed_query(&profile, text).unwrap_err().kind(),
            SearchErrorKind::InvalidOptions
        );
    }
}
