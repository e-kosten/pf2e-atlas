use atlas_domain::normalize_record_name;

pub(super) const CAST_PREFIX: &str = "ability to cast ";

/// The field keeps its original bytes for identity and offsets. Both the
/// compiler and the parser must bind operands inside this same fragment.
pub(super) fn clause_body(source: &str) -> &str {
    source.trim_start().trim_end_matches(['.', ' '])
}

pub(super) fn normalize_title(text: &str) -> String {
    normalize_record_name(&text.replace('’', "'"))
}
