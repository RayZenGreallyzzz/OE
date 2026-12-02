//! Android NativeActivity diagnostic. The surface and every device-owned
//! resource are released synchronously on Suspended, before returning to winit.
#![deny(unsafe_code)]

#[cfg(target_os="android")]
mod android {
    use oe_core::{assets::{Assets,Material,TextureId,cube},budget::Budget,camera::Camera,
        compute::ComputeBackend,ecs::World,math::{Vec3,Quat,Transform},
        render::{Draw,MeshId,MaterialId,Renderable,extract}};
    use oe_gpu::{Gpu,graphics::{GraphicsResources,FrameTarget,RenderLimits},
        surface::{SurfacePresenter,PresentStatus}};
    use std::{sync::Arc,time::{Duration,Instant}};
    use winit::{dpi::PhysicalSize,event::{Event,WindowEvent},
        event_loop::{EventLoopBuilder,ControlFlow},
        platform::android::{activity::AndroidApp,EventLoopBuilderExtAndroid},
        window::{Window,WindowBuilder}};

    // Drop order is intentional: target and resources before surface/device,
    // then the native window. No native surface survives suspension.
    struct Scene{
        target:Option<FrameTarget>,
        resources:GraphicsResources,
        presenter:SurfacePresenter<'static>,
        gpu:Gpu,
        window:Arc<Window>,
        draws:Vec<Draw>,
        budget:Budget,
        started:Instant,
        frames:u64,
    }
    type Failure=String;
    fn fail(e:impl std::fmt::Debug)->Failure{format!("{e:?}")}
    impl Scene{
        fn new(window:Arc<Window>,budget:Budget)->Result<Self,Failure>{
            let instance=wgpu::Instance::new(wgpu::InstanceDescriptor{
                backends:wgpu::Backends::VULKAN,..Default::default()
            });
            let surface=instance.create_surface(window.clone()).map_err(fail)?;
            let (gpu,presenter)=SurfacePresenter::new(&instance,surface,budget.clone(),false).map_err(fail)?;
            let mut assets=Assets::new(budget.clone(),3);
            let (v,i)=cube();
            assets.add_mesh(MeshId(1),&v,&i).map_err(fail)?;
            assets.add_texture(TextureId(1),2,2,&[
                235,145,40,255,30,130,230,255,40,190,110,255,190,65,160,255
            ]).map_err(fail)?;
            assets.add_material(MaterialId(1),Material{color:[255;4],texture:Some(TextureId(1))}).map_err(fail)?;
            let mut world=World::new(1);
            let e=world.spawn().map_err(fail)?;
            world.insert(e,Transform{translation:Vec3::new(0.,0.,-3.),..Transform::default()}).map_err(fail)?;
            world.insert(e,Renderable{mesh:MeshId(1),material:MaterialId(1),visible:true}).map_err(fail)?;
            let mut draws=Vec::new();
            if extract(&world,1,&mut draws)||draws.len()!=1{return Err("draw extraction failed".into());}
            let resources=gpu.prepare_graphics(&assets,&draws,RenderLimits::default()).map_err(fail)?;
            drop(assets);
            log::info!("adapter={} kind={:?} surface={:?}",gpu.name(),gpu.kind(),presenter.format());
            let size=window.inner_size();
            let mut scene=Self{target:None,resources,presenter,gpu,window,draws,budget,started:Instant::now(),frames:0};
            scene.resize(size)?;
            Ok(scene)
        }
        fn resize(&mut self,size:PhysicalSize<u32>)->Result<(),Failure>{
            if self.presenter.size()==Some((size.width,size.height))&&self.target.is_some(){return Ok(());}
            self.target=None;
            self.presenter.resize(&self.gpu,size.width,size.height).map_err(fail)?;
            if size.width!=0&&size.height!=0{
                self.target=Some(self.gpu.create_frame_target(size.width,size.height).map_err(fail)?);
            }
            let expected=self.resources.resident_bytes()+self.target.as_ref().map_or(0,FrameTarget::resident_bytes);
            if self.budget.used()!=expected{return Err("resize budget mismatch".into());}
            log::info!("resize {}x{} resident={expected}",size.width,size.height);
            Ok(())
        }
        fn render(&mut self)->Result<(),Failure>{
            let Some(target)=self.target.as_mut() else{return Ok(());};
            let angle=self.started.elapsed().as_secs_f32()%6.283185;
            self.draws[0].model=Transform{translation:Vec3::new(0.,0.,-3.),
                rotation:Quat::from_axis_angle(Vec3::new(0.4,1.,0.),angle).ok_or("invalid rotation")?,
                scale:Vec3::new(1.0,1.0,1.0)}.matrix();
            let vp=Camera::perspective(Vec3::ZERO,Quat::IDENTITY,1.,
                target.width() as f32/target.height() as f32,0.1,100.)
                .ok_or("invalid camera")?.view_projection();
            self.gpu.render_to_target(&self.resources,target,&self.draws,vp,[18,24,36,255],RenderLimits::default()).map_err(fail)?;
            match self.presenter.present(&self.gpu,target).map_err(fail)?{
                PresentStatus::Presented=>{
                    self.frames=self.frames.saturating_add(1);
                    if self.frames==1||self.frames%120==0{log::info!("presented frames={}",self.frames);}
                }
                PresentStatus::Reconfigured=>log::info!("surface reconfigured"),
                PresentStatus::Timeout|PresentStatus::Suspended=>{}
            }
            Ok(())
        }
    }
    fn release(scene:&mut Option<Scene>,budget:&Budget){
        drop(scene.take());
        log::info!("released scene; logical bytes={}",budget.used());
    }

