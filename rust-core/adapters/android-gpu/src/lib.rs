//! Android NativeActivity diagnostic. The surface and every device-owned
//! resource are released synchronously on Suspended, before returning to winit.
#![deny(unsafe_code)]

#[cfg(target_os="android")]
mod android {
    use oe_core::{assets::{Assets,Material,TextureId,cube},budget::Budget,camera::Camera,
        compute::ComputeBackend,ecs::World,math::{Vec2,Vec3,Quat,Transform},
        input::{OrbitInput,PointerPhase,FrameMeter,TapTracker},
        picking::Ray,
        lighting::DirectionalLight,
        playground::{self,Playground},
        render::{Draw,MeshId,MaterialId,Renderable,extract}};
    use oe_gpu::{Gpu,graphics::{GraphicsResources,FrameTarget,RenderLimits},
        surface::{SurfacePresenter,PresentStatus},hud::HudText};
    use std::{sync::Arc,time::{Duration,Instant}};
    use winit::{dpi::PhysicalSize,event::{Event,WindowEvent,Touch,TouchPhase},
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
        cube:Draw,
        playground:Playground,
        show_physics:bool,
        budget:Budget,
        input:OrbitInput,
        tap:TapTracker,
        touch_epoch:Instant,
        last_camera:Option<Camera>,
        meter:FrameMeter,
        hud:HudText,
        last_frame:Instant,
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
            let mut assets=Assets::new(budget.clone(),9);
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
            let cube=draws[0];
            playground::add_assets(&mut assets).map_err(fail)?;
            let playground=Playground::new().map_err(fail)?;
            playground.extract(&mut draws);
            draws.push(cube);
            let resources=gpu.prepare_graphics(&assets,&draws,RenderLimits::default()).map_err(fail)?;
            drop(assets);
            log::info!("adapter={} kind={:?} surface={:?}",gpu.name(),gpu.kind(),presenter.format());
            let size=window.inner_size();
            let mut scene=Self{target:None,resources,presenter,gpu,window,draws,cube,playground,show_physics:true,budget,input:OrbitInput::default(),tap:TapTracker::default(),touch_epoch:Instant::now(),last_camera:None,meter:FrameMeter::default(),hud:HudText::telemetry(None),last_frame:Instant::now(),frames:0};
            scene.resize(size)?;
            Ok(scene)
        }
        fn resize(&mut self,size:PhysicalSize<u32>)->Result<(),Failure>{
            if self.presenter.size()==Some((size.width,size.height))&&self.target.is_some(){return Ok(());}
            self.reset_gestures();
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
        fn reset_gestures(&mut self){
            self.input.cancel_all();
            self.tap.cancel();
            self.last_camera=None;
            self.playground.reset_clock();
            self.meter.reset();
            self.hud=HudText::telemetry(None);
            self.last_frame=Instant::now();
        }
        fn touch(&mut self,t:Touch){
            let Some(target)=self.target.as_ref() else{return;};
            let phase=match t.phase{
                TouchPhase::Started=>PointerPhase::Start,
                TouchPhase::Moved=>PointerPhase::Move,
                TouchPhase::Ended=>PointerPhase::End,
                TouchPhase::Cancelled=>PointerPhase::Cancel,
            };
            // Tap the diagnostics panel to switch between the two scenes.
            // Match the presentation shader's physical-pixel panel bounds.
            let scale=(target.width().min(target.height())/200).clamp(1,4);
            if phase==PointerPhase::Start&&self.input.active_count()==0
                &&t.location.x>=8.&&t.location.y>=8.
                &&t.location.x<f64::from(8+84*scale)&&t.location.y<f64::from(8+18*scale){
                self.show_physics=!self.show_physics;
                self.input.reset();self.reset_gestures();
                log::info!("scene={}",if self.show_physics{"physics"}else{"cube"});
                return;
            }
            // Android can deliver stale contacts after focus/size changes.
            let p=Vec2::new(t.location.x as f32,t.location.y as f32);
            let viewport=Vec2::new(target.width() as f32,target.height() as f32);
            let at=self.touch_epoch.elapsed();
            let active=self.input.active_count();
            let accepted=self.input.pointer(t.id,phase,p,viewport).is_ok();
            if !accepted{self.tap.cancel();return;}
            if !self.show_physics{return;}
            match phase{
                PointerPhase::Start if active==0=>self.tap.start(t.id,p,viewport,at),
                PointerPhase::Start|PointerPhase::Cancel=>self.tap.cancel(),
                PointerPhase::Move=>self.tap.moved(t.id,p),
                PointerPhase::End=>{
                    if let Some(point)=self.tap.finish(t.id,p,at){
                        if let Some(ray)=self.last_camera.and_then(|c|Ray::from_screen(c,point,viewport)){
                            match self.playground.kick(ray){
                                Ok(Some(entity))=>log::info!("physics kick entity={entity:?}"),
                                Ok(None)=>{},
                                Err(e)=>log::warn!("physics kick rejected: {e:?}"),
                            }
                        }
                    }
                }
            }
        }
        fn render(&mut self)->Result<(),Failure>{
            let Some(target)=self.target.as_mut() else{return Ok(());};
            let start=Instant::now();
            let dt=start.duration_since(self.last_frame);
            self.last_frame=start;
            let aspect=target.width() as f32/target.height() as f32;
            self.last_camera=None;
            let camera=if self.show_physics{
                let report=self.playground.advance(dt,&self.budget).map_err(fail)?;
                if report.restarted{log::info!("physics playground restarted");}
                if self.frames%120==0{
                    log::info!("physics steps={} floor={} sphere={} sweep={} pairs={} dropped_ms={}",
                        report.steps,report.floor_contacts,report.sphere_contacts,
                        report.sweep_checks,report.pair_checks,report.dropped.as_millis());
                }
                self.playground.extract(&mut self.draws);
                let base=Quat::from_axis_angle(Vec3::new(1.,0.,0.),-0.36).ok_or("invalid camera")?;
                let rotation=self.input.rotation().compose(base);
                let center=Vec3::new(0.,1.5,0.);
                let distance=(self.input.distance()*3.2).max(5.5)/aspect.min(1.);
                let position=center+rotation.rotate(Vec3::new(0.,0.,distance));
                Camera::perspective(position,rotation,0.9,aspect,0.1,100.)
                    .ok_or("invalid physics camera")?
            }else{
                self.input.advance(dt);
                self.draws.clear();
                let mut cube=self.cube;
                cube.model=Transform{translation:Vec3::new(0.,0.,-self.input.distance()),
                    rotation:self.input.rotation(),scale:Vec3::ONE}.matrix();
                self.draws.push(cube);
                Camera::perspective(Vec3::ZERO,Quat::IDENTITY,1.,aspect,0.1,100.)
                    .ok_or("invalid cube camera")?
            };
            let light=DirectionalLight::new(Vec3::new(-0.5,0.8,1.),0.28).ok_or("invalid light")?;
            self.gpu.render_to_target_lit(&self.resources,target,&self.draws,camera.view_projection(),[18,24,36,255],RenderLimits::default(),Some(light)).map_err(fail)?;
            let status=self.presenter.present_with_hud(&self.gpu,target,&self.hud).map_err(fail)?;
            match status{
                PresentStatus::Presented=>{
                    if self.show_physics{self.last_camera=Some(camera);}
                    self.frames=self.frames.saturating_add(1);
                    if self.frames==1||self.frames%120==0{log::info!("presented frames={}",self.frames);}
                }
                PresentStatus::Reconfigured=>log::info!("surface reconfigured"),
                PresentStatus::Timeout|PresentStatus::Suspended=>{}
            }
            if let Some(r)=self.meter.sample(dt,(status==PresentStatus::Presented).then(||start.elapsed())){
                self.hud=HudText::telemetry(Some(r));
                log::info!("present_fps={:.1} mean_work_ms={:.2} max_work_ms={:.2} presented={} logical_bytes={}",
                    r.fps,r.mean_work_ms,r.max_work_ms,r.presented,self.budget.used());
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
                            WindowEvent::Focused(f)=>{focused=f;s.reset_gestures();next=Instant::now();Ok(())}
                            WindowEvent::Resized(size)=>s.resize(size),
                            WindowEvent::Touch(t) if focused=>{s.touch(t);Ok(())}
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
