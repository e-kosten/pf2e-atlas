//! Ordering reads projected facts; neither membership nor source bodies change.
//! Random v1 hashes the ASCII domain `pf2e-atlas/result-order/random/v1` plus NUL,
//! the seed as u32 big-endian, canonical-key UTF-8 length as u64 big-endian, then
//! canonical-key UTF-8 bytes. Digest bytes ascend, with canonical-key ties.
use crate::query::{
    catalog::descriptor,
    compiler::{bound_field, bound_unit_price_cp},
};
use crate::{IndexError, SqliteIndexReader};
use atlas_domain::{QueryFieldState, RecordKey, ResultSort, SourceQueryFact};
use rusqlite::{params_from_iter, types::Value};

#[derive(Debug, Clone)]
pub struct SourceUnitPrice {
    pub key: RecordKey,
    pub copper: SourceQueryFact<f64>,
}

/// Page rows reuse their parent's root for eligibility, with their own sort name.
pub struct SearchOrderTarget<'a> {
    pub key: &'a RecordKey,
    pub page: Option<(&'a str, &'a atlas_domain::OwnedContentLocator)>,
}

/// Each rule puts unavailable values last independently; later rules break unavailable ties.
pub(crate) fn attribute_order(sort: &ResultSort) -> Result<String, IndexError> {
    attribute_order_for(sort, None)
}

fn attribute_order_for(sort: &ResultSort, page_name: Option<&str>) -> Result<String, IndexError> {
    sort.validate()
        .map_err(|message| IndexError::Invalid(message.into()))?;
    let ResultSort::Attributes { rules } = sort else {
        return Err(IndexError::Invalid(
            "attribute ordering requires attribute rules".into(),
        ));
    };
    let root_name = "CASE WHEN r.name_state='value' THEN r.name_lookup_key END";
    let name = page_name
        .map(|value| format!("coalesce({value}, {root_name})"))
        .unwrap_or_else(|| root_name.to_owned());
    let mut comparisons = Vec::new();
    for rule in rules {
        let direction = match rule.direction {
            atlas_domain::SortDirection::Asc => "ASC",
            atlas_domain::SortDirection::Desc => "DESC",
        };
        let value = if rule.field == atlas_domain::SortField::Name {
            name.clone()
        } else {
            let field = if rule.field == atlas_domain::SortField::UnitPrice {
                bound_unit_price_cp()?
            } else {
                bound_field(
                    descriptor(None, "level_or_rank")?.ok_or_else(|| {
                        IndexError::Invalid("level/rank binding is unavailable".into())
                    })?,
                    None,
                )
            };
            let root_only = page_name
                .map(|value| format!("{value} IS NULL AND "))
                .unwrap_or_default();
            format!(
                "CASE WHEN {root_only}({})='value' THEN ({}) END",
                field.state, field.value
            )
        };
        comparisons.push(format!("({value}) IS NULL, ({value}) {direction}"));
    }
    comparisons.push(format!("({name}) IS NULL, ({name}) ASC, r.key ASC"));
    Ok(comparisons.join(","))
}

fn random_digest(domain: &[u8], text: &str, seed: u32) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(domain);
    hash.update(seed.to_be_bytes());
    hash.update((text.len() as u64).to_be_bytes());
    hash.update(text.as_bytes());
    hash.finalize().into()
}

const ROOT_RANDOM_DOMAIN: &[u8] = b"pf2e-atlas/result-order/random/v1\0";
const PAGE_RANDOM_DOMAIN: &[u8] = b"pf2e-atlas/result-order/random-page/v1\0";

