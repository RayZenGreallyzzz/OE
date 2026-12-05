//! OE universal headless runtime. No external dependencies.
#![forbid(unsafe_code)]

pub mod assets;
pub mod autograd;
pub mod camera;
pub mod neural;
pub mod scene;
pub mod software;
pub mod tilemap;
pub mod budget;
pub mod buffer;
pub mod math;
pub mod profile;
pub mod render;
pub mod tensor;
pub mod compute;
pub mod ecs;
pub mod fixed_step;
pub mod jobs;
pub mod resources;
pub mod adaptive;
pub mod identity;
pub mod resource_format;
pub mod resource_manager;
pub mod device_buffer;
pub mod input;
pub mod lighting;
pub mod environment;
pub mod physics;
pub mod playground;
pub mod picking;
pub mod actions;
pub mod task_runtime;
pub mod animation;
pub mod particles;
pub mod skeletal;

use std::{
    any::{type_name, Any, TypeId},
    collections::{HashMap, HashSet},
    fmt,
    time::{Duration, Instant},
};

pub type Result<T = ()> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    DuplicateModule(String),
    DuplicateSystem(String),
    DuplicateResource(&'static str),
    MissingResource(&'static str),
    InvalidState { operation: &'static str, state: State },
    ClockOverflow,
    EventCapacity { limit: usize },
    SystemFailed { name: String, stage: Stage, reason: String },
    Message(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateModule(n) => write!(f, "duplicate module: {n}"),
            Self::DuplicateSystem(n) => write!(f, "duplicate system: {n}"),
            Self::DuplicateResource(n) => write!(f, "duplicate resource: {n}"),
            Self::MissingResource(n) => write!(f, "missing resource: {n}"),
            Self::InvalidState { operation, state } => write!(f, "cannot {operation} in {state:?}"),
            Self::ClockOverflow => write!(f, "simulation clock overflow"),
            Self::EventCapacity { limit } => write!(f, "event queue capacity reached ({limit})"),
            Self::SystemFailed { name, stage, reason } => write!(f, "{stage:?}/{name}: {reason}"),
            Self::Message(m) => f.write_str(m),
        }
    }
}
impl std::error::Error for Error {}

type Value = Box<dyn Any + Send + Sync>;
type Buffer = HashMap<TypeId, Value>;

/// One value per concrete Rust type.
#[derive(Default)]
pub struct Resources {
    values: Buffer,
}
impl Resources {
    pub fn insert<T: Send + Sync + 'static>(&mut self, value: T) -> Result {
        let key = TypeId::of::<T>();
        if self.values.contains_key(&key) {
            return Err(Error::DuplicateResource(type_name::<T>()));
        }
        self.values.insert(key, Box::new(value));
        Ok(())
    }
    pub fn get<T: Send + Sync + 'static>(&self) -> Result<&T> {
        self.values.get(&TypeId::of::<T>())
            .and_then(|v| v.downcast_ref::<T>())
            .ok_or(Error::MissingResource(type_name::<T>()))
    }
    pub fn get_mut<T: Send + Sync + 'static>(&mut self) -> Result<&mut T> {
        self.values.get_mut(&TypeId::of::<T>())
            .and_then(|v| v.downcast_mut::<T>())
            .ok_or(Error::MissingResource(type_name::<T>()))
    }
    pub fn remove<T: Send + Sync + 'static>(&mut self) -> Option<T> {
        self.values.remove(&TypeId::of::<T>())
            .and_then(|v| v.downcast::<T>().ok()).map(|v| *v)
    }
    pub fn contains<T: Send + Sync + 'static>(&self) -> bool {
        self.values.contains_key(&TypeId::of::<T>())
    }
}

/// Default maximum number of pending events across all event types.
pub const DEFAULT_EVENT_LIMIT: usize = 4096;