    // Android's native-activity glue requires this exported Rust ABI symbol.
    // No unsafe block or raw handle construction is used in the adapter.
    #[allow(unsafe_code)]
    #[no_mangle]
    fn android_main(app:AndroidApp){
        android_logger::init_once(android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info).with_tag("OE-GPU"));
        let event_loop=match EventLoopBuilder::new().with_android_app(app).build(){
            Ok(e)=>e,Err(e)=>{log::error!("event loop: {e:?}");return;}
        };
        let budget=Budget::new(128*1024*1024);
        let mut scene:Option<Scene>=None;
        let mut focused=true;
        let mut next=Instant::now();
        let result=event_loop.run(move |event,elwt|{
            elwt.set_control_flow(ControlFlow::Wait);
            match event{
                Event::Resumed=>{
                    if scene.is_none(){
                        focused=true;
                        let opened=WindowBuilder::new().with_title("OE GPU Smoke").build(elwt)
                            .map_err(fail).and_then(|w|Scene::new(Arc::new(w),budget.clone()));
                        match opened{
                            Ok(s)=>{scene=Some(s);next=Instant::now();log::info!("resumed");}
                            Err(e)=>{log::error!("resume failed: {e}");elwt.exit();}
                        }
                    }
                }
                Event::Suspended=>{focused=false;release(&mut scene,&budget);}
                Event::WindowEvent{window_id,event}=>{
                    if let Some(s)=scene.as_mut(){
                        if s.window.id()!=window_id{return;}
                        let result=match event{
                            WindowEvent::CloseRequested=>{elwt.exit();Ok(())}
                            WindowEvent::Focused(f)=>{focused=f;next=Instant::now();Ok(())}
                            WindowEvent::Resized(size)=>s.resize(size),
                            WindowEvent::RedrawRequested if focused=>s.render(),
                            _=>Ok(()),
                        };
                        if let Err(e)=result{
                            log::error!("frame failed: {e}");
                            release(&mut scene,&budget);elwt.exit();
                        }
                    }
                }
                Event::AboutToWait=>{
                    if let Some(s)=scene.as_ref(){
                        if focused&&s.target.is_some(){
                            let now=Instant::now();
                            if now>=next{
                                s.window.request_redraw();
                                next=now+Duration::from_millis(33);
                            }
                            elwt.set_control_flow(ControlFlow::WaitUntil(next));
                        }
                    }
                }
                Event::LoopExiting=>release(&mut scene,&budget),
                _=>{}
            }
        });
        if let Err(e)=result{log::error!("event loop ended: {e:?}");}
    }
}
