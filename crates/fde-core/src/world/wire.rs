//! Serialized ingress for [`World`].
//!
//! Loading is the only path that rebuilds a World from untrusted bytes, so it
//! keeps field presence (absent versus explicit `null`) for every store whose
//! legacy default depends on it, bootstraps stores introduced by later schema
//! versions, migrates legacy history, rebuilds derived indexes and finally runs
//! the full [`World::validate`] boundary.

use std::collections::{BTreeMap, BTreeSet};

use fde_types::{PersonId, Tick};
use serde::{Deserialize, Deserializer, de::Error as _};

use super::{
    ActionBinding, ActorBinding, CapabilityObservation, ConflictReceipt, LifecycleJournalEntry,
    LifecyclePolicy, NativeConfirmationReceipt, OperationReceipt, OperationalConfig, PendingAction,
    RulesSnapshot, SettlementReceipt, SplitReceipt, World, capacity::CapacityStore, cases,
    contracts::ContractStore, departure, destination, finance::FinanceStore, groups, issuer,
    knowledge, legal::StatusStore, logistics::LogisticsStore, movement::MovementStore, obligations,
    offers, production, rules, services, social,
};
use crate::{
    assets::AssetRegistry,
    economy::Economy,
    institutions::Institutions,
    justice::Justice,
    people::{ActionTemplateConfig, DecisionConfig, Individual},
};

/// Deserialize a present field as `Some`, so an explicit `null` is refused
/// instead of collapsing into the legacy default reserved for an absent field.
pub(super) fn explicit<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
struct WorldWire {
    schema_version: u32,
    tick: Tick,
    people: BTreeMap<PersonId, Individual>,
    economy: Economy,
    institutions: Institutions,
    justice: Justice,
    assets: Option<AssetRegistry>,
    asset_bootstrap: Option<AssetRegistry>,
    actions: ActionTemplateConfig,
    decisions: DecisionConfig,
    rules_revision: u64,
    actors: BTreeMap<PersonId, ActorBinding>,
    bindings: Vec<ActionBinding>,
    pending: BTreeMap<PersonId, PendingAction>,
    receipts: Vec<SettlementReceipt>,
    next_transaction: u64,
    status: StatusStore,
    cases: cases::PrivateWorldCaseState,
    movement: MovementStore,
    lifecycle_policy: LifecyclePolicy,
    lifecycle_journal: Vec<LifecycleWitnessWire>,
    #[serde(deserialize_with = "rules::deserialize_rules_history")]
    rules_history: Vec<GroupWitnessWire<RulesSnapshot>>,
    #[serde(default)]
    split_receipts: Vec<SplitReceipt>,
    #[serde(default)]
    native_confirmations: Vec<NativeConfirmationReceipt>,
    #[serde(default)]
    operations: OperationalConfig,
    #[serde(default)]
    operation_receipts: Vec<OperationReceipt>,
    #[serde(default)]
    capability_observations: Vec<CapabilityObservation>,
    #[serde(default)]
    conflict_receipts: Vec<ConflictReceipt>,
    #[serde(default, deserialize_with = "explicit")]
    logistics: Option<LogisticsStore>,
    #[serde(default, deserialize_with = "explicit")]
    contract_journal: Option<ContractStore>,
    #[serde(default, deserialize_with = "explicit")]
    finance: Option<FinanceStore>,
    #[serde(default, deserialize_with = "explicit")]
    capacity_journal: Option<CapacityStore>,
    #[serde(default, deserialize_with = "explicit")]
    production_journal: Option<production::ProductionStore>,
    #[serde(default, deserialize_with = "explicit")]
    offer_journal: Option<offers::OfferStore>,
    #[serde(default, deserialize_with = "explicit")]
    departure_journal: Option<departure::DepartureStore>,
    #[serde(default, deserialize_with = "explicit")]
    social_journal: Option<social::SocialStore>,
    #[serde(default, deserialize_with = "explicit")]
    service_store: Option<services::ServiceStore>,
    #[serde(default, deserialize_with = "explicit")]
    knowledge: Option<knowledge::KnowledgeStore>,
    #[serde(default, deserialize_with = "explicit")]
    destination_decisions: Option<destination::DestinationStore>,
    #[serde(default, deserialize_with = "explicit")]
    obligation_journal: Option<obligations::ObligationStore>,
    #[serde(default, deserialize_with = "explicit")]
    issuer_journal: Option<issuer::IssuerStore>,
    #[serde(default, deserialize_with = "explicit")]
    join_journal: Option<super::joining::JoinStore>,
    #[serde(default, deserialize_with = "explicit")]
    appointment_journal: Option<super::appointment::AppointStore>,
    #[serde(default, deserialize_with = "explicit")]
    deposition_journal: Option<super::deposition::DeposeStore>,
    #[serde(default, deserialize_with = "explicit")]
    founding_journal: Option<super::founding::FoundStore>,
    #[serde(default, deserialize_with = "explicit")]
    bridge_journal: Option<super::bridge::BridgeStore>,
    #[serde(default, deserialize_with = "explicit")]
    household_store: Option<super::households::HouseholdStore>,
    #[serde(default, deserialize_with = "explicit")]
    robbery_journal: Option<super::robbery::RobberyStore>,
    #[serde(default, deserialize_with = "explicit")]
    assault_journal: Option<super::assault::AssaultStore>,
    #[serde(default, deserialize_with = "explicit")]
    checkpoint: Option<super::HistoryCheckpoint>,
}

