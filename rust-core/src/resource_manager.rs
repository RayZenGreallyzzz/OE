//! In-memory OERF manager. Dependencies must already be loaded.
//! Immutable packets and explicit unload keep the loaded graph acyclic.
use crate::{
    budget::{Budget, BudgetExceeded, Reservation},
    identity::StableId,
    resource_format::{decode, FormatError, FormatLimits, ResourceKind, ResourceView},
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagerError {
    Format(FormatError),
    Duplicate(StableId),
    Missing(StableId),
    MissingDependency(StableId),
    InUse { id: StableId, dependents: usize },
    Capacity,
    Budget(BudgetExceeded),
    Allocation,
    Overflow,
}

struct Entry {
    bytes: Vec<u8>,
    dependents: usize,
    _reservation: Reservation,
}

/// Each loaded packet owns its byte reservation. Map overhead is not accounted.
/// No file I/O, asynchronous loading, automatic eviction or semantic decoding.
pub struct ResourceManager {
    entries: BTreeMap<StableId, Entry>,
    budget: Budget,
    limits: FormatLimits,
    capacity: usize,
    loaded_bytes: usize,
}

impl ResourceManager {
    pub fn new(capacity: usize, limits: FormatLimits, budget: Budget) -> Self {
        Self { entries: BTreeMap::new(), budget, limits, capacity, loaded_bytes: 0 }
    }
    pub fn len(&self) -> usize { self.entries.len() }
    pub fn is_empty(&self) -> bool { self.entries.is_empty() }
    pub fn capacity(&self) -> usize { self.capacity }
    pub fn loaded_bytes(&self) -> usize { self.loaded_bytes }
    pub fn contains(&self, id: StableId) -> bool { self.entries.contains_key(&id) }
    pub fn dependents(&self, id: StableId) -> Option<usize> {
        self.entries.get(&id).map(|e| e.dependents)
    }

    /// Validate before copying. All referenced IDs must already be loaded.
    /// Failure leaves catalog and budget unchanged.
    pub fn load(&mut self, bytes: &[u8]) -> Result<StableId, ManagerError> {
        let view = decode(bytes, self.limits).map_err(ManagerError::Format)?;
        let id = view.id();
        if self.contains(id) { return Err(ManagerError::Duplicate(id)); }
        if self.len() >= self.capacity { return Err(ManagerError::Capacity); }
        let new_total = self.loaded_bytes.checked_add(bytes.len()).ok_or(ManagerError::Overflow)?;
        for r in view.references() {
            let target = self.entries.get(&r).ok_or(ManagerError::MissingDependency(r))?;
            target.dependents.checked_add(1).ok_or(ManagerError::Overflow)?;
        }
        let reservation = self.budget.reserve(bytes.len()).map_err(ManagerError::Budget)?;
        let mut owned = Vec::new();
        owned.try_reserve_exact(bytes.len()).map_err(|_| ManagerError::Allocation)?;
        owned.extend_from_slice(bytes);
        // All fallible logical checks completed. Unique references guarantee
        // that each increment occurs only once.
        for r in view.references() {
            self.entries.get_mut(&r).expect("validated dependency").dependents += 1;
        }
        self.entries.insert(id, Entry { bytes: owned, dependents: 0, _reservation: reservation });
        self.loaded_bytes = new_total;
        Ok(id)
    }

    /// Borrow immutable validated data. Rust borrowing prevents unloading
    /// while this view is in use. Rechecks CRC; callers can use packet_bytes
    /// for raw export without a second decode.
    pub fn view(&self, id: StableId) -> Result<ResourceView<'_>, ManagerError> {
        let entry = self.entries.get(&id).ok_or(ManagerError::Missing(id))?;
        decode(&entry.bytes, self.limits).map_err(ManagerError::Format)
    }
    pub fn packet_bytes(&self, id: StableId) -> Option<&[u8]> {
        self.entries.get(&id).map(|e| e.bytes.as_slice())
    }
    pub fn ids(&self) -> impl Iterator<Item = StableId> + '_ {
        self.entries.keys().copied()
    }
    pub fn kind(&self, id: StableId) -> Result<ResourceKind, ManagerError> {
        Ok(self.view(id)?.kind())
    }

    /// Refuse unloading a resource referenced by any loaded packet.
    /// Drop dependents first. No implicit cascading deletion.
    pub fn unload(&mut self, id: StableId) -> Result<(), ManagerError> {
        let entry = self.entries.get(&id).ok_or(ManagerError::Missing(id))?;
        if entry.dependents != 0 {
            return Err(ManagerError::InUse { id, dependents: entry.dependents });
        }
        // Check internal invariant before modifying the catalog.
        let view = decode(&entry.bytes, self.limits).map_err(ManagerError::Format)?;
        for r in view.references() {
            if self.entries.get(&r).map_or(true, |e| e.dependents == 0) {
                return Err(ManagerError::MissingDependency(r));
            }
        }
        let entry = self.entries.remove(&id).expect("validated entry");
        let view = decode(&entry.bytes, self.limits).expect("immutable validated packet");
        for r in view.references() {
            self.entries.get_mut(&r).expect("validated dependency").dependents -= 1;
        }
        self.loaded_bytes -= entry.bytes.len();
        drop(entry);
        Ok(())
    }

    /// Explicitly unload the entire catalog. External reservations are unaffected.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.loaded_bytes = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource_format::{encode, EncodedResource};
    fn id(n: u128) -> StableId { StableId::new(n).unwrap() }
    fn packet(n: u128, kind: ResourceKind, refs: &[StableId], b: &Budget) -> EncodedResource {
        encode(id(n), kind, refs, b"payload", FormatLimits::default(), b).unwrap()
    }

    #[test]
    fn game_and_ai_share_dependencies_and_lifetime() {
        let input = Budget::new(4096);
        let storage = Budget::new(4096);
        let base = packet(1, ResourceKind::Tensor, &[], &input);
        let game = packet(2, ResourceKind::Scene, &[id(1)], &input);
        let ai = packet(3, ResourceKind::Model, &[id(1)], &input);
        let mut m = ResourceManager::new(3, FormatLimits::default(), storage.clone());
        for p in [&base, &game, &ai] { m.load(p.as_bytes()).unwrap(); }
        assert_eq!(m.ids().collect::<Vec<_>>(), vec![id(1),id(2),id(3)]);
        assert_eq!(m.kind(id(2)), Ok(ResourceKind::Scene));
        assert_eq!(m.view(id(3)).unwrap().payload(), b"payload");
        assert_eq!(m.dependents(id(1)), Some(2));
        assert_eq!(m.loaded_bytes(), storage.used());
        assert_eq!(m.unload(id(1)), Err(ManagerError::InUse {id:id(1),dependents:2}));
        m.unload(id(2)).unwrap();
        assert_eq!(m.dependents(id(1)), Some(1));
        m.unload(id(3)).unwrap();
        m.unload(id(1)).unwrap();
        assert!(m.is_empty());
        assert_eq!(storage.used(),0);
    }

    #[test]
    fn missing_dependencies_and_duplicate_are_transactional() {
        let input = Budget::new(4096);
        let storage = Budget::new(4096);
        let p = packet(5,ResourceKind::Material,&[id(1),id(2)],&input);
        let a = packet(1,ResourceKind::Texture,&[],&input);
        let mut m = ResourceManager::new(2,FormatLimits::default(),storage.clone());
        m.load(a.as_bytes()).unwrap();
        let before = storage.used();
        assert_eq!(m.load(p.as_bytes()),Err(ManagerError::MissingDependency(id(2))));
        assert_eq!(m.load(a.as_bytes()),Err(ManagerError::Duplicate(id(1))));
        assert_eq!(m.dependents(id(1)),Some(0));
        assert_eq!(m.len(),1);
        assert_eq!(storage.used(),before);
    }

    #[test]
    fn capacity_and_budget_rejection_leave_counts_unchanged() {
        let input = Budget::new(4096);
        let a = packet(1,ResourceKind::Texture,&[],&input);
        let b = packet(2,ResourceKind::Material,&[id(1)],&input);
        let storage = Budget::new(a.as_bytes().len());
        let mut m = ResourceManager::new(2,FormatLimits::default(),storage.clone());
        m.load(a.as_bytes()).unwrap();
        assert!(matches!(m.load(b.as_bytes()),Err(ManagerError::Budget(_))));
        assert_eq!(m.dependents(id(1)),Some(0));
        let mut full = ResourceManager::new(0,FormatLimits::default(),Budget::new(100));
        assert_eq!(full.load(a.as_bytes()),Err(ManagerError::Capacity));
        assert!(full.is_empty());
    }

    #[test]
    fn corrupted_packet_and_limits_do_not_allocate() {
        let input = Budget::new(4096);
        let p = packet(1,ResourceKind::Model,&[],&input);
        let storage = Budget::new(4096);
        let mut m = ResourceManager::new(2,FormatLimits::default(),storage.clone());
        let mut bytes = p.as_bytes().to_vec();
        let last = bytes.len()-1;
        bytes[last] ^= 1;
        assert_eq!(m.load(&bytes),Err(ManagerError::Format(FormatError::ChecksumMismatch)));
        let mut small = ResourceManager::new(2,FormatLimits {max_payload_bytes:1,max_references:0},storage.clone());
        assert_eq!(small.load(p.as_bytes()),Err(ManagerError::Format(FormatError::LimitExceeded)));
        assert_eq!(storage.used(),0);
    }

    #[test]
    fn dependency_first_load_prevents_cycles_and_missing_unload_is_explicit() {
        let input = Budget::new(4096);
        let a = packet(1,ResourceKind::Opaque,&[id(2)],&input);
        let b = packet(2,ResourceKind::Opaque,&[id(1)],&input);
        let mut m = ResourceManager::new(2,FormatLimits::default(),Budget::new(4096));
        assert_eq!(m.load(a.as_bytes()),Err(ManagerError::MissingDependency(id(2))));
        assert_eq!(m.load(b.as_bytes()),Err(ManagerError::MissingDependency(id(1))));
        assert_eq!(m.unload(id(1)),Err(ManagerError::Missing(id(1))));
        assert!(m.is_empty());
    }

    #[test]
    fn clear_and_drop_release_only_owned_reservations() {
        let input = Budget::new(4096);
        let p = packet(1,ResourceKind::AssistantMemory,&[],&input);
        let storage = Budget::new(4096);
        let external = storage.reserve(16).unwrap();
        {
            let mut m = ResourceManager::new(1,FormatLimits::default(),storage.clone());
            m.load(p.as_bytes()).unwrap();
            m.clear();
            assert_eq!(m.loaded_bytes(),0);
            assert_eq!(storage.used(),16);
            m.load(p.as_bytes()).unwrap();
        }
        assert_eq!(storage.used(),16);
        drop(external);
        assert_eq!(storage.used(),0);
    }
}
