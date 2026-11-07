//! Non-canonical cache of derived local maps (gap round after data wave 3).
//!
//! [`LocalMap::generate`] is a pure function of the validated laboratory world,
//! the map seed and the region id, so remembering one region's grid never
//! changes an answer: a cache hit is identical to a regeneration. The cache is
//! server state like the metric and position rings, never canonical state, the
//! state hash, an event, a snapshot or a replay document.
//!
//! The generator is passed in at each lookup instead of being stored, so a test
//! can inject one that counts calls, and the backend can derive from whatever
//! laboratory world is current. The cache is cleared wherever the rings are
//! cleared (reset, import, `with_lab_world`), because those replace the geometry
//! every entry was derived from.

use std::collections::BTreeMap;
use std::sync::Arc;

use fde_environment::local_map::{LocalMap, LocalMapError, LocationId};

#[derive(Clone, Debug, Default)]
pub(crate) struct LocalMapCache {
    maps: BTreeMap<u64, Arc<LocalMap>>,
}

impl LocalMapCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Drop every derived grid. The next read of a region generates it again.
    pub(crate) fn clear(&mut self) {
        self.maps.clear();
    }

    /// One region's grid, generated on first use and reused afterwards. A
    /// failed derivation is not remembered.
    pub(crate) fn get(
        &mut self,
        region: u64,
        generate: impl FnOnce(LocationId) -> Result<LocalMap, LocalMapError>,
    ) -> Result<Arc<LocalMap>, LocalMapError> {
        if let Some(local) = self.maps.get(&region) {
            return Ok(Arc::clone(local));
        }
        let local = Arc::new(generate(LocationId(region))?);
        self.maps.insert(region, Arc::clone(&local));
        Ok(local)
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.maps.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use fde_environment::laboratory::LabWorld;

    fn world() -> LabWorld {
        LabWorld::generate(42011, 6).unwrap()
    }

    #[test]
    fn repeated_reads_of_one_region_generate_once() {
        let world = world();
        let mut cache = LocalMapCache::new();
        let calls = Cell::new(0_u64);
        let generate = |region: LocationId| {
            calls.set(calls.get() + 1);
            LocalMap::generate(&world, region)
        };

        let first = cache.get(1, generate).unwrap();
        let second = cache.get(1, generate).unwrap();
        assert_eq!(calls.get(), 1, "one region is generated once");
        assert!(Arc::ptr_eq(&first, &second), "both reads share the entry");

        cache.get(2, generate).unwrap();
        assert_eq!(calls.get(), 2, "another region is its own entry");
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn a_cached_map_equals_a_freshly_generated_one() {
        let world = world();
        let mut cache = LocalMapCache::new();
        let cached = cache
            .get(1, |region| LocalMap::generate(&world, region))
            .unwrap();
        let fresh = LocalMap::generate(&world, LocationId(1)).unwrap();
        assert_eq!(*cached, fresh);
        cached.validate(&world).unwrap();
    }

    #[test]
    fn clearing_on_reset_and_import_forces_a_regeneration() {
        let world = world();
        let mut cache = LocalMapCache::new();
        let calls = Cell::new(0_u64);
        let generate = |region: LocationId| {
            calls.set(calls.get() + 1);
            LocalMap::generate(&world, region)
        };

        cache.get(1, generate).unwrap();
        cache.clear();
        cache.get(1, generate).unwrap();
        assert_eq!(calls.get(), 2, "reset clears the cache");
        cache.clear();
        cache.get(1, generate).unwrap();
        assert_eq!(calls.get(), 3, "import clears the cache");
    }

    #[test]
    fn a_failed_generation_is_not_cached() {
        let mut cache = LocalMapCache::new();
        let calls = Cell::new(0_u64);
        let generate = |_: LocationId| {
            calls.set(calls.get() + 1);
            Err(LocalMapError::InvalidRegion)
        };
        assert_eq!(
            cache.get(9, generate).unwrap_err(),
            LocalMapError::InvalidRegion
        );
        assert_eq!(
            cache.get(9, generate).unwrap_err(),
            LocalMapError::InvalidRegion
        );
        assert_eq!(calls.get(), 2, "a failure never leaves an entry");
        assert_eq!(cache.len(), 0);
    }
}
