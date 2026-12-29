use crate::{AppServiceResult, AtlasAppService};
use atlas_app_model::CharacterMutationView;
impl AtlasAppService {
    pub fn edit_character_metadata(
        &self,
        key: &str,
        revision: i64,
        name: Option<String>,
        level: Option<Option<i64>>,
    ) -> AppServiceResult<CharacterMutationView> {
        self.with_write(|session| {
            session.local_state()?.characters().update_metadata(
                key,
                revision,
                name.as_deref(),
                level,
            )?;
            Ok(CharacterMutationView {
                character_key: key.into(),
                available: true,
            })
        })
    }
}
