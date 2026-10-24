use std::collections::BTreeSet;

use super::{World, WorldError};
impl World {
    pub(super) fn validate_asset_registry(&self) -> Result<(), WorldError> {
        let known: BTreeSet<_> = self.institutions.organizations.keys().copied().collect();
        self.assets
            .validate(&known, &self.economy)
            .map_err(|_| WorldError::InvalidBinding)?;
        if self
            .assets
            .assets()
            .values()
            .flat_map(|asset| asset.history())
            .any(|record| record.tick > self.tick)
        {
            return Err(WorldError::InvalidBinding);
        }

        let mut historical_economy = self.economy.clone();
        let mut later_splits = self.applied_splits();
        for entry in self.lifecycle_journal.iter().rev() {
            // Splits that followed this entry re-owned accounts without a
            // journal row; undo them before undoing the entry itself.
            while let Some(split) = later_splits
                .last()
                .filter(|split| split.lifecycle_sequence >= entry.sequence)
            {
                unwind_split_owners(&mut historical_economy, split)?;
                later_splits.pop();
            }
            for (account_id, old_owner) in &entry.old_owners {
                let account = historical_economy
                    .accounts
                    .get_mut(account_id)
                    .ok_or(WorldError::InvalidBinding)?;
                if account.owner != entry.new_owner {
                    return Err(WorldError::InvalidBinding);
                }
                account.owner = *old_owner;
            }
        }

        // Splits positioned before the first journal entry.
        for split in later_splits.drain(..).rev() {
            unwind_split_owners(&mut historical_economy, split)?;
        }
        let mut replay = self.asset_bootstrap.clone();
        replay
            .validate(&known, &historical_economy)
            .map_err(|_| WorldError::InvalidBinding)?;
        let mut replay_economy = historical_economy;
        let mut earlier_splits = self.applied_splits().into_iter().peekable();
        for entry in &self.lifecycle_journal {
            while let Some(split) =
                earlier_splits.next_if(|split| split.lifecycle_sequence < entry.sequence)
            {
                apply_split(&mut replay, &mut replay_economy, split, &known)?;
            }
            let ids: Vec<_> = replay
                .assets()
                .values()
                .filter(|asset| asset.owner() == entry.source)
                .map(|asset| asset.id().clone())
                .collect();
            let asset_labels: Vec<_> = replay
                .asset_labels()
                .iter()
                .filter(|binding| binding.organization() == entry.source)
                .cloned()
                .collect();
            let contract_labels: Vec<_> = replay
                .contract_labels()
                .iter()
                .filter(|binding| binding.organization() == entry.source)
                .cloned()
                .collect();
            if ids != entry.transferred_asset_ids
                || asset_labels != entry.transferred_asset_labels
                || contract_labels != entry.transferred_contract_labels
            {
                return Err(WorldError::InvalidBinding);
            }
            let before = replay_economy.clone();
            for (account_id, old_owner) in &entry.old_owners {
                let account = replay_economy
                    .accounts
                    .get_mut(account_id)
                    .ok_or(WorldError::InvalidBinding)?;
                if account.owner != *old_owner {
                    return Err(WorldError::InvalidBinding);
                }
                account.owner = entry.new_owner;
            }
            let after = replay_economy.clone();
            let cause = match entry.operation {
                super::LifecycleOperation::Merge => "world_merge",
                super::LifecycleOperation::Dissolve => "world_dissolve",
            };
            replay
                .remap_organization(
                    entry.source,
                    entry.successor,
                    entry.tick,
                    cause,
                    entry.ledger_boundary,
                    &before,
                    &after,
                    &known,
                )
                .map_err(|_| WorldError::InvalidBinding)?;
        }
        for split in earlier_splits {
            apply_split(&mut replay, &mut replay_economy, split, &known)?;
        }
        if replay != self.assets {
            return Err(WorldError::InvalidBinding);
        }

        for organization in self.institutions.organizations.values() {
            let mut asset_labels: Vec<_> = self
                .assets
                .asset_labels()
                .iter()
                .filter(|binding| binding.organization() == organization.id)
                .map(|binding| binding.label().to_owned())
                .collect();
            let mut contract_labels: Vec<_> = self
                .assets
                .contract_labels()
                .iter()
                .filter(|binding| binding.organization() == organization.id)
                .map(|binding| binding.label().to_owned())
                .collect();
            asset_labels.sort();
            contract_labels.sort();
            let mut declared_assets = organization.assets.clone();
            let mut declared_contracts = organization.contracts.clone();
            declared_assets.sort();
            declared_contracts.sort();
            if asset_labels != declared_assets || contract_labels != declared_contracts {
                return Err(WorldError::InvalidBinding);
            }
            if organization.dissolved
                && (self
                    .assets
                    .assets()
                    .values()
                    .any(|asset| asset.owner() == organization.id)
                    || self
                        .assets
                        .asset_labels()
                        .iter()
                        .any(|binding| binding.organization() == organization.id)
                    || self
                        .assets
                        .contract_labels()
                        .iter()
                        .any(|binding| binding.organization() == organization.id))
            {
                return Err(WorldError::InvalidBinding);
            }
        }
        for record in self
            .assets
            .assets()
            .values()
            .flat_map(|asset| asset.history())
        {
            if !known.contains(&record.owner) {
                return Err(WorldError::InvalidBinding);
            }
        }
        Ok(())
    }

