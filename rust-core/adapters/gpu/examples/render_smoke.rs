use oe_core::{assets::{AlphaMode,Assets,Material,TextureId,quad,cube},budget::Budget,camera::Camera,
    compute::ComputeBackend,lighting::DirectionalLight,ecs::World,math::{Vec3,Quat,Transform},
    render::{extract,Renderable,MeshId,MaterialId}};
use oe_gpu::{Gpu,graphics::{RenderLimits,RenderedImage,PbrSurface,PbrView,ShadowView,HdrSettings,HdrView,SkyView}};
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
    // Four-sample coverage must resolve fractional edge colors at native size.
    {
        let baseline=budget.used();
        let snapshot=gpu.prepare_graphics_msaa(&assets,&draws,limits).unwrap();
        let mut aa=gpu.create_frame_target_msaa(129,97).unwrap();
        assert_eq!(aa.resident_bytes(),129*97*36);
        let mut draw=draws[0];draw.mesh=MeshId(1);draw.material=MaterialId(1);
        draw.model=Transform{translation:Vec3::new(0.,0.,-2.),rotation:Quat::from_axis_angle(Vec3::new(0.,0.,1.),0.37).unwrap(),..Transform::default()}.matrix();
        gpu.render_to_target(&snapshot,&mut aa,&[draw],vp,clear,limits).unwrap();
        let image=gpu.read_target(&aa).unwrap();
        assert!(image.rgba().chunks_exact(4).any(|p|p[0]>clear[0]&&p[0]<red[0]));
        drop(image);drop(aa);drop(snapshot);assert_eq!(budget.used(),baseline);
    }
    // Known +Z-facing quad: viewer-facing geometric normal and exact
    // ambient-only color when the light is behind the plane.
    let resources=gpu.prepare_graphics(&assets,&draws,limits).unwrap();
    let mut target=gpu.create_frame_target(129,97).unwrap();
    for (direction,expected) in [(Vec3::new(0.,0.,1.),red),
        (Vec3::new(0.,0.,-1.),[55,10,15,255])]{
        let light=DirectionalLight::new(direction,0.25).unwrap();
        gpu.render_to_target_lit(&resources,&mut target,&draws,vp,clear,limits,Some(light)).unwrap();
        let lit=gpu.read_target(&target).unwrap();
        assert_eq!(pixel(&lit,64,48),expected);
        assert_eq!(pixel(&lit,0,0),clear);
    }
    // Reuse the same resources and target while changing the light, then
    // restore the original unlit path. A rejected draw must preserve it.
    gpu.render_to_target(&resources,&mut target,&draws,vp,clear,limits).unwrap();
    let original=gpu.read_target(&target).unwrap();
    assert_eq!(pixel(&original,64,48),red);
    let mut invalid=draws[0];
    invalid.model.cols[0][3]=0.25; // projective rather than affine
    let light=DirectionalLight::new(Vec3::new(0.,0.,1.),0.25).unwrap();
    assert!(gpu.render_to_target_lit(&resources,&mut target,&[invalid],vp,clear,limits,Some(light)).is_err());
    assert!(target.has_frame());
    let hold=budget.reserve(budget.available()).unwrap();
    assert!(gpu.render_to_target_lit(&resources,&mut target,&draws,vp,clear,limits,Some(light)).is_err());
    drop(hold);
    let preserved=gpu.read_target(&target).unwrap();
    assert_eq!(original.rgba(),preserved.rgba());
    drop(preserved);drop(original);
    // PBR parameters must change real pixels without changing the upload.
    {
        let mut surfaces=std::collections::HashMap::new();
        let light=DirectionalLight::new(Vec3::new(0.,0.,1.),0.15).unwrap();
        let mut images=Vec::new();
        for surface in [PbrSurface{metallic:0,roughness:200},
            PbrSurface{metallic:255,roughness:200},PbrSurface{metallic:255,roughness:80}]{
            surfaces.insert(MaterialId(1),surface);
            gpu.render_to_target_pbr(&resources,&mut target,&draws,vp,clear,limits,
                PbrView{eye:Vec3::ZERO,light,surfaces:&surfaces,shadow:None}).unwrap();
            let image=gpu.read_target(&target).unwrap();
            assert_eq!(pixel(&image,0,0),clear);
            let center=pixel(&image,64,48);
            assert_eq!(center[3],255);
            images.push(center);
        }
        assert_ne!(images[0],images[1]);assert_ne!(images[1],images[2]);
        assert!(gpu.render_to_target_pbr(&resources,&mut target,&draws,vp,clear,limits,
            PbrView{eye:Vec3::new(f32::NAN,0.,0.),light,surfaces:&surfaces,shadow:None}).is_err());
        assert!(target.has_frame());
        // A small front quad casts a displaced shadow on a larger rear quad.
        let mut front=draws[0];front.material=MaterialId(1);
        front.model=Transform{translation:Vec3::new(0.,0.,-2.),
            scale:Vec3::new(0.6,0.6,1.),..Transform::default()}.matrix();
        let mut back=draws[0];back.material=MaterialId(2);
        back.model=Transform{translation:Vec3::new(0.,0.,-3.),
            scale:Vec3::new(3.,2.,1.),..Transform::default()}.matrix();
        let view=Camera::orthographic(Vec3::ZERO,Quat::IDENTITY,4.,3.,0.1,10.).unwrap().view_projection();
        let light=DirectionalLight::new(Vec3::new(0.7,0.,1.),0.12).unwrap();
        surfaces.clear();
        gpu.render_to_target_pbr(&resources,&mut target,&[back,front],view,clear,limits,
            PbrView{eye:Vec3::ZERO,light,surfaces:&surfaces,shadow:None}).unwrap();
        let lit=gpu.read_target(&target).unwrap();
        gpu.render_to_target_pbr(&resources,&mut target,&[back,front],view,clear,limits,
            PbrView{eye:Vec3::ZERO,light,surfaces:&surfaces,
                shadow:Some(ShadowView{center:Vec3::new(0.,0.,-2.5),radius:3.,resolution:256})}).unwrap();
        let shaded=gpu.read_target(&target).unwrap();
        let darkened=lit.rgba().chunks_exact(4).zip(shaded.rgba().chunks_exact(4))
            .filter(|(a,b)|a[2]>a[0]&&a[2]>60&&a[2].saturating_sub(b[2])>15).count();
        assert!(darkened>10,"expected visible shadow on blue receiver, got {darkened}");
        assert_eq!(pixel(&shaded,0,0),clear);
        assert_eq!(pixel(&lit,100,48),pixel(&shaded,100,48));
        println!("PBR/shadow checks: metallic and roughness pixels {images:?}, {darkened} darkened receiver pixels");
    }
    // Smooth normals must change pixels inside a planar triangle, not
    // merely change the overall face brightness. The geometric normal is
    // identical everywhere; only the imported vertex normals vary.
    {
        let baseline=budget.used();
        let mut scene=Assets::new(budget.clone(),2);
        let (mut vertices,indices)=quad();
        for v in &mut vertices{
            v.normal=if v.position.x<0.{Vec3::new(1.,0.,0.)}else{Vec3::new(0.,0.,1.)};
        }
        scene.add_mesh(MeshId(1),&vertices,&indices).unwrap();
        scene.add_material(MaterialId(1),Material{color:[200,200,200,255],texture:None}).unwrap();
        let mut draw=draws[0];draw.mesh=MeshId(1);draw.material=MaterialId(1);
        draw.model=Transform{translation:Vec3::new(0.,0.,-2.),..Transform::default()}.matrix();
        let view=Camera::orthographic(Vec3::ZERO,Quat::IDENTITY,2.,1.5,0.1,10.).unwrap().view_projection();
        let snapshot=gpu.prepare_graphics(&scene,&[draw],limits).unwrap();
        let light=DirectionalLight::new(Vec3::new(0.,0.,1.),0.25).unwrap();
        gpu.render_to_target_lit(&snapshot,&mut target,&[draw],view,clear,limits,Some(light)).unwrap();
        let image=gpu.read_target(&target).unwrap();
        let left=pixel(&image,40,50)[0];let middle=pixel(&image,64,50)[0];let right=pixel(&image,88,50)[0];
        assert!(left>=50&&middle>left+20&&right>middle+10,"smooth GPU gradient {left} {middle} {right}");
        assert_eq!(pixel(&image,0,0),clear);
        drop(image);drop(snapshot);drop(scene);assert_eq!(budget.used(),baseline);
        println!("Smooth vertex normal interpolation passed: {left} -> {middle} -> {right}");
    }
    // glTF packed metallic/roughness data must change actual PBR pixels.
    {
        let baseline=budget.used();let mut scene=Assets::new(budget.clone(),4);
        let (v,i)=quad();scene.add_mesh(MeshId(1),&v,&i).unwrap();
        scene.add_material(MaterialId(1),Material{color:[200,90,50,255],texture:None}).unwrap();
        scene.add_texture(TextureId(1),1,1,&[0,230,0,255]).unwrap();
        scene.add_texture(TextureId(2),1,1,&[0,60,255,255]).unwrap();
        let mut draw=draws[0];draw.mesh=MeshId(1);draw.material=MaterialId(1);
        draw.model=Transform{translation:Vec3::new(0.,0.,-2.),..Transform::default()}.matrix();
        let light=DirectionalLight::new(Vec3::new(0.,0.,1.),0.2).unwrap();
        let surfaces=std::collections::HashMap::from([(MaterialId(1),PbrSurface{metallic:255,roughness:255})]);
        let mut pixels=Vec::new();
        for id in [TextureId(1),TextureId(2)]{
            scene.set_metallic_roughness_map(MaterialId(1),Some(id)).unwrap();
            assert!(scene.remove_texture(id).is_err());
            let snapshot=gpu.prepare_graphics(&scene,&[draw],limits).unwrap();
            gpu.render_to_target_pbr(&snapshot,&mut target,&[draw],vp,clear,limits,PbrView{eye:Vec3::ZERO,light,surfaces:&surfaces,shadow:None}).unwrap();
            let image=gpu.read_target(&target).unwrap();pixels.push(pixel(&image,64,48));
        }
        assert_ne!(pixels[0],pixels[1]);drop(scene);assert_eq!(budget.used(),baseline);
        println!("Packed metallic/roughness map pixels: {pixels:?}");
    }
    // Occlusion darkens ambient only; emissive color is independent of base.
    {
        let baseline=budget.used();let mut scene=Assets::new(budget.clone(),4);
        let (v,i)=quad();scene.add_mesh(MeshId(1),&v,&i).unwrap();
        scene.add_material(MaterialId(1),Material{color:[180,180,180,255],texture:None}).unwrap();
        scene.add_texture(TextureId(1),1,1,&[0,0,0,255]).unwrap();
        scene.add_texture(TextureId(2),1,1,&[255,0,0,255]).unwrap();
        let mut draw=draws[0];draw.mesh=MeshId(1);draw.material=MaterialId(1);
        draw.model=Transform{translation:Vec3::new(0.,0.,-2.),..Transform::default()}.matrix();
        let light=DirectionalLight::new(Vec3::new(0.,0.,-1.),0.5).unwrap();
        let surfaces=std::collections::HashMap::new();
        let mut pixels=Vec::new();
        use oe_core::assets::MaterialDetail;
        for detail in [MaterialDetail::default(),MaterialDetail{occlusion:Some(TextureId(1)),..Default::default()},
            MaterialDetail{occlusion:Some(TextureId(1)),emissive:Some(TextureId(2)),emissive_factor:[1.;3],..Default::default()}]{
            scene.set_material_detail(MaterialId(1),detail).unwrap();
            let snapshot=gpu.prepare_graphics(&scene,&[draw],limits).unwrap();
            gpu.render_to_target_pbr(&snapshot,&mut target,&[draw],vp,clear,limits,PbrView{eye:Vec3::ZERO,light,surfaces:&surfaces,shadow:None}).unwrap();
            let image=gpu.read_target(&target).unwrap();pixels.push(pixel(&image,64,48));
        }
        assert!(pixels[0][0]>60);assert_eq!(pixels[1],[0,0,0,255]);assert_eq!(pixels[2],[255,0,0,255]);
        assert!(scene.remove_texture(TextureId(2)).is_err());
        drop(scene);assert_eq!(budget.used(),baseline);
        println!("Occlusion and emissive map pixels: {pixels:?}");
    }
    // Opposite tangent-space normals must produce visibly different lighting.
    {
        let baseline=budget.used();
        let mut mapped=Assets::new(budget.clone(),4);
        let (v,i)=quad();mapped.add_mesh(MeshId(1),&v,&i).unwrap();
        mapped.add_material(MaterialId(1),Material{color:[200,200,200,255],texture:None}).unwrap();
        mapped.add_texture(TextureId(1),1,1,&[255,128,128,255]).unwrap();
        mapped.add_texture(TextureId(2),1,1,&[0,128,128,255]).unwrap();
        let mut draw=draws[0];draw.material=MaterialId(1);
        draw.model=Transform{translation:Vec3::new(0.,0.,-2.),..Transform::default()}.matrix();
        let light=DirectionalLight::new(Vec3::new(1.,0.,0.25),0.05).unwrap();
        let surfaces=std::collections::HashMap::new();
        let mut samples=Vec::new();
        for id in [TextureId(1),TextureId(2)]{
            mapped.set_normal_map(MaterialId(1),Some(id)).unwrap();
            let snapshot=gpu.prepare_graphics(&mapped,&[draw],limits).unwrap();
            assert_eq!(snapshot.texture_count(),2);
            gpu.render_to_target_pbr(&snapshot,&mut target,&[draw],vp,clear,limits,
                PbrView{eye:Vec3::ZERO,light,surfaces:&surfaces,shadow:None}).unwrap();
            let image=gpu.read_target(&target).unwrap();
            samples.push(pixel(&image,64,48));
            assert_eq!(pixel(&image,0,0),clear);
        }
        assert!(i32::from(samples[0][0])-i32::from(samples[1][0])>40,"normal response: {samples:?}");
        drop(mapped);assert_eq!(budget.used(),baseline);
        println!("Tangent normal texture checks: {samples:?}");
    }
    // Authored tangent handedness must override the UV-derived fallback.
    {
        let baseline=budget.used();let mut samples=Vec::new();
        for sign in [1.,-1.]{
            let mut mapped=Assets::new(budget.clone(),3);
            let (mut v,i)=quad();for vert in &mut v{vert.normal=Vec3::new(0.,0.,1.);vert.tangent=[1.,0.,0.,sign];}
            mapped.add_mesh(MeshId(1),&v,&i).unwrap();
            mapped.add_material(MaterialId(1),Material{color:[200,200,200,255],texture:None}).unwrap();
            mapped.add_texture(TextureId(1),1,1,&[128,255,128,255]).unwrap();
            mapped.set_normal_map(MaterialId(1),Some(TextureId(1))).unwrap();
            let mut draw=draws[0];draw.mesh=MeshId(1);draw.material=MaterialId(1);
            draw.model=Transform{translation:Vec3::new(0.,0.,-2.),..Transform::default()}.matrix();
            let light=DirectionalLight::new(Vec3::new(0.,1.,0.25),0.05).unwrap();
            let surfaces=std::collections::HashMap::new();
            let snapshot=gpu.prepare_graphics(&mapped,&[draw],limits).unwrap();
            gpu.render_to_target_pbr(&snapshot,&mut target,&[draw],vp,clear,limits,PbrView{eye:Vec3::ZERO,light,surfaces:&surfaces,shadow:None}).unwrap();
            let image=gpu.read_target(&target).unwrap();samples.push(pixel(&image,64,48));
        }
        assert!(i32::from(samples[0][0])-i32::from(samples[1][0])>40,"authored tangent response: {samples:?}");
        assert_eq!(budget.used(),baseline);
    }
    // Source-over blending: opaque depth first, distant green before near red.
    {
        let baseline=budget.used();
        let mut scene=Assets::new(budget.clone(),5);
        let (v,i)=quad();scene.add_mesh(MeshId(1),&v,&i).unwrap();
        for (id,color,mode) in [(1,[255,0,0,128],AlphaMode::Blend),
            (2,[0,255,0,128],AlphaMode::Blend),(3,[0,0,255,255],AlphaMode::Opaque),
            (4,[23,45,67,0],AlphaMode::Opaque)]{
            scene.add_material(MaterialId(id),Material{color,texture:None}).unwrap();
            scene.set_alpha_mode(MaterialId(id),mode).unwrap();
        }
        let make=|id,z|{let mut d=draws[0];d.material=MaterialId(id);
            d.model=Transform{translation:Vec3::new(0.,0.,z),..Transform::default()}.matrix();d};
        let near=make(1,-2.);let far=make(2,-3.);let back=make(3,-4.);let occluder=make(4,-1.5);
        assert!(gpu.prepare_graphics(&scene,&[near,far,back],limits).is_err());
        let snapshot=gpu.prepare_graphics_cutout(&scene,&[near,far,back,occluder],limits).unwrap();
        for order in [[near,far,back],[back,near,far],[far,back,near]]{
            gpu.render_to_target(&snapshot,&mut target,&order,vp,clear,limits).unwrap();
            let image=gpu.read_target(&target).unwrap();
            let p=pixel(&image,63,47);
            for (actual,expected) in p.into_iter().zip([128,64,63,255]){
                assert!((i32::from(actual)-expected).abs()<=2,"blend pixel {p:?}");
            }
            assert_eq!(pixel(&image,0,0),clear);
        }
        gpu.render_to_target(&snapshot,&mut target,&[near,far,occluder,back],vp,clear,limits).unwrap();
        let image=gpu.read_target(&target).unwrap();
        assert_eq!(pixel(&image,63,47),[23,45,67,255]);
        drop(image);drop(snapshot);drop(scene);assert_eq!(budget.used(),baseline);
        println!("Alpha blend: source-over, sorting, opaque depth occlusion and opaque alpha override passed");
    }
    // Linear HDR response: emission survives above unity, exposure maps
    // it back to display space, bloom reaches background pixels.
    {
        let baseline=budget.used();
        let mut scene=Assets::new(budget.clone(),2);
        let (v,i)=quad();scene.add_mesh(MeshId(1),&v,&i).unwrap();
        scene.add_material(MaterialId(1),Material{color:[255;4],texture:None}).unwrap();
        let mut d=draws[0];d.material=MaterialId(1);
        d.model=Transform{translation:Vec3::new(0.,0.,-2.),..Transform::default()}.matrix();
        let snapshot=gpu.prepare_graphics_hdr(&scene,&[d],limits).unwrap();
        let light=DirectionalLight::new(Vec3::new(0.,0.,-1.),0.).unwrap();
        let mut surfaces=std::collections::HashMap::new();
        surfaces.insert(MaterialId(1),PbrSurface{metallic:255,roughness:128});
        let mut emission=std::collections::HashMap::new();
        let mut settings=HdrSettings{exposure:0.,environment:0.,bloom:0.,threshold:1.};
        let black=[0,0,0,255];
        let render=|target:&mut oe_gpu::graphics::FrameTarget,settings,emission:&std::collections::HashMap<MaterialId,u8>,sky|{
            gpu.render_to_target_hdr(&snapshot,target,&[d],vp,black,limits,
                PbrView{eye:Vec3::ZERO,light,surfaces:&surfaces,shadow:None},
                HdrView{settings,emission,sky}).unwrap();
            gpu.read_target(target).unwrap()
        };
        let dark=render(&mut target,settings,&emission,None);
        assert_eq!(pixel(&dark,64,48),black);drop(dark);
        settings.environment=1.;
        let reflection=render(&mut target,settings,&emission,None);
        assert!(pixel(&reflection,64,48)[2]>60);drop(reflection);
        // Real floating-point radiance must change the reflected spectrum.
        {
            use oe_core::environment::{Radiance,IblMaps};
            let before=budget.used();
            let source=Radiance::generate(16,8,&budget,|_,_|[4.,0.1,0.02,1.]).unwrap();
            let maps=IblMaps::bake(&source,16,8,32,&budget).unwrap();
            let mut env=gpu.prepare_graphics_hdr(&scene,&[d],limits).unwrap();
            gpu.set_environment(&mut env,Some(&maps)).unwrap();
            gpu.render_to_target_hdr(&env,&mut target,&[d],vp,black,limits,PbrView{eye:Vec3::ZERO,light,surfaces:&surfaces,shadow:None},HdrView{settings,emission:&emission,sky:None}).unwrap();
            let image=gpu.read_target(&target).unwrap();let p=pixel(&image,64,48);
            assert!(p[0]>180&&p[0]>p[1]+50,"HDR environment reflection: {p:?}");
            drop(image);drop(env);drop(maps);drop(source);assert_eq!(budget.used(),before);
        }
        settings.environment=0.;emission.insert(MaterialId(1),255);
        let bright=render(&mut target,settings,&emission,None);
        assert!(pixel(&bright,64,48)[0]>225);
        settings.exposure=-3.;
        let exposed=render(&mut target,settings,&emission,None);
        let p=pixel(&exposed,64,48)[0];
        assert!((180..=195).contains(&p),"linear HDR exposure pixel: {p}");
        drop(exposed);
        settings.exposure=0.;settings.bloom=1.;
        let bloom=render(&mut target,settings,&emission,None);
        let halo=bright.rgba().chunks_exact(4).zip(bloom.rgba().chunks_exact(4))
            .filter(|(a,b)|a[0]==0&&b[0]>10).count();
        assert!(halo>10,"bloom halo: {halo}");
        drop(bloom);drop(bright);
        settings.bloom=0.;
        let sky=render(&mut target,settings,&emission,Some(SkyView{
            forward:Vec3::new(0.,0.,-1.),right:Vec3::new(0.7,0.,0.),up:Vec3::new(0.,0.5,0.),
        }));
        assert!(pixel(&sky,0,0)[2]>pixel(&sky,0,96)[2]);drop(sky);
        assert!(gpu.render_to_target(&snapshot,&mut target,&[d],vp,black,limits).is_err());
        assert!(target.has_frame());
        let hold=budget.reserve(budget.available()).unwrap();
        assert!(gpu.render_to_target_hdr(&snapshot,&mut target,&[d],vp,black,limits,
            PbrView{eye:Vec3::ZERO,light,surfaces:&surfaces,shadow:None},
            HdrView{settings,emission:&emission,sky:None}).is_err());
        assert!(target.has_frame());drop(hold);
        // Cached attachment path retains logical memory and gives the same pixels.
        let mut cached=gpu.create_frame_target(128,96).unwrap();
        let base=cached.resident_bytes();cached.cache_attachments(true);
        let shadow=Some(ShadowView{center:Vec3::new(0.,0.,-2.),radius:3.,resolution:128});
        for _ in 0..2{
            gpu.render_to_target_hdr(&snapshot,&mut cached,&[d],vp,black,limits,
                PbrView{eye:Vec3::ZERO,light,surfaces:&surfaces,shadow},
                HdrView{settings,emission:&emission,sky:None}).unwrap();
            let result=gpu.read_target_cached(&mut cached).unwrap();
            assert!(pixel(&result,64,48)[0]>225);drop(result);
            assert_eq!(cached.resident_bytes(),base+128*128*4+128*96*8+128*96*4);
        }
        cached.cache_attachments(false);assert_eq!(cached.resident_bytes(),base);
        // Resolve HDR multisampling into linear RGBA16F, including sky,
        // before the post pass. Do not resolve directly into RGBA8.
        {
            let before=budget.used();
            let aa=gpu.prepare_graphics_hdr_msaa(&scene,&[d],limits).unwrap();
            let mut target=gpu.create_frame_target_hdr_msaa(129,97).unwrap();
            assert_eq!(target.resident_bytes(),129*97*52);
            let mut tilted=d;tilted.model=Transform{translation:Vec3::new(0.,0.,-2.),rotation:Quat::from_axis_angle(Vec3::new(0.,0.,1.),0.37).unwrap(),..Transform::default()}.matrix();
            for sky in [None,Some(SkyView{forward:Vec3::new(0.,0.,-1.),right:Vec3::new(0.7,0.,0.),up:Vec3::new(0.,0.5,0.)})]{
                gpu.render_to_target_hdr(&aa,&mut target,&[tilted],vp,black,limits,
                    PbrView{eye:Vec3::ZERO,light,surfaces:&surfaces,shadow:None},
                    HdrView{settings,emission:&emission,sky}).unwrap();
                let image=gpu.read_target(&target).unwrap();
                assert!(pixel(&image,64,48)[0]>225);
                if sky.is_none(){assert!(image.rgba().chunks_exact(4).any(|p|p[0]>10&&p[0]<225));}
                else{assert!(pixel(&image,0,0)[2]>pixel(&image,0,96)[2]);}
            }
            drop(target);drop(aa);assert_eq!(budget.used(),before);
        }
        drop(cached);
        drop(snapshot);drop(scene);assert_eq!(budget.used(),baseline);
        println!("HDR exposure, environment, procedural sky, emission and bloom: {halo} halo pixels");
    }
    // Tilt a nonuniformly scaled quad. Its center remains in view; the
    // geometric normal should match a CPU reference in world space.
    let mut tilted=draws[0];
    // Select the red material explicitly rather than relying on draw order.
    tilted.material=MaterialId(1);
    let rotation=Quat::from_axis_angle(Vec3::new(0.,1.,0.),0.6).unwrap();
    tilted.model=Transform{translation:Vec3::new(0.,0.,-2.),rotation,
        scale:Vec3::new(1.4,0.8,0.6)}.matrix();
    let expected=light.brightness(rotation.rotate(Vec3::new(0.,0.,1.))).unwrap();
    gpu.render_to_target_lit(&resources,&mut target,&[tilted],vp,clear,limits,Some(light)).unwrap();
    let tilted_image=gpu.read_target(&target).unwrap();
    let actual=pixel(&tilted_image,64,48);
    for i in 0..3{
        assert!((i32::from(actual[i])-(f32::from(red[i])*expected).round() as i32).abs()<=1,
            "tilted quad channel {i}: {:?}, reference brightness {expected}",actual);
    }
    assert_eq!(actual[3],255);
    drop(tilted_image);
    drop(target);drop(resources);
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
    drop(image);
    // Asymmetric 3x2 texture makes UV orientation, nearest lookup and tint
    // observable independently of the final cube image.
    let texels=[255,30,60,255, 20,240,80,255, 40,70,255,255,
                210,150,10,255, 110,40,190,255, 10,200,220,255];
    assets.add_texture(TextureId(1),3,2,&texels).unwrap();
    let tint=[127,200,255,255];
    assets.add_material(MaterialId(3),Material{color:tint,texture:Some(TextureId(1))}).unwrap();
    assets.add_texture(TextureId(2),1,1,&[255,255,255,128]).unwrap();
    assets.add_material(MaterialId(4),Material{color:[255;4],texture:Some(TextureId(2))}).unwrap();
    let baseline=budget.used();
    draws[0].mesh=MeshId(1);
    draws[0].material=MaterialId(3);
    draws[0].model=Transform{translation:Vec3::new(0.,0.,-2.),..Transform::default()}.matrix();
    let ortho=Camera::orthographic(Vec3::ZERO,Quat::IDENTITY,1.,1.,0.1,10.).unwrap();
    let image=gpu.render_offscreen(&assets,&draws,ortho.view_projection(),120,80,clear,limits).unwrap();
    for (row,y) in [15,65].into_iter().enumerate() {
        for (col,x) in [10,60,110].into_iter().enumerate() {
            let offset=(row*3+col)*4;
            let expected=std::array::from_fn(|i|(u16::from(texels[offset+i])*u16::from(tint[i])/255) as u8);
            assert_eq!(pixel(&image,x,y),expected,"texel {col},{row}");
        }
    }
    drop(image);
    assert_eq!(budget.used(),baseline);
    draws[0].material=MaterialId(4);
    assert!(gpu.render_offscreen(&assets,&draws,ortho.view_projection(),120,80,clear,limits).is_err());
    assert_eq!(budget.used(),baseline);
    draws[0].material=MaterialId(3);
    draws[0].mesh=MeshId(2);
    draws[0].model=Transform{translation:Vec3::new(0.,0.,-3.),
        rotation:Quat::from_axis_angle(Vec3::new(0.5,1.,0.),0.6).unwrap(),
        scale:Vec3::new(1.5,1.5,1.5)}.matrix();
    let image=gpu.render_offscreen(&assets,&draws,vp,129,97,clear,limits).unwrap();
    assert!(image.rgba().chunks_exact(4).filter(|p|*p!=clear).count()>100);
    assert_eq!(pixel(&image,0,0),clear);
    // Explicit cutout path: alpha 127 must not write depth; 128 is opaque.
    {
        let baseline=budget.used();
        let mut sprites=Assets::new(budget.clone(),4);
        let (v,i)=quad();
        sprites.add_mesh(MeshId(1),&v,&i).unwrap();
        sprites.add_texture(TextureId(1),2,1,&[255,255,255,127,255,255,255,128]).unwrap();
        sprites.add_material(MaterialId(1),Material{color:red,texture:None}).unwrap();
        sprites.add_material(MaterialId(2),Material{color:[255;4],texture:Some(TextureId(1))}).unwrap();
        let mut back=draws[0];back.mesh=MeshId(1);back.material=MaterialId(1);
        back.model=Transform{translation:Vec3::new(0.,0.,-3.),..Transform::default()}.matrix();
        let mut front=back;front.material=MaterialId(2);
        front.model=Transform{translation:Vec3::new(0.,0.,-2.),..Transform::default()}.matrix();
        assert!(gpu.prepare_graphics(&sprites,&[back,front],limits).is_err());
        let prepared=gpu.prepare_graphics_cutout(&sprites,&[back,front],limits).unwrap();
        let mut target=gpu.create_frame_target(120,80).unwrap();
        for order in [[back,front],[front,back]]{
            gpu.render_to_target(&prepared,&mut target,&order,ortho.view_projection(),clear,limits).unwrap();
            let cutout=gpu.read_target(&target).unwrap();
            assert_eq!(pixel(&cutout,20,40),red);
            assert_eq!(pixel(&cutout,100,40),[255;4]);
        }
        drop(target);drop(prepared);drop(sprites);
        assert_eq!(budget.used(),baseline);
    }
    println!("Textured graphics checks passed: six texels, orientation, tint, alpha rejection and opt-in cutout.");
    let path=std::env::args().skip(1).find(|a|!a.starts_with("--")).unwrap_or_else(||"gpu-scene.ppm".into());
    let mut f=std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
    write!(f,"P6\n{} {}\n255\n",image.width(),image.height()).unwrap();
    for p in image.rgba().chunks_exact(4){f.write_all(&p[..3]).unwrap();}
    f.flush().unwrap();
    // A persistent snapshot deduplicates shared geometry/textures, even
    // across separate materials, and survives host-side asset removal.
    assert!(assets.remove_material(MaterialId(4)));
    assert!(assets.remove_texture(TextureId(2)).unwrap());
    assets.add_material(MaterialId(5),Material{color:[255;4],texture:Some(TextureId(1))}).unwrap();
    let mut second=draws[0];
    second.material=MaterialId(5);
    let both=[draws[0],second];
    let baseline=budget.used();
    let hold=budget.reserve(budget.available()).unwrap();
    assert!(gpu.prepare_graphics(&assets,&both,limits).is_err());
    drop(hold);
    assert_eq!(budget.used(),baseline);
    let snapshot=gpu.prepare_graphics(&assets,&both,limits).unwrap();
    assert_eq!(snapshot.mesh_count(),1);
    assert_eq!(snapshot.material_count(),2);
    assert_eq!(snapshot.texture_count(),1);
    assert_eq!(snapshot.resident_bytes(),24*48+36*4+24);
    assert_eq!(budget.used(),baseline+snapshot.resident_bytes());
    drop(assets);
    let baseline=budget.used();
    for _ in 0..3 {
        let cached=gpu.render_prepared(&snapshot,&draws,vp,129,97,clear,limits).unwrap();
        assert_eq!(cached.rgba(),image.rgba());
        drop(cached);
        assert_eq!(budget.used(),baseline);
    }
    let mut target=gpu.create_frame_target(129,97).unwrap();
    let light=DirectionalLight::new(Vec3::new(-0.5,0.8,1.),0.22).unwrap();
    gpu.render_to_target_lit(&snapshot,&mut target,&draws,vp,clear,limits,Some(light)).unwrap();
    let lit=gpu.read_target(&target).unwrap();
    assert_eq!(pixel(&lit,0,0),clear);
    let mut darkened=0usize;
    for (a,b) in image.rgba().chunks_exact(4).zip(lit.rgba().chunks_exact(4)){
        if a==clear{assert_eq!(b,clear);}
        else{
            assert_eq!(a[3],b[3]);
            assert!(b[..3].iter().zip(&a[..3]).all(|(x,y)|x<=y));
            if a!=b{darkened+=1;}
        }
    }
    assert!(darkened>100);
    let lit_path=format!("{path}.lit.ppm");
    let mut lit_file=std::io::BufWriter::new(std::fs::File::create(&lit_path).unwrap());
    write!(lit_file,"P6\n{} {}\n255\n",lit.width(),lit.height()).unwrap();
    for p in lit.rgba().chunks_exact(4){lit_file.write_all(&p[..3]).unwrap();}
    lit_file.flush().unwrap();
    drop(lit);drop(target);
    assert_eq!(budget.used(),baseline);
    println!("Directional lighting checks passed: exact front/back lighting and textured cube; wrote {lit_path}");
    let mut absent=draws[0];
    absent.mesh=MeshId(999);
    assert!(gpu.render_prepared(&snapshot,&[absent],vp,129,97,clear,limits).is_err());
    let mut shifted=draws[0];
    shifted.model=Transform{translation:Vec3::new(100.,0.,-3.),..Transform::default()}.matrix();
    let offscreen=gpu.render_prepared(&snapshot,&[shifted],vp,129,97,clear,limits).unwrap();
    assert!(offscreen.rgba().chunks_exact(4).all(|p|p==clear));
    drop(offscreen);
    assert_eq!(budget.used(),baseline);
    let other=Gpu::new(Budget::new(1024*1024),fallback).unwrap();
    assert!(matches!(other.render_prepared(&snapshot,&draws,vp,129,97,clear,limits),
        Err(oe_core::device_buffer::TransferError::ForeignBuffer)));
    drop(snapshot);
    drop(image);
    assert_eq!(budget.used(),0);
    println!("Persistent graphics checks passed: shared uploads, repeated frames, snapshot lifetime and budget.");
    println!("Offscreen graphics checks passed: {} ({:?}), wrote {path}",gpu.name(),gpu.kind());
}
