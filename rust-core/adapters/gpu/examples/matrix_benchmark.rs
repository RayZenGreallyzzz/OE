//! Synchronous matrix compute reference timings. No performance thresholds.
//! Includes explicit host transfers separately from resident dispatch.
use oe_core::{
    budget::Budget,
    compute::ComputeBackend,
    device_buffer::{BufferBackend, CpuStorage, MatrixCompute, MatmulShape},
};
use oe_gpu::Gpu;
use std::{hint::black_box, time::Instant};

fn median(mut samples: Vec<u128>) -> u128 {
    samples.sort_unstable();
    samples[samples.len()/2]
}

fn run<B: MatrixCompute>(label: &str, backend: &B, shape: MatmulShape, repeats: usize) {
    let [al,bl,cl] = shape.lengths().unwrap();
    let input_a: Vec<f32> = (0..al).map(|i| (i%7) as f32-3.0).collect();
    let input_b: Vec<f32> = (0..bl).map(|i| (i%5) as f32-2.0).collect();
    let mut expected = vec![0.0;cl];
    for row in 0..shape.m {
        for col in 0..shape.n {
            for p in 0..shape.k {
                expected[row*shape.n+col] += input_a[row*shape.k+p]*input_b[p*shape.n+col];
            }
        }
    }
    let mut a = backend.allocate(al).unwrap();
    let mut b = backend.allocate(bl).unwrap();
    let mut c = backend.allocate(cl).unwrap();
    let mut out = vec![0.0;cl];
    let mut uploads = Vec::new();
    let mut kernels = Vec::new();
    let mut downloads = Vec::new();
    let mut totals = Vec::new();
    // One warm-up. Allocation and correctness comparison excluded from timings.
    for i in 0..=repeats {
        let start = Instant::now();
        backend.upload(&mut a,0,black_box(&input_a)).unwrap();
        backend.upload(&mut b,0,black_box(&input_b)).unwrap();
        let uploaded = Instant::now();
        backend.matmul_buffer(shape,&a,&b,&mut c).unwrap();
        let computed = Instant::now();
        backend.download(&c,0,black_box(&mut out)).unwrap();
        let finished = Instant::now();
        assert_eq!(out,expected);
        if i != 0 {
            uploads.push(uploaded.duration_since(start).as_nanos());
            kernels.push(computed.duration_since(uploaded).as_nanos());
            downloads.push(finished.duration_since(computed).as_nanos());
            totals.push(finished.duration_since(start).as_nanos());
        }
    }
    println!("{label},{},{},{},{repeats},{},{},{},{}",shape.m,shape.k,shape.n,
        median(uploads),median(kernels),median(downloads),median(totals));
}

fn main() {
    let mut software = false;
    let mut smoke = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--software" => software = true,
            "--smoke" => smoke = true,
            _ => panic!("usage: matrix_benchmark [--software] [--smoke]"),
        }
    }
    let budget = Budget::new(32*1024*1024);
    let cpu = CpuStorage::new(budget.clone());
    let gpu = Gpu::new(budget.clone(),software).expect("compute adapter required");
    let shape = if smoke { MatmulShape {m:9,k:7,n:11} } else { MatmulShape {m:128,k:96,n:160} };
    let repeats = if smoke {3} else {11};
    eprintln!("adapter={} kind={:?} os={} arch={} release={}",gpu.name(),gpu.kind(),
        std::env::consts::OS,std::env::consts::ARCH,!cfg!(debug_assertions));
    println!("backend,m,k,n,samples,median_upload_ns,median_kernel_ns,median_download_ns,median_total_ns");
    run("cpu_reference",&cpu,shape,repeats);
    assert_eq!(budget.used(),0);
    run("wgpu_adapter",&gpu,shape,repeats);
    assert_eq!(budget.used(),0);
    eprintln!("Matrix benchmark correctness checks passed.");
}
