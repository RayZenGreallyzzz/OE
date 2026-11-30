//! Sparse, type-erased component storage with generational entity handles.
use std::{
    any::{Any, TypeId},
    collections::{BTreeMap, HashMap},
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_WORLD: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Entity {
    world: u64,
    index: u32,
    generation: u32,
}
impl Entity {
    pub fn index(self) -> u32 { self.index }
    pub fn generation(self) -> u32 { self.generation }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldError { Capacity, DeadEntity }

struct Slot { generation: u32, alive: bool }

trait Storage: Send + Sync {
    fn erase(&mut self, index: u32);
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}
impl<T: Send + Sync + 'static> Storage for BTreeMap<u32, T> {
    fn erase(&mut self, index: u32) { self.remove(&index); }
    fn as_any(&self) -> &dyn Any { self }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

/// Entity identities are local to a world and are not persistent save IDs.
/// Queries are ordered by slot index, independent of hash iteration order.
pub struct World {
    id: u64,
    slots: Vec<Slot>,
    free: Vec<u32>,
    stores: HashMap<TypeId, Box<dyn Storage>>,
    live: usize,
    limit: usize,
}
impl Default for World {
    fn default() -> Self { Self::new(u32::MAX as usize) }
}
impl World {
    pub fn new(max_slots: usize) -> Self {
        let id = NEXT_WORLD.fetch_update(Ordering::Relaxed, Ordering::Relaxed,
            |n| n.checked_add(1)).expect("world identity exhausted");
        Self { id, slots: Vec::new(), free: Vec::new(), stores: HashMap::new(),
            live: 0, limit: max_slots.min(u32::MAX as usize) }
    }
    pub fn len(&self) -> usize { self.live }
    pub fn is_empty(&self) -> bool { self.live == 0 }
    pub fn spawn(&mut self) -> Result<Entity, WorldError> {
        let index = if let Some(index) = self.free.pop() {
            self.slots[index as usize].alive = true;
            index
        } else {
            if self.slots.len() >= self.limit { return Err(WorldError::Capacity); }
            let index = self.slots.len() as u32;
            self.slots.push(Slot { generation: 0, alive: true });
            index
        };
        self.live += 1;
        Ok(self.handle(index))
    }
    fn handle(&self, index: u32) -> Entity {
        Entity { world: self.id, index, generation: self.slots[index as usize].generation }
    }
    pub fn is_alive(&self, e: Entity) -> bool {
        e.world == self.id && self.slots.get(e.index as usize)
            .map(|s| s.alive && s.generation == e.generation).unwrap_or(false)
    }
    pub fn despawn(&mut self, e: Entity) -> Result<(), WorldError> {
        if !self.is_alive(e) { return Err(WorldError::DeadEntity); }
        for store in self.stores.values_mut() { store.erase(e.index); }
        let s = &mut self.slots[e.index as usize];
        s.alive = false;
        // Retire exhausted slots, never resurrect a stale handle.
        if let Some(generation) = s.generation.checked_add(1) {
            s.generation = generation;
            self.free.push(e.index);
        }
        self.live -= 1;
        Ok(())
    }
    fn store<T: Send + Sync + 'static>(&self) -> Option<&BTreeMap<u32, T>> {
        self.stores.get(&TypeId::of::<T>())?.as_any().downcast_ref()
    }
    fn store_mut<T: Send + Sync + 'static>(&mut self) -> Option<&mut BTreeMap<u32, T>> {
        self.stores.get_mut(&TypeId::of::<T>())?.as_any_mut().downcast_mut()
    }
    pub fn insert<T: Send + Sync + 'static>(&mut self, e: Entity, value: T)
        -> Result<Option<T>, WorldError> {
        if !self.is_alive(e) { return Err(WorldError::DeadEntity); }
        let store = self.stores.entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(BTreeMap::<u32, T>::new()));
        Ok(store.as_any_mut().downcast_mut::<BTreeMap<u32, T>>()
            .expect("component type invariant").insert(e.index, value))
    }
    pub fn get<T: Send + Sync + 'static>(&self, e: Entity) -> Option<&T> {
        if !self.is_alive(e) { return None; }
        self.store::<T>()?.get(&e.index)
    }
    pub fn get_mut<T: Send + Sync + 'static>(&mut self, e: Entity) -> Option<&mut T> {
        if !self.is_alive(e) { return None; }
        self.store_mut::<T>()?.get_mut(&e.index)
    }
    pub fn remove<T: Send + Sync + 'static>(&mut self, e: Entity) -> Option<T> {
        if !self.is_alive(e) { return None; }
        self.store_mut::<T>()?.remove(&e.index)
    }
    pub fn query<T: Send + Sync + 'static>(&self) -> impl Iterator<Item = (Entity, &T)> + '_ {
        self.store::<T>().into_iter().flat_map(|s| s.iter())
            .map(move |(&i, value)| (self.handle(i), value))
    }
    pub fn query2<A: Send + Sync + 'static, B: Send + Sync + 'static>(
        &self,
    ) -> impl Iterator<Item = (Entity, &A, &B)> + '_ {
        self.query::<A>().filter_map(move |(e, a)| self.get::<B>(e).map(|b| (e, a, b)))
    }
    /// Mutate one component type in deterministic slot order.
    pub fn for_each_mut<T: Send + Sync + 'static>(&mut self, mut f: impl FnMut(Entity, &mut T)) {
        let world = self.id;
        let slots = &self.slots;
        if let Some(store) = self.stores.get_mut(&TypeId::of::<T>()) {
            let map = store.as_any_mut().downcast_mut::<BTreeMap<u32, T>>()
                .expect("component type invariant");
            for (&index, value) in map {
                f(Entity { world, index, generation: slots[index as usize].generation }, value);
            }
        }
    }
}
