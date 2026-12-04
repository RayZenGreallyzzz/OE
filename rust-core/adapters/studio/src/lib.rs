//! INFERNO desktop foundation: real OE physics preview, UI-only workspace state.
#![deny(unsafe_code)]
mod theme;
mod timeline;
mod project;
mod imports;
mod library;
mod model_preview;
mod scene_editor;
mod viewport;
mod vfx;
mod rig_player;
mod gpu_preview;
use scene_editor::SceneEditor;
#[cfg(target_os="android")]
mod android_picker;
use imports::Imports;
use project::Project;
use timeline::Timeline;
mod icons;
mod thumbnails;
mod metrics;
use metrics::PreviewMetrics;
use icons::Icon;
mod brand;
mod state;
mod locale;
use locale::Language;
use std::path::PathBuf;
use eframe::egui::{self,Color32,RichText,Vec2,TextureHandle,TextureOptions};
use oe_core::{assets::Assets,budget::Budget,camera::Camera,ecs::Entity,math::{Quat,Transform,Vec3,Vec2 as CoreVec2},
    physics::SphereBody,picking::Ray,playground::{self,Playground,PlaygroundReport},render::Draw,software::Frame};
use state::{Dock,Playback,StudioState,Workspace,WORKSPACES,compact_layout,layout_for,Layout,Profile,preview_active};
use theme::*;
use std::time::{Duration,Instant};


