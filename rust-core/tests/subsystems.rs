use oe_core::{
    budget::Budget,
    compute::{ComputeBackend, ComputeError, Cpu, DeviceKind},
    ecs::{World, WorldError},
    fixed_step::FixedStep,
    jobs::{JobError, JobPool, SubmitError},
    AppBuilder, Stage,
};
use std::{sync::{mpsc, Arc, Barrier}, time::Duration};

#[derive(Debug, PartialEq)]
struct Position(i32);
struct Velocity(i32);

#[test]
fn entity_lifecycle_and_components() {
    let mut world = World::new(2);
    let a = world.spawn().unwrap();
    let b = world.spawn().unwrap();
    assert_eq!(world.spawn(), Err(WorldError::Capacity));
    assert_eq!(world.insert(a, Position(1)).unwrap(), None);
    assert_eq!(world.insert(a, Position(2)).unwrap(), Some(Position(1)));
    world.insert(b, Position(4)).unwrap();
    world.insert(a, Velocity(3)).unwrap();
    let values: Vec<_> = world.query2::<Position, Velocity>()
        .map(|(e, p, v)| (e, p.0 + v.0)).collect();
    assert_eq!(values, vec![(a, 5)]);
    world.for_each_mut::<Position>(|_, p| p.0 += 1);
    assert_eq!(world.get::<Position>(b), Some(&Position(5)));
    assert_eq!(world.remove::<Position>(b), Some(Position(5)));
    world.despawn(a).unwrap();
    let replacement = world.spawn().unwrap();
    assert_eq!(replacement.index(), a.index());
    assert_ne!(replacement.generation(), a.generation());
    assert!(!world.is_alive(a));
    assert!(world.get::<Velocity>(replacement).is_none());
    assert_eq!(world.insert(a, Position(8)), Err(WorldError::DeadEntity));
    assert_eq!(world.len(), 2);
    assert!(world.query::<Position>().next().is_none());
    let mut other = World::new(1);
    let foreign = other.spawn().unwrap();
    assert!(!world.is_alive(foreign));
}

#[test]
fn world_is_integrated_into_runtime() {
    let mut b = AppBuilder::with_world_limit(1);
    b.add_system(Stage::Startup, 0, "spawn", |c| {
        let e = c.world.spawn().unwrap();
        c.world.insert(e, Position(0)).unwrap();
        Ok(())
    }).unwrap();
    b.add_system(Stage::Update, 0, "advance", |c| {
        c.world.for_each_mut::<Position>(|_, p| p.0 += 1);
        Ok(())
    }).unwrap();
    let mut app = b.build();
    app.start().unwrap();
    app.tick(Duration::from_millis(16)).unwrap();
    assert_eq!(app.context().world.query::<Position>().next().unwrap().1.0, 1);
    assert!(app.shutdown().is_empty());
}

#[test]
fn memory_budget_releases_on_drop() {
    let budget = Budget::new(100);
    let a = budget.reserve(80).unwrap();
    let b = budget.clone().reserve(20).unwrap();
    assert_eq!(budget.used(), 100);
    assert!(budget.reserve(1).is_err());
    assert_eq!(a.bytes(), 80);
    drop(a);
    assert_eq!(budget.available(), 80);
    drop(b);
    assert_eq!(budget.used(), 0);
}

#[test]
fn concurrent_reservations_never_exceed_limit() {
    let budget = Budget::new(1);
    let barrier = Arc::new(Barrier::new(3));
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..2).map(|_| {
            let barrier = barrier.clone();
            let budget = budget.clone();
            scope.spawn(move || {
                let reservation = budget.reserve(1);
                barrier.wait();
                barrier.wait();
                reservation.is_ok()
            })
        }).collect();
        barrier.wait();
        let used = budget.used();
        barrier.wait();
        let successes = handles.into_iter().map(|h| h.join().unwrap())
            .filter(|ok| *ok).count();
        assert_eq!(used, 1);
        assert_eq!(successes, 1);
    });
    assert_eq!(budget.used(), 0);
}

#[test]
fn bounded_queue_and_panic_recovery() {
    let mut pool = JobPool::new(1, 1).unwrap();
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let first = pool.submit(move || {
        started_tx.send(()).unwrap();
        release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        7
    }).unwrap();
    started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let second = pool.submit(|| 9).unwrap();
    let overflow = pool.submit(|| 11);
    release_tx.send(()).unwrap();
    assert!(matches!(overflow, Err(SubmitError::Full)));
    assert_eq!(first.wait(), Ok(7));
    assert_eq!(second.wait(), Ok(9));
    let failed = pool.submit(|| -> u32 { panic!("intentional test panic") }).unwrap();
    assert_eq!(failed.wait(), Err(JobError::Panicked));
    assert_eq!(pool.submit(|| 17).unwrap().wait(), Ok(17));
    pool.close();
    assert!(matches!(pool.submit(|| 0), Err(SubmitError::Closed)));
}

#[test]
fn two_jobs_can_run_at_the_same_time() {
    let pool = JobPool::new(2, 2).unwrap();
    let (tx, rx) = mpsc::channel();
    let (release_a, wait_a) = mpsc::channel();
    let (release_b, wait_b) = mpsc::channel();
    let a_tx = tx.clone();
    let a = pool.submit(move || {
        a_tx.send(1).unwrap();
        wait_a.recv_timeout(Duration::from_secs(5)).unwrap();
    }).unwrap();
    let b = pool.submit(move || {
        tx.send(2).unwrap();
        wait_b.recv_timeout(Duration::from_secs(5)).unwrap();
    }).unwrap();
    let one = rx.recv_timeout(Duration::from_secs(3));
    let two = rx.recv_timeout(Duration::from_secs(3));
    let _ = release_a.send(());
    let _ = release_b.send(());
    assert_ne!(one.unwrap(), two.unwrap());
    assert_eq!(a.wait(), Ok(()));
    assert_eq!(b.wait(), Ok(()));
}

#[test]
fn reference_compute_and_fixed_step() {
    let cpu = Cpu;
    let mut y = [1.0, 2.0];
    assert_eq!(cpu.kind(), DeviceKind::Cpu);
    cpu.saxpy(2.0, &[3.0, 4.0], &mut y).unwrap();
    assert_eq!(y, [7.0, 10.0]);
    assert_eq!(cpu.saxpy(2.0, &[1.0], &mut y), Err(ComputeError::LengthMismatch));
    assert_eq!(y, [7.0, 10.0]);

    assert!(FixedStep::new(Duration::ZERO, 2).is_err());
    let mut step = FixedStep::new(Duration::from_millis(10), 2).unwrap();
    let plan = step.advance(Duration::from_millis(47));
    assert_eq!(plan.steps, 2);
    assert_eq!(plan.dropped, Duration::from_millis(20));
    assert_eq!(plan.remainder, Duration::from_millis(7));
    assert_eq!(step.advance(Duration::from_millis(3)).steps, 1);
}
