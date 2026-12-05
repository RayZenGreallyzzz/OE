//! Host-selected resource policies shared by game, AI and headless workloads.
//! Limits are cooperative: no OS memory enforcement, GPU detection or thermal control.
use std::{io, thread, time::Instant};
use crate::{
    AppBuilder,
    budget::{Budget, BudgetExceeded},
    jobs::{ControlledJob, JobContext, JobError, JobPool, Priority, SubmitError},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Workload { Game, Assistant, Hybrid, Headless }

/// Explicit limits. Memory is an accounting budget, not a measured RSS limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceLimits {
    pub memory_bytes: usize,
    pub workers: usize,
    pub queue_capacity: usize,
    pub entity_slots: usize,
    pub events_per_tick: usize,
    pub profile_systems: usize,
}

impl ResourceLimits {
    /// Conservative starting policies, not hardware benchmarks.
    /// Host supplies the actual memory allowance and logical CPU availability.
    pub fn for_workload(workload: Workload, memory_bytes: usize, logical_cpus: usize) -> Self {
        let cpus = logical_cpus.max(1);
        let background = cpus.saturating_sub(1).max(1);
        let (workers, queue_capacity, entity_slots, events_per_tick, profile_systems) =
            match workload {
                Workload::Game => (background.min(4), 64, 32_768, 4096, 128),
                Workload::Assistant => (background.min(8), 32, 1024, 1024, 64),
                Workload::Hybrid => (background.min(6), 64, 16_384, 4096, 128),
                Workload::Headless => (cpus.min(16), 128, 65_536, 8192, 128),
            };
        Self { memory_bytes, workers, queue_capacity, entity_slots, events_per_tick, profile_systems }
    }

    /// CPU availability is an OS hint. RAM allowance remains host-selected.
    pub fn for_host(workload: Workload, memory_bytes: usize) -> Self {
        let cpus = thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        Self::for_workload(workload, memory_bytes, cpus)
    }