/// Preserve field presence only at ingress so legacy defaults cannot erase
/// witnesses required by newer World-authored group receipts.
#[derive(Deserialize)]
pub(super) struct GroupWitnessWire<T> {
    #[serde(default, deserialize_with = "explicit")]
    pub(super) existing_internal_group_ids: Option<BTreeSet<u64>>,
    #[serde(flatten)]
    pub(super) state: T,
}

/// Capacity defaults are legacy only when both fields were absent, never when
/// an explicit null erased a recorded witness. Keep this typed: decoding an
/// entire World through `Value` loses numeric map-key handling in other stores.
#[derive(Deserialize)]
struct LifecycleWitnessWire {
    #[serde(default, deserialize_with = "explicit")]
    moved_capacity: Option<u64>,
    #[serde(default, deserialize_with = "explicit")]
    successor_capacity_before: Option<u64>,
    #[serde(flatten)]
    group: GroupWitnessWire<LifecycleJournalEntry>,
}

/// A store introduced at schema `since` must be present from that version on;
/// older saves bootstrap it from the state they already carry.
fn store_since<T, E: serde::de::Error>(
    store: Option<T>,
    schema_version: u32,
    since: u32,
    missing: &'static str,
    bootstrap: impl FnOnce() -> T,
) -> Result<T, E> {
    match store {
        Some(store) => Ok(store),
        None if schema_version >= since => Err(E::custom(missing)),
        None => Ok(bootstrap()),
    }
}

