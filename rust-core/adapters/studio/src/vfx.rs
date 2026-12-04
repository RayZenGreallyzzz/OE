//! Session-local particle editor. Shared billboard mesh, radial texture
//! and eight age buckets. All draws use the normal scene depth pipeline.
use eframe::egui;
use oe_core::{assets::{AlphaMode,Assets,Material,TextureId,quad},budget::Budget,camera::Camera,
    ecs::{Entity,World},math::{Mat4,Transform,Vec3},particles::{Effect,Emitter,ParticlePool},
    render::{Draw,MaterialId,MeshId}};
use crate::{locale::Language,state::Profile};
pub const PALETTE:usize=8;
pub const MAX_PREVIEW:usize=512;
const MESH:MeshId=MeshId(u64::MAX);
const TEXTURE:TextureId=TextureId(u64::MAX);
pub fn material(i:usize)->MaterialId{MaterialId(u64::MAX-i as u64)}
pub fn reserved(id:u64)->bool{id>=u64::MAX-PALETTE as u64+1}
#[derive(Clone,Copy,PartialEq,Eq)]
enum Preset{Fire,Smoke,Sparks,Rain,Snow,Magic}
impl Preset{
    fn effect(self)->Effect{
        let mut e=Effect{origin:Vec3::new(0.,1.,0.),velocity:Vec3::new(0.,2.,0.),spread:0.8,
            acceleration:Vec3::new(0.,1.,0.),rate:50.,lifetime:1.4,start_size:0.22,end_size:0.5,
            start_color:[255,210,90,255],end_color:[230,45,10,0]};
        match self{
            Self::Fire=>{},
            Self::Smoke=>{e.velocity=Vec3::new(0.,0.9,0.);e.spread=0.4;e.rate=32.;e.lifetime=3.;
                e.start_size=0.35;e.end_size=1.1;e.start_color=[130,135,145,180];e.end_color=[80,80,90,0];},
            Self::Sparks=>{e.velocity=Vec3::new(0.,3.,0.);e.spread=3.;e.acceleration=Vec3::new(0.,-5.,0.);
                e.rate=0.;e.lifetime=1.2;e.start_size=0.12;e.end_size=0.04;e.start_color=[255,245,170,255];},
            Self::Rain=>{e.origin.y=4.;e.velocity=Vec3::new(0.,-6.,0.);e.spread=1.8;e.acceleration=Vec3::ZERO;
                e.rate=100.;e.lifetime=1.1;e.start_size=0.09;e.end_size=0.09;e.start_color=[140,185,255,230];e.end_color=[100,150,255,0];},
            Self::Snow=>{e.origin.y=4.;e.velocity=Vec3::new(0.,-1.4,0.);e.spread=1.;e.acceleration=Vec3::ZERO;
                e.rate=55.;e.lifetime=3.;e.start_size=0.12;e.end_size=0.18;e.start_color=[245,250,255,255];e.end_color=[220,235,255,0];},
            Self::Magic=>{e.velocity=Vec3::new(0.,0.6,0.);e.spread=2.;e.acceleration=Vec3::ZERO;
                e.rate=65.;e.lifetime=1.8;e.start_size=0.19;e.end_size=0.04;e.start_color=[130,200,255,255];e.end_color=[160,40,255,0];},
        }
        e
    }
}
pub struct Preview{
    pub effect:Effect,preset:Preset,pool:Option<ParticlePool>,emitter:Emitter,entity:Entity,
    installed:bool,playing:bool,last:Option<f64>,accumulator:f64,notice:String,changed:bool,
}
impl Preview{
    pub fn new()->Self{
        let mut world=World::new(1);
        // Draw identity is metadata; the renderer does not query this world.
        let entity=world.spawn().expect("one preview entity");
        Self{effect:Preset::Fire.effect(),preset:Preset::Fire,pool:None,emitter:Emitter::new(42),entity,
            installed:false,playing:false,last:None,accumulator:0.,notice:String::new(),changed:false}
    }
    pub fn active(&self)->bool{self.installed}
    fn limit(profile:Profile)->usize{match profile{Profile::Eco=>64,Profile::Balanced=>128,Profile::High=>256,Profile::Ultra=>MAX_PREVIEW}}
    fn palette(&self,i:usize)->[u8;4]{
        let t=i as f32/(PALETTE-1) as f32;
        std::array::from_fn(|j|(f32::from(self.effect.start_color[j])*(1.-t)+f32::from(self.effect.end_color[j])*t).round() as u8)
    }
    fn install(&mut self,assets:&mut Assets,budget:&Budget,profile:Profile)->Result<(),String>{
        let pool=ParticlePool::new(budget,Self::limit(profile)).map_err(|e|format!("{e:?}"))?;
        let (v,i)=quad();
        assets.add_mesh(MESH,&v,&i).map_err(|e|format!("{e:?}"))?;
        let mut rgba=[255u8;16*16*4];
        for y in 0..16{for x in 0..16{
            let dx=(x as f32+0.5)/8.-1.;let dy=(y as f32+0.5)/8.-1.;
            rgba[(y*16+x)*4+3]=((1.-(dx*dx+dy*dy).sqrt()).clamp(0.,1.)*255.) as u8;
        }}
        let result=(||{
            assets.add_texture(TEXTURE,16,16,&rgba)?;
            for i in 0..PALETTE{
                assets.add_material(material(i),Material{color:self.palette(i),texture:Some(TEXTURE)})?;
                assets.set_alpha_mode(material(i),AlphaMode::Blend)?;
            }
            Ok::<(),oe_core::assets::AssetError>(())
        })();
        if let Err(e)=result{self.remove(assets);return Err(format!("{e:?}"));}
        self.pool=Some(pool);self.installed=true;self.playing=true;self.last=None;self.accumulator=0.;Ok(())
    }
    fn remove(&mut self,assets:&mut Assets){
        for i in 0..PALETTE{assets.remove_material(material(i));}
        let _=assets.remove_texture(TEXTURE);assets.remove_mesh(MESH);
        self.pool=None;self.installed=false;self.playing=false;self.last=None;self.accumulator=0.;
    }
    fn restart(&mut self){
        if let Some(p)=&mut self.pool{p.clear();}
        self.emitter=Emitter::new(42);self.last=None;self.accumulator=0.;self.changed=true;
    }
    /// Returns whether asset snapshot must be rebuilt.
    pub fn controls(&mut self,ui:&mut egui::Ui,lang:Language,assets:&mut Assets,budget:&Budget,profile:Profile,selected:Option<Vec3>)->bool{
        let mut changed_assets=false;
        ui.collapsing(lang.text("Particle effects"),|ui|{
            if !self.installed{
                if ui.button(lang.text("Enable particle preview")).clicked(){
                    match self.install(assets,budget,profile){Ok(())=>{changed_assets=true;self.notice.clear();},Err(e)=>self.notice=e}
                }
            }else{
                if ui.button(lang.text("Disable particle preview")).clicked(){self.remove(assets);changed_assets=true;}
            }
            if !self.installed{if !self.notice.is_empty(){ui.label(&self.notice);}return;}
            let previous=self.preset;
            ui.horizontal_wrapped(|ui|{
                for (p,label) in [(Preset::Fire,"Fire"),(Preset::Smoke,"Smoke"),(Preset::Sparks,"Sparks"),
                    (Preset::Rain,"Rain"),(Preset::Snow,"Snow"),(Preset::Magic,"Magic")]{ui.selectable_value(&mut self.preset,p,lang.text(label));}
            });
            let old=(self.effect.start_color,self.effect.end_color);
            if previous!=self.preset{self.effect=self.preset.effect();self.restart();}
            ui.horizontal_wrapped(|ui|{
                if ui.button(lang.text(if self.playing{"Pause effect"}else{"Play effect"})).clicked(){self.playing=!self.playing;self.last=None;}
                if ui.button(lang.text("Restart effect")).clicked(){self.restart();}
                if ui.button(lang.text("Burst")).clicked(){
                    if let Some(p)=&mut self.pool{let _=self.emitter.burst(p,self.effect,64);}
                    self.changed=true;ui.ctx().request_repaint();
                }
                if ui.add_enabled(selected.is_some(),egui::Button::new(lang.text("Emitter at selected object"))).clicked(){
                    if let Some(p)=selected{self.effect.origin=p;}
                }
            });
            for (label,v,range) in [
                ("Rate",&mut self.effect.rate,0.0..=300.),("Lifetime",&mut self.effect.lifetime,0.05..=10.),
                ("Spread",&mut self.effect.spread,0.0..=10.),("Start size",&mut self.effect.start_size,0.01..=2.),
                ("End size",&mut self.effect.end_size,0.01..=2.),
                ("Vertical acceleration",&mut self.effect.acceleration.y,-20.0..=20.),
            ]{ui.add(egui::Slider::new(v,range).text(lang.text(label)));}
            for (label,v) in [("Emitter position",&mut self.effect.origin),("Velocity",&mut self.effect.velocity)]{
                ui.label(lang.text(label));ui.horizontal(|ui|{
                    for (axis,x) in [("X",&mut v.x),("Y",&mut v.y),("Z",&mut v.z)]{
                        ui.add(egui::DragValue::new(x).prefix(format!("{axis} ")).speed(0.05).clamp_range(-100.0..=100.));
                    }
                });
            }
            ui.horizontal(|ui|{
                ui.label(lang.text("Start color"));ui.color_edit_button_srgba_unmultiplied(&mut self.effect.start_color);
                ui.label(lang.text("End color"));ui.color_edit_button_srgba_unmultiplied(&mut self.effect.end_color);
            });
            if old!=(self.effect.start_color,self.effect.end_color){
                self.restart();
                for i in 0..PALETTE{let _=assets.replace_material(material(i),Material{color:self.palette(i),texture:Some(TEXTURE)});}
                changed_assets=true;
            }
            if let Some(p)=&self.pool{ui.label(format!("{}: {}/{} | {}: {}",lang.text("Particles"),p.particles().len(),p.limit(),lang.text("Dropped particles"),p.dropped()));}
            ui.label(lang.text("Session preview; GPU blend, CPU mask. No collisions."));
        });
        changed_assets
    }
    pub fn tick(&mut self,now:f64,profile:Profile,budget:&Budget)->bool{
        if !self.installed{return false;}
        let mut changed=std::mem::take(&mut self.changed);
        let limit=Self::limit(profile);
        // Reallocate only on quality change; preserves bounded memory on ECO.
        if self.pool.as_ref().map(ParticlePool::limit)!=Some(limit){
            changed=true;
            match ParticlePool::new(budget,limit){
                Ok(p)=>{self.pool=Some(p);self.emitter=Emitter::new(42);}
                Err(_)=>{if let Some(p)=&mut self.pool{p.set_limit(limit);}}
            }
        }
        let Some(pool)=&mut self.pool else{return false;};
        if !self.playing{self.last=None;return changed;}
        if self.last.is_some_and(|t|now-t<profile.period().as_secs_f64()){return changed;}
        let dt=self.last.replace(now).map_or(0.,|t|(now-t).clamp(0.,0.1));
        self.accumulator+=dt;
        const STEP:f64=1./60.;
        let mut steps=0;
        while self.accumulator>=STEP&&steps<6{
            self.accumulator-=STEP;steps+=1;
            let _=pool.advance(STEP as f32);
            let _=self.emitter.emit(pool,self.effect,STEP as f32);
        }
        changed||steps>0
    }
    pub fn playing(&self)->bool{self.installed&&self.playing}
    pub fn emission(&self)->u8{match self.preset{Preset::Fire|Preset::Sparks=>160,Preset::Magic=>100,_=>0}}
    pub fn append(&self,draws:&mut Vec<Draw>,camera:Camera){
        if let Some(pool)=&self.pool{
            for p in pool.particles(){
                let i=((p.progress()*(PALETTE-1) as f32).round() as usize).min(PALETTE-1);
                let s=p.size();let model=Transform{translation:p.position,rotation:camera.rotation,scale:Vec3::new(s,s,1.)}.matrix();
                draws.push(Draw{entity:self.entity,mesh:MESH,material:material(i),model});
            }
        }
    }
    /// Snapshot preflight only. All palette IDs are uploaded even before
    /// particles reach those age buckets; these draws are never submitted.
    pub fn palette_draws(&self)->Vec<Draw>{
        if !self.installed{return Vec::new();}
        (0..PALETTE).map(|i|Draw{entity:self.entity,mesh:MESH,material:material(i),model:Mat4::IDENTITY}).collect()
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use oe_core::math::Quat;
    #[test]fn particles_are_depth_tested_in_cpu_fallback(){
        let budget=Budget::new(1024*1024);let mut a=Assets::new(budget.clone(),16);let mut p=Preview::new();
        p.install(&mut a,&budget,Profile::Eco).unwrap();
        p.effect.start_size=1.;p.effect.end_size=1.;p.emitter.burst(p.pool.as_mut().unwrap(),p.effect,1).unwrap();
        let cam=Camera::perspective(Vec3::new(0.,1.,3.),Quat::IDENTITY,0.9,1.,0.1,100.).unwrap();
        let mut draws=Vec::new();p.append(&mut draws,cam);
        let clear=[0,0,0,255];let mut f=oe_core::software::Frame::new(65,65,&budget).unwrap();
        f.clear(clear);f.draw_cutout(&a,&draws,cam.view_projection(),100).unwrap();
        assert_eq!(&f.rgba()[(32*65+32)*4..(32*65+32)*4+4],&p.effect.start_color);
        let (v,i)=quad();a.add_mesh(MeshId(1),&v,&i).unwrap();
        a.add_material(MaterialId(1),Material{color:[0,0,255,255],texture:None}).unwrap();
        draws.push(Draw{entity:p.entity,mesh:MeshId(1),material:MaterialId(1),
            model:Transform{translation:Vec3::new(0.,1.,1.),..Transform::default()}.matrix()});
        f.clear(clear);f.draw_cutout(&a,&draws,cam.view_projection(),100).unwrap();
        assert_eq!(&f.rgba()[(32*65+32)*4..(32*65+32)*4+4],&[0,0,255,255]);
    }
    #[test]fn preview_resources_and_draws(){
        let budget=Budget::new(1024*1024);let mut a=Assets::new(budget.clone(),16);let mut p=Preview::new();
        p.install(&mut a,&budget,Profile::Eco).unwrap();
        assert_eq!(p.pool.as_ref().unwrap().limit(),64);
        assert_eq!(p.palette_draws().len(),PALETTE);
        p.emitter.burst(p.pool.as_mut().unwrap(),p.effect,100).unwrap();
        let cam=Camera::perspective(Vec3::new(0.,1.,8.),Quat::IDENTITY,0.9,16./9.,0.1,100.).unwrap();
        let mut draws=Vec::new();p.append(&mut draws,cam);assert_eq!(draws.len(),64);
        assert!(draws.iter().all(|d|a.alpha_mode(d.material)==AlphaMode::Blend));
        p.tick(0.,Profile::Ultra,&budget);
        assert_eq!(p.pool.as_ref().unwrap().limit(),MAX_PREVIEW);
        p.tick(0.1,Profile::Eco,&budget);
        assert_eq!(p.pool.as_ref().unwrap().limit(),64);
        p.remove(&mut a);assert!(a.is_empty());assert_eq!(budget.used(),0);
    }
}
