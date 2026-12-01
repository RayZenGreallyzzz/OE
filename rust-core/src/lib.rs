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

use std::{
    any::{type_name, Any, TypeId},
    collections::{HashMap, HashSet},
    fmt,
    time::Duration,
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

/// Events emitted during tick N are visible throughout tick N+1.
/// Reads do not consume events. Events expire after one readable tick.
#[derive(Default)]
pub struct Events {
    current: Buffer,
    pending: Buffer,
}
impl Events {
    pub fn send<T: Send + Sync + 'static>(&mut self, event: T) {
        self.pending.entry(TypeId::of::<T>())
            .or_insert_with(|| Box::new(Vec::<T>::new()))
            .downcast_mut::<Vec<T>>().expect("event type invariant").push(event);
    }
    pub fn read<T: Send + Sync + 'static>(&self) -> &[T] {
        self.current.get(&TypeId::of::<T>())
            .and_then(|v| v.downcast_ref::<Vec<T>>())
            .map(Vec::as_slice).unwrap_or(&[])
    }
    fn advance(&mut self) {
        self.current.clear();
        std::mem::swap(&mut self.current, &mut self.pending);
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
}
impl AppBuilder {
    pub fn new() -> Self { Self::default() }
    /// Configure a bounded entity-slot count before modules install.
    pub fn with_world_limit(max_slots: usize) -> Self {
        Self { ctx: Context { world: ecs::World::new(max_slots), ..Context::default() }, ..Self::default() }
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
        App { ctx: self.ctx, systems: self.systems, state: State::Created }
    }
}

pub struct App {
    ctx: Context,
    systems: Vec<System>,
    state: State,
}
impl App {
    pub fn state(&self) -> State { self.state }
    pub fn context(&self) -> &Context { &self.ctx }
    pub fn context_mut(&mut self) -> &mut Context { &mut self.ctx }

    fn run(&mut self, stage: Stage) -> Result {
        for s in self.systems.iter_mut().filter(|s| s.stage == stage) {
            if let Err(e) = s.execute(&mut self.ctx) {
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
            if let Err(e) = s.execute(&mut self.ctx) { errors.push(e); }
        }
        errors
    }
}
