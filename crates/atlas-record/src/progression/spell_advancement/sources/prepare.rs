//! Resolve reviewed reference positions during preparation. Target facts and
//! indirect suppliers arrive independently, in arbitrary source order.
use super::*;
use crate::progression::{
    RuleInputs, access,
    awards::spells::SpellTarget,
    class_sources::{self, SpellLists},
};
use crate::source_content::ContentReferenceOccurrence;
use crate::source_record::SourceNodeView;

#[derive(Default, Clone)]
pub(in crate::progression) struct Evidence {
    pub(in crate::progression) rows: BTreeMap<RecordKey, SourceRule>,
    ranks: BTreeMap<RecordKey, u8>,
    pub(in crate::progression) domains: Vec<atlas_domain::SpellDomain>,
    ancestry_feats: BTreeMap<RecordKey, Vec<String>>,
    errors: Vec<String>,
    prompts: BTreeMap<RecordKey, branches::Prompt>,
    upgrades: BTreeMap<RecordKey, (String, Vec<String>)>,
}

fn school(rules: &RuleInputs<'_>) -> bool {
    let Some(feat) = access::feat_source(rules.record()) else {
        return false;
    };
    feat.system
        .as_value()
        .and_then(|s| s.traits.as_value())
        .and_then(|t| t.other_tags.as_value())
        .is_some_and(|tags| tags.iter().any(|t| t == "wizard-arcane-school"))
}

impl SpellAdvancementPreparation {
    pub fn needs_links(&self, key: &RecordKey) -> bool {
        self.evidence.rows.get(key).is_some_and(|r| {
            r.path.is_some() || r.uses_linked_spells() || !r.positions.is_empty() || r.school()
        }) || key.to_string() == domains::JOURNAL
    }

