//! Compare the same offscreen frames with transient versus retained GPU resources.
//! Wall time includes synchronization and readback; not a presentation FPS test.
use oe_core::{
    assets::{Assets,Material,TextureId,cube},budget::Budget,camera::Camera,
    compute::ComputeBackend,ecs::World,math::{Vec3,Quat,Transform,Mat4},
    render::{extract,Draw,Renderable,MeshId,MaterialId},
};
use oe_gpu::{Gpu,graphics::{GraphicsResources,RenderLimits,RenderedImage}};
use std::time::Instant;

const CLEAR:[u8;4]=[18,24,36,255];

struct Sample {
    prepare_ns:u128, frame_ns:u128, total_ns:u128,
    resident_bytes:usize, output_bytes:usize,
}
fn timed(gpu:&Gpu, assets:&Assets, cached:Option<&GraphicsResources>,
    draws:&[Draw], vp:Mat4, width:u32,height:u32,limits:RenderLimits,
    budget:&Budget) -> (Sample,RenderedImage)
{
    // Other live reservations (e.g. the retained snapshot and comparison
    // image) are excluded from each operation's delta.
    let before=budget.used();
    let start=Instant::now();
    let temporary=if cached.is_none() {
        Some(gpu.prepare_graphics(assets,draws,limits).unwrap())
    } else {None};
    let resources=cached.or(temporary.as_ref()).unwrap();
    let prepared=Instant::now();
    let resident_bytes=resources.resident_bytes();
    if cached.is_none() {assert_eq!(budget.used(),before+resident_bytes);}
    let image=gpu.render_prepared(resources,draws,vp,width,height,CLEAR,limits).unwrap();
    let rendered=Instant::now();
    let output_bytes=width as usize*height as usize*4;
    assert_eq!(image.rgba().len(),output_bytes);
    assert_eq!(budget.used(),before+output_bytes+if cached.is_none(){resident_bytes}else{0});
    drop(temporary);
    let finished=Instant::now();
    assert_eq!(budget.used(),before+output_bytes);
    (Sample {
        prepare_ns:if cached.is_none(){prepared.duration_since(start).as_nanos()}else{0},
        frame_ns:rendered.duration_since(prepared).as_nanos(),
        total_ns:finished.duration_since(start).as_nanos(),
        resident_bytes,output_bytes,
    },image)
}
fn report(mode:&str,idx:usize,width:u32,height:u32,draws:usize,
    initial_prepare_ns:u128,s:&Sample,checksum:u64)
{
    let retained=if mode=="persistent"{s.resident_bytes}else{0};
    println!("{mode},{idx},{width},{height},{draws},{},{initial_prepare_ns},{},{},{},{},{},{},{checksum:016x}",
        draws*12,s.prepare_ns,s.frame_ns,s.total_ns,s.resident_bytes,s.output_bytes,retained);
}
fn checksum(bytes:&[u8])->u64 {
    bytes.iter().fold(0xcbf29ce484222325u64,|h,&b|(h^u64::from(b)).wrapping_mul(0x100000001b3))
}