/// Events emitted during tick N are visible throughout tick N+1.
/// Reads do not consume events. Events expire after one readable tick.
/// Each of the two buffers holds at most limit events. This is a count
/// limit, not a byte limit; event payloads can own additional allocations.
pub struct Events {
    current: Buffer,
    pending: Buffer,
    limit: usize,
    current_len: usize,
    pending_len: usize,
    accepted: u64,
    rejected: u64,
}
impl Default for Events {
    fn default() -> Self { Self::new(DEFAULT_EVENT_LIMIT) }
}
impl Events {
    /// A zero limit disables event submission.
    pub fn new(limit: usize) -> Self {
        Self {
            current: Buffer::new(), pending: Buffer::new(), limit,
            current_len: 0, pending_len: 0, accepted: 0, rejected: 0,
        }
    }
    pub fn limit(&self) -> usize { self.limit }
    pub fn current_len(&self) -> usize { self.current_len }
    pub fn pending_len(&self) -> usize { self.pending_len }
    /// Lifetime counters; saturate rather than wrap.
    pub fn accepted(&self) -> u64 { self.accepted }
    pub fn rejected(&self) -> u64 { self.rejected }
    /// Reject the newest event when the pending buffer is full.
    /// The caller chooses whether to propagate or handle the error.
    pub fn send<T: Send + Sync + 'static>(&mut self, event: T) -> Result {
        if self.pending_len >= self.limit {
            self.rejected = self.rejected.saturating_add(1);
            return Err(Error::EventCapacity { limit: self.limit });
        }
        self.pending.entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(Vec::<T>::new()))
            .downcast_mut::<Vec<T>>().expect("event type invariant").push(event);
        self.pending_len += 1;
        self.accepted = self.accepted.saturating_add(1);
        Ok(())
    }
    pub fn read<T: Send + Sync + 'static>(&self) -> &[T] {
        self.current.get(&TypeId::of::<T>())
            .and_then(|v| v.downcast_ref::<Vec<T>>())
            .map(Vec::as_slice).unwrap_or(&[])
    }
    fn advance(&mut self) {
        self.current.clear();
        std::mem::swap(&mut self.current, &mut self.pending);
        self.current_len = self.pending_len;
        self.pending_len = 0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage { Startup, PreUpdate, Update, PostUpdate, Shutdown }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State { Created, Running, Failed, Stopped }

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    frame: u64,
    delta: Duration,
    elapsed: Duration,
}
impl Clock {
    pub fn frame(&self) -> u64 { self.frame }
    pub fn delta(&self) -> Duration { self.delta }
    pub fn elapsed(&self) -> Duration { self.elapsed }
    fn next(self, delta: Duration) -> Result<Self> {
        Ok(Self {
            frame: self.frame.checked_add(1).ok_or(Error::ClockOverflow)?,
            elapsed: self.elapsed.checked_add(delta).ok_or(Error::ClockOverflow)?,
            delta,
        })
    }
}

#[derive(Default)]
pub struct Context {
    pub resources: Resources,
    pub events: Events,
    pub world: ecs::World,
    clock: Clock,
}
impl Context {
    pub fn clock(&self) -> Clock { self.clock }
}

/// Aggregate wall-clock measurements. No per-tick history is retained.
#[derive(Debug, Default, Clone, Copy)]
pub struct RuntimeTiming {
    pub timing: profile::Stats,
    pub failures: u64,
}
impl RuntimeTiming {
    fn record(&mut self, elapsed: Duration, failed: bool) {
        self.timing.samples = self.timing.samples.saturating_add(1);
        self.timing.total = self.timing.total.saturating_add(elapsed);
        self.timing.max = self.timing.max.max(elapsed);
        self.timing.last = elapsed;
        if failed { self.failures = self.failures.saturating_add(1); }
    }
}

