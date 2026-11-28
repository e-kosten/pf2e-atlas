use atlas_domain::normalize_record_name;

pub(super) fn normalize_title(text: &str) -> String {
    normalize_record_name(&text.replace('’', "'"))
}
