//! Shared immutable clips, independent cursors, ECS transforms, render extraction.
use oe_core::{animation::{Clip,Keyframe,Interpolation,Repeat,Player},budget::Budget,
    ecs::World,math::{Transform,Vec3,Quat},render::{self,Renderable,Draw,MeshId,MaterialId}};
use std::time::Duration;
fn main(){
    let budget=Budget::new(64*1024);
    let keys=[
        Keyframe{time:Duration::ZERO,transform:Transform::default()},
        Keyframe{time:Duration::from_secs(1),transform:Transform{
            translation:Vec3::new(2.,1.,0.),
            rotation:Quat::from_axis_angle(Vec3::new(0.,1.,0.),std::f32::consts::FRAC_PI_2).unwrap(),
            scale:Vec3::ONE*1.5}},
        Keyframe{time:Duration::from_secs(2),transform:Transform::default()}];
    let clip=Clip::new(&keys,Interpolation::Linear,16,&budget).unwrap();
    let baseline=budget.used();
    let mut world=World::new(64);
    let mut bindings=Vec::with_capacity(64);
    for i in 0..64{
        let e=world.spawn().unwrap();world.insert(e,Transform::default()).unwrap();
        world.insert(e,Renderable{mesh:MeshId(1),material:MaterialId(1),visible:true}).unwrap();
        let mut player=Player::new(&clip,Repeat::Loop);
        player.seek(Duration::from_millis(i*25));player.play();
        bindings.push((e,player));
    }
    let mut draws:Vec<Draw>=Vec::with_capacity(64);
    for _ in 0..300{
        for (e,p) in &mut bindings{
            p.advance_entity(&mut world,*e,Duration::from_millis(10)).unwrap();
            assert_eq!(*world.get::<Transform>(*e).unwrap(),p.pose());
        }
        assert!(!render::extract(&world,64,&mut draws));assert_eq!(draws.len(),64);
        assert!(draws.iter().all(|d|d.model.cols.iter().flatten().all(|v|v.is_finite())));
        assert_eq!(budget.used(),baseline);
    }
    for (i,(_,p)) in bindings.iter().enumerate(){
        assert_eq!(p.time(),Duration::from_millis((i as u64*25+3000)%2000));
    }
    drop(bindings);drop(clip);assert_eq!(budget.used(),0);
    println!("Animation smoke passed: 64 entities, 300 steps, 19200 poses, 64 render draws; clip budget released");
}
