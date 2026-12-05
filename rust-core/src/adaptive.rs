//! Host-driven adaptive admission. No automatic OS/GPU/thermal control.
use crate::{jobs::{ControlledJob, JobContext, JobError, Priority}, resources::{ResourceController, ResourceSubmitError}};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pressure { Normal, Constrained, Critical }

#[derive(Debug, Clone, Copy)]
pub struct PolicyConfig {
    pub latency_target: Duration,
    pub normal_background: usize,
    pub constrained_background: usize,
}
impl PolicyConfig {
    pub fn new(latency_target: Duration) -> Self {
        Self { latency_target, normal_background: 4, constrained_background: 1 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyError { InvalidConfig, InvalidSample, PriorityPoolRequired }

#[derive(Debug, Clone, Copy)]
pub struct PressureSample {
    /// Measured wall-clock tick/request latency, not simulated delta.
    pub latency: Option<Duration>,
    pub queued: usize,
    pub queue_capacity: usize,
    pub memory_used: usize,
    pub memory_limit: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decision {
    pub pressure: Pressure,
    pub background_remaining: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdaptiveSubmitError {
    Deferred, Resource(ResourceSubmitError),
}

/// One policy per host-controlled sampling interval. Only jobs submitted
/// through this object are limited; accepted jobs are never revoked.
pub struct AdaptivePolicy {
    config: PolicyConfig,
    pressure: Pressure,
    high: u8,
    low: u8,
    remaining: usize,
}

fn at_least(value: usize, limit: usize, percent: u128) -> bool {
    (value as u128) * 100 >= (limit as u128) * percent
}
fn at_most(value: usize, limit: usize, percent: u128) -> bool {
    (value as u128) * 100 <= (limit as u128) * percent
}

impl AdaptivePolicy {
    pub fn new(config: PolicyConfig) -> Result<Self, PolicyError> {
        if config.latency_target.is_zero() || config.constrained_background > config.normal_background {
            return Err(PolicyError::InvalidConfig);
        }
        Ok(Self { config, pressure: Pressure::Normal, high: 0, low: 0,
            remaining: config.normal_background })
    }
    pub fn decision(&self) -> Decision {
        Decision { pressure: self.pressure, background_remaining: self.remaining }
    }

    /// Call exactly once per host-defined interval. Each valid observation
    /// refreshes the background admission quota. Invalid input changes nothing.
    pub fn observe(&mut self, s: PressureSample) -> Result<Decision, PolicyError> {
        if s.queue_capacity == 0 || s.memory_limit == 0 ||
            s.queued > s.queue_capacity || s.memory_used > s.memory_limit {
            return Err(PolicyError::InvalidSample);
        }
        let target = self.config.latency_target;
        let critical = at_least(s.queued, s.queue_capacity, 95) ||
            at_least(s.memory_used, s.memory_limit, 95) ||
            s.latency.is_some_and(|d| d >= target.saturating_mul(2));
        let high = at_least(s.queued, s.queue_capacity, 80) ||
            at_least(s.memory_used, s.memory_limit, 80) ||
            s.latency.is_some_and(|d| d >= target);
        // Missing latency permits recovery from resource-only pressure.
        let low = at_most(s.queued, s.queue_capacity, 50) &&
            at_most(s.memory_used, s.memory_limit, 50) &&
            s.latency.map_or(true, |d| d <= target / 2);
        if critical {
            self.pressure = Pressure::Critical;
            self.high = 0;
            self.low = 0;
        } else {
            self.high = if high { self.high.saturating_add(1) } else { 0 };
            self.low = if low { self.low.saturating_add(1) } else { 0 };
            match self.pressure {
                Pressure::Normal if self.high >= 2 => {
                    self.pressure = Pressure::Constrained;
                    self.high = 0;
                }
                Pressure::Critical if self.low >= 4 => {
                    self.pressure = Pressure::Constrained;
                    self.low = 0;
                }
                Pressure::Constrained if self.low >= 4 => {
                    self.pressure = Pressure::Normal;
                    self.low = 0;
                }
                _ => {}
            }
        }
        self.remaining = match self.pressure {
            Pressure::Normal => self.config.normal_background,
            Pressure::Constrained => self.config.constrained_background,
            Pressure::Critical => 0,
        };
        Ok(self.decision())
    }

    /// Uses actual queue and budget snapshots. Latency is supplied by host
    /// (e.g. RuntimeProfile::tick().timing.last). Not an atomic combined snapshot.
    pub fn observe_controller(&mut self, controller: &ResourceController, latency: Option<Duration>)
        -> Result<Decision, PolicyError>
    {
        let (queued, queue_capacity) = controller.queue_snapshot().ok_or(PolicyError::PriorityPoolRequired)?;
        let budget = controller.budget();
        self.observe(PressureSample { latency, queued, queue_capacity,
            memory_used: budget.used(), memory_limit: budget.limit() })
    }

    /// Interactive/Normal remain subject to the resource controller's hard
    /// admission checks. Background quota is charged only on successful submit.
    pub fn submit<T, F>(&mut self, controller: &ResourceController, priority: Priority,
        working_bytes: usize, deadline: Option<Instant>, f: F)
        -> Result<ControlledJob<T>, AdaptiveSubmitError>
    where T: Send + 'static, F: FnOnce(&JobContext) -> Result<T, JobError> + Send + 'static {
        if priority == Priority::Background && self.remaining == 0 {
            return Err(AdaptiveSubmitError::Deferred);
        }
        let job = controller.submit_priority(priority, working_bytes, deadline, f)
            .map_err(AdaptiveSubmitError::Resource)?;
        if priority == Priority::Background { self.remaining -= 1; }
        Ok(job)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::{ResourceLimits, Workload};

    fn sample(q: usize, m: usize, ms: u64) -> PressureSample {
        PressureSample { latency: Some(Duration::from_millis(ms)), queued: q,
            queue_capacity: 100, memory_used: m, memory_limit: 100 }
    }
    fn policy() -> AdaptivePolicy {
        AdaptivePolicy::new(PolicyConfig::new(Duration::from_millis(16))).unwrap()
    }
    #[test]
    fn high_pressure_requires_two_samples_and_recovery_four() {
        let mut p = policy();
        assert_eq!(p.observe(sample(80, 0, 1)).unwrap().pressure, Pressure::Normal);
        assert_eq!(p.observe(sample(60, 0, 1)).unwrap().pressure, Pressure::Normal);
        assert_eq!(p.observe(sample(0, 80, 1)).unwrap().pressure, Pressure::Normal);
        assert_eq!(p.observe(sample(0, 0, 16)).unwrap().pressure, Pressure::Constrained);
        for _ in 0..3 { assert_eq!(p.observe(sample(50, 50, 8)).unwrap().pressure, Pressure::Constrained); }
        assert_eq!(p.observe(sample(50, 50, 8)).unwrap().pressure, Pressure::Normal);
    }
    #[test]
    fn critical_is_immediate_and_recovery_is_staged() {
        let mut p = policy();
        assert_eq!(p.observe(sample(0, 95, 1)).unwrap(), Decision { pressure: Pressure::Critical, background_remaining: 0 });
        for _ in 0..3 { assert_eq!(p.observe(sample(0, 0, 1)).unwrap().pressure, Pressure::Critical); }
        assert_eq!(p.observe(sample(0, 0, 1)).unwrap().pressure, Pressure::Constrained);
        for _ in 0..4 { p.observe(sample(0, 0, 1)).unwrap(); }
        assert_eq!(p.decision().pressure, Pressure::Normal);
        assert_eq!(p.observe(sample(0, 0, 32)).unwrap().pressure, Pressure::Critical);
    }
    #[test]
    fn invalid_input_does_not_refill_quota() {
        let mut p = policy();
        let before = p.decision();
        assert_eq!(p.observe(sample(101, 0, 1)), Err(PolicyError::InvalidSample));
        assert_eq!(p.decision(), before);
        assert!(matches!(AdaptivePolicy::new(PolicyConfig::new(Duration::ZERO)), Err(PolicyError::InvalidConfig)));
    }
    #[test]
    fn quota_and_actual_budget_preserve_interactive_submission() {
        let c = ResourceController::new_prioritized(
            ResourceLimits::for_workload(Workload::Hybrid, 100, 1)).unwrap();
        let mut p = policy();
        p.observe_controller(&c, Some(Duration::from_millis(16))).unwrap();
        p.observe_controller(&c, Some(Duration::from_millis(16))).unwrap();
        assert_eq!(p.decision().background_remaining, 1);
        assert!(matches!(p.submit(&c, Priority::Background, 101, None, |_| Ok(())),
            Err(AdaptiveSubmitError::Resource(_))));
        assert_eq!(p.decision().background_remaining, 1);
        assert_eq!(p.submit(&c, Priority::Background, 10, None, |_| Ok(7)).unwrap().wait(), Ok(7));
        assert!(matches!(p.submit(&c, Priority::Background, 0, None, |_| Ok(())), Err(AdaptiveSubmitError::Deferred)));
        assert_eq!(p.submit(&c, Priority::Interactive, 10, None, |_| Ok(9)).unwrap().wait(), Ok(9));
        assert_eq!(c.budget().used(), 0);
        let hold = c.budget().reserve(95).unwrap();
        assert_eq!(p.observe_controller(&c, None).unwrap().pressure, Pressure::Critical);
        drop(hold);
        assert!(matches!(p.submit(&c, Priority::Background, 0, None, |_| Ok(())), Err(AdaptiveSubmitError::Deferred)));
    }
    #[test]
    fn fifo_has_no_queue_snapshot() {
        let c = ResourceController::new(ResourceLimits::for_workload(Workload::Game, 100, 1)).unwrap();
        assert_eq!(policy().observe_controller(&c, None), Err(PolicyError::PriorityPoolRequired));
    }
}
