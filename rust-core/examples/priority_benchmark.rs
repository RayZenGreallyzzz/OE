//! Compare FIFO and weighted dispatch on the same mixed workload.
//! Release-only reference timings; no pass/fail timing thresholds.
use oe_core::{
    compute::{ComputeBackend, Cpu}, ecs::World,
    jobs::Priority,
    resources::{ResourceController, ResourceLimits, Workload},
    tensor::Tensor,
};
use std::{
    hint::black_box,
    sync::{atomic::{AtomicUsize, Ordering}, mpsc, Arc, OnceLock},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class { Interactive, Normal, Background }
impl Class {
    fn priority(self) -> Priority {
        match self {
            Self::Interactive => Priority::Interactive,
            Self::Normal => Priority::Normal,
            Self::Background => Priority::Background,
        }
    }
    fn name(self) -> &'static str {
        match self { Self::Interactive => "interactive", Self::Normal => "normal", Self::Background => "background" }
    }
}

#[derive(Debug)]
struct Sample { class: Class, id: usize, rank: usize, start_ns: u128, finish_ns: u128 }

fn run_batch(prioritized: bool, workers: usize, smoke: bool) -> Vec<Sample> {
    let mut limits = ResourceLimits::for_workload(Workload::Hybrid, 32 * 1024 * 1024, workers);
    limits.workers = workers;
    limits.queue_capacity = 14;
    let controller = if prioritized { ResourceController::new_prioritized(limits) }
        else { ResourceController::new(limits) }.unwrap();

    // Occupy every worker while filling an identical queue for both policies.
    // A separate release channel per blocker avoids serial receive locks.
    let (ready_tx, ready_rx) = mpsc::channel();
    let mut blockers = Vec::new();
    let mut releases = Vec::new();
    for _ in 0..workers {
        let (tx, rx) = mpsc::channel();
        let ready = ready_tx.clone();
        let priority = if prioritized { Priority::Background } else { Priority::Normal };
        blockers.push(controller.submit_priority(priority, 0, None, move |_| {
            ready.send(()).unwrap();
            rx.recv_timeout(Duration::from_secs(10)).unwrap();
            Ok(())
        }).unwrap());
        releases.push(tx);
    }
    for _ in 0..workers { ready_rx.recv_timeout(Duration::from_secs(10)).unwrap(); }

    let start = Arc::new(OnceLock::<Instant>::new());
    let rank = Arc::new(AtomicUsize::new(0));
    let mut jobs = Vec::new();
    // Intentionally queue background first, then normal, then interactive.
    for (class, count) in [(Class::Background, 2), (Class::Normal, 4), (Class::Interactive, 8)] {
        for id in 0..count {
            let start = start.clone();
            let rank = rank.clone();
            let budget = controller.budget();
            let priority = if prioritized { class.priority() } else { Priority::Normal };
            jobs.push(controller.submit_priority(priority, 0, None, move |ctx| {
                let gate = *start.get().expect("gate published before releasing workers");
                let rank = rank.fetch_add(1, Ordering::Relaxed);
                let start_ns = gate.elapsed().as_nanos();
                ctx.checkpoint()?;
                match class {
                    Class::Interactive => {
                        // A small game-like ECS query/update workload.
                        let n = if smoke { 32 } else { 256 };
                        let mut world = World::new(n);
                        for _ in 0..n {
                            let e = world.spawn().unwrap();
                            world.insert(e, 1u32).unwrap();
                        }
                        world.for_each_mut::<u32>(|_, x| *x += 1);
                        let sum: usize = world.query::<u32>().map(|(_, x)| *x as usize).sum();
                        assert_eq!(black_box(sum), n * 2);
                    }
                    Class::Normal => {
                        let mut y = [1.0f32; 1024];
                        let x = [2.0f32; 1024];
                        Cpu.saxpy(3.0, black_box(&x), black_box(&mut y)).unwrap();
                        assert!(y.iter().all(|&x| x == 7.0));
                    }
                    Class::Background => {
                        // AI-like reference tensor work; no LLM or GPU claim.
                        let n = if smoke { 16 } else { 128 };
                        let mut a = Tensor::zeros(&[n,n], &budget).unwrap();
                        let mut b = Tensor::zeros(&[n,n], &budget).unwrap();
                        a.values_mut().fill(2.0);
                        b.values_mut().fill(3.0);
                        for _ in 0..if smoke { 1 } else { 4 } {
                            ctx.checkpoint()?;
                            let out = a.matmul(&b, &budget).unwrap();
                            assert!(black_box(out.values()).iter().all(|&x| x == 6.0 * n as f32));
                        }
                    }
                }
                Ok(Sample { class, id, rank, start_ns, finish_ns: gate.elapsed().as_nanos() })
            }).unwrap());
        }
    }
    start.set(Instant::now()).unwrap();
    for release in releases { release.send(()).unwrap(); }
    for blocker in blockers { blocker.wait().unwrap(); }
    let mut samples: Vec<_> = jobs.into_iter().map(|job| job.wait().unwrap()).collect();
    samples.sort_by_key(|s| s.rank);
    assert_eq!(samples.len(), 14);
    for (i, s) in samples.iter().enumerate() {
        assert_eq!(s.rank, i);
        assert!(s.finish_ns >= s.start_ns);
    }
    if workers == 1 {
        let expected = if prioritized {
            [Class::Interactive, Class::Interactive, Class::Interactive, Class::Interactive,
             Class::Normal, Class::Normal, Class::Background,
             Class::Interactive, Class::Interactive, Class::Interactive, Class::Interactive,
             Class::Normal, Class::Normal, Class::Background]
        } else {
            [Class::Background, Class::Background, Class::Normal, Class::Normal,
             Class::Normal, Class::Normal, Class::Interactive, Class::Interactive,
             Class::Interactive, Class::Interactive, Class::Interactive, Class::Interactive,
             Class::Interactive, Class::Interactive]
        };
        assert!(samples.iter().map(|s| s.class).eq(expected));
        for class in [Class::Interactive, Class::Normal, Class::Background] {
            assert!(samples.iter().filter(|s| s.class == class).map(|s| s.id)
                .eq(0..samples.iter().filter(|s| s.class == class).count()));
        }
    }
    assert_eq!(controller.budget().used(), 0);
    samples
}