/// Optional runtime diagnostics, separate from simulated clock time.
/// System names are globally unique. The first limit distinct measured
/// systems get entries; later names increment dropped_system_samples.
pub struct RuntimeProfile {
    limit: usize,
    systems: HashMap<String, RuntimeTiming>,
    tick: RuntimeTiming,
    dropped_system_samples: u64,
}
impl RuntimeProfile {
    fn new(limit: usize) -> Self {
        Self { limit, systems: HashMap::new(), tick: RuntimeTiming::default(), dropped_system_samples: 0 }
    }
    pub fn system_limit(&self) -> usize { self.limit }
    pub fn system(&self, name: &str) -> Option<RuntimeTiming> { self.systems.get(name).copied() }
    pub fn system_count(&self) -> usize { self.systems.len() }
    pub fn systems(&self) -> impl Iterator<Item = (&str, RuntimeTiming)> + '_ {
        self.systems.iter().map(|(name, timing)| (name.as_str(), *timing))
    }
    pub fn tick(&self) -> RuntimeTiming { self.tick }
    pub fn dropped_system_samples(&self) -> u64 { self.dropped_system_samples }
    fn record_system(&mut self, name: &str, elapsed: Duration, failed: bool) {
        if let Some(stats) = self.systems.get_mut(name) {
            stats.record(elapsed, failed);
        } else if self.systems.len() < self.limit {
            let mut stats = RuntimeTiming::default();
            stats.record(elapsed, failed);
            self.systems.insert(name.to_owned(), stats);
        } else {
            self.dropped_system_samples = self.dropped_system_samples.saturating_add(1);
        }
    }
    fn reset(&mut self) {
        self.systems.clear();
        self.tick = RuntimeTiming::default();
        self.dropped_system_samples = 0;
    }
}

type Callback = Box<dyn FnMut(&mut Context) -> Result + Send + 'static>;
struct System {
    name: String,
    stage: Stage,
    priority: i32,
    callback: Callback,
}
impl System {
    fn execute(&mut self, ctx: &mut Context) -> Result {
        (self.callback)(ctx).map_err(|error| Error::SystemFailed {
            name: self.name.clone(), stage: self.stage, reason: error.to_string(),
        })
    }
}

fn execute_profiled(system: &mut System, ctx: &mut Context, profiler: &mut Option<RuntimeProfile>) -> Result {
    if let Some(p) = profiler {
        let start = Instant::now();
        let result = system.execute(ctx);
        p.record_system(&system.name, start.elapsed(), result.is_err());
        result
    } else {
        system.execute(ctx)
    }
}

/// Statically linked module. This is not a dynamic plugin ABI or sandbox.
pub trait Module {
    fn name(&self) -> &str;
    fn install(&self, builder: &mut AppBuilder) -> Result;
}

#[derive(Default)]
pub struct AppBuilder {
    ctx: Context,
    systems: Vec<System>,
    names: HashSet<String>,
    modules: HashSet<String>,
    profile_limit: Option<usize>,
}
impl AppBuilder {
    pub fn new() -> Self { Self::default() }
    /// Configure a bounded entity-slot count before modules install.
    pub fn with_world_limit(max_slots: usize) -> Self {
        Self { ctx: Context { world: ecs::World::new(max_slots), ..Context::default() }, ..Self::default() }
    }
    /// Set the per-tick event count limit before building the application.
    pub fn with_event_limit(mut self, limit: usize) -> Self {
        self.ctx.events = Events::new(limit);
        self
    }
    /// Enable wall-clock diagnostics. Zero records only aggregate tick time.
    /// Disabled by default; no timing calls when profiling is disabled.
    pub fn with_runtime_profile(mut self, max_systems: usize) -> Self {
        self.profile_limit = Some(max_systems);
        self
    }
    pub fn add_resource<T: Send + Sync + 'static>(&mut self, value: T) -> Result {
        self.ctx.resources.insert(value)
    }
    /// Lower priority runs first. Equal priorities preserve registration order.
    pub fn add_system<F>(&mut self, stage: Stage, priority: i32, name: impl Into<String>, system: F) -> Result
    where F: FnMut(&mut Context) -> Result + Send + 'static {
        let name = name.into();
        if !self.names.insert(name.clone()) {
            return Err(Error::DuplicateSystem(name));
        }
        self.systems.push(System { name, stage, priority, callback: Box::new(system) });
        Ok(())
    }
    /// A failed install consumes the builder instead of exposing a partial app.
    pub fn with_module<M: Module>(mut self, module: M) -> Result<Self> {
        let name = module.name().to_owned();
        if !self.modules.insert(name.clone()) {
            return Err(Error::DuplicateModule(name));
        }
        module.install(&mut self)?;
        Ok(self)
    }
    pub fn build(mut self) -> App {
        self.systems.sort_by_key(|s| (s.stage, s.priority));
        App { ctx: self.ctx, systems: self.systems, state: State::Created, profiler: self.profile_limit.map(RuntimeProfile::new) }
    }
}

