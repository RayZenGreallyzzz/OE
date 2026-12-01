//! Headless entity simulation plus background computation.
use oe_core::{budget::Budget, jobs::JobPool, fixed_step::FixedStep, AppBuilder, Stage};
use std::time::Duration;

struct Position(f32);
struct Velocity(f32);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut builder = AppBuilder::with_world_limit(1024);
    builder.add_system(Stage::Startup, 0, "spawn", |ctx| {
        for i in 0..100 {
            let e = ctx.world.spawn().expect("entity capacity");
            ctx.world.insert(e, Position(i as f32)).expect("live entity");
            ctx.world.insert(e, Velocity(2.0)).expect("live entity");
        }
        Ok(())
    })?;
    builder.add_system(Stage::Update, 0, "move", |ctx| {
        let dt = ctx.clock().delta().as_secs_f32();
        // Snapshot read-only pairs before mutating the world.
        let changes: Vec<_> = ctx.world.query2::<Position, Velocity>()
            .map(|(e, p, v)| (e, p.0 + v.0 * dt)).collect();
        for (e, value) in changes {
            ctx.world.get_mut::<Position>(e).expect("live entity").0 = value;
        }
        Ok(())
    })?;
    let mut app = builder.build();
    app.start()?;
    let mut fixed = FixedStep::new(Duration::from_millis(10), 4).expect("valid step");
    for _ in 0..10 {
        let plan = fixed.advance(Duration::from_millis(10));
        for _ in 0..plan.steps { app.tick(fixed.step())?; }
    }

    let budget = Budget::new(4096);
    let reservation = budget.reserve(100 * std::mem::size_of::<f32>()).expect("memory budget");
    let snapshot: Vec<_> = app.context().world.query::<Position>().map(|(_, p)| p.0).collect();
    let pool = JobPool::new(2, 4)?;
    let job = pool.submit_controlled(None, move |ctx| {
        let mut sum = 0.0f32;
        for chunk in snapshot.chunks(32) {
            ctx.checkpoint()?;
            sum += chunk.iter().sum::<f32>();
        }
        drop(snapshot);
        drop(reservation);
        Ok(sum)
    }).expect("queue capacity");
    println!("entities={}, sum={:.2}", app.context().world.len(), job.wait().expect("job completed"));
    println!("tracked bytes after job: {}", budget.used());
    assert!(app.shutdown().is_empty());
    Ok(())
}
