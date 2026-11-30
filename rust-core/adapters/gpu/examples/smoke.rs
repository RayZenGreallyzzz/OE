use oe_core::{budget::Budget,compute::ComputeBackend};
use oe_gpu::Gpu;
fn main() {
    let fallback=std::env::args().any(|a|a=="--software");
    let gpu=Gpu::new(Budget::new(1024*1024),fallback).expect("compute adapter required");
    let x=vec![3.0;129];let mut y=vec![1.0;129];
    gpu.saxpy(2.0,&x,&mut y).expect("dispatch");
    assert!(y.iter().all(|&v| (v-7.0).abs()<1e-5));
    println!("adapter: {} ({:?}), verified {} values",gpu.name(),gpu.kind(),y.len());
}
