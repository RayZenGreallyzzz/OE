use oe_core::{budget::Budget, jobs::{JobContext, JobError}, neural::BinaryNet, resources::{ResourceController, ResourceLimits, Workload}};

fn main() {
    let controller = ResourceController::new(
        ResourceLimits::for_host(Workload::Assistant, 1024 * 1024)
    ).expect("worker");
    let budget = controller.budget();
    // BinaryNet accounts for its own buffers through the shared budget.
    let job = controller.submit(0, None, move |ctx| train_xor(ctx, &budget))
        .expect("queue capacity");
    // CLI demo only: an interactive host should poll instead of blocking.
    job.wait().expect("training completed");
}

fn train_xor(ctx: &JobContext, budget: &Budget) -> Result<(), JobError> {
    let mut model=BinaryNet::new(2,8,12345,budget).expect("model");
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