/// Stable Random v1: SHA-256 of the ASCII domain ending in NUL, seed u32 BE,
/// canonical-key UTF-8 length u64 BE, then canonical-key UTF-8. Digest ASC, key ASC.
pub(crate) fn random_order(keys: &mut [RecordKey], seed: u32) {
    keys.sort_by_cached_key(|key| {
        let text = key.to_string();
        (random_digest(ROOT_RANDOM_DOMAIN, &text, seed), text)
    });
}
fn key_values(keys: &[RecordKey]) -> Result<String, IndexError> {
    Ok(serde_json::to_string(
        &keys.iter().map(ToString::to_string).collect::<Vec<_>>(),
    )?)
}
impl SqliteIndexReader {
    /// Order the accepted targets, returning their input offsets. The caller
    /// supplies distinct checked page locators and a deterministic intake order.
    pub fn order_search_targets(
        &self,
        targets: &[SearchOrderTarget<'_>],
        sort: &ResultSort,
    ) -> Result<Vec<usize>, IndexError> {
        if let ResultSort::Random { seed } = sort {
            let mut keyed = targets
                .iter()
                .enumerate()
                .map(|(offset, target)| {
                    let (domain, identity) = match target.page {
                        None => (ROOT_RANDOM_DOMAIN, target.key.to_string()),
                        Some((_, locator)) => (
                            PAGE_RANDOM_DOMAIN,
                            serde_json::to_string(&(target.key, locator))
                                .map_err(|e| IndexError::Invalid(e.to_string()))?,
                        ),
                    };
                    Ok((random_digest(domain, &identity, *seed), identity, offset))
                })
                .collect::<Result<Vec<_>, IndexError>>()?;
            keyed.sort_unstable();
            return Ok(keyed.into_iter().map(|(_, _, offset)| offset).collect());
        }
        let order = attribute_order_for(sort, Some("json_extract(requested.value, '$[1]')"))?;
        let values: Vec<_> = targets
            .iter()
            .map(|target| {
                (
                    target.key,
                    target
                        .page
                        .map(|(title, _)| atlas_domain::normalize_record_name(title)),
                )
            })
            .collect();
        let args =
            serde_json::to_string(&values).map_err(|e| IndexError::Invalid(e.to_string()))?;
        let sql = format!(
            "SELECT requested.key FROM json_each(?) requested
             JOIN records r ON r.key=json_extract(requested.value, '$[0]')
             WHERE r.document_kind<>'Macro' ORDER BY {order}, requested.key ASC"
        );
        self.count_statement();
        self.native()?
            .prepare(&sql)?
            .query_map([args], |row| row.get(0))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    /// Order matching product keys, preserving request multiplicity. Callers can
    /// detect missing candidates by comparing the result and request lengths.
    pub fn order_record_keys(
        &self,
        keys: &[RecordKey],
        sort: ResultSort,
    ) -> Result<Vec<RecordKey>, IndexError> {
        if let ResultSort::Random { seed } = sort {
            self.count_statement();
            let mut statement = self.native()?.prepare("SELECT r.key FROM records r JOIN json_each(?) requested ON requested.value=r.key WHERE r.document_kind<>'Macro'")?;
            let strings = statement
                .query_map([key_values(keys)?], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            let mut ordered = strings
                .into_iter()
                .map(crate::read_units::parse_key)
                .collect::<Result<Vec<_>, _>>()?;
            random_order(&mut ordered, seed);
            return Ok(ordered);
        }
        let order = attribute_order(&sort)?;
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT r.key FROM records r JOIN json_each(?) requested ON requested.value=r.key WHERE r.document_kind<>'Macro' ORDER BY {order}"
        );
        self.count_statement();
        let mut statement = self.native()?.prepare(&sql)?;
        let strings = statement
            .query_map([key_values(keys)?], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        strings
            .into_iter()
            .map(crate::read_units::parse_key)
            .collect()
    }
    /// One body-free batch, including explicit availability for every product key.
    pub fn read_unit_prices(&self, keys: &[RecordKey]) -> Result<Vec<SourceUnitPrice>, IndexError> {
        if keys.is_empty() {
            return Ok(Vec::new());
        }
        let field = bound_unit_price_cp()?;
        let sql = format!(
            "SELECT r.key,{},{} FROM records r JOIN json_each(?) requested ON requested.value=r.key WHERE r.document_kind<>'Macro'",
            field.state, field.value
        );
        self.count_statement();
        let mut statement = self.native()?.prepare(&sql)?;
        let rows = statement
            .query_map(params_from_iter([Value::Text(key_values(keys)?)]), |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<f64>>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|(key, state, value)| {
                let state: QueryFieldState =
                    serde_json::from_value(serde_json::Value::String(state))?;
                let copper = SourceQueryFact { state, value };
                if !copper.is_valid() || copper.value.is_some_and(|v| !v.is_finite()) {
                    return Err(IndexError::Invalid("invalid stored unit-price fact".into()));
                }
                Ok(SourceUnitPrice {
                    key: crate::read_units::parse_key(key)?,
                    copper,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn random_v1_encoding_has_fixed_seed_key_order_vectors() {
        let key = |i| RecordKey::parse(&format!("items:{i:016}")).unwrap();
        for (seed, expected) in [
            (0, vec![3, 2, 1, 0]),
            (42, vec![0, 1, 2, 3]),
            (u32::MAX, vec![1, 2, 0, 3]),
        ] {
            let mut keys = (0..4).rev().map(key).collect::<Vec<_>>();
            random_order(&mut keys, seed);
            assert_eq!(keys, expected.into_iter().map(key).collect::<Vec<_>>());
        }
    }
}
