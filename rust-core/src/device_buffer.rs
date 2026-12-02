//! Synchronous persistent f32 storage shared by CPU and optional GPU adapters.
//! Indices and lengths are in elements. Persistent SAXPY is supported; no rendering yet.
use crate::{budget::{Budget, BudgetExceeded}, buffer::{BufferError, FloatBuffer}, compute::{Cpu, DeviceKind}};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferError {
    EmptyBuffer, SizeOverflow, OutOfBounds, ForeignBuffer, DeviceLimit, LengthMismatch,
    Budget(BudgetExceeded), Host(BufferError), Backend(String),
}

/// Shared checked range semantics. Empty ranges at the end are allowed.
pub fn checked_range(total: usize, offset: usize, count: usize)
    -> Result<std::ops::Range<usize>, TransferError>
{
    let end = offset.checked_add(count).ok_or(TransferError::SizeOverflow)?;
    if end > total { return Err(TransferError::OutOfBounds); }
    Ok(offset..end)
}

pub fn storage_bytes(len: usize) -> Result<usize, TransferError> {
    if len == 0 { return Err(TransferError::EmptyBuffer); }
    len.checked_mul(4).ok_or(TransferError::SizeOverflow)
}

/// Persistent storage, with a backend-specific owning handle. Allocation is
/// zero-initialized. Transfers complete before returning; use a worker thread.
/// A backend may reject handles created by another instance.
pub trait BufferBackend {
    type Buffer;
    fn buffer_device_kind(&self) -> DeviceKind;
    fn allocate(&self, len: usize) -> Result<Self::Buffer, TransferError>;
    fn buffer_len(&self, buffer: &Self::Buffer) -> usize;
    fn upload(&self, buffer: &mut Self::Buffer, offset: usize, values: &[f32])
        -> Result<(), TransferError>;
    fn download(&self, buffer: &Self::Buffer, offset: usize, output: &mut [f32])
        -> Result<(), TransferError>;
}

/// Compute operations on existing owning buffers. No implicit host transfer.
/// Synchronous completion; use a worker thread. Inputs and output must have
/// identical lengths. Rust borrowing prevents aliasing x and y.
pub trait PersistentCompute: BufferBackend {
    /// y[i] += alpha * x[i]. Validation failure before dispatch leaves y unchanged.
    /// Backend/device failure after dispatch has no rollback guarantee.
    fn saxpy_buffer(&self, alpha: f32, x: &Self::Buffer, y: &mut Self::Buffer)
        -> Result<(), TransferError>;
}

/// CPU storage implementation. The separate existing Cpu compute API remains
/// unchanged. A host buffer is portable between CPU storage instances.
pub struct CpuStorage {
    budget: Budget,
}
impl CpuStorage {
    pub fn new(budget: Budget) -> Self { Self { budget } }
    pub fn compute(&self) -> Cpu { Cpu }
}
impl BufferBackend for CpuStorage {
    type Buffer = FloatBuffer;
    fn buffer_device_kind(&self) -> DeviceKind { DeviceKind::Cpu }
    fn allocate(&self, len: usize) -> Result<Self::Buffer, TransferError> {
        storage_bytes(len)?;
        FloatBuffer::zeros(len, &self.budget).map_err(TransferError::Host)
    }
    fn buffer_len(&self, buffer: &Self::Buffer) -> usize { buffer.len() }
    fn upload(&self, buffer: &mut Self::Buffer, offset: usize, values: &[f32])
        -> Result<(), TransferError>
    {
        let range = checked_range(buffer.len(), offset, values.len())?;
        buffer.as_mut_slice()[range].copy_from_slice(values);
        Ok(())
    }
    fn download(&self, buffer: &Self::Buffer, offset: usize, output: &mut [f32])
        -> Result<(), TransferError>
    {
        let range = checked_range(buffer.len(), offset, output.len())?;
        output.copy_from_slice(&buffer.as_slice()[range]);
        Ok(())
    }
}

impl PersistentCompute for CpuStorage {
    fn saxpy_buffer(&self, alpha: f32, x: &FloatBuffer, y: &mut FloatBuffer)
        -> Result<(), TransferError>
    {
        if x.len() != y.len() { return Err(TransferError::LengthMismatch); }
        for (&a, b) in x.as_slice().iter().zip(y.as_mut_slice()) { *b += alpha * a; }
        Ok(())
    }
}

