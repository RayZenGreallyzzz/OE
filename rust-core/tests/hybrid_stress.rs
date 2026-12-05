//! Repeated mixed game/AI correctness under changing logical memory pressure.
//! No timing thresholds: this is a regression test, not a thermal endurance test.
use oe_core::{
    adaptive::{AdaptivePolicy, AdaptiveSubmitError, PolicyConfig, Pressure},
    jobs::Priority,
    resources::{ResourceController, ResourceLimits, Workload},
    tensor::Tensor, Stage,
};
use std::time::Duration;

#[test]
fn repeated_hybrid_pressure_and_recovery() {
    const ENTITIES: usize = 128;
    const CYCLES: usize = 100;
    const STEPS: usize = 16;
    const MEMORY: usize = 1024 * 1024;
    let mut limits = ResourceLimits::for_workload(Workload::Hybrid, MEMORY, 3);
    limits.workers = 2;
    limits.entity_slots = ENTITIES;
    limits.queue_capacity = 8;
    let mut controller = ResourceController::new_prioritized(limits).unwrap();
    let budget = controller.budget();
    let mut builder = controller.app_builder().unwrap();
    builder.add_system(Stage::Startup, 0, "spawn", |ctx| {
        for _ in 0..ENTITIES {
            let e = ctx.world.spawn().unwrap();
            ctx.world.insert(e, 0u64).unwrap();
        }
        Ok(())
    }).unwrap();
    builder.add_system(Stage::Update, 0, "game_tick", |ctx| {
        let frame = ctx.clock().frame();
        if frame == 1 {
            assert!(ctx.events.read::<u64>().is_empty());
        } else {
            assert_eq!(ctx.events.read::<u64>(), &[frame - 1]);
        }
        ctx.world.for_each_mut::<u64>(|_, v| *v += 1);
        ctx.events.send(frame)
    }).unwrap();
    let mut app = builder.build();
    app.start().unwrap();
    let mut policy = AdaptivePolicy::new(PolicyConfig::new(Duration::from_millis(16))).unwrap();
    let mut completed = 0usize;
    let mut deferred = 0usize;
    for _ in 0..CYCLES {
        for step in 0..STEPS {
            let percent = match step { 0..=1 => 85, 2..=3 => 96, _ => 0 };
            let hold = budget.reserve(MEMORY * percent / 100).unwrap();
            let d = policy.observe_controller(&controller, None).unwrap();
            let expected = match step {
                0 => Pressure::Normal,
                1 => Pressure::Constrained,
                2..=6 => Pressure::Critical,
                7..=10 => Pressure::Constrained,
                _ => Pressure::Normal,
            };
            assert_eq!(d.pressure, expected, "step {step}");
            let mut jobs = Vec::new();
            for _ in 0..5 {
                let budget = budget.clone();
                match policy.submit(&controller, Priority::Background, 0, None, move |ctx| {
                    ctx.checkpoint()?;
                    let a = Tensor::from_slice(&[2,2], &[1.,2.,3.,4.], &budget).unwrap();
                    let b = Tensor::from_slice(&[2,2], &[5.,6.,7.,8.], &budget).unwrap();
                    let c = a.matmul(&b, &budget).unwrap();
                    Ok(c.values() == [19.,22.,43.,50.])
                }) {
                    Ok(j) => jobs.push(j),
                    Err(AdaptiveSubmitError::Deferred) => deferred += 1,
                    Err(e) => panic!("unexpected admission error: {e:?}"),
                }
            }
            assert_eq!(jobs.len(), d.background_remaining);
            let interactive = policy.submit(&controller, Priority::Interactive, 64, None, |ctx| {
                ctx.checkpoint()?;
                Ok(42u32)
            }).unwrap();
            // The game tick can overlap the independent tensor jobs.
            app.tick(Duration::from_millis(16)).unwrap();
            assert_eq!(interactive.wait(), Ok(42));
            completed += jobs.len();
            for job in jobs { assert_eq!(job.wait(), Ok(true)); }
            assert_eq!(budget.used(), hold.bytes());
            assert_eq!(controller.queue_snapshot(), Some((0, 8)));
            drop(hold);
            assert_eq!(budget.used(), 0);
        }
    }
    assert_eq!(completed, CYCLES * 29);
    assert_eq!(deferred, CYCLES * (STEPS * 5 - 29));
    assert_eq!(app.context().clock().frame(), (CYCLES * STEPS) as u64);
    assert_eq!(app.context().world.query::<u64>().map(|(_,v)| *v).sum::<u64>(),
        (ENTITIES * CYCLES * STEPS) as u64);
    assert_eq!(app.runtime_profile().unwrap().tick().failures, 0);
    assert!(app.shutdown().is_empty());
    controller.close();
    assert_eq!(budget.used(), 0);
    println!("Hybrid regression: {} ticks, {completed} background jobs, {deferred} deferrals", CYCLES * STEPS);
}
