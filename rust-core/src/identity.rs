//! Stable identities for project data, independent of ECS handles and GPU resources.
//! IDs are assigned by the host or loaded from project data; no random ID generator.
use std::{collections::BTreeMap, fmt, num::NonZeroU128, str::FromStr};

/// Nonzero 128-bit identity. Canonical text: exactly 32 lowercase hex digits.
/// Binary encoding: 16 bytes, big endian. Zero is reserved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StableId(NonZeroU128);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdError { Zero, InvalidText }

impl StableId {
    pub fn new(value: u128) -> Result<Self, IdError> {
        NonZeroU128::new(value).map(Self).ok_or(IdError::Zero)
    }
    pub fn get(self) -> u128 { self.0.get() }
    pub fn to_bytes(self) -> [u8; 16] { self.get().to_be_bytes() }
    pub fn from_bytes(bytes: [u8; 16]) -> Result<Self, IdError> {
        Self::new(u128::from_be_bytes(bytes))
    }
}
impl fmt::Display for StableId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:032x}", self.get())
    }
}
impl FromStr for StableId {
    type Err = IdError;
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.len() != 32 || !text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return Err(IdError::InvalidText);
        }
        Self::new(u128::from_str_radix(text, 16).map_err(|_| IdError::InvalidText)?)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogError { Duplicate, Capacity, Missing }

/// Bounded catalog of host-owned values keyed by persistent identities.
/// Ordering is deterministic. No global allocator hook or disk persistence.
/// Values may carry their own Budget reservations. Removed IDs may be reused
/// only if the host intentionally preserves the identity's meaning.
pub struct Catalog<T> {
    limit: usize,
    entries: BTreeMap<StableId, T>,
}
impl<T> Catalog<T> {
    pub fn new(limit: usize) -> Self {
        Self { limit, entries: BTreeMap::new() }
    }
    pub fn len(&self) -> usize { self.entries.len() }
    pub fn is_empty(&self) -> bool { self.entries.is_empty() }
    pub fn limit(&self) -> usize { self.limit }

    /// Reject duplicates even at capacity. On failure returns ownership of
    /// the incoming value so a caller can retry without losing data.
    pub fn insert(&mut self, id: StableId, value: T) -> Result<(), (CatalogError, T)> {
        if self.entries.contains_key(&id) {
            return Err((CatalogError::Duplicate, value));
        }
        if self.len() >= self.limit {
            return Err((CatalogError::Capacity, value));
        }
        self.entries.insert(id, value);
        Ok(())
    }

    pub fn get(&self, id: StableId) -> Option<&T> { self.entries.get(&id) }
    pub fn get_mut(&mut self, id: StableId) -> Option<&mut T> { self.entries.get_mut(&id) }

    /// Explicit replacement only, returning the previous value.
    pub fn replace(&mut self, id: StableId, value: T) -> Result<T, (CatalogError, T)> {
        match self.entries.get_mut(&id) {
            Some(previous) => Ok(std::mem::replace(previous, value)),
            None => Err((CatalogError::Missing, value)),
        }
    }

    pub fn remove(&mut self, id: StableId) -> Option<T> { self.entries.remove(&id) }
    pub fn iter(&self) -> impl Iterator<Item = (StableId, &T)> + '_ {
        self.entries.iter().map(|(id, value)| (*id, value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{budget::Budget, ecs::World};

    fn id(n: u128) -> StableId { StableId::new(n).unwrap() }

    #[test]
    fn canonical_text_and_bytes_roundtrip() {
        for n in [1, 0x0102030405060708090a0b0c0d0e0f10, u128::MAX] {
            let key = id(n);
            let text = key.to_string();
            assert_eq!(text.len(), 32);
            assert_eq!(text.parse::<StableId>(), Ok(key));
            assert_eq!(StableId::from_bytes(key.to_bytes()), Ok(key));
        }
        assert_eq!(id(1).to_string(), "00000000000000000000000000000001");
        assert_eq!(id(1).to_bytes()[15], 1);
    }

    #[test]
    fn reject_zero_and_noncanonical_text() {
        assert_eq!(StableId::new(0), Err(IdError::Zero));
        assert_eq!(StableId::from_bytes([0;16]), Err(IdError::Zero));
        assert_eq!("00000000000000000000000000000000".parse::<StableId>(), Err(IdError::Zero));
        for s in ["1", "0000000000000000000000000000000A", "0000000000000000000000000000000g",
            "+0000000000000000000000000000001", " 0000000000000000000000000000001"] {
            assert_eq!(s.parse::<StableId>(), Err(IdError::InvalidText));
        }
    }

    #[test]
    fn bounded_catalog_rejects_duplicates_and_iterates_in_order() {
        let mut c = Catalog::new(2);
        c.insert(id(9), "nine").unwrap();
        c.insert(id(2), "two").unwrap();
        assert_eq!(c.insert(id(9), "duplicate"), Err((CatalogError::Duplicate, "duplicate")));
        assert_eq!(c.insert(id(3), "three"), Err((CatalogError::Capacity, "three")));
        assert_eq!(c.iter().map(|(k,_)| k.get()).collect::<Vec<_>>(), vec![2,9]);
        assert_eq!(c.replace(id(9), "new"), Ok("nine"));
        assert_eq!(c.replace(id(3), "missing"), Err((CatalogError::Missing, "missing")));
        assert_eq!(c.remove(id(2)), Some("two"));
        c.insert(id(3), "three").unwrap();
        assert_eq!(c.get(id(9)), Some(&"new"));
        assert_eq!(Catalog::new(0).insert(id(1), 7), Err((CatalogError::Capacity, 7)));
    }

    #[test]
    fn identity_can_be_rebound_to_new_world_entity() {
        let key = id(11);
        let mut old = World::new(1);
        let old_entity = old.spawn().unwrap();
        let mut c = Catalog::new(1);
        c.insert(key, old_entity).unwrap();
        let mut new = World::new(1);
        let new_entity = new.spawn().unwrap();
        assert_ne!(old_entity, new_entity);
        assert_eq!(c.replace(key, new_entity), Ok(old_entity));
        assert_eq!(c.get(key), Some(&new_entity));
    }

    #[test]
    fn catalog_preserves_value_ownership_and_reservations() {
        let budget = Budget::new(64);
        let mut c = Catalog::new(1);
        assert!(c.insert(id(1), budget.reserve(16).unwrap()).is_ok());
        let rejected = match c.insert(id(2), budget.reserve(24).unwrap()) {
            Err((CatalogError::Capacity, value)) => value,
            _ => panic!("expected full catalog"),
        };
        assert_eq!(budget.used(), 40);
        drop(rejected);
        assert_eq!(budget.used(), 16);
        drop(c.remove(id(1)));
        assert_eq!(budget.used(), 0);
    }
}
