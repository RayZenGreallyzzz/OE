//! Desktop demonstration: resident graphics -> retained target -> native surface.
#![forbid(unsafe_code)]
use oe_core::{assets::{Assets,Material,cube},budget::Budget,camera::Camera,
    compute::ComputeBackend,ecs::World,math::{Vec3,Quat,Transform},
    render::{Draw,MeshId,MaterialId,Renderable,extract}};
use oe_gpu::{Gpu,graphics::{GraphicsResources,FrameTarget,RenderLimits},
    surface::{SurfacePresenter,PresentStatus},hud::HudText};
use std::{cell::Cell,rc::Rc,sync::Arc};
use winit::{dpi::PhysicalSize,event::{Event,WindowEvent},event_loop::{EventLoop,ControlFlow},
    window::{Window,WindowBuilder}};

struct Scene {
    gpu:Gpu,
    presenter:SurfacePresenter<'static>,
    resources:GraphicsResources,
    target:Option<FrameTarget>,
    draws:Vec<Draw>,
    frames:u64,
    budget:Budget,
}
impl Scene{
    fn new(window:Arc<Window>,software:bool)->Self{
        let budget=Budget::new(128*1024*1024);
        let instance=wgpu::Instance::default();
        let surface=instance.create_surface(window.clone()).expect("create window surface");
        let (gpu,presenter)=SurfacePresenter::new(&instance,surface,budget.clone(),software)
            .expect("surface-compatible GPU");
        let mut assets=Assets::new(budget.clone(),2);
        let (v,i)=cube();
        assets.add_mesh(MeshId(1),&v,&i).unwrap();
        assets.add_material(MaterialId(1),Material{color:[52,180,235,255],texture:None}).unwrap();
        let mut world=World::new(1);
        let e=world.spawn().unwrap();
        world.insert(e,Transform{translation:Vec3::new(0.,0.,-3.),..Transform::default()}).unwrap();
        world.insert(e,Renderable{mesh:MeshId(1),material:MaterialId(1),visible:true}).unwrap();
        let mut draws=Vec::new();assert!(!extract(&world,1,&mut draws));
        let resources=gpu.prepare_graphics(&assets,&draws,RenderLimits::default()).unwrap();
        drop(assets);
        eprintln!("OE desktop adapter={} kind={:?} surface={:?}",gpu.name(),gpu.kind(),presenter.format());
        let mut scene=Self{gpu,presenter,resources,target:None,draws,frames:0,budget};
        scene.resize(window.inner_size());
        scene
    }
    fn resize(&mut self,size:PhysicalSize<u32>){
        if self.presenter.size()==Some((size.width,size.height))&&self.target.is_some(){return;}
        // Drop old attachments before reserving a new size.
        self.target=None;
        self.presenter.resize(&self.gpu,size.width,size.height).expect("configure surface");
        if size.width>0&&size.height>0{
            self.target=Some(self.gpu.create_frame_target(size.width,size.height).expect("frame target"));
        }
        let target_bytes=self.target.as_ref().map_or(0,FrameTarget::resident_bytes);
        assert_eq!(self.budget.used(),self.resources.resident_bytes()+target_bytes);
    }
    fn draw(&mut self)->bool{
        let Some(target)=self.target.as_mut() else{return false;};
        let angle=(self.frames%360) as f32*0.025;
        self.draws[0].model=Transform{translation:Vec3::new(0.,0.,-3.),
            rotation:Quat::from_axis_angle(Vec3::new(0.4,1.,0.),angle).unwrap(),
            scale:Vec3::new(1.2,1.2,1.2)}.matrix();
        let vp=Camera::perspective(Vec3::ZERO,Quat::IDENTITY,1.,
            target.width() as f32/target.height() as f32,0.1,100.).unwrap().view_projection();
        self.gpu.render_to_target(&self.resources,target,&self.draws,vp,[18,24,36,255],RenderLimits::default()).unwrap();
        match self.presenter.present_with_hud(&self.gpu,target,&HudText::telemetry(None)).expect("present frame"){
            PresentStatus::Presented=>{self.frames+=1;true}
            PresentStatus::Suspended|PresentStatus::Timeout|PresentStatus::Reconfigured=>false,
        }
    }
}
fn main(){
    let mut software=false;
    let mut smoke=false;
    for arg in std::env::args().skip(1){
        match arg.as_str(){
            "--software"=>software=true,"--smoke"=>smoke=true,
            _=>panic!("usage: oe-desktop [--software] [--smoke]"),
        }
    }
    let event_loop=EventLoop::new().unwrap();
    let window=Arc::new(WindowBuilder::new().with_title("OE — Orvetra Engine")
        .with_inner_size(PhysicalSize::new(640,480)).build(&event_loop).unwrap());
    let mut scene=Scene::new(window.clone(),software);
    let passed=Rc::new(Cell::new(false));
    let completed=passed.clone();
    let mut resized=false;
    let mut resize_requested=false;
    event_loop.run(move |event,elwt|{
        elwt.set_control_flow(ControlFlow::Wait);
        match event{
            Event::WindowEvent{window_id,event} if window_id==window.id()=>match event{
                WindowEvent::CloseRequested=>elwt.exit(),
                WindowEvent::Resized(size)=>{
                    scene.resize(size);
                    if resize_requested&&size==PhysicalSize::new(400,300){resized=true;}
                    window.request_redraw();
                }
                WindowEvent::RedrawRequested=>{
                    if scene.draw()&&smoke{
                        if !resize_requested{
                            // Explicitly exercise the zero-size suspension path.
                            scene.resize(PhysicalSize::new(0,0));
                            assert!(scene.presenter.size().is_none());
                            assert!(scene.target.is_none());
                            resize_requested=true;
                            if let Some(size)=window.request_inner_size(PhysicalSize::new(400,300)){
                                scene.resize(size);resized=size==PhysicalSize::new(400,300);
                            }
                        }else if resized&&scene.frames>=4{
                            println!("OE desktop surface smoke passed: {} presented frames, resize and suspension.",scene.frames);
                            completed.set(true);elwt.exit();
                        }
                    }
                }
                _=>{}
            },
            Event::AboutToWait=>{if scene.target.is_some(){window.request_redraw();}},
            _=>{}
        }
    }).unwrap();
    if smoke{assert!(passed.get(),"desktop smoke did not complete");}
}
