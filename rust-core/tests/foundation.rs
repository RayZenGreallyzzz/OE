use oe_core::{
    budget::Budget,buffer::{FloatBuffer,BufferError},
    math::{Vec3,Quat,Mat4,Transform},tensor::{Tensor,TensorError},
    profile::Profiler,ecs::World,render::{extract,Renderable,MeshId,MaterialId},
};
use std::{f32::consts::FRAC_PI_2,time::Duration};
fn close(a:f32,b:f32){assert!((a-b).abs()<1e-5,"{a} != {b}");}

#[test]
fn quaternion_and_transform(){
    assert!(Vec3::ZERO.normalized().is_none());
    assert!(Quat::from_axis_angle(Vec3::ZERO,1.0).is_none());
    let q=Quat::from_axis_angle(Vec3::new(0.,0.,1.),FRAC_PI_2).unwrap();
    let v=q.rotate(Vec3::new(1.,0.,0.));
    close(v.x,0.);close(v.y,1.);
    let t=Transform{translation:Vec3::new(2.,3.,4.),rotation:q,scale:Vec3::new(2.,1.,1.)};
    let v=t.matrix().transform_point(Vec3::new(1.,0.,0.)).unwrap();
    close(v.x,2.);close(v.y,5.);close(v.z,4.);
    let parent=Transform{translation:Vec3::new(1.,0.,0.),..Transform::default()}.matrix();
    let v=t.world_matrix(parent).transform_point(Vec3::ZERO).unwrap();
    close(v.x,3.);close(v.y,3.);
}
#[test]
fn projection_depth(){
    let m=Mat4::perspective(FRAC_PI_2,1.,0.1,100.).unwrap();
    close(m.transform_point(Vec3::new(0.,0.,-0.1)).unwrap().z,0.);
    close(m.transform_point(Vec3::new(0.,0.,-100.)).unwrap().z,1.);
    assert!(Mat4::perspective(0.,1.,0.1,100.).is_none());
}
#[test]
fn buffer_budget_and_write(){
    let b=Budget::new(16);
    let mut a=FloatBuffer::zeros(4,&b).unwrap();
    assert_eq!(b.used(),16);
    assert!(matches!(FloatBuffer::zeros(1,&b),Err(BufferError::Budget(_))));
    assert!(matches!(FloatBuffer::zeros(usize::MAX,&b),Err(BufferError::SizeOverflow)));
    assert_eq!(a.write(&[1.]),Err(BufferError::LengthMismatch));
    a.write(&[1.,2.,3.,4.]).unwrap();
    assert_eq!(a.as_slice(),&[1.,2.,3.,4.]);
    drop(a);assert_eq!(b.used(),0);
}
#[test]
fn tensor_matmul_add_relu(){
    let budget=Budget::new(1024);
    let a=Tensor::from_slice(&[2,3],&[1.,2.,3.,4.,5.,6.],&budget).unwrap();
    let b=Tensor::from_slice(&[3,2],&[7.,8.,9.,10.,11.,12.],&budget).unwrap();
    let c=a.matmul(&b,&budget).unwrap();
    assert_eq!(c.shape(),&[2,2]);
    assert_eq!(c.values(),&[58.,64.,139.,154.]);
    let d=Tensor::from_slice(&[2,2],&[-60.,1.,-140.,0.],&budget).unwrap();
    let mut e=c.add(&d,&budget).unwrap();e.relu_in_place();
    assert_eq!(e.values(),&[0.,65.,0.,154.]);
    assert!(matches!(a.add(&b,&budget),Err(TensorError::Shape)));
    assert!(matches!(Tensor::zeros(&[usize::MAX,2],&budget),Err(TensorError::Overflow)));
    drop((a,b,c,d,e));assert_eq!(budget.used(),0);
}
#[test]
fn profiler_is_bounded(){
    let mut p=Profiler::new(1);
    p.record("tick",Duration::from_millis(1));
    p.record("tick",Duration::from_millis(3));
    p.record("other",Duration::ZERO);
    let s=p.get("tick").unwrap();
    assert_eq!(s.samples,2);assert_eq!(s.total,Duration::from_millis(4));
    assert_eq!(s.max,Duration::from_millis(3));assert_eq!(p.dropped(),1);
    p.reset();assert!(p.get("tick").is_none());
}
#[test]
fn render_extract_respects_limit(){
    let mut w=World::new(3);
    for visible in [true,false,true] {
        let e=w.spawn().unwrap();
        w.insert(e,Transform::default()).unwrap();
        w.insert(e,Renderable{mesh:MeshId(1),material:MaterialId(2),visible}).unwrap();
    }
    let mut draws=Vec::new();
    assert!(extract(&w,1,&mut draws));assert_eq!(draws.len(),1);
    assert!(!extract(&w,2,&mut draws));assert_eq!(draws.len(),2);
    assert_eq!(draws[0].entity.index(),0);assert_eq!(draws[1].entity.index(),2);
}
