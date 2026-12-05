//! Render actual ECS physics states before and after falling.
use oe_core::{assets::Assets,budget::Budget,camera::Camera,math::{Quat,Vec3},
    lighting::DirectionalLight,playground::{self,Playground}};
use oe_gpu::{Gpu,graphics::{RenderLimits,RenderedImage}};
use std::{io::Write,time::Duration};
fn write_ppm(path:&str,image:&RenderedImage){
    let mut out=std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    write!(out,"P6\n{} {}\n255\n",image.width(),image.height()).unwrap();
    for p in image.rgba().chunks_exact(4){out.write_all(&p[..3]).unwrap();}
    out.flush().unwrap();
}
fn main(){
    let budget=Budget::new(16*1024*1024);
    let fallback=std::env::args().any(|a|a=="--software");
    let gpu=Gpu::new(budget.clone(),fallback).unwrap();
    let mut assets=Assets::new(budget.clone(),6);
    playground::add_assets(&mut assets).unwrap();
    let mut scene=Playground::new().unwrap();
    let mut draws=Vec::new();scene.extract(&mut draws);
    let limits=RenderLimits::default();
    let resources=gpu.prepare_graphics(&assets,&draws,limits).unwrap();
    drop(assets);
    assert_eq!(resources.mesh_count(),2);
    assert_eq!(resources.material_count(),4);
    let mut target=gpu.create_frame_target(320,240).unwrap();
    let baseline=budget.used();
    let rotation=Quat::from_axis_angle(Vec3::new(1.,0.,0.),-0.36).unwrap();
    let pos=Vec3::new(0.,1.5,0.)+rotation.rotate(Vec3::new(0.,0.,9.6));
    let vp=Camera::perspective(pos,rotation,0.9,320./240.,0.1,100.).unwrap().view_projection();
    let light=DirectionalLight::new(Vec3::new(-0.5,0.8,1.),0.28).unwrap();
    let clear=[18,24,36,255];
    gpu.render_to_target_lit(&resources,&mut target,&draws,vp,clear,limits,Some(light)).unwrap();
    let first=gpu.read_target(&target).unwrap();
    assert!(first.rgba().chunks_exact(4).any(|p|p[0]>p[1]&&p[0]>p[2]));
    write_ppm("physics-start.ppm",&first);
    let mut floor=0;let mut contacts=0;
    for _ in 0..200{
        let r=scene.advance(Duration::from_millis(10),&budget).unwrap();
        floor+=r.floor_contacts;contacts+=r.sphere_contacts;
    }
    assert!(floor>0&&contacts>0);
    scene.extract(&mut draws);
    gpu.render_to_target_lit(&resources,&mut target,&draws,vp,clear,limits,Some(light)).unwrap();
    let after=gpu.read_target(&target).unwrap();
    assert_ne!(first.rgba(),after.rgba());
    assert!(after.rgba().chunks_exact(4).any(|p|p[0]>p[1]&&p[0]>p[2]));
    write_ppm("physics-after.ppm",&after);
    drop(first);drop(after);assert_eq!(budget.used(),baseline);
    drop(target);drop(resources);assert_eq!(budget.used(),0);
    println!("Physics scene smoke passed: 12 spheres, 200 steps, {floor} floor contacts, {contacts} sphere contact visits, two rendered frames.");
}
