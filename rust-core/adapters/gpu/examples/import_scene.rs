//! End-to-end file import -> Assets -> CPU reference + resident GPU graphics.
//! Generates deterministic GLB and PNG fixtures, then reads them back as files.
use oe_core::{assets::{Assets,Material,TextureId},budget::Budget,camera::Camera,
    ecs::World,math::{Vec3,Quat,Transform},render::{extract,Renderable,MeshId,MaterialId},
    software::Frame,compute::ComputeBackend};
use oe_gpu::{Gpu,graphics::{RenderLimits,DRAW_UNIFORM_BYTES}};
use oe_import::{import_png,PngLimits,glb::{import_glb,import_opaque_primitive,PrimitiveIds,GlbLimits}};
use std::{io::{Read,Write},path::{Path,PathBuf}};

const PNG:&[u8]=&[137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,2,0,0,0,2,8,6,0,0,0,114,182,13,36,0,0,0,27,73,68,65,84,120,156,99,124,61,81,227,191,241,199,125,12,76,182,186,110,12,11,246,239,98,0,0,74,48,7,82,198,42,94,96,0,0,0,0,73,69,78,68,174,66,96,130];
const CLEAR:[u8;4]=[18,24,36,255];
const COLORS:[[u8;4];4]=[[235,145,40,255],[30,130,230,255],[40,190,110,255],[190,65,160,255]];
const W:u32=160;
const H:u32=120;