fn main() {
    let mut software=false;
    let mut smoke=false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--software"=>software=true,
            "--smoke"=>smoke=true,
            _=>panic!("usage: graphics_benchmark [--software] [--smoke]"),
        }
    }
    let (side,width,height,tex_size,repeats) = if smoke {(2usize,129u32,97u32,16usize,3usize)}
        else {(6,257,193,256,11)};
    let count=side*side;
    let limits=RenderLimits{max_draws:count,max_triangles:count*12};
    let budget=Budget::new(32*1024*1024);
    let gpu=Gpu::new(budget.clone(),software).expect("graphics adapter required");
    let mut assets=Assets::new(budget.clone(),3);
    let (vertices,indices)=cube();
    assets.add_mesh(MeshId(1),&vertices,&indices).unwrap();
    let mut texture=Vec::new();
    for y in 0..tex_size {
        for x in 0..tex_size {
            texture.extend_from_slice(if (x/(tex_size/4)+y/(tex_size/4))%2==0
                { &[230,160,30,255] } else { &[40,100,220,255] });
        }
    }
    assets.add_texture(TextureId(1),tex_size as u32,tex_size as u32,&texture).unwrap();
    assets.add_material(MaterialId(1),Material{color:[255;4],texture:Some(TextureId(1))}).unwrap();
    drop(texture);
    let mut world=World::new(count);
    for i in 0..count {
        let e=world.spawn().unwrap();
        world.insert(e,Transform{translation:Vec3::new(
            (i%side) as f32-(side-1) as f32*0.5,
            (i/side) as f32-(side-1) as f32*0.5,-5.),
            scale:Vec3::new(0.65,0.65,0.65),..Transform::default()}).unwrap();
        world.insert(e,Renderable{mesh:MeshId(1),material:MaterialId(1),visible:true}).unwrap();
    }
    let mut draws=Vec::new();
    assert!(!extract(&world,count,&mut draws));
    assert_eq!(draws.len(),count);
    let vp=Camera::orthographic(Vec3::ZERO,Quat::IDENTITY,side as f32*width as f32/height as f32,
        side as f32,0.1,100.).unwrap().view_projection();
    let host_baseline=budget.used();
    let start=Instant::now();
    let persistent=gpu.prepare_graphics(&assets,&draws,limits).unwrap();
    let initial_prepare_ns=start.elapsed().as_nanos();
    assert_eq!((persistent.mesh_count(),persistent.material_count(),persistent.texture_count()),(1,1,1));
    assert_eq!(persistent.resident_bytes(),24*32+36*4+tex_size*tex_size*4);
    let resident_baseline=budget.used();
    assert_eq!(resident_baseline,host_baseline+persistent.resident_bytes());
    eprintln!("adapter={} kind={:?} os={} arch={} release={} warmups=2 texture={}x{} budget_bytes={}",
        gpu.name(),gpu.kind(),std::env::consts::OS,std::env::consts::ARCH,!cfg!(debug_assertions),
        tex_size,tex_size,budget.limit());
    println!("mode,sample,width,height,draws,triangles,initial_persistent_prepare_ns,prepare_ns,frame_ns,total_ns,resident_bytes,output_bytes,retained_between_frames_bytes,checksum");
    for i in 0..repeats+2 {
        // Identical animated model transforms for both paths; setup is untimed.
        for (j,draw) in draws.iter_mut().enumerate() {
            draw.model=Transform{translation:Vec3::new(
                (j%side) as f32-(side-1) as f32*0.5,
                (j/side) as f32-(side-1) as f32*0.5,-5.),
                rotation:Quat::from_axis_angle(Vec3::new(0.5,1.,0.),0.2+i as f32*0.035+j as f32*0.01).unwrap(),
                scale:Vec3::new(0.65,0.65,0.65)}.matrix();
        }
        let run=|cached|timed(&gpu,&assets,cached,&draws,vp,width,height,limits,&budget);
        // Alternate order to reduce systematic first/second-run effects.
        let ((t,ti),(p,pi))=if i%2==0 {
            let t=run(None);let p=run(Some(&persistent));(t,p)
        } else {
            let p=run(Some(&persistent));let t=run(None);(t,p)
        };
        assert_eq!(ti.rgba(),pi.rgba(),"frame {i} mismatch");
        assert!(ti.rgba().chunks_exact(4).any(|pixel|pixel!=CLEAR));
        let hash=checksum(ti.rgba());
        drop(ti);drop(pi);
        assert_eq!(budget.used(),resident_baseline);
        if i>=2 {
            report("temporary",i-2,width,height,count,initial_prepare_ns,&t,hash);
            report("persistent",i-2,width,height,count,initial_prepare_ns,&p,hash);
        }
    }
    drop(persistent);
    assert_eq!(budget.used(),host_baseline);
    drop(assets);
    assert_eq!(budget.used(),0);
    eprintln!("Graphics benchmark correctness checks passed: identical frames and released reservations.");
}
