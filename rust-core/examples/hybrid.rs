use oe_core::{AppBuilder, Module, Result, Stage};
use std::time::Duration;

struct Position(i32);
struct Observation(i32);
struct MoveCommand(i32);
struct Game;
struct Agent;

impl Module for Game {
    fn name(&self) -> &str { "game" }
    fn install(&self, b: &mut AppBuilder) -> Result {
        b.add_resource(Position(0))?;
        b.add_system(Stage::Startup, 0, "game.initial", |ctx| {
            ctx.events.send(Observation(0))?;
            Ok(())
        })?;
        b.add_system(Stage::Update, 0, "game.move", |ctx| {
            let dx: i32 = ctx.events.read::<MoveCommand>().iter().map(|m| m.0).sum();
            ctx.resources.get_mut::<Position>()?.0 += dx;
            Ok(())
        })?;
        b.add_system(Stage::PostUpdate, 0, "game.observe", |ctx| {
            let x = ctx.resources.get::<Position>()?.0;
            ctx.events.send(Observation(x))?;
            println!("tick {}: position {x}", ctx.clock().frame());
            Ok(())
        })
    }
}

impl Module for Agent {
    fn name(&self) -> &str { "agent-demo" }
    fn install(&self, b: &mut AppBuilder) -> Result {
        // Rule-based agent, not a neural network.
        b.add_system(Stage::Update, 10, "agent.decide", |ctx| {
            let step = ctx.events.read::<Observation>().last()
                .map(|o| (3 - o.0).clamp(-1, 1));
            if let Some(dx) = step { ctx.events.send(MoveCommand(dx))?; }
            Ok(())
        })
    }
}

fn main() -> Result {
    let mut app = AppBuilder::new().with_runtime_profile(16).with_module(Game)?.with_module(Agent)?.build();
    let result = (|| -> Result {
        app.start()?;
        for _ in 0..8 { app.tick(Duration::from_millis(16))?; }
        Ok(())
    })();
    let errors = app.shutdown();
    if let Some(p) = app.runtime_profile() {
        let tick = p.tick();
        println!("profile: ticks={}, failures={}, total={:?}, max={:?}",
            tick.timing.samples, tick.failures, tick.timing.total, tick.timing.max);
        let mut systems: Vec<_> = p.systems().collect();
        systems.sort_by(|a, b| a.0.cmp(b.0));
        for (name, stats) in systems {
            println!("  {name}: calls={}, failures={}, total={:?}",
                stats.timing.samples, stats.failures, stats.timing.total);
        }
    }
    result?;
    if let Some(error) = errors.into_iter().next() { return Err(error); }
    Ok(())
}