    pub fn observe_references(
        &mut self,
        record: &SourceBackedRecord,
        locator: &SourceContentLocator,
        references: &[ContentReferenceOccurrence],
    ) {
        if locator.record != *record.key() {
            return;
        }
        if locator.field == description()
            && locator.owners.is_empty()
            && self.source(record.key()).is_some_and(|r| r.path.is_some())
        {
            self.path_links
                .entry(record.key().clone())
                .or_default()
                .extend_from_slice(references);
        }
        if locator.field == description()
            && locator.owners.is_empty()
            && let Some(row) = self.evidence.rows.get_mut(record.key())
            && row.sacrifice.is_some()
        {
            let mut actions =
                references.iter().filter_map(|reference| {
                    if let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record {
                        key,
                    }) = &reference.resolution
                        && key.pack().as_str() == "feats-srd"
                    {
                        Some(key.clone())
                    } else {
                        None
                    }
                });
            row.resolved.action = actions.next();
            if actions.next().is_some() {
                self.evidence
                    .errors
                    .push(format!("Ambiguous sacrifice action on {}", record.key()));
            }
        }
        let spells = references
            .iter()
            .filter_map(|reference| {
                if reference.kind == ContentReferenceKind::Uuid
                    && let ContentReferenceResolution::Resolved(ContentReferenceTarget::Record {
                        key,
                    }) = &reference.resolution
                    && key.pack().as_str() == "spells-srd"
                {
                    Some(key.clone())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        if locator.field == JOURNAL_TEXT && record.key().to_string() == domains::JOURNAL {
            match domains::page(record, locator, &spells) {
                Ok(page) => self.evidence.domains.push(page),
                Err(reason) => self.evidence.errors.push(reason),
            }
        } else if locator.field == description()
            && locator.owners.is_empty()
            && let Some(row) = self.evidence.rows.get_mut(record.key())
            && let Err(reason) = row.resolve(&spells)
        {
            self.evidence
                .errors
                .push(format!("{}: {reason}", record.key()));
        }
    }

    pub fn finish(&mut self) -> Result<(), String> {
        if let Some(reason) = self.evidence.errors.first() {
            return Err(reason.clone());
        }
        if let Err(reason) = REVIEWS.as_ref() {
            return Err(reason.clone());
        }
        self.evidence.finish()?;
        self.prepare_paths()
    }

    pub(in crate::progression) fn source(&self, key: &RecordKey) -> Option<&SourceRule> {
        self.evidence.rows.get(key)
    }
}

impl Evidence {
    pub(in crate::progression) fn observe(
        &mut self,
        rules: &RuleInputs<'_>,
        hash: &str,
        decisions: &crate::progression::decisions::Decisions,
    ) {
        let record = rules.record();
        let key = record.key();
        if key.pack().as_str() == "spells-srd" {
            if let Some(target) = SpellTarget::read(record) {
                self.ranks.insert(key.clone(), target.printed_rank());
            }
            return;
        }
        let derived = if key.pack().as_str() == "classfeatures" {
            match families::read(rules, hash) {
                Ok(row) => row,
                Err(reason) => {
                    self.errors.push(reason);
                    return;
                }
            }
        } else {
            None
        };
        let mut row = if let Some(row) = derived {
            row
        } else if let Some(row) = review(key) {
            row.clone()
        } else if key.pack().as_str() == "classfeatures" && school(rules) {
            SourceRule {
                kind: Kind::School,
                source_hash: hash.into(),
                class_name: Some("Wizard".into()),
                mode: Some(CastingMode::Prepared),
                tradition: Some(SpellTradition::Arcane),
                ..Default::default()
            }
        } else {
            return;
        };
        if let Some(system) = access::feat_source(record).and_then(|f| f.system.as_value())
            && system.category.as_value()
                == Some(&atlas_foundry_model::generated::FeatSystemSourceCategory::Ancestry)
            && let Some(traits) = system.traits.as_value().and_then(|t| t.value.as_value())
        {
            self.ancestry_feats.insert(key.clone(), traits.clone());
        }
        if row.source_hash != hash {
            self.errors.push(format!("Spell source changed for {key}"));
            return;
        }
        if row.kind == Kind::Font {
            let Some(options) = branches::font(rules) else {
                self.errors
                    .push(format!("Invalid deity font choice on {key}"));
                return;
            };
            row.resolved.font = options;
        }
        if row.role == Some(Member::Repertoire(Entry::TemporaryRepertoire)) {
            use atlas_foundry_model::generated::AbilitySystemSourceFrequencyPer::PT1H;
            row.resolved.per_hour = access::feat_source(record)
                .and_then(|f| f.system.as_value()?.frequency.as_value())
                .filter(|f| f.per.as_value() == Some(&PT1H))
                .and_then(|f| u8::try_from(f.max.as_value()?.as_i64()?).ok())
                .filter(|n| *n > 0);
            if row.resolved.per_hour.is_none() {
                self.errors
                    .push(format!("Missing hourly frequency on {key}"));
                return;
            }
        }
        // Some upgrades cover every held feat, others have one local prompt.
        if matches!(row.innate, Some(InnatePrior::Upgrade(_))) {
            match branches::upgrade(rules) {
                Ok(Some(prompt)) => {
                    self.upgrades.insert(key.clone(), prompt);
                }
                Ok(None) => {}
                Err(()) => self
                    .errors
                    .push(format!("Invalid spell upgrade choice on {key}")),
            }
        }
        if let Some(flag) = row.branch.as_deref() {
            if let Some(prompt) = branches::prompt(rules, flag) {
                self.prompts.insert(key.clone(), prompt);
            }
            if !row.branch_providers.is_empty() {
                let Some(text) = access::description_text(record) else {
                    self.errors
                        .push(format!("Missing conditional spells on {key}"));
                    return;
                };
                row.branches = branches::clauses(text);
            }
        }
        row.resolved.name = SourceNodeView::from(record.source())
            .name()
            .value()
            .cloned()
            .unwrap_or_default();
        // Keep explicit thresholds for sources without a feat level and for
        // grants that start at a different level from the provider.
        row.threshold = row
            .threshold
            .or_else(|| crate::progression::timing::provider_level(record));
        if row.kind == Kind::Attunement {
            row.resolved.attunements = match row.threshold {
                Some(1) => match decisions.routes(key).as_slice() {
                    [route] if route.mode == crate::progression::decisions::Terms::Literal => {
                        Some(route.picks)
                    }
                    _ => None,
                },
                Some(7) => Some(3),
                Some(15) => Some(4),
                _ => None,
            };
            if row.resolved.attunements.is_none() {
                self.errors
                    .push(format!("Missing attunement choice on {key}"));
            }
        }
        if row.school() {
            match curriculum(rules, row.kind) {
                Ok(lengths) => row.resolved.lengths = lengths,
                Err(reason) => self.errors.push(format!("{key}: {reason}")),
            }
        }
        if self.rows.insert(key.clone(), row).is_some() {
            self.errors.push(format!("Duplicate spell source {key}"))
        }
    }
    fn finish(&mut self) -> Result<(), String> {
        let mut names = BTreeMap::new();
        for (key, row) in &mut self.rows {
            names.insert(key.clone(), row.resolved.name.clone());
            if let Some(s) = &row.sacrifice
                && (row.resolved.action.is_none()
                    || row.requirement.as_ref().is_none_or(String::is_empty)
                    || row.resolved.spells.len() != 1
                    || !(1..=10).contains(&s.minimum_remaining_slot)
                    || !(1..=10).contains(&s.minimum_prepared_rank))
            {
                return Err(format!("Incomplete preparation sacrifice on {key}"));
            }
            for mention in row.unlinked.drain(..) {
                if let Some(name) = mention.name {
                    row.resolved
                        .written_names
                        .insert(mention.target.clone(), name);
                }
                row.resolved.spells.push(mention.target);
            }
            if row.uses_linked_spells() && row.resolved.spells.is_empty()
                || row.resolved.spells.len() < row.positions.len()
                || row.school() && row.resolved.curriculum.len() != 10
                || row.kind == Kind::Font && row.resolved.spells.len() != row.resolved.font.len()
            {
                return Err(format!("Missing spell references on {key}"));
            }
            if !row.branch_providers.is_empty() && !branches::bind(row, &self.prompts) {
                return Err(format!("Unverified spell branches on {key}"));
            }
            for event in &row.effects {
                if !event.valid_for(row) {
                    return Err(format!(
                        "Invalid spell contribution on {key}: {:?}",
                        event.operation
                    ));
                }
            }
            for terms in row.overrides.drain(..) {
                let target = row
                    .resolved
                    .spells
                    .get(terms.position.wrapping_sub(1))
                    .ok_or_else(|| format!("Invalid spell position on {key}"))?;
                if row.resolved.members.insert(target.clone(), terms).is_some() {
                    return Err(format!("Duplicate spell terms on {key}"));
                }
            }
            row.resolved.printed_ranks = row
                .resolved
                .spells
                .iter()
                .map(|t| {
                    self.ranks
                        .get(t)
                        .copied()
                        .ok_or_else(|| format!("Missing spell {t} on {key}"))
                })
                .collect::<Result<_, _>>()?;
            if let Some(role) = row.role {
                row.roles = vec![role; row.resolved.spells.len()];
            }
            if let Some(rank) = row.cast_rank {
                row.ranks = vec![rank; row.resolved.spells.len()];
            }
            for (role, (printed, given)) in row
                .roles
                .iter()
                .zip(row.resolved.printed_ranks.iter().zip(&row.ranks))
            {
                if matches!(
                    role,
                    Member::Repertoire(Entry::Gift)
                        | Member::Repertoire(Entry::MysteryGift)
                        | Member::Repertoire(Entry::AttunedSignature)
                ) && (printed > given || (*printed == 0) != (*given == 0))
                {
                    return Err(format!("Invalid learned rank on {key}"));
                }
            }
            for spell in row.resolved.curriculum.iter().flatten() {
                if !self.ranks.contains_key(spell) {
                    return Err(format!("Missing curriculum target {spell} on {key}"));
                }
            }
        }
        domains::expand(&mut self.domains, &mut self.rows, &self.ranks)?;
        rosters::expand(&mut self.rows)?;
        for (owner, row) in &self.rows {
            if let Some(prior) = row.innate_provider()
                && (prior == owner || !self.rows.contains_key(prior))
            {
                return Err(format!("Missing prior spell provider on {owner}"));
            }
        }
        let innate = self
            .rows
            .iter()
            .filter_map(|(key, row)| {
                let mut traditions = row
                    .effects
                    .iter()
                    .filter(|e| e.operation.change() == Change::Innate)
                    .filter_map(|e| e.terms(row.origin()).tradition())
                    .collect::<Vec<_>>();
                if row.kind == Kind::ArcaneCantrip {
                    traditions.push(SpellTradition::Arcane);
                }
                if !row.resolved.spells.is_empty() && self.ancestry_feats.contains_key(key) {
                    traditions.extend(row.tradition);
                }
                traditions.sort();
                traditions.dedup();
                (!traditions.is_empty()).then_some((key.clone(), traditions))
            })
            .collect::<BTreeMap<_, _>>();
        for (key, row) in &mut self.rows {
            if let Some(InnatePrior::Ancestry(ancestry)) = &row.innate {
                for (prior, traits) in &self.ancestry_feats {
                    if prior != key
                        && traits.contains(ancestry)
                        && let Some(lists) = innate.get(prior)
                    {
                        row.resolved
                            .innate_sources
                            .insert(prior.clone(), lists.clone());
                    }
                }
            } else if matches!(
                row.innate,
                Some(InnatePrior::DifferentTradition | InnatePrior::DifferentFrom(_))
            ) {
                let source = row.innate_provider().unwrap_or(key);
                let lists = innate
                    .get(source)
                    .ok_or_else(|| format!("Missing innate tradition on {source}"))?;
                if innate.get(key) != Some(lists) {
                    return Err(format!("Conflicting innate traditions on {key}"));
                }
                row.resolved
                    .innate_sources
                    .insert(source.clone(), lists.clone());
            }
            if matches!(row.innate, Some(InnatePrior::Ancestry(_)))
                && row.resolved.innate_sources.is_empty()
            {
                return Err(format!("Missing earlier ancestry spells on {key}"));
            }
        }
        for (key, row) in &mut self.rows {
            if let Some((flag, values)) = self.upgrades.remove(key) {
                let provider = row
                    .innate_provider()
                    .and_then(|k| names.get(k))
                    .ok_or_else(|| format!("Missing upgrade provider on {key}"))?;
                let value = crate::source_record::foundry_slug(provider);
                if values.iter().filter(|v| **v == value).count() != 1 {
                    return Err(format!("Missing unique upgrade choice on {key}"));
                }
                row.resolved.innate_branch =
                    Some(ActivationCondition::Test(GuardTest::PriorSelection {
                        providers: vec![key.to_string()],
                        flag,
                        value,
                    }));
            }
            row.resolved.names = row
                .parent
                .iter()
                .chain(row.innate_provider())
                .chain(&row.choice_from)
                .chain(row.resolved.indirect.values().flatten())
                .map(|owner| {
                    names
                        .get(owner)
                        .map(|name| (owner.clone(), name.clone()))
                        .ok_or_else(|| format!("Missing supplier {owner} on {key}"))
                })
                .collect::<Result<_, _>>()?;
        }
        Ok(())
    }
}

impl SourceRule {
    // Reject competing sources before resolving a shared role or class fact.
    fn bind_declaration(&mut self) -> Result<(), &'static str> {
        if self.role.is_some() && !self.roles.is_empty()
            || self.cast_rank.is_some() && !self.ranks.is_empty()
        {
            return Err("Conflicting single and per-spell terms");
        }
        self.resolved.benefit_dependencies = self.benefit_dependencies();
        if (self.kind == Kind::Path) != self.path.is_some() {
            return Err("Missing or unexpected archetype path");
        }
        if let Some(path) = &self.path {
            if self.mode.is_some()
                || self.class_name.is_some()
                || self.tradition.is_some()
                || !path.valid_cantrips()
            {
                return Err("Invalid or redundant archetype terms");
            }
            self.mode = Some(path.mode());
            return Ok(());
        }
        // Some feats use a class guard without joining its casting track.
        if self.kind == Kind::Benefit {
            return Ok(());
        }
        if self.kind == Kind::Muse || self.school() {
            if self.class_name.is_some() {
                return Err("Redundant class on school or muse");
            }
            self.class_name = Some(if self.school() { "Wizard" } else { "Bard" }.into());
        }
        let Some(name) = &self.class_name else {
            return Ok(());
        };
        let (_, class, _, lists) = class_sources::casting_sources()
            .find(|(_, c, ..)| name.eq_ignore_ascii_case(c))
            .ok_or("Missing casting class")?;
        // The Animist apparition repertoire is separate from its daily slots.
        match self.mode {
            None => {
                self.mode = Some(class_sources::casting_mode(class).ok_or("Unknown casting mode")?)
            }
            Some(CastingMode::Repertoire)
                if class == "animist"
                    && matches!(self.kind, Kind::Attunement | Kind::Incarnation) => {}
            Some(_) => return Err("Conflicting class casting mode"),
        }
        if let SpellLists::Fixed(list) = lists
            && self.tradition.replace(list.into()).is_some()
        {
            return Err("Redundant fixed class tradition");
        }
        Ok(())
    }

    pub(super) fn school(&self) -> bool {
        matches!(
            self.kind,
            Kind::School | Kind::Trunk | Kind::Branch | Kind::Sin | Kind::Runelord
        )
    }
    // Only reviewed named benefits consume UUIDs. An explicit subset or
    // unlinked roster overrides the normal description order.
    fn uses_linked_spells(&self) -> bool {
        self.positions.is_empty()
            && self.unlinked.is_empty()
            && (self.role.is_some()
                || !self.roles.is_empty()
                || self.sacrifice.is_some()
                || matches!(
                    self.kind,
                    Kind::Muse | Kind::Composition | Kind::Unified | Kind::Font
                ))
    }

    fn resolve(&mut self, links: &[RecordKey]) -> Result<(), String> {
        if !self.resolved.spells.is_empty() || !self.resolved.curriculum.is_empty() {
            return Err("Repeated source description".into());
        }
        if self.school() {
            let mut tail = links;
            for &n in &self.resolved.lengths {
                let Some((group, rest)) = tail.split_at_checked(n) else {
                    return Err("Truncated curriculum".into());
                };
                self.resolved.curriculum.push(group.to_vec());
                tail = rest;
            }
            let expected = match self.kind {
                Kind::Branch => 0,
                Kind::Sin | Kind::Runelord => 1,
                _ => 2,
            };
            if tail.len() != expected {
                return Err("School spells changed".into());
            }
            let distinct = links.iter().collect::<std::collections::BTreeSet<_>>();
            if distinct.len() != links.len() {
                return Err("Ambiguous curriculum member".into());
            }
            self.resolved.spells = tail.to_vec();
        } else if matches!(self.kind, Kind::Mystery | Kind::Apparition)
            || self.kind == Kind::Roster && self.roles.contains(&Member::Repertoire(Entry::Gift))
        {
            families::resolve(self, links)?;
        } else if self.uses_linked_spells() {
            self.resolved.spells = links.to_vec();
        } else if !self.positions.is_empty() {
            for &position in &self.positions {
                let key = links
                    .get(position.wrapping_sub(1))
                    .ok_or("Invalid spell reference position")?;
                self.resolved.spells.push(key.clone());
                self.resolved
                    .mentions
                    .push(links.iter().filter(|k| *k == key).count());
            }
        }
        Ok(())
    }
}

// The rank heading supplies the list rank. Keep empty ranks and trailing
// focus spells distinct from book choices.
fn curriculum(rules: &RuleInputs<'_>, kind: Kind) -> Result<Vec<usize>, String> {
    let (_, html) = rules.declaration_text().ok_or("Missing curriculum")?;
    curriculum_rows(html.root_element().text(), kind)
}

fn curriculum_rows<'a>(
    nodes: impl Iterator<Item = &'a str>,
    kind: Kind,
) -> Result<Vec<usize>, String> {
    const SPELL: &str = "@UUID[Compendium.pf2e.spells-srd.";
    let heading = match kind {
        Kind::Sin => "Sin Spells",
        Kind::Branch => "Additional Curriculum",
        _ => "Curriculum",
    };
    let end = match kind {
        Kind::Branch => None,
        Kind::Sin => Some("Initial School Spell"),
        Kind::Runelord => Some("Advanced School Spell"),
        _ => Some("School Spells"),
    };
    let labels = [
        "cantrips", "1st", "2nd", "3rd", "4th", "5th", "6th", "7th", "8th", "9th",
    ];
    let mut rows = vec![];
    let mut started = false;
    let mut closed = false;
    let mut focus = String::new();
    for node in nodes {
        let text = node.trim().trim_end_matches(':');
        if text == heading {
            if started {
                return Err("Duplicate curriculum".into());
            }
            started = true;
        } else if started && Some(text) == end {
            if closed {
                return Err("Duplicate school spells section".into());
            }
            closed = true;
        } else if closed {
            focus.push_str(node);
        } else if started {
            if let Some(i) = labels.iter().position(|l| text.eq_ignore_ascii_case(l)) {
                if i != rows.len() {
                    return Err("Unexpected rank order".into());
                }
                rows.push(0);
            } else if let Some(count) = rows.last_mut() {
                *count += text.matches(SPELL).count();
            } else if text.contains(SPELL) {
                return Err("Spell outside a curriculum rank".into());
            }
        } else if text.contains(SPELL) {
            return Err("Spell before the curriculum".into());
        }
    }
    if matches!(kind, Kind::School | Kind::Trunk) {
        let roles = focus.to_ascii_lowercase();
        let (initial, advanced) = roles
            .split_once("advanced:")
            .ok_or("Missing advanced school spell")?;
        if !initial.trim().starts_with("initial:")
            || [initial, advanced]
                .iter()
                .any(|s| s.matches("@uuid[compendium.pf2e.spells-srd.").count() != 1)
        {
            return Err("Ambiguous school spell roles".into());
        }
    }
    if rows.len() != 10 || end.is_some() != closed {
        return Err("Incomplete curriculum or school spells section".into());
    }
    Ok(rows)
}
pub(super) fn reviews() -> Result<BTreeMap<RecordKey, SourceRule>, String> {
    let declared: BTreeMap<String, serde_json::Value> =
        serde_json::from_str(DECLARATIONS).map_err(|e| e.to_string())?;
    // Resolve shared entry facts before the strict typed decode. A tier can
    // contribute its own timing and learning supplier, never a second track.
    let mut entries = BTreeMap::new();
    for (key, row) in &declared {
        let path = &row["path"];
        if path["phase"] == "entry" && path["entry"] == key.as_str() {
            entries.insert(key.clone(), path.clone());
        }
    }
    let mut rows = BTreeMap::new();
    for (key, mut row) in declared {
        if let Some(path) = row.get_mut("path") {
            let entry = path["entry"]
                .as_str()
                .and_then(|id| entries.get(id))
                .ok_or_else(|| format!("Missing archetype entry for {key}"))?;
            if path["phase"] != "entry" {
                for field in ["track", "traditions", "selector", "cold"] {
                    if path.get(field).is_some() {
                        return Err(format!("Redundant archetype {field} on {key}"));
                    }
                    if let Some(value) = entry.get(field) {
                        path[field] = value.clone();
                    }
                }
            } else if path["entry"] != key {
                return Err(format!("Mismatched archetype entry on {key}"));
            }
        }
        let mut rule =
            serde_json::from_value::<SourceRule>(row).map_err(|e| format!("{key}: {e}"))?;
        rule.bind_declaration()
            .map_err(|reason| format!("{key}: {reason}"))?;
        rows.insert(RecordKey::parse(&key).map_err(|e| e.to_string())?, rule);
    }
    for (key, class, hash, lists) in class_sources::casting_sources() {
        let mut name = class.to_owned();
        name[..1].make_ascii_uppercase();
        let (tradition, selector) = match lists {
            SpellLists::Fixed(t) => (Some(t.into()), None),
            SpellLists::Choice(source) => (None, Some(source)),
        };
        let mut row = SourceRule {
            kind: Kind::Casting,
            source_hash: hash.into(),
            class_name: Some(name),
            selector,
            tradition,
            mode: class_sources::casting_mode(class),
            ..Default::default()
        };
        if class == "necromancer" {
            row.role = Some(Member::Study(StudyGrant::Dirge));
        }
        if rows
            .insert(RecordKey::parse(key).map_err(|e| format!("{e:?}"))?, row)
            .is_some()
        {
            return Err(format!("Duplicate casting feature {key}"));
        }
    }
    Ok(rows)
}

