//! Synchronous persistent f32 storage shared by CPU and optional GPU adapters.
//! Indices and lengths are in elements. Persistent SAXPY and matrix multiplication; no rendering yet.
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

/// Row-major, contiguous A[m,k], B[k,n], C[m,n] matrix multiplication.
/// All dimensions are positive and all buffer lengths must match exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatmulShape { pub m: usize, pub k: usize, pub n: usize }
impl MatmulShape {
    pub fn lengths(self) -> Result<[usize; 3], TransferError> {
        if self.m == 0 || self.k == 0 || self.n == 0 {
            return Err(TransferError::EmptyBuffer);
        }
        let lengths = [
            self.m.checked_mul(self.k).ok_or(TransferError::SizeOverflow)?,
            self.k.checked_mul(self.n).ok_or(TransferError::SizeOverflow)?,
            self.m.checked_mul(self.n).ok_or(TransferError::SizeOverflow)?,
        ];
        for len in lengths { storage_bytes(len)?; }
        Ok(lengths)
    }
    pub fn validate(self, lengths: [usize; 3]) -> Result<(), TransferError> {
        if self.lengths()? != lengths { return Err(TransferError::LengthMismatch); }
        Ok(())
    }
}

/// Separate extension trait: existing PersistentCompute implementations
/// do not have to implement matrix multiplication.
/// C is overwritten, A and B are preserved. No implicit host transfers.
/// Floating-point rounding may differ across backends.
pub trait MatrixCompute: BufferBackend {
    fn matmul_buffer(&self, shape: MatmulShape, a: &Self::Buffer, b: &Self::Buffer,
        c: &mut Self::Buffer) -> Result<(), TransferError>;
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

impl MatrixCompute for CpuStorage {
    fn matmul_buffer(&self, shape: MatmulShape, a: &FloatBuffer, b: &FloatBuffer,
        c: &mut FloatBuffer) -> Result<(), TransferError>
    {
        shape.validate([a.len(), b.len(), c.len()])?;
        let a = a.as_slice();
        let b = b.as_slice();
        let c = c.as_mut_slice();
        for row in 0..shape.m {
            for col in 0..shape.n {
                let mut sum = 0.0;
                for p in 0..shape.k {
                    sum += a[row * shape.k + p] * b[p * shape.n + col];
                }
                c[row * shape.n + col] = sum;
            }
        }
        Ok(())
    }
}

/// Shared rectangular matrix protocol. Small integer values have exact f32
/// results; non-multiple-of-eight shapes also exercise GPU edge workgroups.
pub fn verify_matrix_compute<B: MatrixCompute>(backend: &B) -> Result<(), TransferError> {
    let shape = MatmulShape { m: 9, k: 7, n: 11 };
    let [al, bl, cl] = shape.lengths()?;
    let mut a = backend.allocate(al)?;
    let mut b = backend.allocate(bl)?;
    let mut c = backend.allocate(cl)?;
    let mut next = backend.allocate(al)?;
    let mut d = backend.allocate(bl)?;
    let av: [f32; 63] = std::array::from_fn(|i| (i % 9) as f32 - 4.0);
    let bv: [f32; 77] = std::array::from_fn(|i| (i % 7) as f32 - 3.0);
    let dv: [f32; 77] = std::array::from_fn(|i| (i % 5) as f32 - 2.0);
    backend.upload(&mut a, 0, &av)?;
    backend.upload(&mut b, 0, &bv)?;
    backend.upload(&mut d, 0, &dv)?;
    backend.upload(&mut c, 0, &[99.0; 99])?;
    let mut expected = [0.0; 99];
    for row in 0..shape.m {
        for col in 0..shape.n {
            for p in 0..shape.k {
                expected[row * shape.n + col] += av[row * shape.k + p] * bv[p * shape.n + col];
            }
        }
    }
    backend.matmul_buffer(shape, &a, &b, &mut c)?;
    backend.matmul_buffer(shape, &a, &b, &mut c)?;
    // Chain another rectangular multiplication on resident C. D is 11x7.
    let chained = MatmulShape { m: 9, k: 11, n: 7 };
    backend.matmul_buffer(chained, &c, &d, &mut next)?;
    let mut expected_next = [0.0; 63];
    for row in 0..9 {
        for col in 0..7 {
            for p in 0..11 { expected_next[row*7+col] += expected[row*11+p] * dv[p*7+col]; }
        }
    }
    if backend.matmul_buffer(shape, &a, &d, &mut next) != Err(TransferError::LengthMismatch)
        || backend.matmul_buffer(MatmulShape {m:0,k:7,n:11}, &a, &b, &mut c)
            != Err(TransferError::EmptyBuffer)
    {
        return Err(TransferError::Backend("invalid matrix shape accepted".into()));
    }
    let mut actual = [0.0; 99];
    let mut actual_next = [0.0; 63];
    let mut actual_b = [0.0; 77];
    backend.download(&c, 0, &mut actual)?;
    backend.download(&next, 0, &mut actual_next)?;
    if actual != expected || actual_next != expected_next {
        return Err(TransferError::Backend("persistent matmul mismatch".into()));
    }
    backend.download(&a, 0, &mut actual_next)?;
    backend.download(&b, 0, &mut actual_b)?;
    if actual_next != av || actual_b != bv {
        return Err(TransferError::Backend("matmul modified input".into()));
    }
    Ok(())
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
    fn matrix_protocol_and_raii() {
        let budget = Budget::new(4096);
        verify_matrix_compute(&CpuStorage::new(budget.clone())).unwrap();
        assert_eq!(budget.used(), 0);
    }
    #[test]
    fn matrix_shapes_reject_overflow_and_invalid_dimensions() {
        assert_eq!(MatmulShape {m:0,k:1,n:1}.lengths(), Err(TransferError::EmptyBuffer));
        assert_eq!(MatmulShape {m:usize::MAX,k:2,n:1}.lengths(), Err(TransferError::SizeOverflow));
        assert_eq!(MatmulShape {m:usize::MAX/2,k:1,n:1}.lengths(), Err(TransferError::SizeOverflow));
        assert_eq!(MatmulShape {m:2,k:3,n:4}.lengths(), Ok([6,12,8]));
        assert_eq!(MatmulShape {m:2,k:3,n:4}.validate([6,12,7]), Err(TransferError::LengthMismatch));
    }
    #[test]
    fn known_matrix_product_overwrites_and_needs_no_extra_cpu_budget() {
        let budget = Budget::new(44);
        let cpu = CpuStorage::new(budget.clone());
        let mut a = cpu.allocate(6).unwrap();
        let mut b = cpu.allocate(3).unwrap();
        let mut c = cpu.allocate(2).unwrap();
        cpu.upload(&mut a,0,&[1.,2.,3.,4.,5.,6.]).unwrap();
        cpu.upload(&mut b,0,&[2.,-1.,3.]).unwrap();
        cpu.upload(&mut c,0,&[100.,100.]).unwrap();
        cpu.matmul_buffer(MatmulShape {m:2,k:3,n:1},&a,&b,&mut c).unwrap();
        assert_eq!(c.as_slice(), &[9.,21.]);
        assert_eq!(budget.used(),44);
    }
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