fn main() {
    let smoke = match std::env::args().nth(1).as_deref() {
        None => false, Some("--smoke") => true, _ => panic!("usage: priority_benchmark [--smoke]"),
    };
    assert!(std::env::args().count() <= 2);
    let repeats = if smoke { 2 } else { 11 };
    eprintln!("OE mixed benchmark os={} arch={} release={} repeats={repeats}", std::env::consts::OS,
        std::env::consts::ARCH, !cfg!(debug_assertions));
    println!("policy,workers,repeat,class,task_id,start_rank,start_ns,finish_ns");
    for workers in [1,2] {
        for prioritized in [false,true] { black_box(run_batch(prioritized, workers, smoke)); }
        for repeat in 0..repeats {
            // Alternate order to reduce systematic warm-cache bias.
            for prioritized in [repeat % 2 != 0, repeat % 2 == 0] {
                let policy = if prioritized { "weighted" } else { "fifo" };
                for s in run_batch(prioritized, workers, smoke) {
                    println!("{policy},{workers},{repeat},{},{},{},{},{}",
                        s.class.name(), s.id, s.rank, s.start_ns, s.finish_ns);
                }
            }
        }
    }
    eprintln!("All mixed benchmark correctness checks passed.");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_workload_checks_both_policies_and_worker_counts() {
        for workers in [1,2] {
            for prioritized in [false,true] {
                assert_eq!(run_batch(prioritized, workers, true).len(), 14);
            }
        }
    }
}