impl Supplement {
    fn valid_for(&self, row: &SourceRule) -> bool {
        use CastingMode::{Prepared, Repertoire};
        use atlas_domain::PreparedSource;
        let terms = self.terms(row.origin());
        if !valid_amount(self.operation)
            || self.member.is_some_and(|n| {
                n.get() > row.resolved.spells.len()
                    || self.enhancement.is_none()
                        && !matches!(self.operation, Op::ReplacePrepared { .. })
            })
            || self.mode.is_some() && (row.alternatives || row.mode.is_some())
            || self.text.trim().is_empty()
        {
            return false;
        }
        use Trigger as T;
        let cadence = match (terms.trigger, self.mode, self.operation) {
            (
                T::AbsorbSpell | T::ConcentrateAction,
                Some(Prepared),
                Op::Substitution {
                    pool: Pool::Prepared,
                    ..
                },
            )
            | (T::AbsorbSpell, Some(Repertoire), Op::Casting { .. } | Op::ExtendCasting { .. })
            | (
                T::ConcentrateAction,
                Some(Repertoire),
                Op::Swap {
                    pool: Pool::Known, ..
                },
            )
            | (T::Substitution { .. }, Some(Prepared), Op::ReplacePrepared { .. })
            | (T::Acquisition, Some(Prepared), Op::Preparation { .. })
            | (
                T::Acquisition,
                Some(Repertoire),
                Op::LearnPermission { .. } | Op::ChooseRepertoire { .. },
            ) => true,
            (T::AbsorbSpell | T::ConcentrateAction, ..) | (_, Some(_), _) => false,
            (trigger, None, Op::StartPool { .. } | Op::StartWithRefocus { .. }) => {
                trigger == T::FirstFocus
            }
            (trigger, None, Op::IncreasePool { .. }) => trigger == T::Acquisition,
            (
                trigger,
                None,
                Op::RefillPool { .. }
                | Op::RecoverPoints { .. }
                | Op::Refocus
                | Op::PermitRecovery
                | Op::TemporaryPoints { .. },
            ) => trigger == T::Recovery,
            _ => true,
        };
        if !cadence {
            return false;
        }
        match self.operation {
            Op::StartPool { count, maximum } | Op::IncreasePool { count, maximum } => {
                maximum == 3 && count <= maximum
            }
            Op::StartWithRefocus { count } | Op::RecoverPoints { count, .. } => count <= 3,
            Op::ReplacePrepared { source } => {
                self.mode == Some(Prepared)
                    && self.trigger.is_none()
                    && terms.duration == SpellDuration::UntilPreparation
                    && match source {
                        PreparedSource::KnownSpell => {
                            self.member.is_some() && row.role == Some(Member::SignatureIfKnown)
                        }
                        PreparedSource::WitchSlot { .. } => {
                            self.member.is_some()
                                && row.role == Some(Member::Study(StudyGrant::FamiliarOffList))
                        }
                        PreparedSource::WitchSummon => {
                            self.member.is_none() && row.resolved.spells.is_empty()
                        }
                    }
            }
            Op::OfferFromOtherLists {
                first_rank,
                middle_minimum,
                middle_maximum,
                ..
            } => {
                terms.recipient == SpellRecipient::Follower
                    && first_rank > 0
                    && first_rank < middle_minimum
                    && middle_minimum <= middle_maximum
                    && middle_maximum <= 10
            }
            _ => true,
        }
    }
}

