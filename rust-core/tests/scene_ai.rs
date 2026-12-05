use oe_core::{assets::{Assets,Material,TextureId,quad},autograd::{Tape,GradError},budget::Budget,
    camera::Camera,ecs::World,math::{Vec3,Quat,Transform},neural::BinaryNet,
    render::{Draw,MeshId,MaterialId},scene::{SceneGraph,SceneError},software::{Frame,RasterError}};
fn close(a:f32,b:f32){assert!((a-b).abs()<1e-4,"{a} != {b}");}
#[test]
fn parent_and_camera(){
    let mut w=World::new(2);
    let p=w.spawn().unwrap();let c=w.spawn().unwrap();
    w.insert(p,Transform{translation:Vec3::new(3.,0.,0.),..Transform::default()}).unwrap();
    w.insert(c,Transform{translation:Vec3::new(2.,0.,0.),..Transform::default()}).unwrap();
    let mut graph=SceneGraph::new(4);
    graph.set_parent(&w,c,Some(p)).unwrap();
    assert_eq!(graph.set_parent(&w,p,Some(c)),Err(SceneError::Cycle));
    close(graph.world_matrix(&w,c).unwrap().transform_point(Vec3::ZERO).unwrap().x,5.);
    w.despawn(p).unwrap();graph.prune(&w);
    assert_eq!(graph.parent(c),None);
    let camera=Camera::orthographic(Vec3::new(1.,0.,0.),Quat::IDENTITY,2.,2.,0.1,10.).unwrap();
    let v=camera.view_projection().transform_point(Vec3::new(1.,0.,-0.1)).unwrap();
    close(v.x,0.);close(v.z,0.);
}
#[test]
fn raster_depth_texture_and_budget(){
    let budget=Budget::new(100_000);
    let mut assets=Assets::new(budget.clone(),4);
    let (v,i)=quad();
    assets.add_mesh(MeshId(1),&v,&i).unwrap();
    assets.add_texture(TextureId(1),1,1,&[100,200,50,255]).unwrap();
    assets.add_material(MaterialId(1),Material{color:[255;4],texture:Some(TextureId(1))}).unwrap();
    assets.add_material(MaterialId(2),Material{color:[255,0,0,255],texture:None}).unwrap();
    assert!(assets.remove_texture(TextureId(1)).is_err());
    let mut w=World::new(1);let entity=w.spawn().unwrap();
    let draw=|z,material|Draw{entity,mesh:MeshId(1),material,
        model:Transform{translation:Vec3::new(0.,0.,z),..Transform::default()}.matrix()};
    let mut f=Frame::new(32,32,&budget).unwrap();
    f.clear([0,0,0,255]);
    let camera=Camera::orthographic(Vec3::ZERO,Quat::IDENTITY,2.,2.,0.1,10.).unwrap();
    let draws=[draw(-1.,MaterialId(1)),draw(-2.,MaterialId(2))];
    assert_eq!(f.draw(&assets,&draws,camera.view_projection(),3),Err(RasterError::TriangleLimit));
    assert_eq!(&f.rgba()[0..4],&[0,0,0,255]);
    f.draw(&assets,&draws,camera.view_projection(),4).unwrap();
    let center=(16*32+16)*4;
    assert_eq!(&f.rgba()[center..center+4],&[100,200,50,255]);
    assert_eq!(&f.rgba()[0..4],&[0,0,0,255]);
    drop(f);drop(assets);assert_eq!(budget.used(),0);
}
#[test]
fn autodiff_matches_analytic_and_numeric(){
    let mut t=Tape::new(5);
    let x=t.variable(0.7).unwrap();let y=t.mul(x,x).unwrap();let z=t.tanh(y).unwrap();
    assert_eq!(t.gradient(x),Err(GradError::NoBackward));
    t.backward(z).unwrap();
    let analytic=1.4*(1.-0.49_f32.tanh().powi(2));
    close(t.gradient(x).unwrap(),analytic);
    let h=0.001_f32;
    let numeric=(((0.7+h).powi(2)).tanh()-((0.7-h).powi(2)).tanh())/(2.*h);
    assert!((t.gradient(x).unwrap()-numeric).abs()<0.001);
    let mut foreign=Tape::new(1);
    let other=foreign.variable(1.).unwrap();
    assert_eq!(t.add(x,other),Err(GradError::Foreign));
}
#[test]
fn sgd_gradient_and_xor(){
    let budget=Budget::new(1024*1024);
    let mut m=BinaryNet::new(2,8,12345,&budget).unwrap();
    let p=m.parameters().to_vec();
    let x=[0.3,-0.2];let h=0.001;let lr=0.01;
    let mut plus=p.clone();plus[0]+=h;m.load_parameters(&plus).unwrap();let a=m.loss(&x,1.).unwrap();
    let mut minus=p.clone();minus[0]-=h;m.load_parameters(&minus).unwrap();let b=m.loss(&x,1.).unwrap();
    m.load_parameters(&p).unwrap();m.train(&x,1.,lr).unwrap();
    assert!(((p[0]-m.parameters()[0])/lr-(a-b)/(2.*h)).abs()<0.001);
    m.load_parameters(&p).unwrap();
    let samples=[([0.,0.],0.),([0.,1.],1.),([1.,0.],1.),([1.,1.],0.)];
    for _ in 0..3000{for (x,y) in samples{m.train(&x,y,0.1).unwrap();}}
    for (x,y) in samples{assert!((m.predict(&x).unwrap()-y).abs()<0.1);}
    let before=m.parameters().to_vec();
    assert!(m.train(&[f32::NAN,0.],0.,0.1).is_err());
    assert_eq!(m.parameters(),before.as_slice());
}

#[test]
fn tile_draw_limit_and_positions(){
    use oe_core::{tilemap::{TileMap,TileError},math::Mat4};
    let budget=Budget::new(1024);
    let mut layer=TileMap::new(2,2,&budget).unwrap();
    layer.set(0,0,Some(MaterialId(1))).unwrap();
    layer.set(1,1,Some(MaterialId(2))).unwrap();
    assert_eq!(layer.set(2,0,None),Err(TileError::Bounds));
    let mut world=World::new(1);let entity=world.spawn().unwrap();
    let mut out=Vec::new();
    assert!(layer.append_draws(entity,MeshId(1),Mat4::IDENTITY,1,&mut out));
    out.clear();
    assert!(!layer.append_draws(entity,MeshId(1),Mat4::IDENTITY,2,&mut out));
    assert_eq!(out.len(),2);
    let v=out[1].model.transform_point(Vec3::ZERO).unwrap();
    close(v.x,1.);close(v.y,-1.);
}