/// Cross-backend correctness check: odd length, repeated dispatches, signed
/// inputs, unchanged source and explicit mismatched-length rejection.
pub fn verify_persistent_compute<B: PersistentCompute>(backend: &B) -> Result<(), TransferError> {
    const N: usize = 129;
    let mut x = backend.allocate(N)?;
    let mut y = backend.allocate(N)?;
    let short = backend.allocate(1)?;
    let input: [f32; N] = std::array::from_fn(|i| (i % 17) as f32 - 8.0);
    let initial: [f32; N] = std::array::from_fn(|i| (i % 5) as f32 * 0.25);
    let mut expected = initial;
    backend.upload(&mut x, 0, &input)?;
    backend.upload(&mut y, 0, &initial)?;
    for alpha in [2.0, -0.5, 0.0, 1.25] {
        backend.saxpy_buffer(alpha, &x, &mut y)?;
        for (&a, b) in input.iter().zip(expected.iter_mut()) { *b += alpha * a; }
    }
    if backend.saxpy_buffer(1.0, &short, &mut y) != Err(TransferError::LengthMismatch) {
        return Err(TransferError::Backend("mismatched kernel length accepted".into()));
    }
    let mut actual = [0.0; N];
    backend.download(&y, 0, &mut actual)?;
    if actual != expected {
        return Err(TransferError::Backend("persistent SAXPY result mismatch".into()));
    }
    backend.download(&x, 0, &mut actual)?;
    if actual != input {
        return Err(TransferError::Backend("persistent SAXPY modified source".into()));
    }
    Ok(())
}

/// Shared smoke protocol for any backend. No timing or hardware claims.
pub fn verify_transfers<B: BufferBackend>(backend: &B) -> Result<(), TransferError> {
    let mut b = backend.allocate(8)?;
    if backend.buffer_len(&b) != 8 {
        return Err(TransferError::Backend("incorrect buffer length".into()));
    }
    let mut values = [1.0; 8];
    backend.download(&b, 0, &mut values)?;
    if values != [0.0; 8] {
        return Err(TransferError::Backend("buffer not zero initialized".into()));
    }
    backend.upload(&mut b, 2, &[1.5, -2.0, 3.25])?;
    backend.upload(&mut b, 3, &[9.0])?;
    backend.upload(&mut b, 8, &[])?;
    backend.download(&b, 8, &mut [])?;
    backend.download(&b, 0, &mut values)?;
    if values != [0.0, 0.0, 1.5, 9.0, 3.25, 0.0, 0.0, 0.0] {
        return Err(TransferError::Backend("incorrect transfer contents".into()));
    }
    let mut partial = [0.0; 2];
    backend.download(&b, 3, &mut partial)?;
    if partial != [9.0, 3.25] {
        return Err(TransferError::Backend("incorrect partial read".into()));
    }
    if backend.upload(&mut b, 7, &[1.0, 2.0]) != Err(TransferError::OutOfBounds)
        || backend.download(&b, usize::MAX, &mut [0.0; 2]) != Err(TransferError::SizeOverflow)
        || backend.download(&b, 9, &mut []) != Err(TransferError::OutOfBounds)
    {
        return Err(TransferError::Backend("invalid range accepted".into()));
    }
    backend.download(&b, 0, &mut values)?;
    if values != [0.0, 0.0, 1.5, 9.0, 3.25, 0.0, 0.0, 0.0] {
        return Err(TransferError::Backend("rejected transfer modified data".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persistent_compute_protocol_and_raii() {
        let budget = Budget::new(4096);
        verify_persistent_compute(&CpuStorage::new(budget.clone())).unwrap();
        assert_eq!(budget.used(), 0);
    }
    #[test]
    fn cpu_kernel_requires_no_additional_payload_budget() {
        let budget = Budget::new(16);
        let cpu = CpuStorage::new(budget.clone());
        let mut x = cpu.allocate(2).unwrap();
        let mut y = cpu.allocate(2).unwrap();
        cpu.upload(&mut x, 0, &[2.0, -3.0]).unwrap();
        cpu.saxpy_buffer(2.0, &x, &mut y).unwrap();
        cpu.saxpy_buffer(-0.5, &x, &mut y).unwrap();
        assert_eq!(y.as_slice(), &[3.0, -4.5]);
        assert_eq!(budget.used(), 16);
    }
    #[test]
    fn shared_protocol_and_raii() {
        let budget = Budget::new(128);
        verify_transfers(&CpuStorage::new(budget.clone())).unwrap();
        assert_eq!(budget.used(), 0);
    }
    #[test]
    fn reject_invalid_allocations_before_reserving() {
        let b = Budget::new(16);
        let cpu = CpuStorage::new(b.clone());
        assert!(matches!(cpu.allocate(0), Err(TransferError::EmptyBuffer)));
        assert!(matches!(cpu.allocate(usize::MAX), Err(TransferError::SizeOverflow)));
        let data = cpu.allocate(4).unwrap();
        assert_eq!(b.used(), 16);
        assert!(matches!(cpu.allocate(1), Err(TransferError::Host(BufferError::Budget(_)))));
        assert_eq!(b.used(), 16);
        drop(data);
        assert_eq!(b.used(), 0);
    }
    #[test]
    fn host_buffer_portability_and_partial_transfers() {
        let b = Budget::new(16);
        let a = CpuStorage::new(b.clone());
        let c = CpuStorage::new(Budget::new(0));
        let mut data = a.allocate(4).unwrap();
        c.upload(&mut data, 1, &[7.0, 8.0]).unwrap();
        let mut out = [0.0; 2];
        a.download(&data, 1, &mut out).unwrap();
        assert_eq!(out, [7.0, 8.0]);
        assert_eq!(b.used(), 16);
    }
}
