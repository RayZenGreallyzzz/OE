use oe_core::{AppBuilder, Error, Module, Resources, Result, Stage, State};
use std::time::Duration;

#[test]
fn typed_resources() {
    let mut r = Resources::default();
    r.insert(42_u32).unwrap();
    assert!(matches!(r.insert(0_u32), Err(Error::DuplicateResource(_))));
    *r.get_mut::<u32>().unwrap() += 1;
    assert_eq!(r.remove::<u32>(), Some(43));
    assert!(matches!(r.get::<u32>(), Err(Error::MissingResource(_))));
}

#[test]
fn lifecycle_and_order() {
    let mut b = AppBuilder::new();
    b.add_resource(Vec::<u8>::new()).unwrap();
    for (stage, priority, n) in [
        (Stage::Update, 10, 3u8), (Stage::Update, -1, 1),
        (Stage::Update, -1, 2), (Stage::Shutdown, 0, 4),
        (Stage::Shutdown, 1, 5),
    ] {
        b.add_system(stage, priority, n.to_string(), move |c| {
            c.resources.get_mut::<Vec<u8>>()?.push(n);
            Ok(())
        }).unwrap();
    }
    let mut app = b.build();
    assert!(app.tick(Duration::ZERO).is_err());
    app.start().unwrap();
    assert!(app.start().is_err());
    app.tick(Duration::from_millis(16)).unwrap();
    assert_eq!(app.context().clock().frame(), 1);
    assert_eq!(app.context().clock().elapsed(), Duration::from_millis(16));
    assert!(app.shutdown().is_empty());
    assert!(app.shutdown().is_empty());
    assert_eq!(app.state(), State::Stopped);
    assert_eq!(app.context().resources.get::<Vec<u8>>().unwrap().as_slice(), &[1, 2, 3, 5, 4]);
}

#[test]
fn events_are_broadcast_and_expire() {
    let mut b = AppBuilder::new();
    b.add_system(Stage::Update, 0, "emit", |c| {
        if c.clock().frame() == 1 { c.events.send(7u32)?; }
        Ok(())
    }).unwrap();
    let mut app = b.build();
    app.start().unwrap();
    app.tick(Duration::ZERO).unwrap();
    assert!(app.context().events.read::<u32>().is_empty());
    app.tick(Duration::ZERO).unwrap();
    assert_eq!(app.context().events.read::<u32>(), &[7]);
    assert_eq!(app.context().events.read::<u32>(), &[7]);
    app.tick(Duration::ZERO).unwrap();
    assert!(app.context().events.read::<u32>().is_empty());
}

#[test]
fn failed_system_stops_tick_but_cleanup_runs() {
    let mut b = AppBuilder::new();
    b.add_resource(false).unwrap();
    b.add_system(Stage::Update, 0, "fail", |_| Err(Error::Message("test".into()))).unwrap();
    b.add_system(Stage::Update, 1, "skip", |_| panic!("must not run")).unwrap();
    b.add_system(Stage::Shutdown, 0, "clean", |c| {
        *c.resources.get_mut::<bool>()? = true;
        Ok(())
    }).unwrap();
    let mut app = b.build();
    app.start().unwrap();
    assert!(matches!(app.tick(Duration::ZERO), Err(Error::SystemFailed { .. })));
    assert_eq!(app.state(), State::Failed);
    assert!(app.shutdown().is_empty());
    assert!(*app.context().resources.get::<bool>().unwrap());
}

struct Demo;
impl Module for Demo {
    fn name(&self) -> &str { "demo" }
    fn install(&self, _: &mut AppBuilder) -> Result { Ok(()) }
}

#[test]
fn duplicate_registration_is_rejected() {
    let b = AppBuilder::new().with_module(Demo).unwrap();
    assert!(matches!(b.with_module(Demo), Err(Error::DuplicateModule(_))));
    let mut b = AppBuilder::new();
    b.add_system(Stage::Update, 0, "a", |_| Ok(())).unwrap();
    assert!(matches!(b.add_system(Stage::Startup, 0, "a", |_| Ok(())), Err(Error::DuplicateSystem(_))));
}

#[test]
fn unhandled_event_overflow_fails_system_explicitly() {
    let mut b = AppBuilder::new().with_event_limit(1);
    b.add_system(Stage::Update, 0, "emit", |c| {
        c.events.send(1u32)?;
        c.events.send(2u32)?;
        Ok(())
    }).unwrap();
    let mut app = b.build();
    app.start().unwrap();
    assert!(matches!(app.tick(Duration::ZERO), Err(Error::SystemFailed { .. })));
    assert_eq!(app.state(), State::Failed);
    assert_eq!(app.context().events.accepted(), 1);
    assert_eq!(app.context().events.rejected(), 1);
    assert_eq!(app.context().events.pending_len(), 1);
    assert!(app.shutdown().is_empty());
}