pub struct App {
    ctx: Context,
    systems: Vec<System>,
    state: State,
    profiler: Option<RuntimeProfile>,
}
impl App {
    pub fn state(&self) -> State { self.state }
    pub fn context(&self) -> &Context { &self.ctx }
    pub fn context_mut(&mut self) -> &mut Context { &mut self.ctx }
    pub fn runtime_profile(&self) -> Option<&RuntimeProfile> { self.profiler.as_ref() }
    pub fn reset_runtime_profile(&mut self) {
        if let Some(p) = &mut self.profiler { p.reset(); }
    }

    fn run(&mut self, stage: Stage) -> Result {
        for s in self.systems.iter_mut().filter(|s| s.stage == stage) {
            if let Err(e) = execute_profiled(s, &mut self.ctx, &mut self.profiler) {
                self.state = State::Failed;
                return Err(e);
            }
        }
        Ok(())
    }
    pub fn start(&mut self) -> Result {
        if self.state != State::Created {
            return Err(Error::InvalidState { operation: "start", state: self.state });
        }
        self.run(Stage::Startup)?;
        self.state = State::Running;
        Ok(())
    }
    /// Host-controlled simulation time, no sleep. Sequential callbacks.
    /// On callback error the app fails; earlier effects are not rolled back.
    pub fn tick(&mut self, delta: Duration) -> Result {
        if self.state != State::Running {
            return Err(Error::InvalidState { operation: "tick", state: self.state });
        }
        let start = self.profiler.as_ref().map(|_| Instant::now());
        let result = self.tick_inner(delta);
        if let (Some(start), Some(p)) = (start, &mut self.profiler) {
            p.tick.record(start.elapsed(), result.is_err());
        }
        result
    }
    fn tick_inner(&mut self, delta: Duration) -> Result {
        self.ctx.clock = match self.ctx.clock.next(delta) {
            Ok(clock) => clock,
            Err(e) => { self.state = State::Failed; return Err(e); }
        };
        self.ctx.events.advance();
        for stage in [Stage::PreUpdate, Stage::Update, Stage::PostUpdate] {
            self.run(stage)?;
        }
        Ok(())
    }
    /// Explicit, idempotent cleanup in reverse priority/registration order.
    /// After attempted startup all cleanup callbacks run, even on error.
    /// Handlers must tolerate partial initialization. Drop does not call them.
    #[must_use]
    pub fn shutdown(&mut self) -> Vec<Error> {
        let previous = self.state;
        self.state = State::Stopped;
        if matches!(previous, State::Created | State::Stopped) {
            return Vec::new();
        }
        let mut errors = Vec::new();
        for s in self.systems.iter_mut().rev().filter(|s| s.stage == Stage::Shutdown) {
            if let Err(e) = execute_profiled(s, &mut self.ctx, &mut self.profiler) { errors.push(e); }
        }
        errors
    }
}

#[cfg(test)]
mod event_capacity_tests {
    use super::*;

    #[test]
    fn mixed_types_share_limit_and_preserve_accepted_events() {
        let mut e = Events::new(2);
        e.send(7u32).unwrap();
        e.send("hello").unwrap();
        assert_eq!(e.send(8u32), Err(Error::EventCapacity { limit: 2 }));
        assert_eq!((e.pending_len(), e.current_len()), (2, 0));
        assert_eq!((e.accepted(), e.rejected()), (2, 1));
        e.advance();
        assert_eq!(e.read::<u32>(), &[7]);
        assert_eq!(e.read::<&str>(), &["hello"]);
        assert_eq!((e.pending_len(), e.current_len()), (0, 2));
        e.send(9u32).unwrap();
        assert_eq!(e.read::<u32>(), &[7]);
        e.advance();
        assert_eq!(e.read::<u32>(), &[9]);
        assert!(e.read::<&str>().is_empty());
        e.advance();
        assert_eq!((e.pending_len(), e.current_len()), (0, 0));
        assert_eq!((e.accepted(), e.rejected()), (3, 1));
    }

    #[test]
    fn zero_limit_and_default() {
        assert_eq!(Events::default().limit(), DEFAULT_EVENT_LIMIT);
        let mut e = Events::new(0);
        assert_eq!(e.send(()), Err(Error::EventCapacity { limit: 0 }));
        e.advance();
        assert_eq!((e.current_len(), e.pending_len()), (0, 0));
        assert_eq!(e.rejected(), 1);
    }

