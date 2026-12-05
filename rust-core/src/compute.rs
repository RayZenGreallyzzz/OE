//! Small synchronous compute contract for future device backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind { Cpu, Gpu }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComputeError { LengthMismatch, Unavailable, Backend(String) }

/// Host slices are used at this stage; this is not yet a GPU buffer API.
/// The CPU backend defines reference semantics for future implementations.
pub trait ComputeBackend: Send + Sync {
    fn name(&self) -> &str;
    fn kind(&self) -> DeviceKind;
    fn saxpy(&self, alpha: f32, x: &[f32], y: &mut [f32]) -> Result<(), ComputeError>;
}

#[derive(Default)]
pub struct Cpu;
impl ComputeBackend for Cpu {
    fn name(&self) -> &str { "cpu-reference" }
    fn kind(&self) -> DeviceKind { DeviceKind::Cpu }
    fn saxpy(&self, alpha: f32, x: &[f32], y: &mut [f32]) -> Result<(), ComputeError> {
        if x.len() != y.len() { return Err(ComputeError::LengthMismatch); }
        for (&x, y) in x.iter().zip(y.iter_mut()) { *y += alpha * x; }
        Ok(())
    }
}