fn workspace_name(lang:Language,w:Workspace)->&'static str{
    lang.text(match w{Workspace::Game=>"Game",Workspace::Ai=>"Ai",Workspace::Hybrid=>"Hybrid",
        Workspace::Assets=>"Assets",Workspace::Code=>"Code",Workspace::Nodes=>"Nodes",
        Workspace::Animation=>"Animation",Workspace::Materials=>"Materials",Workspace::Audio=>"Audio",Workspace::Profiler=>"Profiler"})
}
struct Preview{
    scene:Playground,assets:Assets,budget:Budget,frame:Frame,draws:Vec<Draw>,
    camera:Camera,texture:Option<TextureHandle>,selected:Option<Entity>,
    last:Instant,dirty:bool,work_ms:f64,profile:Profile,metrics:PreviewMetrics,
    contacts:PlaygroundReport,
}
impl Preview{
    fn new(profile:Profile)->Self{
        let (w,h)=profile.dimensions();
        let budget=Budget::new(24*1024*1024);
        let mut assets=Assets::new(budget.clone(),6);
        playground::add_assets(&mut assets).expect("playground assets");
        let rotation=Quat::from_axis_angle(Vec3::new(1.,0.,0.),-0.36).unwrap();
        let position=Vec3::new(0.,1.5,0.)+rotation.rotate(Vec3::new(0.,0.,8.));
        let camera=Camera::perspective(position,rotation,0.9,w as f32/h as f32,0.1,100.).unwrap();
        let mut scene=Playground::new().unwrap();scene.set_contacts(0.35,true).expect("valid contact defaults");let mut draws=Vec::with_capacity(playground::DRAWS);scene.extract(&mut draws);
        Self{scene,assets,frame:Frame::new(w,h,&budget).unwrap(),budget,
            draws,camera,texture:None,selected:None,
            last:Instant::now(),dirty:true,work_ms:0.,profile,metrics:PreviewMetrics::default(),contacts:PlaygroundReport::default()}
    }
    fn reset(&mut self){self.contacts=PlaygroundReport::default();self.scene.restart();self.scene.extract(&mut self.draws);self.reset_clock();self.dirty=true;}
    fn reset_clock(&mut self){self.scene.reset_clock();self.last=Instant::now();}
    fn set_profile(&mut self,profile:Profile)->Result<(),String>{
        if self.profile==profile{return Ok(());}
        let (w,h)=profile.dimensions();
        let frame=Frame::new(w,h,&self.budget).map_err(|e|format!("{e:?}"))?;
        self.frame=frame;self.profile=profile;self.metrics=PreviewMetrics::default();self.texture=None;self.dirty=true;self.reset_clock();Ok(())
    }
    fn update(&mut self,ctx:&egui::Context,playback:Playback)->Result<(),String>{
        let elapsed=self.last.elapsed();
        if !self.dirty&&(playback!=Playback::Playing||elapsed<self.profile.period()){return Ok(());}
        let elapsed=if elapsed>Duration::from_millis(250){self.scene.reset_clock();Duration::ZERO}else{elapsed};
        self.last=Instant::now();
        if playback==Playback::Playing{
            self.contacts=self.scene.advance(elapsed,&self.budget).map_err(|e|format!("{e:?}"))?;
        }
        self.scene.extract(&mut self.draws);
        self.frame.clear([15,20,31,255]);
        self.frame.draw(&self.assets,&self.draws,self.camera.view_projection(),6000)
            .map_err(|e|format!("{e:?}"))?;
        let image=egui::ColorImage::from_rgba_unmultiplied([self.frame.width() as usize,self.frame.height() as usize],self.frame.rgba());
        if let Some(t)=&mut self.texture{t.set(image,TextureOptions::LINEAR);}
        else{self.texture=Some(ctx.load_texture("oe-physics-preview",image,TextureOptions::LINEAR));}
        let work=self.last.elapsed();
        self.work_ms=work.as_secs_f64()*1000.;self.metrics.record(work);
        self.dirty=false;Ok(())
    }
}
#[derive(Clone,Copy,PartialEq,Eq)]
enum MobilePage{Scene,Hierarchy,Inspector,Resources,Assistant}
#[derive(Clone,Copy)]
enum ProjectAction{New,Save(usize),Load(usize)}
struct Studio{
    state:StudioState,preview:Preview,timeline:Timeline,imports:Imports,editor:SceneEditor,editable:bool,filter:String,logs:Vec<String>,
    brand:TextureHandle,
    asset_selected:usize,
    asset_thumbnails:Option<[TextureHandle;3]>,
    mobile_page:MobilePage,
    preview_was_active:bool,
    language:Language,language_path:Option<PathBuf>,
    project_root:Option<PathBuf>,project_slot:usize,project_pending:Option<ProjectAction>,project_notice:Option<(bool,String)>,
    smoke:bool,smoke_profiler:bool,smoke_animation:bool,frames:usize,started:Instant,
}
impl Studio{
    fn new(cc:&eframe::CreationContext<'_>,smoke:bool,profile:Profile,language:Language,language_path:Option<PathBuf>)->Self{
        theme::install(&cc.egui_ctx);
        let preview=Preview::new(profile);
        let asset_thumbnails=thumbnails::load(&cc.egui_ctx,&preview.assets,preview.draws[0],&preview.budget).ok();
        let timeline=Timeline::new(&preview.budget);
        let project_root=language_path.as_ref().and_then(|p|p.parent()).map(|p|p.join("projects"));
        let imports=Imports::new(language_path.as_ref().and_then(|p|p.parent()).map(|p|p.join("imports")));
        let editor=SceneEditor::new(imports.budget());
        Self{state:StudioState::default(),preview,timeline,imports,editor,editable:!smoke,asset_thumbnails,filter:String::new(),brand:brand::load(&cc.egui_ctx),asset_selected:0,mobile_page:MobilePage::Scene,preview_was_active:false,language,language_path,
            project_root,project_slot:1,project_pending:None,project_notice:None,
            logs:vec!["OE Core / physics playground ready".into(),"INFERNO UI foundation / experimental".into()],
            smoke,smoke_profiler:false,smoke_animation:false,frames:0,started:Instant::now()}
    }
    fn accent(&self)->Color32{match self.state.workspace{Workspace::Ai=>VIOLET,Workspace::Hybrid=>AMBER,_=>FIRE}}
    fn log(&mut self,s:impl Into<String>){if self.logs.len()>=128{self.logs.remove(0);}self.logs.push(s.into());}
    fn project_data(&self)->Project{
        Project{scene:self.preview.scene.snapshot(),keys:self.timeline.export_keys(),
            linear:self.timeline.linear(),looping:self.timeline.looping()}
    }
    fn apply_project(&mut self,p:&Project)->Result<(),String>{
        let scene=Playground::from_snapshot(p.scene).map_err(|e|format!("{e:?}"))?;
        let timeline=Timeline::from_project(p,&self.preview.budget)?;
        self.preview.scene=scene;self.timeline=timeline;
        self.preview.selected=None;self.preview.contacts=PlaygroundReport::default();
        self.preview.scene.extract(&mut self.preview.draws);
        self.preview.dirty=true;self.preview.reset_clock();self.preview.metrics=PreviewMetrics::default();
        self.state.stop();self.state.workspace=Workspace::Game;self.mobile_page=MobilePage::Scene;
        Ok(())
    }
    fn execute_project(&mut self,action:ProjectAction)->Result<&'static str,String>{
        match action{
            ProjectAction::New=>{
                let mut scene=Playground::new().map_err(|e|format!("{e:?}"))?;
                scene.set_contacts(0.35,true).map_err(|e|format!("{e:?}"))?;
                let timeline=Timeline::new(&self.preview.budget);
                let p=Project{scene:scene.snapshot(),keys:timeline.export_keys(),linear:true,looping:true};
                drop(timeline);
                self.apply_project(&p)?;self.editor=SceneEditor::new(self.imports.budget());self.editable=true;Ok("New scene project ready")
            }
            ProjectAction::Save(slot)=>{
                let root=self.project_root.as_ref().ok_or("project storage unavailable")?;
                project::save_full(root,slot,&self.project_data(),self.editable,&self.editor.records()).map_err(|e|e.to_string())?;
                Ok("Project saved")
            }
            ProjectAction::Load(slot)=>{
                let root=self.project_root.as_ref().ok_or("project storage unavailable")?;
                let (p,editable,records)=project::load_full(root,slot).map_err(|e|e.to_string())?;
                let editor=SceneEditor::restore(&records,self.imports.library_root(),self.imports.budget())?;
                self.apply_project(&p)?;self.editor=editor;self.editable=editable;Ok("Project loaded")
            }
        }
    }
    fn project_confirmation(&mut self,ctx:&egui::Context){
        let Some(action)=self.project_pending else{return;};
        let lang=self.language;let mut decision=None;
        egui::Window::new(lang.text("Confirm project action")).id(egui::Id::new("project_confirm"))
            .collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER,Vec2::ZERO).show(ctx,|ui|{
                match action{
                    ProjectAction::New=>{ui.label(lang.text("Start a new scene? Unsaved changes will be lost."));}
                    ProjectAction::Load(slot)=>{ui.label(format!("{} {slot}",lang.text("Slot")));ui.label(lang.text("Load saved project? Unsaved changes will be lost."));}
                    ProjectAction::Save(slot)=>{ui.label(format!("{} {slot}",lang.text("Slot")));ui.label(lang.text("Save current scene and animation? Existing slot will be replaced."));}
                }
                ui.horizontal(|ui|{
                    if ui.add_sized([100.,38.],egui::Button::new(lang.text("Confirm"))).clicked(){decision=Some(true);}
                    if ui.add_sized([100.,38.],egui::Button::new(lang.text("Cancel"))).clicked(){decision=Some(false);}
                });
            });
        if let Some(confirm)=decision{
            self.project_pending=None;
            if confirm{
                self.project_notice=Some(match self.execute_project(action){
                    Ok(msg)=>(true,lang.text(msg).to_owned()),
                    Err(e)=>(false,format!("{}: {e}",lang.text("Project operation failed"))),
                });
                ctx.request_repaint();
            }
        }
    }
    fn header(&mut self,ctx:&egui::Context){
        let lang=self.language;
        let accent=self.accent();
        let screen=ctx.screen_rect();
        let compact=compact_layout(screen.width(),screen.height());
        egui::TopBottomPanel::top("brand").frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(8.))).show(ctx,|ui|{
            ui.horizontal(|ui|{
                let width=(ui.available_width()*if compact{1.0}else{0.48}).clamp(1.,if compact{390.}else{520.});
                ui.add(egui::Image::new((self.brand.id(),Vec2::new(width,width*41./390.))));
                if ui.available_width()>260.{ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    ui.label(RichText::new(lang.text("INFERNO  /  FOUNDATION")).color(AMBER).strong());
                    ui.label(RichText::new(lang.text("RUST CORE")).color(GREEN));
                });}
            });
            theme::ornament(ui,accent);
            let tab_width=((ui.available_width()-9.*ui.spacing().item_spacing.x)/10.).clamp(86.,if lang==Language::Russian{146.}else{132.});
            egui::ScrollArea::horizontal().id_source("workspace_tabs").show(ui,|ui|{
                ui.horizontal(|ui|{
                    for (mode,label,sub) in WORKSPACES{
                        let c=match mode{Workspace::Game=>FIRE,Workspace::Ai=>VIOLET,Workspace::Hybrid=>AMBER,_=>MUTED};
                        if theme::tab(ui,lang.text(label),sub,icons::workspace(mode),tab_width,self.state.workspace==mode,c,self.state.glow).clicked(){self.state.workspace=mode;}
                    }
                });
            });
        });
        egui::TopBottomPanel::top("commands").frame(theme::frame()).show(ctx,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.menu_button(lang.text("File"),|ui|{
                    if ui.button(lang.text("New scene project")).clicked(){self.project_pending=Some(ProjectAction::New);ui.close_menu();}
                    ui.separator();
                    ui.label(lang.text("Local projects"));
                    for slot in 1..=3{
                        let exists=self.project_root.as_ref().and_then(|p|project::slot_path(p,slot).ok()).is_some_and(|p|p.is_file());
                        if ui.selectable_label(self.project_slot==slot,format!("{} {} — {}",lang.text("Slot"),slot,lang.text(if exists{"Saved"}else{"Empty"}))).clicked(){self.project_slot=slot;}
                    }
                    if ui.add_enabled(self.project_root.is_some(),egui::Button::new(lang.text("Save project"))).clicked(){
                        self.project_pending=Some(ProjectAction::Save(self.project_slot));ui.close_menu();
                    }
                    if ui.add_enabled(self.project_root.is_some(),egui::Button::new(lang.text("Load project"))).clicked(){
                        self.project_pending=Some(ProjectAction::Load(self.project_slot));ui.close_menu();
                    }
                    if self.project_root.is_none(){ui.label(lang.text("Project storage unavailable"));}
                    if let Some((ok,msg))=&self.project_notice{ui.colored_label(if *ok{GREEN}else{RED},msg);}
                    ui.separator();
                    if ui.button(lang.text("Reset demo scene")).clicked(){self.preview.reset();self.state.stop();ui.close_menu();}
                    if ui.button(lang.text("Exit")).clicked(){ctx.send_viewport_cmd(egui::ViewportCommand::Close);}
                });
                ui.menu_button(lang.text("View"),|ui|{
                    ui.checkbox(&mut self.state.hierarchy,lang.text("Hierarchy"));
                    ui.checkbox(&mut self.state.inspector,lang.text("Inspector"));
                    ui.checkbox(&mut self.state.bottom,lang.text("Bottom dock"));
                    ui.checkbox(&mut self.state.assistant,lang.text("AI assistant"));
                    if ui.button(lang.text("Reset layout")).clicked(){self.state.reset_layout();}
                });
                ui.menu_button(lang.text("Settings"),|ui|{
                    ui.label("Language / Язык");
                    for choice in Language::ALL{
                        if ui.selectable_label(self.language==choice,choice.label()).clicked(){
                            self.language=choice;
                            if let Err(e)=locale::save(self.language_path.as_deref(),choice){
                                self.log(format!("{}: {e}",choice.text("Language preference could not be saved")));
                            }
                            ctx.request_repaint();ui.close_menu();
                        }
                    }
                    ui.separator();
                    ui.checkbox(&mut self.state.glow,lang.text("Neon glow"));
                    ui.label(lang.text("Preview quality"));
                    for (profile,label) in [(Profile::Eco,"ECO / 256×144"),(Profile::Balanced,lang.text("Balanced / 384×216")),(Profile::High,lang.text("High / 640×360")),(Profile::Ultra,lang.text("Ultra / 960×540"))]{
                        if ui.selectable_label(self.preview.profile==profile,label).clicked(){
                            if let Err(e)=self.preview.set_profile(profile){self.log(e);}
                        }
                    }
                });
                let static_scene=self.state.workspace==Workspace::Game&&self.editable;
                if !static_scene&&self.state.workspace!=Workspace::Animation{ui.menu_button(lang.text("Physics"),|ui|{
                    let c=self.preview.scene.contacts();
                    let mut friction=c.friction;let mut arena=c.arena.is_some();
                    let a=ui.add(egui::Slider::new(&mut friction,0.0..=1.0).text(lang.text("Contact friction"))).changed();
                    let b=ui.checkbox(&mut arena,lang.text("Arena bounds (6 × 6)")).changed();
                    if a||b{if let Err(e)=self.preview.scene.set_contacts(friction,arena){self.log(format!("{e:?}"));}}
                    ui.label(lang.text("Logical walls; no wall meshes."));
                    if ui.add_enabled(self.preview.selected.is_some_and(|e|self.preview.scene.world().get::<SphereBody>(e).is_some()),egui::Button::new(lang.text("Kick selected sphere"))).clicked(){
                        if let Some(e)=self.preview.selected{
                            match self.preview.scene.kick_selected(e){Ok(true)=>{self.preview.dirty=true;},Ok(false)=>self.log(lang.text("Impulse rejected (speed limit)")),Err(e)=>self.log(format!("{e:?}"))}
                        }
                    }
                    ui.label(lang.text("Last simulation batch"));
                    ui.label(format!("{}: {}",lang.text("Floor contacts"),self.preview.contacts.floor_contacts));
                    ui.label(format!("{}: {}",lang.text("Wall contacts"),self.preview.contacts.wall_bodies));
                    ui.label(format!("{}: {}",lang.text("Sphere contact visits"),self.preview.contacts.sphere_contacts));
                });}
                ui.separator();
                if static_scene{ui.label(lang.text("Editable scene"));}else{
                let size=if compact{[62.,40.]}else{[62.,26.]};
                let size=Vec2::new(size[0],size[1]);
                let animation=self.state.workspace==Workspace::Animation;
                let playing=if animation{self.timeline.playing()}else{self.state.playback==Playback::Playing};
                let stopped=if animation{!playing&&self.timeline.at_start()}else{self.state.playback==Playback::Stopped};
                if theme::action(ui,lang.text("▶ PLAY"),Icon::Play,GREEN,playing,size).clicked(){
                    if animation{self.timeline.play();}else{self.state.play();self.preview.reset_clock();}
                }
                if theme::action(ui,lang.text("Ⅱ PAUSE"),Icon::Pause,TEXT,!playing&&!stopped,size).clicked(){
                    if animation{self.timeline.pause();}else{self.state.pause();}
                }
                if theme::action(ui,lang.text("■ STOP"),Icon::Stop,RED,stopped,size).clicked(){
                    if animation{self.timeline.stop();}else{self.state.stop();self.preview.reset();}
                }
                if !compact{
                    let visible=preview_active(self.state.workspace,!compact||self.mobile_page==MobilePage::Scene,ctx.input(|i|i.focused)||self.smoke);
                    ui.label(lang.text(if animation{if playing{"Playing"}else if stopped{"Stopped"}else{"Paused"}}else{match self.state.playback{Playback::Stopped=>"Stopped",Playback::Playing if !visible=>"Preview suspended",Playback::Playing=>"Playing",Playback::Paused=>"Paused"}}));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                        ui.label(RichText::new(lang.text("OE CPU reference / wgpu UI")).color(MUTED));
                    });
                }}
            });
        });
    }
    fn status(&self,ctx:&egui::Context){
        let lang=self.language;
        let screen=ctx.screen_rect();
        let compact=compact_layout(screen.width(),screen.height());
        egui::TopBottomPanel::bottom("status").frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::same(7.))).show(ctx,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.label(RichText::new(lang.text("● CORE READY")).color(GREEN).strong());ui.separator();
                if let Some((ok,msg))=&self.project_notice{ui.colored_label(if *ok{GREEN}else{RED},msg);ui.separator();}
                ui.label(format!("{} | {:.2} {}",match self.preview.profile{Profile::Eco=>"ECO",Profile::Balanced=>lang.text("Balanced"),Profile::High=>lang.text("High"),Profile::Ultra=>lang.text("Ultra")},self.preview.work_ms,lang.text("ms")));ui.separator();
                if !compact{theme::sparkline(ui,&self.preview.metrics,AMBER,70.,20.);}
                ui.label(format!("{} {:.2} {}",lang.text("Logical RAM"),self.preview.budget.used() as f64/1048576.,lang.text("MiB")));ui.separator();
                if !compact{
                    ui.label(format!("{} {}",lang.text("Draws"),self.preview.draws.len()));ui.separator();
                    ui.label(RichText::new(lang.text("GPU / VRAM / OS CPU: not sampled")).color(MUTED));
                }
            });
        });
    }
    fn navigation(&mut self,ctx:&egui::Context){
        let lang=self.language;
        egui::SidePanel::left("navigation").exact_width(132.).frame(theme::frame()).show(ctx,|ui|{
            theme::title(ui,lang.text("WORKSPACE"),self.accent());
            for (mode,label) in [(Workspace::Game,lang.text("Scene")),(Workspace::Hybrid,lang.text("World / Hybrid")),
                (Workspace::Assets,lang.text("Resources")),(Workspace::Animation,lang.text("Animation")),
                (Workspace::Materials,lang.text("Materials")),(Workspace::Audio,lang.text("Audio")),
                (Workspace::Ai,lang.text("AI models / agents")),(Workspace::Nodes,lang.text("Node graph")),
                (Workspace::Code,lang.text("Code")),(Workspace::Profiler,lang.text("Profiler"))]{
                if theme::row(ui,label,icons::workspace(mode),self.state.workspace==mode,match mode{Workspace::Game=>FIRE,Workspace::Ai=>VIOLET,Workspace::Hybrid=>AMBER,_=>MUTED}).clicked(){self.state.workspace=mode;}
            }
            ui.separator();
            ui.checkbox(&mut self.state.hierarchy,lang.text("Hierarchy"));
            ui.checkbox(&mut self.state.inspector,lang.text("Inspector"));
            ui.checkbox(&mut self.state.bottom,lang.text("Bottom dock"));
            theme::ornament(ui,FIRE);
        });
    }
    fn hierarchy(&mut self,ctx:&egui::Context,tablet:bool){
        let lang=self.language;
        if self.state.hierarchy{
            egui::SidePanel::left("hierarchy").resizable(true).default_width(if tablet{145.}else{190.}).min_width(125.)
                .frame(theme::frame()).show(ctx,|ui|{
                theme::title(ui,lang.text("SCENE HIERARCHY"),self.accent());
                ui.text_edit_singleline(&mut self.filter);
                egui::ScrollArea::vertical().show(ui,|ui|{
                    ui.label(RichText::new(lang.text("▾ Physics Playground")).strong());
                    let filter=self.filter.to_lowercase();
                    for (i,d) in self.preview.draws.iter().enumerate(){
                        let name=if i==0{"Floor".into()}else{format!("Sphere_{:02}",i)};
                        if !filter.is_empty()&&!name.to_lowercase().contains(&filter){continue;}
                        if theme::row(ui,&name,if i==0{Icon::Layers}else{Icon::Box},self.preview.selected==Some(d.entity),FIRE).clicked(){
                            self.preview.selected=Some(d.entity);
                        }
                    }
                });
            });
        }
    }
    fn inspector(&mut self,ctx:&egui::Context,tablet:bool){
        let lang=self.language;
        if !self.state.inspector{return;}
        egui::SidePanel::right("inspector").resizable(true).default_width(if tablet{180.}else{245.}).min_width(150.)
            .frame(theme::frame()).show(ctx,|ui|{
                theme::title(ui,lang.text("INSPECTOR"),self.accent());
                let Some(e)=self.preview.selected else{ui.label(lang.text("Select a scene object"));theme::metal_trim(ui,FIRE);return;};
                egui::ScrollArea::vertical().show(ui,|ui|{
                    if let Some((i,d))=self.preview.draws.iter().enumerate().find(|(_,d)|d.entity==e){
                        let name=if i==0{"Floor".into()}else{format!("Sphere_{i:02}")};
                        ui.label(RichText::new(name).size(15.).strong().color(CYAN)).on_hover_text(format!("{e:?}"));
                        if let Some(t)=self.preview.scene.world().get::<Transform>(e){
                            egui::CollapsingHeader::new(lang.text("Transform")).id_source("inspector_transform").default_open(true).show(ui,|ui|{
                                theme::axes(ui,lang.text("Position"),t.translation);
                                theme::axes(ui,lang.text("Scale"),t.scale);
                            });
                        }
                        if let Some(mesh)=self.preview.assets.mesh(d.mesh){
                            egui::CollapsingHeader::new(lang.text("Mesh")).id_source("inspector_mesh").default_open(true).show(ui,|ui|{
                                ui.horizontal(|ui|{
                                    if let Some(tex)=&self.asset_thumbnails{
                                        let idx=if d.mesh==playground::FLOOR_MESH{1}else{0};
                                        ui.add(egui::Image::new((tex[idx].id(),Vec2::new(48.,32.))));
                                    }
                                    ui.vertical(|ui|{
                                        ui.label(format!("Mesh #{}",d.mesh.0));
                                        ui.label(format!("{} {}",mesh.indices().len()/3,lang.text("Triangles")));
                                    });
                                });
                            });
                        }
                        if let Some(mat)=self.preview.assets.material(d.material){
                            egui::CollapsingHeader::new(lang.text("Material")).id_source("inspector_material").default_open(true).show(ui,|ui|{
                                ui.horizontal(|ui|{
                                    let (r,_)=ui.allocate_exact_size(Vec2::splat(30.),egui::Sense::hover());
                                    ui.painter().rect_filled(r,3.,Color32::from_rgba_unmultiplied(mat.color[0],mat.color[1],mat.color[2],mat.color[3]));
                                    ui.label(format!("Material #{}",d.material.0));
                                });
                                theme::value_chip(ui,"RGBA",&format!("{:02X}{:02X}{:02X}{:02X}",mat.color[0],mat.color[1],mat.color[2],mat.color[3]),AMBER);
                            });
                        }
                        if let Some(b)=self.preview.scene.world().get::<SphereBody>(e){
                            egui::CollapsingHeader::new(lang.text("Physics")).id_source("inspector_physics").default_open(true).show(ui,|ui|{
                                for (label,v) in [("Mass",b.mass()),("Radius",b.radius()),("Restitution",b.restitution()),("Speed",b.velocity().length())]{
                                    theme::value_chip(ui,lang.text(label),&format!("{v:.3}"),FIRE);
                                }
                            });
                        }
                    }else{ui.label(lang.text("Select a scene object"));}
                    ui.label(RichText::new(lang.text("Read-only foundation")).color(MUTED));
                    theme::ornament(ui,FIRE);
                    theme::metal_trim(ui,FIRE);
                });
            });
    }
    fn bottom(&mut self,ctx:&egui::Context,tablet:bool){
        let lang=self.language;
        if !self.state.bottom{return;}
        let accent=self.accent();
        egui::TopBottomPanel::bottom("dock").resizable(true).default_height(if tablet{136.}else{174.}).min_height(90.)
            .frame(theme::frame()).show(ctx,|ui|{
                egui::ScrollArea::horizontal().id_source("dock_tab_scroll").show(ui,|ui|{
                    ui.horizontal(|ui|{
                        for (d,name,icon) in [(Dock::Assets,"RESOURCES",Icon::Folder),(Dock::Console,"CONSOLE",Icon::Terminal),
                            (Dock::Tasks,"TASKS",Icon::Clock),(Dock::Timeline,"TIMELINE",Icon::Film),
                            (Dock::AiLogs,"AI LOGS",Icon::Brain),(Dock::Network,"NETWORK",Icon::Network)]{
                            if theme::dock_tab(ui,lang.text(name),icon,self.state.dock==d,if d==Dock::AiLogs{VIOLET}else{FIRE}).clicked(){self.state.dock=d;}
                        }
                    });
                });
                ui.separator();
                if self.state.assistant&&!tablet{
                    egui::SidePanel::right("assistant_dock").resizable(false).exact_width(218.).frame(theme::frame())
                        .show_inside(ui,|ui|{
                            theme::title(ui,lang.text("AI ASSISTANT"),VIOLET);
                            ui.horizontal(|ui|{
                                let (r,_)=ui.allocate_exact_size(Vec2::splat(34.),egui::Sense::hover());
                                icons::paint(ui.painter(),r,Icon::Brain,VIOLET);
                                ui.label(lang.text("Local assistant backend not connected."));
                            });
                            ui.label(RichText::new(lang.text("Model / tools / memory — planned")).color(MUTED));
                        });
                }
                egui::ScrollArea::vertical().show(ui,|ui|match self.state.dock{
                    Dock::Assets=>{
                        if !tablet{theme::title(ui,lang.text("PROJECT / ASSETS"),accent);}
                        ui.horizontal_wrapped(|ui|{
                            for (i,(label,detail,icon)) in [(lang.text("Sphere mesh"),lang.text("Procedural / 440 tris"),Icon::Box),
                                (lang.text("Floor mesh"),lang.text("Procedural / 12 tris"),Icon::Layers),
                                (lang.text("Materials"),lang.text("4 resident colors"),Icon::Layers)].into_iter().enumerate(){
                                let texture=self.asset_thumbnails.as_ref().map(|t|t[i].id());
                                if theme::asset_card(ui,label,detail,icon,texture,accent,self.asset_selected==i,tablet).clicked(){self.asset_selected=i;}
                            }
                        });
                        if ui.button(lang.text("Open resource manager")).clicked(){self.state.workspace=Workspace::Assets;ctx.request_repaint();}
                    if ui.button(lang.text("Materials")).clicked(){self.state.workspace=Workspace::Materials;ctx.request_repaint();}
                    }
                    Dock::Console=>{for l in &self.logs{ui.monospace(l);}}
                    Dock::Tasks=>{ui.label(lang.text("No Studio import jobs. Core task runtime available; integration pending."));}
                    Dock::Timeline=>{if ui.button(lang.text("Open animation timeline")).clicked(){self.state.workspace=Workspace::Animation;self.mobile_page=MobilePage::Scene;ctx.request_repaint();}}
                    Dock::AiLogs=>{ui.label(lang.text("No active AI backend."));}
                    Dock::Network=>{ui.label(lang.text("Offline prototype. No network service."));}
                });
            });
    }
    fn mobile(&mut self,ctx:&egui::Context){
        let lang=self.language;
        egui::TopBottomPanel::bottom("touch_navigation").frame(theme::frame()).show(ctx,|ui|{
            ui.horizontal_wrapped(|ui|{
                for (page,label) in [(MobilePage::Scene,lang.text("Scene")),(MobilePage::Hierarchy,lang.text("Objects")),
                    (MobilePage::Inspector,lang.text("Inspect")),(MobilePage::Resources,lang.text("Assets")),(MobilePage::Assistant,lang.text("AI"))]{
                    if ui.add_sized([if lang==Language::Russian{82.}else{58.},42.],egui::SelectableLabel::new(self.mobile_page==page,label)).clicked(){
                        self.mobile_page=page;
                    }
                }
            });
        });
        if self.mobile_page==MobilePage::Scene{self.center(ctx);return;}
        egui::CentralPanel::default().frame(theme::frame()).show(ctx,|ui|{
            egui::ScrollArea::vertical().show(ui,|ui|match self.mobile_page{
                MobilePage::Hierarchy=>{
                    theme::title(ui,lang.text("SCENE HIERARCHY"),self.accent());
                    for (i,d) in self.preview.draws.iter().enumerate(){
                        let name=if i==0{"Floor".into()}else{format!("Sphere_{:02}",i)};
                        if ui.add_sized([ui.available_width(),38.],egui::SelectableLabel::new(self.preview.selected==Some(d.entity),name)).clicked(){
                            self.preview.selected=Some(d.entity);self.mobile_page=MobilePage::Inspector;
                        }
                    }
                }
                MobilePage::Inspector=>{
                    theme::title(ui,lang.text("INSPECTOR"),self.accent());
                    if let Some(e)=self.preview.selected{
                        if let Some(t)=self.preview.scene.world().get::<Transform>(e){
                            ui.label(format!("{}  {:.2}  {:.2}  {:.2}",lang.text("Position"),t.translation.x,t.translation.y,t.translation.z));
                            ui.label(format!("{}  {:.2}  {:.2}  {:.2}",lang.text("Scale"),t.scale.x,t.scale.y,t.scale.z));
                        }
                        if let Some(b)=self.preview.scene.world().get::<SphereBody>(e){
                            ui.label(format!("{} {:.2} / {} {:.3}",lang.text("Mass"),b.mass(),lang.text("Radius"),b.radius()));
                            ui.label(format!("{} {:.2}",lang.text("Speed"),b.velocity().length()));
                        }
                    }else{ui.label(lang.text("Select an object first"));}
                }
                MobilePage::Resources=>{
                    theme::title(ui,lang.text("PROJECT / ASSETS"),self.accent());
                    let accent=self.accent();
                    ui.horizontal_wrapped(|ui|{
                        for (i,(label,detail,icon)) in [(lang.text("Sphere mesh"),lang.text("Procedural / 440 tris"),Icon::Box),
                            (lang.text("Floor mesh"),lang.text("Procedural / 12 tris"),Icon::Layers),
                            (lang.text("Materials"),lang.text("4 resident colors"),Icon::Layers)].into_iter().enumerate(){
                            let texture=self.asset_thumbnails.as_ref().map(|t|t[i].id());
                            if theme::asset_card(ui,label,detail,icon,texture,accent,self.asset_selected==i,false).clicked(){self.asset_selected=i;}
                        }
                    });
                    if ui.button(lang.text("Open resource manager")).clicked(){self.state.workspace=Workspace::Assets;ctx.request_repaint();}
                }
                MobilePage::Assistant=>{
                    theme::title(ui,lang.text("AI ASSISTANT"),VIOLET);
                    ui.label(lang.text("Local assistant backend not connected."));
                }
                MobilePage::Scene=>{}
            });
        });
    }
    fn place_selected_resource(&mut self,ctx:&egui::Context){
        let result=if let Some((source,image))=self.imports.selected_image(){self.editor.add_image(source,image)}
            else if let Some((source,mesh))=self.imports.selected_mesh(){self.editor.add(source,Some(mesh))}
            else{Err("Select a saved asset".into())};
        match result{
            Ok(())=>{self.editor.focus_selected();self.project_notice=None;self.editable=true;self.state.pause();self.state.workspace=Workspace::Game;self.mobile_page=MobilePage::Scene;ctx.request_repaint();}
            Err(e)=>{self.project_notice=Some((false,e));}
        }
    }
    fn center(&mut self,ctx:&egui::Context){
        let lang=self.language;
        egui::CentralPanel::default().frame(theme::frame()).show(ctx,|ui|{
            theme::title(ui,&format!("{} / {}",workspace_name(lang,self.state.workspace),lang.text("MAIN WORKSPACE")),self.accent());
            if self.state.workspace==Workspace::Game&&self.editable{
                ui.horizontal_wrapped(|ui|{
                    if ui.button(lang.text("Open resource manager")).clicked(){self.state.workspace=Workspace::Assets;ctx.request_repaint();}
                    if ui.button(lang.text("Return to live physics scene")).clicked(){self.editable=false;self.preview.dirty=true;ctx.request_repaint();}
                });
                egui::ScrollArea::vertical().id_source("editable_scene_scroll").show(ui,|ui|self.editor.show(ui,lang,self.preview.profile,self.imports.library_root()));
            }else if matches!(self.state.workspace,Workspace::Game|Workspace::Hybrid){
                if self.state.workspace==Workspace::Game&&ui.button(lang.text("Open scene editor")).clicked(){self.editable=true;self.state.pause();ctx.request_repaint();}
                ui.horizontal_wrapped(|ui|{
                    ui.label(lang.text("Perspective"));ui.separator();ui.label(lang.text("CPU reference / unlit"));ui.label(format!("{} × {}",self.preview.frame.width(),self.preview.frame.height()));
                    ui.label(RichText::new(lang.text("Click a sphere to select")).color(MUTED));
                });
                if let Some(t)=&self.preview.texture{
                    let available=ui.available_size();
                    let (w,h)=(self.preview.frame.width() as f32,self.preview.frame.height() as f32);
                    let scale=(available.x/w).min(available.y/h).max(0.01);
                    let size=Vec2::new(w,h)*scale;
                    let (area,_)=ui.allocate_exact_size(available.max(Vec2::splat(1.)),egui::Sense::hover());
                    let rect=egui::Rect::from_center_size(area.center(),size);
                    let response=ui.interact(rect,ui.make_persistent_id("scene_viewport"),egui::Sense::click());
                    ui.painter().image(t.id(),rect,egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.,1.)),Color32::WHITE);
                    theme::viewport_border(ui,rect,self.accent(),self.state.glow);
                    if response.clicked(){
                        if let Some(pos)=response.interact_pointer_pos(){
                            let q=(pos-response.rect.min)/scale;
                            if let Some(ray)=Ray::from_screen(self.preview.camera,CoreVec2::new(q.x,q.y),CoreVec2::new(w,h)){
                                self.preview.selected=self.preview.scene.pick(ray);
                            }
                        }
                    }
                }
            }else if self.state.workspace==Workspace::Assets{
                egui::ScrollArea::vertical().id_source("asset_imports").show(ui,|ui|{
                    ui.horizontal_wrapped(|ui|{
                        if ui.button(lang.text("Open scene editor")).clicked(){
                            self.editable=true;self.state.pause();self.state.workspace=Workspace::Game;self.mobile_page=MobilePage::Scene;ctx.request_repaint();
                        }
                        let png=self.imports.selected_image().is_some();
                        let glb=self.imports.selected_mesh().is_some();
                        if ui.add_enabled(png&&self.editor.has_selection(),egui::Button::new(lang.text("Assign image as normal map"))).clicked(){
                            let result=match self.imports.selected_image(){
                                Some((source,image))=>self.editor.set_normal_map(Some(source),Some(image)),
                                None=>Err("Select a saved image".into()),
                            };
                            match result{
                                Ok(())=>{self.project_notice=None;self.editable=true;self.state.pause();self.state.workspace=Workspace::Game;self.mobile_page=MobilePage::Scene;ctx.request_repaint();}
                                Err(e)=>{self.project_notice=Some((false,e));}
                            }
                        }
                        if ui.add_enabled(png&&self.editor.has_selection(),egui::Button::new(lang.text("Assign image to selected object"))).clicked(){
                            let result=match self.imports.selected_image(){
                                Some((source,image))=>self.editor.assign_texture(source,image),
                                None=>Err("Select a saved image".into()),
                            };
                            match result{
                                Ok(())=>{self.project_notice=None;self.editable=true;self.state.pause();self.state.workspace=Workspace::Game;self.mobile_page=MobilePage::Scene;ctx.request_repaint();}
                                Err(e)=>{self.project_notice=Some((false,e));}
                            }
                        }
                        if ui.add_enabled(png||glb,egui::Button::new(lang.text(if png{"Add image sprite to scene"}else{"Add selected model to scene"}))).clicked(){
                            self.place_selected_resource(ctx);
                        }
                    });
                    if let Some(name)=self.imports.selected_name(){ui.label(format!("{}: {name}",lang.text("Selected resource")));}
                    else{ui.label(lang.text("Select an imported image or model below."));}
                    if let Some((false,msg))=&self.project_notice{ui.colored_label(RED,msg);}
                    if self.imports.show(ui,lang){self.place_selected_resource(ctx);}
                });
            }else if self.state.workspace==Workspace::Materials{
                egui::ScrollArea::vertical().id_source("material_workspace").show(ui,|ui|{
                    ui.horizontal_wrapped(|ui|{
                        if ui.button(lang.text("Open scene editor")).clicked(){
                            self.editable=true;self.state.pause();self.state.workspace=Workspace::Game;self.mobile_page=MobilePage::Scene;ctx.request_repaint();
                        }
                        if ui.button(lang.text("Open resource manager")).clicked(){self.state.workspace=Workspace::Assets;ctx.request_repaint();}
                    });
                    self.editor.material_controls(ui,lang,self.imports.library_root());
                });
            }else if self.state.workspace==Workspace::Animation{
                let focused=ctx.input(|i|i.focused)||self.smoke;
                egui::ScrollArea::vertical().id_source("timeline_scroll").show(ui,|ui|{
                    if let Err(e)=self.timeline.show(ui,lang,&mut self.preview,focused){self.timeline.pause();ui.colored_label(RED,e);}
                });
            }else if self.state.workspace==Workspace::Profiler{
                egui::ScrollArea::vertical().show(ui,|ui|{
                    let stats=self.preview.metrics.summary();
                    theme::title(ui,lang.text("Preview performance"),AMBER);
                    if stats.count>0{
                        ui.horizontal_wrapped(|ui|{
                            ui.label(format!("{} {:.2} {}",lang.text("Average"),stats.mean_ms,lang.text("ms")));
                            ui.label(format!("{} {:.2} {}",lang.text("Peak"),stats.max_ms,lang.text("ms")));
                            ui.label(format!("{} {}",lang.text("Preview updates"),stats.updates));
                        });
                        let width=ui.available_width().max(1.);
                        theme::sparkline(ui,&self.preview.metrics,AMBER,width,90.);
                        ui.label(lang.text("Last 64 preview updates; CPU work, not GPU or display FPS."));
                    }else{ui.label(lang.text("No preview measurements yet."));}
                    ui.separator();
                    theme::title(ui,lang.text("Resource budget"),CYAN);
                    let used=self.preview.budget.used();let limit=self.preview.budget.limit();
                    ui.add(egui::ProgressBar::new(used as f32/limit.max(1) as f32).text(format!("{:.2} / {:.2} {}",used as f64/1048576.,limit as f64/1048576.,lang.text("MiB"))));
                    ui.label(lang.text("Logical core memory only; excludes OS and GPU allocations."));
                    ui.label(lang.text("GPU / VRAM / OS CPU: not sampled"));
                    if ui.button(lang.text("Return to live physics scene")).clicked(){self.state.workspace=Workspace::Game;}
                });
            }else{
                ui.vertical_centered(|ui|{
                    ui.add_space(40.);
                    ui.heading(workspace_name(lang,self.state.workspace));
                    ui.label(lang.text("Workspace registered. Module integration pending."));
                    if ui.button(lang.text("Return to live physics scene")).clicked(){self.state.workspace=Workspace::Game;}
                });
            }
        });
    }
}
impl eframe::App for Studio{
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
        if self.smoke&&self.frames==0{self.state.play();self.started=Instant::now();self.preview.selected=self.preview.draws.get(3).map(|d|d.entity);assert!(self.preview.scene.kick_selected(self.preview.selected.unwrap()).unwrap());}
        if self.smoke_profiler&&self.started.elapsed()>Duration::from_secs(1){self.state.workspace=Workspace::Profiler;}
        if self.smoke_animation&&self.started.elapsed()>Duration::from_secs(1)&&self.state.workspace!=Workspace::Animation{self.state.workspace=Workspace::Animation;self.timeline.play();}
        self.header(ctx);
        let assets_visible=self.state.workspace==Workspace::Assets;
        #[cfg(not(target_os="android"))]
        if assets_visible{
            let dropped=ctx.input(|i|i.raw.dropped_files.iter().filter_map(|f|f.path.clone()).collect::<Vec<_>>());
            if !dropped.is_empty(){self.imports.enqueue(dropped);}
        }
        self.imports.poll(ctx,assets_visible);
        if self.imports.take_placement(){self.place_selected_resource(ctx);}
        let screen=ctx.screen_rect();
        let layout=layout_for(screen.width(),screen.height());
        let compact=layout==Layout::Compact;
        let tablet=layout==Layout::Tablet;
        let active=!(self.state.workspace==Workspace::Game&&self.editable)&&preview_active(self.state.workspace,!compact||self.mobile_page==MobilePage::Scene,ctx.input(|i|i.focused)||self.smoke);
        if active{
            if !self.preview_was_active{self.preview.reset_clock();}
            if let Err(e)=self.preview.update(ctx,self.state.playback){
                self.state.pause();self.preview.dirty=false;self.log(e);
            }
        }else{self.preview.reset_clock();}
        self.preview_was_active=active;
        self.status(ctx);
        if matches!(self.state.workspace,Workspace::Animation|Workspace::Assets)||(self.state.workspace==Workspace::Game&&self.editable){
            if self.state.workspace!=Workspace::Animation{self.timeline.reset_clock();}
            self.center(ctx);
        }else{
            self.timeline.reset_clock();
            if compact{self.mobile(ctx);}else{
            if !tablet{self.navigation(ctx);}
            self.inspector(ctx,tablet);self.bottom(ctx,tablet);self.hierarchy(ctx,tablet);self.center(ctx);
        }}
        self.project_confirmation(ctx);
        let visible_now=!(self.state.workspace==Workspace::Game&&self.editable)&&preview_active(self.state.workspace,!compact||self.mobile_page==MobilePage::Scene,ctx.input(|i|i.focused)||self.smoke);
        if visible_now!=active{ctx.request_repaint();}
        self.frames+=1;
        if self.smoke&&self.started.elapsed()>Duration::from_secs(6){
            if self.smoke_animation{assert_eq!(self.state.workspace,Workspace::Animation);assert!(self.timeline.renders()>1);println!("OE Studio animation smoke passed");}
            if self.smoke_profiler{assert_eq!(self.state.workspace,Workspace::Profiler);println!("OE Studio profiler smoke passed");}
            assert!(self.preview.texture.is_some());assert_eq!(self.preview.scene.contacts().friction,0.35);assert!(self.preview.scene.contacts().arena.is_some());assert!(self.asset_thumbnails.is_some());assert!(self.preview.metrics.summary().count>0);assert_eq!(self.preview.draws.len(),playground::DRAWS);
            println!("OE Studio smoke passed: {} UI updates, live {} draws, layout={} locale={}",self.frames,self.preview.draws.len(),match layout{Layout::Compact=>"compact",Layout::Tablet=>"tablet",Layout::Wide=>"wide"},self.language.code());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }else if (visible_now&&self.state.playback==Playback::Playing)||self.smoke{ctx.request_repaint_after(self.preview.profile.period());}
    }
}
#[cfg(not(target_os="android"))]
pub fn run_desktop()->eframe::Result<()>{
    let args:Vec<_>=std::env::args().collect();
    let portrait=args.iter().any(|a|a=="--smoke-portrait");
    let landscape=args.iter().any(|a|a=="--smoke-landscape");
    let tablet=args.iter().any(|a|a=="--smoke-tablet");
    let profiler=args.iter().any(|a|a=="--smoke-profiler");
    let animation=args.iter().any(|a|a=="--smoke-animation");
    let smoke=portrait||landscape||tablet||profiler||animation||args.iter().any(|a|a=="--smoke");
    let profile=if args.iter().any(|a|a=="--eco")||tablet||profiler||animation{Profile::Eco}else{Profile::for_host()};
    let language_path=if smoke{None}else{locale::desktop_path()};
    let language=if args.iter().any(|a|a=="--ru"){Language::Russian}else{locale::load(language_path.as_deref())};
    let size=if portrait{[390.,844.]}else if landscape{[844.,390.]}else if tablet{[960.,600.]}else if profiler||animation{[1280.,800.]}else{[1536.,864.]};
    let options=eframe::NativeOptions{renderer:eframe::Renderer::Wgpu,
        viewport:egui::ViewportBuilder::default().with_inner_size(size).with_min_inner_size([320.,320.]),
        ..Default::default()};
    eframe::run_native("OE Orvetra Studio — INFERNO",options,Box::new(move|cc|{let mut app=Studio::new(cc,smoke,profile,language,language_path);app.smoke_profiler=profiler;app.smoke_animation=animation;Box::new(app)}))
}
#[cfg(target_os="android")]
#[allow(unsafe_code)]
#[no_mangle]
fn android_main(app:winit::platform::android::activity::AndroidApp){
    use winit::platform::android::EventLoopBuilderExtAndroid;
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info));
    let language_path=app.internal_data_path().map(|p|p.join("language.txt"));
    let language=locale::load(language_path.as_deref());
    let options=eframe::NativeOptions{renderer:eframe::Renderer::Wgpu,
        // eframe 0.27.2 exposes the builder hook, not NativeOptions.android_app.
        event_loop_builder:Some(Box::new(move|builder|{builder.with_android_app(app);})),
        run_and_return:false,..Default::default()};
    if let Err(e)=eframe::run_native("OE Orvetra Studio — INFERNO",options,Box::new(move|cc|Box::new(Studio::new(cc,false,Profile::for_host(),language,language_path)))){
        log::error!("Studio startup failed: {e}");
    }
}
