//! Host-side fixed-step accumulator with bounded catch-up.
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepPlan {
    pub steps: u32,
    pub dropped: Duration,
    pub remainder: Duration,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidStepConfig;

pub struct FixedStep {
    step: Duration,
    max_steps: u32,
    remainder: Duration,
}
impl FixedStep {
    pub fn new(step: Duration, max_steps: u32) -> Result<Self, InvalidStepConfig> {
        if step.is_zero() || max_steps == 0 { return Err(InvalidStepConfig); }
        Ok(Self { step, max_steps, remainder: Duration::ZERO })
    }
    pub fn step(&self) -> Duration { self.step }
    /// Drops excess whole steps after a stall to prevent a spiral of death.
    pub fn advance(&mut self, elapsed: Duration) -> StepPlan {
        let total = self.remainder.as_nanos() + elapsed.as_nanos();
        let unit = self.step.as_nanos();
        let whole = total / unit;
        let steps = whole.min(u128::from(self.max_steps)) as u32;
        let dropped = (whole - u128::from(steps)) * unit;
        self.remainder = nanos_to_duration(total % unit);
        StepPlan { steps, dropped: nanos_to_duration(dropped), remainder: self.remainder }
    }
}
fn nanos_to_duration(nanos: u128) -> Duration {
    let secs = nanos / 1_000_000_000;
    if secs > u128::from(u64::MAX) { return Duration::MAX; }
    Duration::new(secs as u64, (nanos % 1_000_000_000) as u32)
}