/// Group receipts written by the World require explicit phase witnesses on
/// every lifecycle and rules record; legacy records without group receipts
/// default their witness to the bootstrap group set.
fn resolve_group_witnesses<E: serde::de::Error>(
    wire: &mut WorldWire,
) -> Result<(Vec<LifecycleJournalEntry>, Vec<RulesSnapshot>), E> {
    groups::normalize_legacy_markers(&mut wire.institutions.history, &wire.split_receipts);
    for group in wire.institutions.internal_groups.values_mut() {
        groups::normalize_legacy_markers(&mut group.history, &wire.split_receipts);
    }
    let has_group_receipts = wire
        .institutions
        .history
        .iter()
        .chain(
            wire.institutions
                .internal_groups
                .values()
                .flat_map(|group| &group.history),
        )
        .any(|entry| entry.starts_with("world_internal_group_created:"));
    if has_group_receipts
        && (wire
            .lifecycle_journal
            .iter()
            .any(|entry| entry.group.existing_internal_group_ids.is_none())
            || wire
                .rules_history
                .iter()
                .any(|entry| entry.existing_internal_group_ids.is_none()))
    {
        return Err(E::custom(
            "World group receipts require explicit phase witnesses",
        ));
    }
    let bootstrap_groups: BTreeSet<_> = wire.institutions.internal_groups.keys().copied().collect();
    wire.status
        .prepare_group_witnesses(&bootstrap_groups, has_group_receipts)
        .map_err(E::custom)?;
    let lifecycle_journal = std::mem::take(&mut wire.lifecycle_journal)
        .into_iter()
        .map(|mut entry| {
            if entry.moved_capacity.is_some() && entry.successor_capacity_before.is_none() {
                return Err(E::custom(
                    "explicit moved capacity requires a successor capacity witness",
                ));
            }
            entry.group.state.moved_capacity = entry.moved_capacity.unwrap_or(0);
            entry.group.state.successor_capacity_before = entry.successor_capacity_before;
            entry.group.state.existing_internal_group_ids = entry
                .group
                .existing_internal_group_ids
                .unwrap_or_else(|| bootstrap_groups.clone());
            Ok(entry.group.state)
        })
        .collect::<Result<Vec<_>, E>>()?;
    let rules_history = std::mem::take(&mut wire.rules_history)
        .into_iter()
        .map(|mut entry| {
            entry.state.existing_internal_group_ids = entry
                .existing_internal_group_ids
                .unwrap_or_else(|| bootstrap_groups.clone());
            entry.state
        })
        .collect();
    Ok((lifecycle_journal, rules_history))
}

impl<'de> Deserialize<'de> for World {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut wire = WorldWire::deserialize(deserializer)?;
        let (lifecycle_journal, rules_history) = resolve_group_witnesses(&mut wire)?;
        let schema_version = wire.schema_version;
        let has_assets = wire.assets.is_some();
        let has_asset_bootstrap = wire.asset_bootstrap.is_some();
        let assets = wire.assets.unwrap_or_default();
        let asset_bootstrap = wire.asset_bootstrap.unwrap_or_default();
        let (economy, tick, revision) = (&wire.economy, wire.tick, wire.rules_revision);
        let logistics = store_since(
            wire.logistics,
            schema_version,
            4,
            "schema 4 requires logistics bootstrap and receipts",
            || LogisticsStore::bootstrap(economy, tick, revision),
        )?;
        let contract_journal = store_since(
            wire.contract_journal,
            schema_version,
            5,
            "schema 5 requires the contract journal",
            || ContractStore::bootstrap(economy, tick, revision),
        )?;
        let mut finance = store_since(
            wire.finance,
            schema_version,
            6,
            "schema 6 requires the finance journal",
            FinanceStore::default,
        )?;
        finance
            .prepare_budgets(schema_version)
            .map_err(D::Error::custom)?;
        let capacity_journal = store_since(
            wire.capacity_journal,
            schema_version,
            8,
            "schema 8 requires the capacity journal",
            || CapacityStore::bootstrap(economy),
        )?;
        let production_journal = store_since(
            wire.production_journal,
            schema_version,
            9,
            "schema 9 requires the production journal",
            || production::ProductionStore::bootstrap(economy, tick, revision),
        )?;
        let offer_journal = store_since(
            wire.offer_journal,
            schema_version,
            10,
            "schema 10 requires the offer journal",
            || offers::OfferStore::bootstrap(economy, tick, revision),
        )?;
        let departure_journal = store_since(
            wire.departure_journal,
            schema_version,
            11,
            "schema 11 requires the departure journal",
            || {
                departure::DepartureStore::bootstrap(
                    &wire.people,
                    &mut wire.institutions,
                    lifecycle_journal.len(),
                    wire.split_receipts.len(),
                    &wire.operation_receipts,
                    wire.cases.association_keys(),
                    tick,
                )
            },
        )?;
        let social_journal = store_since(
            wire.social_journal,
            schema_version,
            12,
            "schema 12 requires the social journal",
            || social::SocialStore::bootstrap(&wire.people, tick, wire.split_receipts.len()),
        )?;
        let mut world = World {
            schema_version,
            tick: wire.tick,
            people: wire.people,
            economy: wire.economy,
            institutions: wire.institutions,
            justice: wire.justice,
            assets,
            asset_bootstrap,
            actions: wire.actions,
            decisions: wire.decisions,
            rules_revision: wire.rules_revision,
            actors: wire.actors,
            bindings: wire.bindings,
            pending: wire.pending,
            receipts: wire.receipts,
            last_action_settlement: BTreeMap::new(),
            service_history_validated: false,
            next_transaction: wire.next_transaction,
            status: wire.status,
            cases: wire.cases,
            movement: wire.movement,
            lifecycle_policy: wire.lifecycle_policy,
            lifecycle_journal,
            rules_history,
            split_receipts: wire.split_receipts,
            native_confirmations: wire.native_confirmations,
            operations: wire.operations,
            operation_receipts: wire.operation_receipts,
            capability_observations: wire.capability_observations,
            conflict_receipts: wire.conflict_receipts,
            logistics,
            contract_journal,
            finance,
            capacity_journal,
            production_journal,
            offer_journal,
            departure_journal,
            social_journal,
            service_store: wire.service_store.unwrap_or_default(),
            knowledge: wire.knowledge.unwrap_or_default(),
            destination_decisions: wire.destination_decisions.unwrap_or_default(),
            obligation_journal: wire.obligation_journal.unwrap_or_default(),
            issuer_journal: wire.issuer_journal.unwrap_or_default(),
            join_journal: wire.join_journal.unwrap_or_default(),
            appointment_journal: wire.appointment_journal.unwrap_or_default(),
            deposition_journal: wire.deposition_journal.unwrap_or_default(),
            founding_journal: wire.founding_journal.unwrap_or_default(),
            bridge_journal: wire.bridge_journal.unwrap_or_default(),
            household_store: wire.household_store.unwrap_or_default(),
            robbery_journal: wire.robbery_journal.unwrap_or_default(),
            assault_journal: wire.assault_journal.unwrap_or_default(),
            checkpoint: wire.checkpoint,
        };
        world.migrate_legacy_schema(has_assets && has_asset_bootstrap)?;
        world.rebuild_settlement_index();
        crate::cost::record_index_rebuild();
        world.validate().map_err(D::Error::custom)?;
        world.service_history_validated = true;
        Ok(world)
    }
}

