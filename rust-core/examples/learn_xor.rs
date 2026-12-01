use oe_core::{budget::Budget, jobs::{JobContext, JobError, JobPool}, neural::BinaryNet};

fn main() {
    let pool = JobPool::new(1, 1).expect("worker");
    let job = pool.submit_controlled(None, train_xor).expect("queue capacity");
    // CLI demo only: an interactive host should poll instead of blocking.
    job.wait().expect("training completed");
}

fn train_xor(ctx: &JobContext) -> Result<(), JobError> {
    let budget=Budget::new(1024*1024);
    let mut model=BinaryNet::new(2,8,12345,&budget).expect("model");
    let samples=[([0.,0.],0.),([0.,1.],1.),([1.,0.],1.),([1.,1.],0.)];
    let loss=|m:&mut BinaryNet|samples.iter().map(|(x,y)|m.loss(x,*y).unwrap()).sum::<f32>()/4.;
    let initial=loss(&mut model);
    for _ in 0..3000 {
        ctx.checkpoint()?;
        for (x,y) in samples { model.train(&x,y,0.1).expect("SGD"); }
    }
    let final_loss=loss(&mut model);
    println!("XOR BCE: {initial:.5} -> {final_loss:.5}");
    for (x,y) in samples{
        let p=model.predict(&x).unwrap();
        println!("{x:?}: {p:.5} target {y}");
        assert!((p-y).abs()<0.1);
    }
    assert!(final_loss<initial);
    Ok(())
}