    pub fn validate(&self) -> io::Result<()> {
        if self.memory_bytes == 0
            || !(1..=64).contains(&self.workers)
            || self.queue_capacity > 65_536
            || !(1..=1_000_000).contains(&self.entity_slots)
            || self.events_per_tick > 1_000_000
            || self.profile_systems > 4096
        {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid resource limits"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceSubmitError { Memory(BudgetExceeded), Queue(SubmitError) }

/// Host-owned shared budget and worker pool. Dropping this controller drains
/// accepted jobs via JobPool; do not drop it on a latency-critical thread.
pub struct ResourceController {
    limits: ResourceLimits,
    budget: Budget,
    pool: JobPool,
}

impl ResourceController {
    pub fn new(limits: ResourceLimits) -> io::Result<Self> {
        limits.validate()?;
        let pool = JobPool::new(limits.workers, limits.queue_capacity)?;
        Ok(Self { limits, budget: Budget::new(limits.memory_bytes), pool })
    }

    /// Same resource limits with opt-in weighted priority dispatch.
    pub fn new_prioritized(limits: ResourceLimits) -> io::Result<Self> {
        limits.validate()?;
        let pool = JobPool::new_prioritized(limits.workers, limits.queue_capacity)?;
        Ok(Self { limits, budget: Budget::new(limits.memory_bytes), pool })
    }

    pub fn queue_snapshot(&self) -> Option<(usize, usize)> { self.pool.queue_snapshot() }
    pub fn limits(&self) -> ResourceLimits { self.limits }
    pub fn budget(&self) -> Budget { self.budget.clone() }

    /// Each app gets its own ECS/event/profile limits but shares the same
    /// logical byte budget with this controller and its background jobs.
    /// Configure before installing modules; the host can override builder settings.
    pub fn app_builder(&self) -> crate::Result<AppBuilder> {
        let mut builder = AppBuilder::with_world_limit(self.limits.entity_slots)
            .with_event_limit(self.limits.events_per_tick);
        if self.limits.profile_systems > 0 {
            builder = builder.with_runtime_profile(self.limits.profile_systems);
        }
        builder.add_resource(self.budget())?;
        Ok(builder)
    }

    /// Reserves caller-declared temporary working bytes while queued/running.
    /// Reserve before creating allocations when possible; returned/captured
    /// long-lived objects require their own reservations. No allocator hook.
    /// Reservations are released on completion, rejection, cancellation or panic.
    pub fn submit<T, F>(&self, working_bytes: usize, deadline: Option<Instant>, f: F)
        -> Result<ControlledJob<T>, ResourceSubmitError>
    where T: Send + 'static, F: FnOnce(&JobContext) -> Result<T, JobError> + Send + 'static {
        self.submit_priority(Priority::Normal, working_bytes, deadline, f)
    }

    /// Priority applies to dispatch only; shared budget and queue limits remain.
    pub fn submit_priority<T, F>(&self, priority: Priority, working_bytes: usize, deadline: Option<Instant>, f: F)
        -> Result<ControlledJob<T>, ResourceSubmitError>
    where T: Send + 'static, F: FnOnce(&JobContext) -> Result<T, JobError> + Send + 'static {
        let reservation = self.budget.reserve(working_bytes).map_err(ResourceSubmitError::Memory)?;
        self.pool.submit_controlled_priority(priority, deadline, move |ctx| {
            let _reservation = reservation;
            f(ctx)
        }).map_err(ResourceSubmitError::Queue)
    }

    /// Drain and close the pool on the host thread.
    pub fn close(&mut self) { self.pool.close(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    fn limits() -> ResourceLimits {
        ResourceLimits {
            memory_bytes: 128, workers: 1, queue_capacity: 1,
            entity_slots: 2, events_per_tick: 3, profile_systems: 4,
        }
    }

    #[test]
    fn profiles_are_bounded_by_cpu_hint() {
        for workload in [Workload::Game, Workload::Assistant, Workload::Hybrid, Workload::Headless] {
            for cpus in [0, 1, 2, 128] {
                let limits = ResourceLimits::for_workload(workload, 1024, cpus);
                limits.validate().unwrap();
                assert!(limits.workers <= cpus.max(1));
                assert_eq!(limits.memory_bytes, 1024);
            }
        }
    }

    #[test]
    fn invalid_limits_are_rejected_before_creating_pool() {
        let mut l = limits();
        l.workers = 0;
        assert!(ResourceController::new(l).is_err());
        l.workers = 1;
        l.memory_bytes = 0;
        assert!(ResourceController::new(l).is_err());
    }

    #[test]
    fn app_and_host_share_budget_and_app_limits() {
        let controller = ResourceController::new(limits()).unwrap();
        let mut app = controller.app_builder().unwrap().build();
        assert_eq!(app.runtime_profile().unwrap().system_limit(), 4);
        let ctx = app.context_mut();
        let reservation = ctx.resources.get::<Budget>().unwrap().reserve(80).unwrap();
        assert_eq!(controller.budget().used(), 80);
        assert!(ctx.world.spawn().is_ok());
        assert!(ctx.world.spawn().is_ok());
        assert!(ctx.world.spawn().is_err());
        for i in 0..3 { ctx.events.send(i).unwrap(); }
        assert!(ctx.events.send(4).is_err());
        assert!(matches!(controller.submit(49, None, |_| Ok(())), Err(ResourceSubmitError::Memory(_))));
        drop(reservation);
        assert_eq!(controller.budget().used(), 0);
    }

    #[test]
    fn queued_and_running_jobs_share_budget_and_rejections_release_it() {
        let mut controller = ResourceController::new(limits()).unwrap();
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let first = controller.submit(64, None, move |_| {
            started_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            Ok(())
        }).unwrap();
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let second = controller.submit(32, None, |_| Ok(())).unwrap();
        assert_eq!(controller.budget().used(), 96);
        assert!(matches!(controller.submit(16, None, |_| Ok(())), Err(ResourceSubmitError::Queue(SubmitError::Full))));
        assert_eq!(controller.budget().used(), 96);
        second.cancel();
        release_tx.send(()).unwrap();
        assert_eq!(first.wait(), Ok(()));
        assert_eq!(second.wait(), Err(JobError::Cancelled));
        assert_eq!(controller.budget().used(), 0);
        controller.close();
        assert!(matches!(controller.submit(16, None, |_| Ok(())), Err(ResourceSubmitError::Queue(SubmitError::Closed))));
        assert_eq!(controller.budget().used(), 0);
    }

    #[test]
    fn priority_policy_preserves_shared_budget_and_fifo_rejection() {
        let controller = ResourceController::new(limits()).unwrap();
        assert!(matches!(controller.submit_priority(Priority::Interactive, 32, None, |_| Ok(())),
            Err(ResourceSubmitError::Queue(SubmitError::PriorityUnsupported))));
        assert_eq!(controller.budget().used(), 0);
        let controller = ResourceController::new_prioritized(limits()).unwrap();
        let budget = controller.budget();
        let job = controller.submit_priority(Priority::Background, 32, None, move |_| {
            assert_eq!(budget.used(), 32);
            Ok(5)
        }).unwrap();
        assert_eq!(job.wait(), Ok(5));
        assert_eq!(controller.budget().used(), 0);
    }

    #[test]
    fn panic_and_expired_deadline_release_working_reservation() {
        let controller = ResourceController::new(limits()).unwrap();
        let task = controller.submit(64, None, |_| -> Result<(), JobError> {
            panic!("intentional test panic");
        }).unwrap();
        assert_eq!(task.wait(), Err(JobError::Panicked));
        assert_eq!(controller.budget().used(), 0);
        let task = controller.submit(64, Some(Instant::now()), |_| Ok(())).unwrap();
        assert_eq!(task.wait(), Err(JobError::DeadlineExceeded));
        assert_eq!(controller.budget().used(), 0);
    }
}
