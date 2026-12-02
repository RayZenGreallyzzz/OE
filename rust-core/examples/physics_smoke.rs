//! Headless physics diagnostic, independent of graphics and windowing.
use oe_core::{budget::Budget,ecs::World,fixed_step::FixedStep,
    math::{Transform,Vec3},physics::{self,PhysicsConfig,SphereBody}};
use std::time::Duration;

fn main(){
    let budget=Budget::new(64*1024);
    let mut world=World::new(32);
    let mut entities=Vec::new();
    for i in 0..32{
        let entity=world.spawn().unwrap();
        world.insert(entity,Transform{translation:Vec3::new(i as f32,2.+i as f32*0.1,0.),
            ..Transform::default()}).unwrap();
        world.insert(entity,SphereBody::new(0.5,Vec3::ZERO,0.35).unwrap()).unwrap();
        entities.push(entity);
    }
    let mut clock=FixedStep::new(Duration::from_millis(10),8).unwrap();
    let config=PhysicsConfig{max_bodies:32,..PhysicsConfig::default()};
    let mut steps=0usize;
    let mut contacts=0usize;
    for _ in 0..500{
        let plan=clock.advance(Duration::from_millis(16));
        assert!(plan.dropped.is_zero());
        for _ in 0..plan.steps{
            let report=physics::step(&mut world,clock.step(),config,&budget).unwrap();
            assert_eq!(report.bodies,32);
            contacts+=report.floor_contacts;
            steps+=1;
        }
    }
    for e in entities{
        assert_eq!(world.get::<Transform>(e).unwrap().translation.y,0.5);
        assert_eq!(world.get::<SphereBody>(e).unwrap().velocity(),Vec3::ZERO);
    }
    assert_eq!(steps,800);
    assert!(contacts>0);
    assert_eq!(budget.used(),0);
    println!("Physics smoke passed: 32 spheres, {steps} fixed steps, {contacts} floor contacts, scratch released.");
}
