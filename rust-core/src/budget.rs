//! Cooperative byte accounting, not a global allocator or RSS/VRAM limit.
use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

struct Inner { limit: usize, used: AtomicUsize }

#[derive(Clone)]
pub struct Budget(Arc<Inner>);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetExceeded { pub requested: usize, pub available: usize }

impl Budget {
    pub fn new(limit: usize) -> Self {
        Self(Arc::new(Inner { limit, used: AtomicUsize::new(0) }))
    }
    pub fn limit(&self) -> usize { self.0.limit }
    pub fn used(&self) -> usize { self.0.used.load(Ordering::Acquire) }
    pub fn available(&self) -> usize { self.limit() - self.used() }
    pub fn reserve(&self, bytes: usize) -> Result<Reservation, BudgetExceeded> {
        let mut used = self.used();
        loop {
            let available = self.limit() - used;
            if bytes > available { return Err(BudgetExceeded { requested: bytes, available }); }
            match self.0.used.compare_exchange_weak(used, used + bytes,
                Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return Ok(Reservation { budget: self.clone(), bytes }),
                Err(actual) => used = actual,
            }
        }
    }
}

/// A reservation is released once, when dropped. Keep it alive as long as
/// the associated allocation/device resource is alive.
#[must_use]
pub struct Reservation { budget: Budget, bytes: usize }
impl Reservation {
    pub fn bytes(&self) -> usize { self.bytes }
}
impl Drop for Reservation {
    fn drop(&mut self) { self.budget.0.used.fetch_sub(self.bytes, Ordering::AcqRel); }
}