    pub(super) fn capture_asset_transfer_evidence(
        &self,
        source: fde_types::OrganizationId,
    ) -> (
        Vec<crate::assets::AssetId>,
        Vec<crate::assets::AssetLabelBinding>,
        Vec<crate::assets::ContractLabelBinding>,
    ) {
        (
            self.assets
                .assets()
                .values()
                .filter(|asset| asset.owner() == source)
                .map(|asset| asset.id().clone())
                .collect(),
            self.assets
                .asset_labels()
                .iter()
                .filter(|binding| binding.organization() == source)
                .cloned()
                .collect(),
            self.assets
                .contract_labels()
                .iter()
                .filter(|binding| binding.organization() == source)
                .cloned()
                .collect(),
        )
    }
}

/// Restore the owners a split replaced (the split's target owned them after it).
fn unwind_split_owners(
    economy: &mut crate::economy::Economy,
    split: &super::SplitReceipt,
) -> Result<(), WorldError> {
    for (account_id, old_owner) in &split.old_owners {
        let account = economy
            .accounts
            .get_mut(account_id)
            .ok_or(WorldError::InvalidBinding)?;
        if account.owner != crate::economy::AccountOwner::Organization(split.request.target) {
            return Err(WorldError::InvalidBinding);
        }
        account.owner = *old_owner;
    }
    Ok(())
}

/// Re-apply a split (account owners, then asset and contract-label moves)
/// while replaying forward, cross-checking the receipt's derived label list.
fn apply_split(
    registry: &mut crate::assets::AssetRegistry,
    economy: &mut crate::economy::Economy,
    split: &super::SplitReceipt,
    known: &BTreeSet<fde_types::OrganizationId>,
) -> Result<(), WorldError> {
    let before = economy.clone();
    apply_split_owners(economy, split)?;
    let labels = registry
        .split_move(
            split.request.source,
            split.request.target,
            &split.moved_assets,
            &split.moved_contract_labels,
            split.request.tick,
            "world_split",
            split.ledger_boundary,
            &before,
            economy,
            known,
        )
        .map_err(|_| WorldError::InvalidBinding)?;
    if labels != split.moved_asset_labels {
        return Err(WorldError::InvalidBinding);
    }
    Ok(())
}

/// Re-apply a split's owner change while replaying forward.
fn apply_split_owners(
    economy: &mut crate::economy::Economy,
    split: &super::SplitReceipt,
) -> Result<(), WorldError> {
    for (account_id, old_owner) in &split.old_owners {
        let account = economy
            .accounts
            .get_mut(account_id)
            .ok_or(WorldError::InvalidBinding)?;
        if account.owner != *old_owner {
            return Err(WorldError::InvalidBinding);
        }
        account.owner = crate::economy::AccountOwner::Organization(split.request.target);
    }
    Ok(())
}
