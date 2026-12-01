//! Produces a PPM image without windowing or graphics dependencies.
use oe_core::{assets::{Assets,Material,TextureId,cube},budget::Budget,camera::Camera,
    math::{Vec3,Quat,Transform},ecs::World,render::{extract,Renderable,MeshId,MaterialId},software::Frame};
use std::io::Write;
fn main()->std::io::Result<()>{
    let budget=Budget::new(16*1024*1024);
    let mut assets=Assets::new(budget.clone(),8);
    let (vertices,indices)=cube();
    assets.add_mesh(MeshId(1),&vertices,&indices).unwrap();
    assets.add_texture(TextureId(1),2,2,&[255,180,40,255,30,120,255,255,30,120,255,255,255,180,40,255]).unwrap();
    assets.add_material(MaterialId(1),Material{color:[255;4],texture:Some(TextureId(1))}).unwrap();
    let mut world=World::new(4);
    let e=world.spawn().unwrap();
    world.insert(e,Transform{translation:Vec3::new(0.,0.,-3.),
        rotation:Quat::from_axis_angle(Vec3::new(0.5,1.,0.),0.6).unwrap(),scale:Vec3::new(1.5,1.5,1.5)}).unwrap();
    world.insert(e,Renderable{mesh:MeshId(1),material:MaterialId(1),visible:true}).unwrap();
    let mut draws=Vec::new();extract(&world,4,&mut draws);
    let camera=Camera::perspective(Vec3::ZERO,Quat::IDENTITY,1.,1.,0.1,100.).unwrap();
    let mut frame=Frame::new(256,256,&budget).unwrap();
    frame.clear([18,24,36,255]);
    frame.draw(&assets,&draws,camera.view_projection(),100).unwrap();
    assert!(frame.rgba().chunks_exact(4).any(|p|p==[255,180,40,255]));
    let path=std::env::args().nth(1).unwrap_or_else(||"scene.ppm".into());
    let mut f=std::io::BufWriter::new(std::fs::File::create(&path)?);
    write!(f,"P6\n{} {}\n255\n",frame.width(),frame.height())?;
    for p in frame.rgba().chunks_exact(4){f.write_all(&p[..3])?;}
    f.flush()?;
    println!("wrote {path}");
    Ok(())
}
