//! INFERNO desktop foundation: real OE physics preview, UI-only workspace state.
#![deny(unsafe_code)]
mod theme;
mod brand;
mod state;
use eframe::egui::{self,Color32,RichText,Vec2,TextureHandle,TextureOptions};
use oe_core::{assets::Assets,budget::Budget,camera::Camera,ecs::Entity,math::{Quat,Transform,Vec3,Vec2 as CoreVec2},
    physics::SphereBody,picking::Ray,playground::{self,Playground},render::Draw,software::Frame};
use state::{Dock,Playback,StudioState,Workspace,WORKSPACES,compact_layout};
use theme::*;
use std::time::{Duration,Instant};

const W:u32=384;
const H:u32=216;
const PERIOD:Duration=Duration::from_millis(67);
struct Preview{
    scene:Playground,assets:Assets,budget:Budget,frame:Frame,draws:Vec<Draw>,
    camera:Camera,texture:Option<TextureHandle>,selected:Option<Entity>,
    last:Instant,dirty:bool,work_ms:f64,
}
impl Preview{
    fn new()->Self{
        let budget=Budget::new(8*1024*1024);
        let mut assets=Assets::new(budget.clone(),6);
        playground::add_assets(&mut assets).expect("playground assets");
        let rotation=Quat::from_axis_angle(Vec3::new(1.,0.,0.),-0.36).unwrap();
        let position=Vec3::new(0.,1.5,0.)+rotation.rotate(Vec3::new(0.,0.,8.));
        let camera=Camera::perspective(position,rotation,0.9,W as f32/H as f32,0.1,100.).unwrap();
        Self{scene:Playground::new().unwrap(),assets,frame:Frame::new(W,H,&budget).unwrap(),budget,
            draws:Vec::with_capacity(playground::DRAWS),camera,texture:None,selected:None,
            last:Instant::now(),dirty:true,work_ms:0.}
    }
    fn reset(&mut self){self.scene.restart();self.reset_clock();self.dirty=true;}
    fn reset_clock(&mut self){self.scene.reset_clock();self.last=Instant::now();}
    fn update(&mut self,ctx:&egui::Context,playback:Playback)->Result<(),String>{
        let elapsed=self.last.elapsed();
        if !self.dirty&&(playback!=Playback::Playing||elapsed<PERIOD){return Ok(());}
        self.last=Instant::now();
        if playback==Playback::Playing{
            self.scene.advance(elapsed,&self.budget).map_err(|e|format!("{e:?}"))?;
        }
        self.scene.extract(&mut self.draws);
        self.frame.clear([15,20,31,255]);
        self.frame.draw(&self.assets,&self.draws,self.camera.view_projection(),6000)
            .map_err(|e|format!("{e:?}"))?;
        let image=egui::ColorImage::from_rgba_unmultiplied([W as usize,H as usize],self.frame.rgba());
        if let Some(t)=&mut self.texture{t.set(image,TextureOptions::LINEAR);}
        else{self.texture=Some(ctx.load_texture("oe-physics-preview",image,TextureOptions::LINEAR));}
        self.work_ms=self.last.elapsed().as_secs_f64()*1000.;
        self.dirty=false;Ok(())
    }
}
#[derive(Clone,Copy,PartialEq,Eq)]
enum MobilePage{Scene,Hierarchy,Inspector,Resources,Assistant}
struct Studio{
    state:StudioState,preview:Preview,filter:String,logs:Vec<String>,
    brand:TextureHandle,
    mobile_page:MobilePage,
    smoke:bool,frames:usize,started:Instant,
}
impl Studio{
    fn new(cc:&eframe::CreationContext<'_>,smoke:bool)->Self{
        theme::install(&cc.egui_ctx);
        Self{state:StudioState::default(),preview:Preview::new(),filter:String::new(),brand:brand::load(&cc.egui_ctx),mobile_page:MobilePage::Scene,
            logs:vec!["OE Core / physics playground ready".into(),"INFERNO UI foundation / experimental".into()],
            smoke,frames:0,started:Instant::now()}
    }
    fn accent(&self)->Color32{match self.state.workspace{Workspace::Ai=>VIOLET,Workspace::Hybrid=>AMBER,_=>FIRE}}
    fn log(&mut self,s:impl Into<String>){if self.logs.len()>=128{self.logs.remove(0);}self.logs.push(s.into());}
    fn header(&mut self,ctx:&egui::Context){
        let accent=self.accent();
        let screen=ctx.screen_rect();
        let compact=compact_layout(screen.width(),screen.height());
        egui::TopBottomPanel::top("brand").frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(8.))).show(ctx,|ui|{
            ui.horizontal(|ui|{
                let width=(ui.available_width()*if compact{1.0}else{0.48}).clamp(1.,if compact{430.}else{780.});
                ui.add(egui::Image::new((self.brand.id(),Vec2::new(width,width*41./390.))));
                if ui.available_width()>260.{ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    ui.label(RichText::new("INFERNO  /  FOUNDATION").color(AMBER).strong());
                    ui.label(RichText::new("RUST CORE").color(GREEN));
                });}
            });
            ui.separator();
            egui::ScrollArea::horizontal().id_source("workspace_tabs").show(ui,|ui|{
                ui.horizontal(|ui|{
                    for (mode,label,sub) in WORKSPACES{
                        let c=match mode{Workspace::Game=>FIRE,Workspace::Ai=>VIOLET,Workspace::Hybrid=>AMBER,_=>accent};
                        if theme::tab(ui,label,sub,110.,self.state.workspace==mode,c,self.state.glow).clicked(){self.state.workspace=mode;}
                    }
                });
            });
        });
        egui::TopBottomPanel::top("commands").frame(theme::frame()).show(ctx,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.menu_button("File",|ui|{
                    if ui.button("Reset demo scene").clicked(){self.preview.reset();self.state.stop();ui.close_menu();}
                    if ui.button("Exit").clicked(){ctx.send_viewport_cmd(egui::ViewportCommand::Close);}
                });
                ui.menu_button("View",|ui|{
                    ui.checkbox(&mut self.state.hierarchy,"Hierarchy");
                    ui.checkbox(&mut self.state.inspector,"Inspector");
                    ui.checkbox(&mut self.state.bottom,"Bottom dock");
                    ui.checkbox(&mut self.state.assistant,"AI assistant");
                    if ui.button("Reset layout").clicked(){self.state.reset_layout();}
                });
                ui.menu_button("Settings",|ui|{ui.checkbox(&mut self.state.glow,"Neon glow");});
                ui.separator();
                let size=if compact{[62.,40.]}else{[62.,26.]};
                if ui.add_sized(size,egui::Button::new(RichText::new("▶ PLAY").color(GREEN))).clicked(){self.state.play();self.preview.reset_clock();}
                if ui.add_sized(size,egui::Button::new(RichText::new("Ⅱ PAUSE").color(TEXT))).clicked(){self.state.pause();}
                if ui.add_sized(size,egui::Button::new(RichText::new("■ STOP").color(RED))).clicked(){self.state.stop();self.preview.reset();}
                if !compact{
                    ui.label(format!("{:?}",self.state.playback));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                        ui.label(RichText::new("OE CPU reference / wgpu UI").color(MUTED));
                    });
                }
            });
        });
    }
    fn status(&self,ctx:&egui::Context){
        let screen=ctx.screen_rect();
        let compact=compact_layout(screen.width(),screen.height());
        egui::TopBottomPanel::bottom("status").frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(7.))).show(ctx,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.label(RichText::new("● CORE READY").color(GREEN).strong());ui.separator();
                ui.label(format!("Preview {:.2} ms",self.preview.work_ms));ui.separator();
                ui.label(format!("Logical RAM {:.2} MiB",self.preview.budget.used() as f64/1048576.));ui.separator();
                if !compact{
                    ui.label(format!("Draws {}",self.preview.draws.len()));ui.separator();
                    ui.label(RichText::new("GPU / VRAM / OS CPU: not sampled").color(MUTED));
                }
            });
        });
    }
    fn navigation(&mut self,ctx:&egui::Context){
        egui::SidePanel::left("navigation").exact_width(132.).frame(theme::frame()).show(ctx,|ui|{
            theme::title(ui,"WORKSPACE",self.accent());
            for (mode,label) in [(Workspace::Game,"Scene"),(Workspace::Hybrid,"World / Hybrid"),
                (Workspace::Assets,"Resources"),(Workspace::Animation,"Animation"),
                (Workspace::Materials,"Materials"),(Workspace::Audio,"Audio"),
                (Workspace::Ai,"AI models / agents"),(Workspace::Nodes,"Node graph"),
                (Workspace::Code,"Code"),(Workspace::Profiler,"Profiler")]{
                if ui.selectable_label(self.state.workspace==mode,label).clicked(){self.state.workspace=mode;}
            }
            ui.separator();
            ui.checkbox(&mut self.state.hierarchy,"Hierarchy");
            ui.checkbox(&mut self.state.inspector,"Inspector");
            ui.checkbox(&mut self.state.bottom,"Bottom dock");
        });
    }
    fn hierarchy(&mut self,ctx:&egui::Context){
        if self.state.hierarchy{
            egui::SidePanel::left("hierarchy").resizable(true).default_width(190.).min_width(135.)
                .frame(theme::frame()).show(ctx,|ui|{
                theme::title(ui,"SCENE HIERARCHY",self.accent());
                ui.text_edit_singleline(&mut self.filter);
                egui::ScrollArea::vertical().show(ui,|ui|{
                    ui.label(RichText::new("▾ Physics Playground").strong());
                    let filter=self.filter.to_lowercase();
                    for (i,d) in self.preview.draws.iter().enumerate(){
                        let name=if i==0{"Floor".into()}else{format!("Sphere_{:02}",i)};
                        if !filter.is_empty()&&!name.to_lowercase().contains(&filter){continue;}
                        if ui.selectable_label(self.preview.selected==Some(d.entity),name).clicked(){
                            self.preview.selected=Some(d.entity);
                        }
                    }
                });
            });
        }
    }
    fn inspector(&mut self,ctx:&egui::Context){
        if !self.state.inspector{return;}
        egui::SidePanel::right("inspector").resizable(true).default_width(245.).min_width(180.)
            .frame(theme::frame()).show(ctx,|ui|{
                theme::title(ui,"INSPECTOR",self.accent());
                let Some(e)=self.preview.selected else{ui.label("Select a scene object");return;};
                ui.label(RichText::new(format!("{e:?}")).color(CYAN));
                if let Some(t)=self.preview.scene.world().get::<Transform>(e){
                    ui.separator();ui.strong("Transform");
                    for (name,v) in [("Position",t.translation),("Scale",t.scale)]{
                        ui.label(name);
                        ui.horizontal(|ui|{
                            for (name,n,c) in [("X",v.x,RED),("Y",v.y,GREEN),("Z",v.z,CYAN)]{
                                ui.label(RichText::new(format!("{name} {n:.2}")).color(c));
                            }
                        });
                    }
                }
                if let Some(b)=self.preview.scene.world().get::<SphereBody>(e){
                    ui.separator();ui.strong("Physics");
                    ui.label(format!("Mass {:.2}",b.mass()));ui.label(format!("Radius {:.3}",b.radius()));
                    ui.label(format!("Restitution {:.2}",b.restitution()));
                    ui.label(format!("Speed {:.2}",b.velocity().length()));
                }
                ui.label(RichText::new("Read-only foundation").color(MUTED));
            });
    }
    fn bottom(&mut self,ctx:&egui::Context){
        if !self.state.bottom{return;}
        let accent=self.accent();
        egui::TopBottomPanel::bottom("dock").resizable(true).default_height(174.).min_height(90.)
            .frame(theme::frame()).show(ctx,|ui|{
                ui.horizontal_wrapped(|ui|{
                    for (d,name) in [(Dock::Assets,"RESOURCES"),(Dock::Console,"CONSOLE"),(Dock::Tasks,"TASKS"),
                        (Dock::Timeline,"TIMELINE"),(Dock::AiLogs,"AI LOGS"),(Dock::Network,"NETWORK")]{
                        if ui.selectable_label(self.state.dock==d,name).clicked(){self.state.dock=d;}
                    }
                });
                ui.separator();
                if self.state.assistant{
                    egui::SidePanel::right("assistant_dock").resizable(false).exact_width(218.).frame(theme::frame())
                        .show_inside(ui,|ui|{
                            theme::title(ui,"AI ASSISTANT",VIOLET);
                            ui.label("Local assistant backend not connected.");
                            ui.label(RichText::new("Model / tools / memory — planned").color(MUTED));
                        });
                }
                egui::ScrollArea::vertical().show(ui,|ui|match self.state.dock{
                    Dock::Assets=>{
                        theme::title(ui,"PROJECT / ASSETS",accent);
                        ui.horizontal_wrapped(|ui|{
                            for (label,sub) in [("Sphere mesh","Procedural / 440 tris"),("Floor mesh","Procedural / 12 tris"),
                                ("Materials","4 resident colors")]{
                                ui.group(|ui|{
                                    ui.label(RichText::new(label).strong().color(accent));ui.label(sub);
                                });
                            }
                        });
                        ui.label("Importer baseline: PNG / limited GLB (registry pending)");
                    }
                    Dock::Console=>{for l in &self.logs{ui.monospace(l);}}
                    Dock::Tasks=>{ui.label("No Studio import jobs. Core task runtime available; integration pending.");}
                    Dock::Timeline=>{ui.label("Animation timeline — not implemented.");}
                    Dock::AiLogs=>{ui.label("No active AI backend.");}
                    Dock::Network=>{ui.label("Offline prototype. No network service.");}
                });
            });
    }
    fn mobile(&mut self,ctx:&egui::Context){
        egui::TopBottomPanel::bottom("touch_navigation").frame(theme::frame()).show(ctx,|ui|{
            ui.horizontal_wrapped(|ui|{
                for (page,label) in [(MobilePage::Scene,"Scene"),(MobilePage::Hierarchy,"Objects"),
                    (MobilePage::Inspector,"Inspect"),(MobilePage::Resources,"Assets"),(MobilePage::Assistant,"AI")]{
                    if ui.add_sized([58.,42.],egui::SelectableLabel::new(self.mobile_page==page,label)).clicked(){
                        self.mobile_page=page;
                    }
                }
            });
        });
        if self.mobile_page==MobilePage::Scene{self.center(ctx);return;}
        egui::CentralPanel::default().frame(theme::frame()).show(ctx,|ui|{
            egui::ScrollArea::vertical().show(ui,|ui|match self.mobile_page{
                MobilePage::Hierarchy=>{
                    theme::title(ui,"SCENE HIERARCHY",self.accent());
                    for (i,d) in self.preview.draws.iter().enumerate(){
                        let name=if i==0{"Floor".into()}else{format!("Sphere_{:02}",i)};
                        if ui.add_sized([ui.available_width(),38.],egui::SelectableLabel::new(self.preview.selected==Some(d.entity),name)).clicked(){
                            self.preview.selected=Some(d.entity);self.mobile_page=MobilePage::Inspector;
                        }
                    }
                }
                MobilePage::Inspector=>{
                    theme::title(ui,"INSPECTOR",self.accent());
                    if let Some(e)=self.preview.selected{
                        if let Some(t)=self.preview.scene.world().get::<Transform>(e){
                            ui.label(format!("Position  {:.2}  {:.2}  {:.2}",t.translation.x,t.translation.y,t.translation.z));
                            ui.label(format!("Scale  {:.2}  {:.2}  {:.2}",t.scale.x,t.scale.y,t.scale.z));
                        }
                        if let Some(b)=self.preview.scene.world().get::<SphereBody>(e){
                            ui.label(format!("Mass {:.2} / Radius {:.3}",b.mass(),b.radius()));
                            ui.label(format!("Speed {:.2}",b.velocity().length()));
                        }
                    }else{ui.label("Select an object first");}
                }
                MobilePage::Resources=>{
                    theme::title(ui,"PROJECT / ASSETS",self.accent());
                    ui.label("Sphere mesh / Floor mesh / 4 materials");
                    ui.label("PNG / limited GLB importer; file browser pending");
                }
                MobilePage::Assistant=>{
                    theme::title(ui,"AI ASSISTANT",VIOLET);
                    ui.label("Local assistant backend not connected.");
                }
                MobilePage::Scene=>{}
            });
        });
    }
    fn center(&mut self,ctx:&egui::Context){
        egui::CentralPanel::default().frame(theme::frame()).show(ctx,|ui|{
            theme::title(ui,&format!("{:?} / MAIN WORKSPACE",self.state.workspace),self.accent());
            if matches!(self.state.workspace,Workspace::Game|Workspace::Hybrid){
                ui.horizontal_wrapped(|ui|{
                    ui.label("Perspective");ui.separator();ui.label("CPU reference / unlit");
                    ui.label(RichText::new("Click a sphere to select").color(MUTED));
                });
                if let Some(t)=&self.preview.texture{
                    let available=ui.available_size();
                    let scale=(available.x/W as f32).min(available.y/H as f32).max(0.01);
                    let size=Vec2::new(W as f32,H as f32)*scale;
                    let response=ui.add(egui::Image::new((t.id(),size)).sense(egui::Sense::click()));
                    theme::viewport_border(ui,response.rect,self.accent(),self.state.glow);
                    if response.clicked(){
                        if let Some(pos)=response.interact_pointer_pos(){
                            let q=(pos-response.rect.min)/scale;
                            if let Some(ray)=Ray::from_screen(self.preview.camera,CoreVec2::new(q.x,q.y),CoreVec2::new(W as f32,H as f32)){
                                self.preview.selected=self.preview.scene.pick(ray);
                            }
                        }
                    }
                }
            }else{
                ui.vertical_centered(|ui|{
                    ui.add_space(40.);
                    ui.heading(format!("{:?} Studio",self.state.workspace));
                    ui.label("Workspace registered. Module integration pending.");
                    if ui.button("Return to live physics scene").clicked(){self.state.workspace=Workspace::Game;}
                });
            }
        });
    }
}
impl eframe::App for Studio{
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
        if self.smoke&&self.frames==0{self.state.play();self.started=Instant::now();}
        if let Err(e)=self.preview.update(ctx,self.state.playback){
            self.state.pause();self.preview.dirty=false;self.log(e);
        }
        self.header(ctx);self.status(ctx);
        let screen=ctx.screen_rect();
        let compact=compact_layout(screen.width(),screen.height());
        if compact{self.mobile(ctx);}else{
            self.navigation(ctx);self.inspector(ctx);self.bottom(ctx);self.hierarchy(ctx);self.center(ctx);
        }
        self.frames+=1;
        if self.smoke&&self.started.elapsed()>Duration::from_secs(6){
            assert!(self.preview.texture.is_some());assert_eq!(self.preview.draws.len(),playground::DRAWS);
            println!("OE Studio smoke passed: {} UI updates, live {} draws, layout={}",self.frames,self.preview.draws.len(),if compact{"compact"}else{"wide"});
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }else if self.state.playback==Playback::Playing||self.smoke{ctx.request_repaint_after(PERIOD);}
    }
}
#[cfg(not(target_os="android"))]
pub fn run_desktop()->eframe::Result<()>{
    let args:Vec<_>=std::env::args().collect();
    let portrait=args.iter().any(|a|a=="--smoke-portrait");
    let landscape=args.iter().any(|a|a=="--smoke-landscape");
    let smoke=portrait||landscape||args.iter().any(|a|a=="--smoke");
    let size=if portrait{[390.,844.]}else if landscape{[844.,390.]}else{[1536.,864.]};
    let options=eframe::NativeOptions{renderer:eframe::Renderer::Wgpu,
        viewport:egui::ViewportBuilder::default().with_inner_size(size).with_min_inner_size([320.,320.]),
        ..Default::default()};
    eframe::run_native("OE Orvetra Studio — INFERNO",options,Box::new(move|cc|Box::new(Studio::new(cc,smoke))))
}
#[cfg(target_os="android")]
#[allow(unsafe_code)]
#[no_mangle]
fn android_main(app:winit::platform::android::activity::AndroidApp){
    use winit::platform::android::EventLoopBuilderExtAndroid;
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info));
    let options=eframe::NativeOptions{renderer:eframe::Renderer::Wgpu,
        // eframe 0.27.2 exposes the builder hook, not NativeOptions.android_app.
        event_loop_builder:Some(Box::new(move|builder|{builder.with_android_app(app);})),
        run_and_return:false,..Default::default()};
    if let Err(e)=eframe::run_native("OE Orvetra Studio — INFERNO",options,Box::new(|cc|Box::new(Studio::new(cc,false)))){
        log::error!("Studio startup failed: {e}");
    }
}
