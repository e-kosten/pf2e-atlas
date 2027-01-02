//! Runtime-owned release schema and authenticated upgrade baseline.
use atlas_storage::{BaselineProvenance, DataBackfill, Migration, MigrationHistory};

pub(crate) const RELEASE_HISTORY: MigrationHistory<'static> = MigrationHistory {
    migrations: &[
        BASELINE,
        Migration {
            version: 43,
            name: "workspace-settings-and-trait-memberships",
            sql: include_str!("workspace_settings.sql"),
            backfill: Some(DataBackfill {
                reconstruct_tables: false,
                id: "trait-membership-attestation/v1",
                apply: super::migrate_trait_membership_digests,
            }),
        },
        Migration {
            version: 44,
            name: "saved-list-archiving",
            sql: include_str!("../../atlas-local-state/src/release/saved_list_archiving.sql"),
            backfill: None,
        },
        Migration {
            version: 45,
            name: "encounter-initiative-entries",
            sql: include_str!("initiative_entries.sql"),
            backfill: Some(DataBackfill {
                reconstruct_tables: true,
                id: "encounter-initiative-entries/v1",
                apply: |_| Ok(()),
            }),
        },
        Migration {
            version: 46,
            name: "encounter-adjustments",
            sql: include_str!("../../atlas-local-state/src/release/encounter_adjustments.sql"),
            backfill: None,
        },
        Migration {
            version: 47,
            name: "shared-characters",
            sql: include_str!("../../atlas-local-state/src/release/characters.sql"),
            backfill: Some(DataBackfill {
                reconstruct_tables: true,
                id: "shared-characters/v1",
                apply: |_| Ok(()),
            }),
        },
        Migration {
            version: 48,
            name: "pathbuilder-character-sources",
            sql: include_str!("../../atlas-local-state/src/release/pathbuilder_sources.sql"),
            backfill: None,
        },
        Migration {
            version: 49,
            name: "encounter-record-addition-receipts",
            sql: include_str!("../../atlas-local-state/src/release/record_addition_receipts.sql"),
            backfill: Some(DataBackfill {
                reconstruct_tables: true,
                id: "encounter-record-addition-receipts/v1",
                apply: |_| Ok(()),
            }),
        },
        Migration {
            version: 50,
            name: "encounter-creation-receipts",
            sql: include_str!(
                "../../atlas-local-state/src/release/encounter_creation_receipts.sql"
            ),
            backfill: None,
        },
        Migration {
            version: 51,
            name: "encounter-archiving",
            sql: include_str!("../../atlas-local-state/src/release/encounter_archiving.sql"),
            backfill: None,
        },
        Migration {
            version: 52,
            name: "kind-specific-search-filters",
            sql: include_str!("../../atlas-index/src/kind_filter_projections.sql"),
            backfill: None,
        },
        Migration {
            version: 53,
            name: "record-progression",
            sql: include_str!("../../atlas-index/src/record_progression.sql"),
            backfill: None,
        },
        Migration {
            version: 54,
            name: "spell-search-filters",
            sql: include_str!("../../atlas-index/src/spell_filter_projections.sql"),
            backfill: None,
        },
        Migration {
            version: 55,
            name: "spell-cast-actions",
            sql: include_str!("../../atlas-index/src/spell_cast_actions.sql"),
            backfill: None,
        },
        Migration {
            version: 56,
            name: "progression-edges",
            sql: include_str!("../../atlas-index/src/progression_edges.sql"),
            backfill: None,
        },
        Migration {
            version: 57,
            name: "encounter-tags",
            sql: include_str!("../../atlas-local-state/src/release/encounter_tags.sql"),
            backfill: None,
        },
        Migration {
            version: 58,
            name: "progression-outcomes",
            sql: include_str!("../../atlas-index/src/progression_outcomes.sql"),
            backfill: None,
        },
        Migration {
            version: 59,
            name: "prepared-progression",
            sql: include_str!("../../atlas-index/src/prepared_progression.sql"),
            backfill: None,
        },
        Migration {
            version: 60,
            name: "progression-contributors",
            sql: include_str!("../../atlas-index/src/progression_contributors.sql"),
            backfill: None,
        },
        Migration {
            version: 61,
            name: "spell-benefits",
            sql: include_str!("../../atlas-index/src/spell_benefits.sql"),
            backfill: None,
        },
    ],
    baseline_provenance: Some(PROVENANCE),
};

const BASELINE: Migration = Migration {
    version: 42,
    name: "release-baseline",
    sql: concat!(
        include_str!("../../atlas-index/src/release_schema.sql"),
        include_str!("../../atlas-local-state/src/release/saved_lists.sql"),
        include_str!("../../atlas-local-state/src/release/parties.sql"),
        include_str!("../../atlas-local-state/src/release/encounters.sql"),
        include_str!("../../atlas-local-state/src/release/schema.sql"),
    ),
    backfill: None,
};

const PROVENANCE: BaselineProvenance = BaselineProvenance {
    // Schema 41 history at b17f8482d, from an executable-created workspace.
    ledger_sha256: "063c58315d7841c8dff56ed43ddc6a9465d92e1ff9924e59f250879d9815dd85",
    reconstruct_tables: true,
    bridge_id: "release-explicit-saved-owners/v1",
};
