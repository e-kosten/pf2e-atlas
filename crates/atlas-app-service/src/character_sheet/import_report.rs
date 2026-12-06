//! Pathbuilder's source-based CLI and re-import report.

use super::*;
use atlas_app_model::CharacterSection;

pub(crate) struct ImportExport<'a> {
    pub(crate) json: &'a str,
    pub(crate) parsed: PathbuilderSheet,
}

impl<'a> ImportExport<'a> {
    pub(crate) fn read(json: &'a str) -> AppServiceResult<Self> {
        Ok(Self {
            json,
            parsed: read_sheet(json)?,
        })
    }

    pub(crate) fn selected_groups(
        &self,
        reference: Option<&PcReference>,
        retrieval: Option<&AtlasRetrievalService>,
        selected: &[CharacterSection],
    ) -> AppServiceResult<BTreeMap<CharacterSection, Vec<SheetGroupView>>> {
        let keys = std::cell::LazyCell::new(|| ability_keys(reference));
        let mut items = inventory::ItemResolver::new(retrieval);
        let mut context = BTreeMap::new();
        for &part in selected {
            let groups = match part {
                CharacterSection::Identity => stats::identity_context(&self.parsed, retrieval)?,
                CharacterSection::Statistics => stats::statistics_context(&self.parsed),
                CharacterSection::Abilities | CharacterSection::Source => continue,
                _ => source_groups(&self.parsed, part, &keys, &mut items)?,
            };
            context.insert(part, groups);
        }
        Ok(context)
    }
}

pub(super) fn comparison_sections(
    sheet: &PathbuilderSheet,
) -> AppServiceResult<Vec<SheetSectionView>> {
    use CharacterSection as C;
    use SheetSectionKind as S;

    let mut sections = stats::comparison_sections(sheet)?;
    let keys = AbilityKeys::default();
    let mut items = inventory::ItemResolver::new(None);
    for (kind, parts) in [
        (S::Progression, &[C::CharacterOptions][..]),
        (S::Magic, &[C::Spellcasting]),
        (S::Inventory, &[C::Equipment, C::Money, C::Crafting]),
        (S::Companions, &[C::Companions]),
        (S::Proficiencies, &[C::Proficiencies]),
    ] {
        let mut groups = Vec::new();
        for &part in parts {
            groups.extend(source_groups(sheet, part, &keys, &mut items)?);
        }
        sections.push(section(kind, groups));
    }
    Ok(sections)
}

fn source_groups(
    sheet: &PathbuilderSheet,
    part: CharacterSection,
    keys: &AbilityKeys<'_>,
    items: &mut inventory::ItemResolver<'_>,
) -> AppServiceResult<Vec<SheetGroupView>> {
    use CharacterSection as C;

    Ok(match part {
        C::Equipment => inventory::equipment(sheet, items)?,
        C::Money => inventory::coins(sheet).into_iter().collect(),
        C::Crafting => inventory::formulas(sheet, items, inventory::ItemAdmission::Report)?
            .into_iter()
            .map(|(label, rows)| typed_group(SheetGroupKind::Formulas, label, rows))
            .collect(),
        C::Proficiencies => stats::proficiencies(sheet),
        C::CharacterOptions => progression::groups(sheet, keys),
        C::Spellcasting => magic::groups(sheet, keys),
        C::Companions => vec![group("Companions", companion_rows(sheet))],
        C::Identity | C::Statistics | C::Abilities | C::Source => Vec::new(),
    })
}

pub(super) fn companion_rows(sheet: &PathbuilderSheet) -> Vec<SheetRowView> {
    values(&sheet.pets)
        .filter_map(|companion| {
            let mut facts = Vec::new();
            add_facts(
                &mut facts,
                [
                    ("Type", shown(&companion.kind)),
                    ("Animal", shown(&companion.animal)),
                    ("Mature", yes_no(&companion.mature)),
                    ("Incredible", yes_no(&companion.incredible)),
                    ("Incredible type", shown(&companion.incredible_type)),
                    ("Specializations", text_list(&companion.specializations)),
                    ("Armor", shown(&companion.armor)),
                ],
            );
            facts.retain(|fact| !fact.value.trim().is_empty());
            let name = value(&companion.name).filter(|name| !name.trim().is_empty());
            if name.is_none() && facts.is_empty() {
                return None;
            }
            Some(row(
                name.map(String::as_str).unwrap_or("Unnamed companion"),
                facts,
            ))
        })
        .collect()
}
