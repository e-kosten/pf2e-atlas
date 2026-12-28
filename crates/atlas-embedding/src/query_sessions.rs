//! Shared retained native sessions. Runtime composes one owner across SQL workers.
use crate::TextEmbedder;
use atlas_domain::SearchProfileId;
use atlas_embedding_contract::{
    EmbeddingError, EmbeddingModelId, EmbeddingRuntimeConfig, QueryInference, SEARCH_PROFILES,
    search_profile,
};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicU8, Ordering},
    },
};

pub struct SharedQueryInference {
    cache_root: PathBuf,
    sessions: Mutex<BTreeMap<SearchProfileId, TextEmbedder>>,
    loaded: AtomicU8,
}

impl SharedQueryInference {
    pub fn new(cache_root: impl Into<PathBuf>) -> Self {
        Self {
            cache_root: cache_root.into(),
            sessions: Mutex::new(BTreeMap::new()),
            loaded: AtomicU8::new(0),
        }
    }
    fn lock(
        &self,
    ) -> Result<MutexGuard<'_, BTreeMap<SearchProfileId, TextEmbedder>>, EmbeddingError> {
        self.sessions.lock().map_err(|e| {
            EmbeddingError::ModelRunFailed(format!("shared inference lock poisoned: {e}"))
        })
    }
    fn load<'a>(
        &self,
        sessions: &'a mut BTreeMap<SearchProfileId, TextEmbedder>,
        id: &SearchProfileId,
    ) -> Result<&'a mut TextEmbedder, EmbeddingError> {
        let spec = search_profile(id)?;
        Ok(match sessions.entry(id.clone()) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                let model =
                    TextEmbedder::load(&EmbeddingRuntimeConfig::new(spec.model, &self.cache_root))?;
                let session = entry.insert(model);
                self.loaded
                    .fetch_or(model_flag(spec.model), Ordering::Release);
                session
            }
        })
    }
}

impl QueryInference for SharedQueryInference {
    fn preload(&self, id: &SearchProfileId) -> Result<(), EmbeddingError> {
        let mut sessions = self.lock()?;
        self.load(&mut sessions, id)?;
        Ok(())
    }
    /// The single global lane covers loading and inference, then releases before SQL ranking.
    /// Caller admission is bounded by the runtime's existing retrieval worker queue.
    fn embed_query(&self, id: &SearchProfileId, text: &str) -> Result<Vec<f32>, EmbeddingError> {
        let mut sessions = self.lock()?;
        self.load(&mut sessions, id)?.embed_query(text)
    }
    /// A retained-session snapshot must not wait behind model loading/inference.
    fn loaded_profiles(&self) -> Vec<SearchProfileId> {
        let loaded = self.loaded.load(Ordering::Acquire);
        SEARCH_PROFILES
            .iter()
            .filter(|profile| loaded & model_flag(profile.model) != 0)
            .map(|profile| profile.profile_id())
            .collect()
    }
}
fn model_flag(model: EmbeddingModelId) -> u8 {
    match model {
        EmbeddingModelId::BgeBaseEnV15 => 1,
        EmbeddingModelId::EmbeddingGemma300M => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    #[test]
    fn readiness_snapshot_does_not_wait_for_the_native_lane() {
        let inference = Arc::new(SharedQueryInference::new("/missing/cache"));
        let worker = inference.clone();
        let native_lane = inference.lock().unwrap();
        let (sender, receiver) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || sender.send(worker.loaded_profiles()).unwrap());
        let observed = receiver.recv_timeout(std::time::Duration::from_secs(2));
        drop(native_lane);
        thread.join().unwrap();
        assert_eq!(observed.unwrap(), Vec::<SearchProfileId>::new());
    }
    #[test]
    fn cloned_workers_share_one_global_inference_lane_without_eager_loads() {
        let empty = tempfile::tempdir().unwrap();
        let inference = Arc::new(SharedQueryInference::new(empty.path()));
        let worker = Arc::clone(&inference);
        assert!(inference.loaded_profiles().is_empty());
        let guard = inference.lock().unwrap();
        assert!(worker.sessions.try_lock().is_err());
        drop(guard);
        assert!(worker.sessions.try_lock().is_ok());
        let provider: &dyn QueryInference = &*worker;
        assert!(matches!(
            provider.preload(&SearchProfileId::new("bge-base")),
            Err(EmbeddingError::ModelLoadFailed { .. })
        ));
        assert!(inference.loaded_profiles().is_empty());
    }
    #[test]
    #[ignore = "requires verified local BGE Base/Gemma assets and native runtime"]
    fn actual_shared_sessions_warm_default_load_secondary_once_and_retain_both() {
        let cache = crate::tests::local_model_config().cache_root;
        let inference: Arc<dyn QueryInference> = Arc::new(SharedQueryInference::new(cache));
        let base = SearchProfileId::new("bge-base");
        let gemma = SearchProfileId::new("embeddinggemma");
        assert!(inference.loaded_profiles().is_empty());
        inference.preload(&base).unwrap();
        assert_eq!(inference.loaded_profiles(), vec![base.clone()]);
        let clone = inference.clone();
        let before = clone.embed_query(&base, "forest guardian").unwrap();
        clone.preload(&base).unwrap();
        assert_eq!(inference.loaded_profiles().len(), 1);
        clone.embed_query(&gemma, "forest guardian").unwrap();
        assert_eq!(inference.loaded_profiles(), vec![base.clone(), gemma]);
        let after = inference.embed_query(&base, "forest guardian").unwrap();
        assert_eq!(before.len(), 768);
        assert_eq!(after.len(), 768);
        assert!(before.iter().zip(after).all(|(a, b)| (a - b).abs() < 2e-5));
        eprintln!(
            "shared sessions: default warm, secondary lazy, both retained, clone shares native lane"
        );
    }
}
