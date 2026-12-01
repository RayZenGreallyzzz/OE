//! Reproducible CPU reference benchmark. Run with --release; --smoke reduces work.
//! CSV output; timings are observational, correctness assertions are mandatory.
use oe_core::{
    assets::{Assets, Material, cube},
    budget::Budget,
    camera::Camera,
    compute::{ComputeBackend, Cpu},
    ecs::World,
    jobs::JobPool,
    math::{Quat, Transform, Vec3},
    render::{extract, MaterialId, MeshId, Renderable},
    software::Frame,
    tensor::Tensor,
};
use std::{hint::black_box, time::Instant};

#[derive(Debug, Clone, Copy)]
struct Config {
    samples: usize,
    entities: usize,
    vector: usize,
    matrix: usize,
    jobs: usize,
    pixels: u32,
}
impl Config {
    fn new(smoke: bool) -> Self {
        if smoke {
            Self { samples: 3, entities: 256, vector: 4096, matrix: 16, jobs: 8, pixels: 64 }
        } else {
            Self { samples: 11, entities: 32_768, vector: 262_144, matrix: 128, jobs: 32, pixels: 256 }
        }
    }
}

fn measure(name: &str, units: usize, samples: usize, mut work: impl FnMut()) {
    // One untimed warm-up, then independent wall-clock samples.
    work();
    let mut times = Vec::with_capacity(samples);
    for _ in 0..samples {
        let start = Instant::now();
        work();
        times.push(start.elapsed().as_nanos());
    }
    times.sort_unstable();
    let median = times[samples / 2];
    let p95 = times[(samples * 95).div_ceil(100) - 1];
    println!("{name},{units},{samples},{},{median},{p95},{}", times[0], times[samples - 1]);
}

#[derive(Clone, Copy)]
struct Position(u64);
struct Velocity(u64);

fn ecs(c: Config) {
    let mut world = World::new(c.entities);
    for _ in 0..c.entities {
        let e = world.spawn().unwrap();
        world.insert(e, Position(0)).unwrap();
        world.insert(e, Velocity(1)).unwrap();
    }
    // Measures pair query, not spawn, and mutation in the same sample.
    measure("ecs_query_update", c.entities, c.samples, || {
        let sum: u64 = world.query2::<Position, Velocity>().map(|(_, p, v)| p.0 + v.0).sum();
        black_box(sum);
        world.for_each_mut::<Position>(|_, p| p.0 += 1);
    });
    assert_eq!(world.query::<Position>().map(|(_, p)| p.0).sum::<u64>(),
        c.entities as u64 * (c.samples + 1) as u64);
    assert_eq!(world.query2::<Position, Velocity>().count(), c.entities);
}

fn cpu(c: Config, budget: &Budget) {
    let _reservation = budget.reserve(c.vector * 8).unwrap();
    let x = vec![2.0f32; c.vector];
    let mut y = vec![0.0f32; c.vector];
    measure("cpu_saxpy", c.vector, c.samples, || {
        Cpu.saxpy(3.0, black_box(&x), black_box(&mut y)).unwrap();
        black_box(&y);
    });
    assert!(y.iter().all(|&v| v == 6.0 * (c.samples + 1) as f32));
}

fn tensor(c: Config, budget: &Budget) {
    let mut a = Tensor::zeros(&[c.matrix, c.matrix], budget).unwrap();
    let mut b = Tensor::zeros(&[c.matrix, c.matrix], budget).unwrap();
    a.values_mut().fill(2.0);
    b.values_mut().fill(3.0);
    measure("tensor_matmul", c.matrix * c.matrix * c.matrix, c.samples, || {
        let out = black_box(&a).matmul(black_box(&b), budget).unwrap();
        black_box(out.values());
        // Correctness checked in each sample, including output allocation/free.
        assert!(out.values().iter().all(|&v| v == 6.0 * c.matrix as f32));
    });
}

fn jobs(c: Config) {
    let pool = JobPool::new(2, c.jobs).unwrap();
    measure("jobs_roundtrip", c.jobs, c.samples, || {
        let tasks: Vec<_> = (0..c.jobs)
            .map(|i| pool.submit_controlled(None, move |ctx| {
                ctx.checkpoint()?;
                Ok(black_box(i) * 2)
            }).unwrap()).collect();
        let sum: usize = tasks.into_iter().map(|j| j.wait().unwrap()).sum();
        assert_eq!(sum, c.jobs * (c.jobs - 1));
    });
}

fn render(c: Config, budget: &Budget) {
    let mut assets = Assets::new(budget.clone(), 2);
    let (vertices, indices) = cube();
    assets.add_mesh(MeshId(1), &vertices, &indices).unwrap();
    let color = [200, 100, 50, 255];
    assets.add_material(MaterialId(1), Material { color, texture: None }).unwrap();
    let mut world = World::new(1);
    let e = world.spawn().unwrap();
    world.insert(e, Transform {
        translation: Vec3::new(0.0, 0.0, -3.0),
        ..Transform::default()
    }).unwrap();
    world.insert(e, Renderable { mesh: MeshId(1), material: MaterialId(1), visible: true }).unwrap();
    let mut draws = Vec::new();
    assert!(!extract(&world, 1, &mut draws));
    assert_eq!(draws.len(), 1);
    let camera = Camera::perspective(Vec3::ZERO, Quat::IDENTITY, 1.0, 1.0, 0.1, 100.0).unwrap();
    let mut frame = Frame::new(c.pixels, c.pixels, budget).unwrap();
    measure("cpu_render", c.pixels as usize * c.pixels as usize, c.samples, || {
        frame.clear([0, 0, 0, 255]);
        frame.draw(&assets, &draws, camera.view_projection(), 12).unwrap();
        black_box(frame.rgba());
    });
    assert!(frame.rgba().chunks_exact(4).any(|p| p == color));
}

fn main() {
    let mut args = std::env::args().skip(1);
    let smoke = match args.next().as_deref() {
        None => false,
        Some("--smoke") => true,
        _ => panic!("usage: benchmark [--smoke]"),
    };
    assert!(args.next().is_none(), "usage: benchmark [--smoke]");
    let c = Config::new(smoke);
    let budget = Budget::new(32 * 1024 * 1024);
    eprintln!("OE benchmark: {c:?}; os={} arch={} logical_cpus={} debug_assertions={}",
        std::env::consts::OS, std::env::consts::ARCH,
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
        cfg!(debug_assertions));
    println!("case,units_per_sample,samples,min_ns,median_ns,p95_ns,max_ns");
    ecs(c);
    cpu(c, &budget);
    tensor(c, &budget);
    jobs(c);
    render(c, &budget);
    assert_eq!(budget.used(), 0, "tracked reservations must be released");
    eprintln!("All benchmark correctness checks passed.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn benchmark_smoke_checks_all_subsystems() {
        let c = Config::new(true);
        let budget = Budget::new(32 * 1024 * 1024);
        ecs(c);
        cpu(c, &budget);
        tensor(c, &budget);
        jobs(c);
        render(c, &budget);
        assert_eq!(budget.used(), 0);
    }
}
