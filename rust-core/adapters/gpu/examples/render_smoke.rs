use oe_core::{assets::{Assets,Material,quad,cube},budget::Budget,camera::Camera,
    compute::ComputeBackend,ecs::World,math::{Vec3,Quat,Transform},
    render::{extract,Renderable,MeshId,MaterialId}};
use oe_gpu::{Gpu,graphics::{RenderLimits,RenderedImage}};
use std::io::Write;

fn pixel(image:&RenderedImage,x:usize,y:usize)->[u8;4] {
    let i=(y*image.width() as usize+x)*4;
    image.rgba()[i..i+4].try_into().unwrap()
}
fn main() {
    let fallback=std::env::args().any(|a|a=="--software");
    let budget=Budget::new(16*1024*1024);
    let gpu=Gpu::new(budget.clone(),fallback).unwrap();
    let mut assets=Assets::new(budget.clone(),8);
    let (v,i)=quad();
    assets.add_mesh(MeshId(1),&v,&i).unwrap();
    let (v,i)=cube();
    assets.add_mesh(MeshId(2),&v,&i).unwrap();
    let red=[220,40,60,255];
    let blue=[40,100,230,255];
    let clear=[18,24,36,255];
    assets.add_material(MaterialId(1),Material{color:red,texture:None}).unwrap();
    assets.add_material(MaterialId(2),Material{color:blue,texture:None}).unwrap();
    let mut world=World::new(4);
    for (z,material) in [(-2.,MaterialId(1)),(-3.,MaterialId(2))] {
        let e=world.spawn().unwrap();
        world.insert(e,Transform{translation:Vec3::new(0.,0.,z),..Transform::default()}).unwrap();
        world.insert(e,Renderable{mesh:MeshId(1),material,visible:true}).unwrap();
    }
    let mut draws=Vec::new();
    assert!(!extract(&world,4,&mut draws));
    let camera=Camera::perspective(Vec3::ZERO,Quat::IDENTITY,1.,129./97.,0.1,100.).unwrap();
    let vp=camera.view_projection();
    let limits=RenderLimits::default();
    let baseline=budget.used();
    // Odd width exercises row padding removal. Near red quad wins in both draw orders.
    for _ in 0..2 {
        let image=gpu.render_offscreen(&assets,&draws,vp,129,97,clear,limits).unwrap();
        assert_eq!(image.rgba().len(),129*97*4);
        assert_eq!(pixel(&image,64,48),red);
        assert_eq!(pixel(&image,0,0),clear);
        assert_eq!(budget.used(),baseline+129*97*4);
        drop(image);
        assert_eq!(budget.used(),baseline);
        draws.reverse();
    }
    assert!(gpu.render_offscreen(&assets,&draws,vp,0,97,clear,limits).is_err());
    assert!(gpu.render_offscreen(&assets,&draws,vp,129,97,clear,RenderLimits{max_draws:1,max_triangles:100}).is_err());
    assert!(gpu.render_offscreen(&assets,&draws,vp,129,97,clear,RenderLimits{max_draws:4,max_triangles:1}).is_err());
    let hold=budget.reserve(budget.available()).unwrap();
    assert!(gpu.render_offscreen(&assets,&draws,vp,129,97,clear,limits).is_err());
    drop(hold);
    assert_eq!(budget.used(),baseline);
    // Actual cube scene, using extracted model and camera transforms.
    draws.truncate(1);
    draws[0].mesh=MeshId(2);
    draws[0].model=Transform{translation:Vec3::new(0.,0.,-3.),
        rotation:Quat::from_axis_angle(Vec3::new(0.5,1.,0.),0.6).unwrap(),
        scale:Vec3::new(1.5,1.5,1.5)}.matrix();
    let image=gpu.render_offscreen(&assets,&draws,vp,129,97,clear,limits).unwrap();
    assert!(image.rgba().chunks_exact(4).filter(|p|*p==red).count()>100);
    assert_eq!(pixel(&image,0,0),clear);
    let path=std::env::args().skip(1).find(|a|!a.starts_with("--")).unwrap_or_else(||"gpu-scene.ppm".into());
    let mut f=std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
    write!(f,"P6\n{} {}\n255\n",image.width(),image.height()).unwrap();
    for p in image.rgba().chunks_exact(4){f.write_all(&p[..3]).unwrap();}
    f.flush().unwrap();
    drop(image);
    drop(assets);
    assert_eq!(budget.used(),0);
    println!("Offscreen graphics checks passed: {} ({:?}), wrote {path}",gpu.name(),gpu.kind());
}