fn fixture_glb(embedded:bool)->Vec<u8>{
    // A rectangular prism with distinct front/back planes and UVs.
    // The rendering path consumes only the encoded file, not these arrays.
    let mut bin=Vec::new();
    for z in [0.5f32,-0.5]{
        for [x,y,u,v] in [[-0.75f32,-0.5,0.,1.],[0.75,-0.5,1.,1.],
            [0.75,0.5,1.,0.],[-0.75,0.5,0.,0.]]{
            for value in [x,y,z,u,v]{bin.extend_from_slice(&value.to_le_bytes());}
        }
    }
    let indices:[u16;36]=[0,1,2,0,2,3,4,6,5,4,7,6,0,4,5,0,5,1,
        1,5,6,1,6,2,2,6,7,2,7,3,3,7,4,3,4,0];
    for index in indices{bin.extend_from_slice(&index.to_le_bytes());}
    assert_eq!(bin.len(),232);
    let mut json=br#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":232}],"bufferViews":[{"buffer":0,"byteLength":160,"byteStride":20,"target":34962},{"buffer":0,"byteOffset":160,"byteLength":72,"target":34963}],"accessors":[{"bufferView":0,"componentType":5126,"count":8,"type":"VEC3","min":[-0.75,-0.5,-0.5],"max":[0.75,0.5,0.5]},{"bufferView":0,"byteOffset":12,"componentType":5126,"count":8,"type":"VEC2"},{"bufferView":1,"componentType":5123,"count":36,"type":"SCALAR"}],"meshes":[{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"indices":2}]}],"nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}],"scene":0}"#.to_vec();
    if embedded{
        bin.extend_from_slice(PNG);
        let source=String::from_utf8(json).unwrap()
            .replace("\"byteLength\":232",&format!("\"byteLength\":{}",bin.len()))
            .replace("\"target\":34963}]",&format!("\"target\":34963}},{{\"buffer\":0,\"byteOffset\":232,\"byteLength\":{}}}]",PNG.len()))
            .replace("\"indices\":2}", "\"indices\":2,\"material\":0}")
            .replace("\"nodes\":[{\"mesh\":0}]", "\"images\":[{\"bufferView\":2,\"mimeType\":\"image/png\"}],\"textures\":[{\"source\":0}],\"materials\":[{\"pbrMetallicRoughness\":{\"baseColorTexture\":{\"index\":0}}}],\"nodes\":[{\"mesh\":0}]");
        json=source.into_bytes();
        while bin.len()%4!=0{bin.push(0);}
    }
    while json.len()%4!=0{json.push(b' ');}
    let mut out=b"glTF".to_vec();
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&((12+8+json.len()+8+bin.len()) as u32).to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");out.extend_from_slice(&json);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");out.extend_from_slice(&bin);
    out
}
fn read_bounded(path:&Path,max:usize)->std::io::Result<Vec<u8>>{
    let file=std::fs::File::open(path)?;
    let mut data=Vec::new();
    file.take(max as u64+1).read_to_end(&mut data)?;
    if data.len()>max{return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"input limit exceeded"));}
    Ok(data)
}
fn pixel(bytes:&[u8],x:usize,y:usize)->[u8;4]{
    let i=(y*W as usize+x)*4;
    bytes[i..i+4].try_into().unwrap()
}
fn check_front(bytes:&[u8]){
    assert_eq!(bytes.len(),(W*H*4) as usize);
    assert_eq!(pixel(bytes,0,0),CLEAR);
    for (row,y) in [35,85].into_iter().enumerate(){
        for (col,x) in [40,120].into_iter().enumerate(){
            assert_eq!(pixel(bytes,x,y),COLORS[row*2+col],"texture quadrant {col},{row}");
        }
    }
}
fn write_ppm(path:&Path,rgba:&[u8])->std::io::Result<()>{
    let mut file=std::io::BufWriter::new(std::fs::File::create(path)?);
    write!(file,"P6\n{W} {H}\n255\n")?;
    for p in rgba.chunks_exact(4){file.write_all(&p[..3])?;}
    file.flush()
}
fn main()->std::io::Result<()>{
    let mut software=false;
    let mut embedded=false;
    let mut output=PathBuf::from("imported-scene");
    let mut args=std::env::args().skip(1);
    while let Some(arg)=args.next(){
        match arg.as_str(){
            "--software"=>software=true,
            "--embedded"=>embedded=true,
            "--output"=>output=PathBuf::from(args.next().expect("output directory required")),
            _=>panic!("usage: import_scene [--software] [--embedded] [--output DIR]"),
        }
    }
    std::fs::create_dir_all(&output)?;
    let model=output.join("model.glb");
    let texture=output.join("texture.png");
    std::fs::write(&model,fixture_glb(embedded))?;
    if !embedded{std::fs::write(&texture,PNG)?;}
    let budget=Budget::new(8*1024*1024);
    let mut assets=Assets::new(budget.clone(),3);
    let gl=GlbLimits{max_input_bytes:64*1024,max_json_bytes:16*1024,max_vertices:256,
        max_indices:768,json_allowance:1024*1024};
    let pl=PngLimits{max_input_bytes:64*1024,max_dimension:64,max_pixels:4096,
        decoder_bytes:1024*1024};
    let bytes=read_bounded(&model,gl.max_input_bytes)?;
    if embedded{
        import_opaque_primitive(&mut assets,PrimitiveIds{mesh:MeshId(1),material:MaterialId(1),
            texture:Some(TextureId(1))},&bytes,0,0,gl,pl,&budget).unwrap();
    }else{
        import_glb(&mut assets,MeshId(1),&bytes,0,0,gl,&budget).unwrap();
        import_png(&mut assets,TextureId(1),&read_bounded(&texture,pl.max_input_bytes)?,pl,&budget).unwrap();
        assets.add_material(MaterialId(1),Material{color:[255;4],texture:Some(TextureId(1))}).unwrap();
    }
    assert_eq!(assets.mesh(MeshId(1)).unwrap().indices().len(),36);
    assert_eq!(assets.mesh(MeshId(1)).unwrap().vertices().len(),8);
    assert_eq!(assets.texture(TextureId(1)).unwrap().rgba(),&COLORS.concat());
    assert_eq!(assets.material(MaterialId(1)).unwrap().texture,Some(TextureId(1)));
    let mut world=World::new(1);
    let e=world.spawn().unwrap();
    world.insert(e,Transform{translation:Vec3::new(0.,0.,-3.),..Transform::default()}).unwrap();
    world.insert(e,Renderable{mesh:MeshId(1),material:MaterialId(1),visible:true}).unwrap();
    let mut draws=Vec::new();
    assert!(!extract(&world,1,&mut draws));
    assert_eq!(draws.len(),1);
    let vp=Camera::orthographic(Vec3::ZERO,Quat::IDENTITY,2.,1.5,0.1,10.).unwrap().view_projection();
    let mut frame=Frame::new(W,H,&budget).unwrap();
    frame.clear(CLEAR);
    frame.draw(&assets,&draws,vp,12).unwrap();
    check_front(frame.rgba());
    write_ppm(&output.join("cpu-front.ppm"),frame.rgba())?;
    drop(frame);
    let gpu=Gpu::new(budget.clone(),software).expect("graphics adapter required");
    let limits=RenderLimits{max_draws:1,max_triangles:12};
    let resources=gpu.prepare_graphics(&assets,&draws,limits).unwrap();
    assert_eq!((resources.mesh_count(),resources.texture_count(),resources.material_count()),(1,1,1));
    assert_eq!(resources.resident_bytes(),8*20+36*4+16);
    drop(assets);
    assert_eq!(budget.used(),resources.resident_bytes());
    let mut target=gpu.create_frame_target(W,H).unwrap();
    assert!(!target.has_frame());
    assert!(gpu.read_target(&target).is_err());
    assert_eq!(target.resident_bytes(),(W*H*8) as usize);
    let baseline=budget.used();
    // Only uniform payload space remains: rendering can succeed without readback.
    let hold=budget.reserve(budget.available()-DRAW_UNIFORM_BYTES).unwrap();
    gpu.render_to_target(&resources,&mut target,&draws,vp,CLEAR,limits).unwrap();
    assert!(target.has_frame());
    assert!(gpu.read_target(&target).is_err());
    drop(hold);
    assert_eq!(budget.used(),baseline);
    let image=gpu.read_target(&target).unwrap();
    check_front(image.rgba());
    let again=gpu.read_target(&target).unwrap();
    assert_eq!(again.rgba(),image.rgba());
    drop(again);
    write_ppm(&output.join("gpu-front.ppm"),image.rgba())?;
    drop(image);
    draws[0].model=Transform{translation:Vec3::new(0.,0.,-3.),
        rotation:Quat::from_axis_angle(Vec3::new(0.4,1.,0.),0.65).unwrap(),
        scale:Vec3::new(0.8,0.8,0.8)}.matrix();
    let mut invalid=draws[0];invalid.mesh=MeshId(999);
    assert!(gpu.render_to_target(&resources,&mut target,&[invalid],vp,CLEAR,limits).is_err());
    assert!(target.has_frame());
    let preserved=gpu.read_target(&target).unwrap();check_front(preserved.rgba());drop(preserved);
    gpu.render_to_target(&resources,&mut target,&draws,vp,CLEAR,limits).unwrap();
    let image=gpu.read_target(&target).unwrap();
    assert_eq!(pixel(image.rgba(),0,0),CLEAR);
    assert!(image.rgba().chunks_exact(4).filter(|p|*p!=CLEAR).count()>100);
    for color in COLORS{assert!(image.rgba().chunks_exact(4).any(|p|p==color));}
    write_ppm(&output.join("gpu-rotated.ppm"),image.rgba())?;
    drop(image);drop(target);drop(resources);
    assert_eq!(budget.used(),0);
    println!("Imported GLB+PNG CPU/GPU scene and reusable target checks passed: embedded={embedded}, {} ({:?})",gpu.name(),gpu.kind());
    Ok(())
}