impl World {
    /// Migrate schema 1 legal history and refuse schema 1-2 asset data that
    /// predates the registry; schema 3 and later must carry both registries.
    fn migrate_legacy_schema<E: serde::de::Error>(
        &mut self,
        has_asset_registries: bool,
    ) -> Result<(), E> {
        let schema_version = self.schema_version;
        if schema_version == 1 {
            self.migrate_legacy_legal_history().map_err(E::custom)?;
        }
        if schema_version == 1 || schema_version == 2 {
            if !self.assets.is_empty_registry()
                || !self.asset_bootstrap.is_empty_registry()
                || self.institutions.organizations.values().any(|org| {
                    !org.assets.is_empty()
                        || !org.contracts.is_empty()
                        || org.history.iter().any(|event| {
                            event.starts_with("asset_transferred:")
                                || event.starts_with("contract_transferred:")
                        })
                })
            {
                return Err(E::custom(
                    "legacy World contains asset data that cannot be migrated unambiguously",
                ));
            }
            self.assets = AssetRegistry::new();
            self.asset_bootstrap = AssetRegistry::new();
        } else if schema_version >= 3 && !has_asset_registries {
            return Err(E::custom(
                "schema 3 and later require asset registry and bootstrap witness",
            ));
        }
        if matches!(schema_version, 1..=11) {
            self.schema_version = Self::SCHEMA_VERSION;
        }
        Ok(())
    }

    /// The admission index is derived from settlement receipts and never
    /// serialized.
    fn rebuild_settlement_index(&mut self) {
        if let Some(record) = &self.checkpoint {
            self.last_action_settlement = record.actions.last_settlement.clone();
        }
        for receipt in &self.receipts {
            self.last_action_settlement
                .entry(receipt.intent.actor)
                .and_modify(|tick| *tick = (*tick).max(receipt.settled_at))
                .or_insert(receipt.settled_at);
        }
    }
}