    #[test]
    fn limit_reopens_each_tick_and_is_shared_across_systems() {
        let mut b = AppBuilder::with_world_limit(8).with_event_limit(1);
        b.add_system(Stage::Update, 0, "first", |c| c.events.send(42u32)).unwrap();
        b.add_system(Stage::PostUpdate, 0, "second", |c| {
            assert_eq!(c.events.send(true), Err(Error::EventCapacity { limit: 1 }));
            Ok(())
        }).unwrap();
        let mut a = b.build();
        a.start().unwrap();
        a.tick(Duration::ZERO).unwrap();
        assert_eq!(a.context().events.current_len(), 0);
        a.tick(Duration::ZERO).unwrap();
        assert_eq!(a.context().events.read::<u32>(), &[42]);
        assert_eq!(a.context().events.pending_len(), 1);
        assert_eq!(a.context().events.rejected(), 2);
    }
}

#[cfg(test)]
mod runtime_profile_tests {
    use super::*;

    #[test]
    fn profile_is_opt_in_and_counts_lifecycle_without_changing_clock() {
        assert!(AppBuilder::new().build().runtime_profile().is_none());
        let mut b = AppBuilder::new().with_runtime_profile(4);
        for (stage, name) in [(Stage::Startup, "start"), (Stage::Update, "update"), (Stage::Shutdown, "stop")] {
            b.add_system(stage, 0, name, |_| Ok(())).unwrap();
        }
        let mut a = b.build();
        assert!(a.tick(Duration::ZERO).is_err());
        a.start().unwrap();
        for _ in 0..3 { a.tick(Duration::from_millis(16)).unwrap(); }
        assert_eq!(a.context().clock().elapsed(), Duration::from_millis(48));
        assert!(a.shutdown().is_empty());
        assert!(a.shutdown().is_empty());
        let p = a.runtime_profile().unwrap();
        assert_eq!(p.tick().timing.samples, 3);
        assert_eq!(p.tick().failures, 0);
        assert_eq!(p.system("start").unwrap().timing.samples, 1);
        assert_eq!(p.system("update").unwrap().timing.samples, 3);
        assert_eq!(p.system("stop").unwrap().timing.samples, 1);
        assert_eq!(p.systems().count(), 3);
        a.reset_runtime_profile();
        let p = a.runtime_profile().unwrap();
        assert_eq!(p.system_count(), 0);
        assert_eq!(p.tick().timing.samples, 0);
    }

    #[test]
    fn bounded_profile_keeps_existing_names_and_records_failures() {
        let mut b = AppBuilder::new().with_runtime_profile(1);
        b.add_system(Stage::Update, 0, "first", |c| {
            if c.clock().frame() == 2 { Err(Error::Message("test".into())) } else { Ok(()) }
        }).unwrap();
        b.add_system(Stage::PostUpdate, 0, "second", |_| Ok(())).unwrap();
        let mut a = b.build();
        a.start().unwrap();
        a.tick(Duration::ZERO).unwrap();
        assert!(a.tick(Duration::ZERO).is_err());
        let p = a.runtime_profile().unwrap();
        assert_eq!(p.system_count(), 1);
        assert_eq!(p.system("first").unwrap().timing.samples, 2);
        assert_eq!(p.system("first").unwrap().failures, 1);
        assert!(p.system("second").is_none());
        assert_eq!(p.dropped_system_samples(), 1);
        assert_eq!(p.tick().timing.samples, 2);
        assert_eq!(p.tick().failures, 1);
    }

    #[test]
    fn zero_system_limit_keeps_tick_timing() {
        let mut b = AppBuilder::new().with_runtime_profile(0);
        b.add_system(Stage::Update, 0, "work", |_| Ok(())).unwrap();
        let mut a = b.build();
        a.start().unwrap();
        a.tick(Duration::ZERO).unwrap();
        let p = a.runtime_profile().unwrap();
        assert_eq!(p.system_count(), 0);
        assert_eq!(p.dropped_system_samples(), 1);
        assert_eq!(p.tick().timing.samples, 1);
    }
}