// Only some operations can change an existing benefit or be optional.
// Reject a declaration that would silently turn a pick into a grant.
fn valid_amount(operation: Op) -> bool {
    use Amount::*;
    use Op::*;
    let (amount, allowed) = match operation {
        CastChoice { amount, .. } | CastListed { amount, .. } | ChooseRepertoire { amount, .. } => {
            (amount, matches!(amount, Choose { .. }))
        }
        ChangePreparation { amount, .. } => {
            (amount, matches!(amount, Replace { .. } | Within { .. }))
        }
        Heighten { amount, .. } => (
            amount,
            matches!(amount, Add { .. } | Permission | Replace { .. }),
        ),
        List { amount, .. } => (amount, matches!(amount, Choose { .. } | Permission)),
        Preparation { amount, .. } => (
            amount,
            matches!(amount, Add { .. } | Permission | Total { .. }),
        ),
        PrimaryApparitions { amount } => (amount, matches!(amount, Choose { .. } | Within { .. })),
        PriorFocus { amount } => (amount, matches!(amount, Choose { .. } | Add { .. })),
        Recall { amount, .. } => (
            amount,
            matches!(
                amount,
                Add { .. } | Exchange { .. } | Permission | Refill | Replace { .. }
            ),
        ),
        Repertoire { amount, .. } => (
            amount,
            matches!(amount, Add { .. } | Permission | Within { .. }),
        ),
        Signature { amount, .. } => (
            amount,
            matches!(
                amount,
                Add { .. } | Permission | Choose { .. } | Replace { .. } | Within { .. }
            ),
        ),
        Substitution { amount, .. } => (
            amount,
            matches!(
                amount,
                Permission | Choose { .. } | Replace { .. } | Within { .. }
            ),
        ),
        Swap { amount, .. } => (amount, matches!(amount, Permission | Replace { .. })),
        _ => return true,
    };
    allowed && !matches!(amount, Choose { minimum, maximum, .. } if minimum>maximum)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curriculum_needs_ordered_headings_and_both_named_roles() {
        let source = [
            "Curriculum",
            "Cantrips:",
            "@UUID[Compendium.pf2e.spells-srd.Item.A]",
            "1st:",
            "@UUID[Compendium.pf2e.spells-srd.Item.B]",
            "2nd:",
            "3rd:",
            "4th:",
            "5th:",
            "6th:",
            "7th:",
            "8th:",
            "9th:",
            "School Spells",
            "initial: @UUID[Compendium.pf2e.spells-srd.Item.C]",
            "advanced: @UUID[Compendium.pf2e.spells-srd.Item.D]",
        ];
        assert_eq!(
            curriculum_rows(source.into_iter(), Kind::School).unwrap(),
            [1, 1, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        for (index, replacement) in [
            (0, "Other"),
            (3, "2nd:"),
            (5, "1st:"),
            (13, "Other"),
            (14, source[15]),
        ] {
            let mut changed = source;
            changed[index] = replacement;
            assert!(curriculum_rows(changed.into_iter(), Kind::School).is_err());
        }
        assert!(curriculum_rows(std::iter::once(source[2]).chain(source), Kind::School).is_err());
    }

    #[test]
    fn reviewed_positions_keep_role_order_and_repeated_mentions() {
        let a = RecordKey::parse("spells-srd:0000000000000001").unwrap();
        let b = RecordKey::parse("spells-srd:0000000000000002").unwrap();
        let links = [a.clone(), b.clone(), a.clone()];
        let mut row = SourceRule {
            kind: Kind::Benefit,
            positions: vec![2, 1],
            ..Default::default()
        };
        row.resolve(&links).unwrap();
        assert_eq!(row.resolved.spells, [b, a]);
        assert_eq!(row.resolved.mentions, [1, 2]);
        assert!(row.resolve(&links).is_err());
        for missing in [0, 4] {
            let mut bad = SourceRule {
                positions: vec![missing],
                ..Default::default()
            };
            assert!(bad.resolve(&links).is_err());
        }
    }
    #[test]
    fn conflicting_declarations_fail_before_class_or_member_inheritance() {
        for fields in [
            serde_json::json!({"role":"creed","roles":["battle_font"]}),
            serde_json::json!({"cast_rank":2,"ranks":[1]}),
            serde_json::json!({"kind":"muse","tradition":"divine"}),
            serde_json::json!({"kind":"school","mode":"repertoire"}),
        ] {
            let mut row = fields;
            row["source_hash"] = "test".into();
            let mut terms = serde_json::from_value::<SourceRule>(row).unwrap();
            assert!(terms.bind_declaration().is_err());
        }
    }

    #[test]
    fn incomplete_or_incompatible_contributions_cannot_be_published() {
        let row = SourceRule::default();
        let parse = |operation| {
            serde_json::from_value::<Supplement>(
                serde_json::json!({"operation":operation,"text":"Test benefit"}),
            )
        };
        let mut pick = serde_json::json!({"kind":"choose_innate","pool":"common","learned_rank":{"kind":"cantrip"},"cast_rank":{"kind":"half_level_up"},"filter":{"kind":"ordinary"},"uses":{"kind":"at_will"}});
        assert!(parse(pick.clone()).is_err());
        pick["count"] = 0.into();
        assert!(parse(pick.clone()).is_err());
        assert!(parse(serde_json::json!({"kind":"split_summoning_slot","output":0})).is_err());
        assert!(
            parse(serde_json::json!({"kind":"blend_slots","input":0,"maximum_increase":2}))
                .is_err()
        );
        pick["count"] = 1.into();
        pick["learned_rank"] = serde_json::json!({"kind":"exact","rank":11});
        assert!(parse(pick.clone()).is_err());
        pick["learned_rank"] = serde_json::json!({"kind":"cantrip"});
        pick["uses"] = serde_json::json!({"kind":"per_week","count":0});
        assert!(parse(pick.clone()).is_err());
        pick["uses"]["count"] = 1.into();
        assert!(parse(pick).unwrap().valid_for(&row));
        assert!(parse(serde_json::json!({"kind":"start_pool","count":1,"maximum":3,"amount":{"kind":"exchange","input":1,"output":1}})).is_err());
        // A rank-1 replacement schedule has no lower rank yet.
        let first = Op::ReplaceSlots {
            count: 1,
            slot_rank: Rank::Exact { rank: 1 },
            next_lower: 0,
        };
        assert_eq!(
            serde_json::from_value::<Op>(serde_json::to_value(first).unwrap()).unwrap(),
            first
        );
        let mut recovery =
            parse(serde_json::json!({"kind":"refill_pool","method":"refocus"})).unwrap();
        assert!(!recovery.valid_for(&row));
        recovery.trigger = Some(Trigger::Recovery);
        assert!(recovery.valid_for(&row));
        recovery.mode = Some(CastingMode::Prepared);
        assert!(!recovery.valid_for(&row));
        let mut exchange = review(&RecordKey::parse("boons-and-curses:8ZNtiMxoJIP1DJ9Q").unwrap())
            .unwrap()
            .effects[0]
            .clone();
        assert!(exchange.valid_for(&row));
        exchange.mode = Some(CastingMode::Repertoire);
        assert!(!exchange.valid_for(&row));
        exchange.operation = Op::Casting {
            pool: Pool::ChosenSource,
            cast_rank: Rank::Unspecified,
            limit: atlas_domain::CastingTerms::SingleUse,
        };
        assert!(!exchange.valid_for(&row));
    }
}
