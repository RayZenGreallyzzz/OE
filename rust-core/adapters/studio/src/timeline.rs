//! Dedicated diagnostic animation workspace; never writes physics entities.
use crate::{locale::Language,theme::{self,FIRE,GREEN,MUTED},Preview};
use eframe::egui::{self,Color32,RichText,TextureHandle,TextureOptions,Vec2};
use oe_core::{animation::{Clip,Keyframe,Interpolation,Player,Repeat},
    budget::Budget,math::{Quat,Transform,Vec3}};
use std::time::{Duration,Instant};

const LENGTH:Duration=Duration::from_secs(4);
fn demo_clip(budget:&Budget)->Clip{
    let keys=[(0,-1.5,0.7,0.,0.55),(1,0.,2.,1.2,0.85),
        (2,1.5,0.7,2.4,0.55),(3,0.,1.5,1.2,0.85),(4,-1.5,0.7,0.,0.55)]
        .map(|(seconds,x,y,angle,scale)|Keyframe{time:Duration::from_secs(seconds),
            transform:Transform{translation:Vec3::new(x,y,0.),
                rotation:Quat::from_axis_angle(Vec3::new(0.,0.,1.),angle).unwrap(),
                scale:Vec3::new(scale,scale*0.55,scale*0.7)}});
    Clip::new(&keys,Interpolation::Linear,5,budget).expect("valid demo clip")
}
pub(crate) struct Timeline{
    clip:Clip,cursor:Duration,playing:bool,repeat:Repeat,dirty:bool,selected:usize,angles:[f32;5],
    last:Instant,texture:Option<TextureHandle>,renders:u64,
}
impl Timeline{
    pub fn new(budget:&Budget)->Self{Self{clip:demo_clip(budget),cursor:Duration::ZERO,
        playing:false,repeat:Repeat::Loop,dirty:true,selected:0,angles:[0.,1.2,2.4,1.2,0.],last:Instant::now(),texture:None,renders:0}}
    pub fn export_keys(&self)->[[f32;7];5]{
        std::array::from_fn(|i|{
            let t=self.clip.keys()[i].transform;
            [t.translation.x,t.translation.y,t.translation.z,t.scale.x,t.scale.y,t.scale.z,self.angles[i]]
        })
    }
    pub fn linear(&self)->bool{self.clip.interpolation()==Interpolation::Linear}
    pub fn looping(&self)->bool{self.repeat==Repeat::Loop}
    pub fn from_project(p:&crate::project::Project,budget:&Budget)->Result<Self,String>{
        if !p.valid(){return Err("invalid project".into());}
        let keys=std::array::from_fn::<_,5,_>(|i|{
            let k=p.keys[i];
            Keyframe{time:Duration::from_secs(i as u64),transform:Transform{
                translation:Vec3::new(k[0],k[1],k[2]),scale:Vec3::new(k[3],k[4],k[5]),
                rotation:Quat::from_axis_angle(Vec3::new(0.,0.,1.),k[6]).expect("validated finite angle")}}
        });
        let clip=Clip::new(&keys,if p.linear{Interpolation::Linear}else{Interpolation::Step},5,budget).map_err(|e|format!("{e:?}"))?;
        Ok(Self{clip,cursor:Duration::ZERO,playing:false,repeat:if p.looping{Repeat::Loop}else{Repeat::Once},
            dirty:true,selected:0,angles:p.keys.map(|k|k[6]),last:Instant::now(),texture:None,renders:0})
    }
    pub fn playing(&self)->bool{self.playing}
    pub fn renders(&self)->u64{self.renders}
    pub fn at_start(&self)->bool{self.cursor==Duration::ZERO}
    fn replace(&mut self,keys:&[Keyframe],mode:Interpolation,budget:&Budget)->Result<(),String>{
        let next=Clip::new(keys,mode,5,budget).map_err(|e|format!("{e:?}"))?;
        self.clip=next;self.dirty=true;Ok(())
    }
    pub fn reset_clock(&mut self){self.last=Instant::now();}
    pub fn play(&mut self){
        if self.cursor==self.clip.duration(){self.cursor=Duration::ZERO;self.dirty=true;}
        self.playing=true;self.reset_clock();
    }
    pub fn pause(&mut self){self.playing=false;self.reset_clock();}
    pub fn stop(&mut self){self.pause();self.seek(Duration::ZERO);}
    fn seek(&mut self,t:Duration){self.cursor=t.min(self.clip.duration());self.dirty=true;self.reset_clock();}
    fn advance(&mut self,delta:Duration){
        if !self.playing{return;}
        // Borrow immutable clip; independent cursor is owned by the host.
        let mut p=Player::new(&self.clip,self.repeat);p.seek(self.cursor);
        if self.repeat==Repeat::Once&&self.cursor==self.clip.duration(){self.playing=false;return;}
        p.play();p.advance(delta);self.cursor=p.time();self.playing=p.is_playing();self.dirty=true;
    }
    pub fn show(&mut self,ui:&mut egui::Ui,lang:Language,preview:&mut Preview,focused:bool)->Result<(),String>{
        let period=preview.profile.period();
        let elapsed=self.last.elapsed();
        if !focused{self.reset_clock();}
        else if elapsed>=period{
            self.reset_clock();
            if elapsed<=Duration::from_millis(250){self.advance(elapsed);}
        }
        theme::title(ui,lang.text("Animation timeline"),FIRE);
        ui.horizontal_wrapped(|ui|{
            ui.label(RichText::new("OE_Demo_TRS").strong().color(GREEN));
            ui.label(format!("{:.2} / {:.2} s",self.cursor.as_secs_f64(),LENGTH.as_secs_f64()));
            let mut repeat=self.repeat==Repeat::Loop;
            if ui.checkbox(&mut repeat,lang.text("Loop")).changed(){self.repeat=if repeat{Repeat::Loop}else{Repeat::Once};}
        });
        let mut t=self.cursor.as_secs_f64();
        if ui.add(egui::Slider::new(&mut t,0.0..=LENGTH.as_secs_f64()).text(lang.text("Time"))).changed(){
            self.pause();self.seek(Duration::from_secs_f64(t));
        }
        ui.horizontal_wrapped(|ui|{
            for i in 0..self.clip.keys().len(){
                let time=self.clip.keys()[i].time;
                if ui.selectable_label(self.selected==i,format!("◆ {:.0} s",time.as_secs_f64())).clicked(){self.selected=i;self.pause();self.seek(time);}
            }
        });
        let mut keys:[Keyframe;5]=self.clip.keys().try_into().expect("five demo keys");
        let mut angle=self.angles[self.selected];
        let key=&mut keys[self.selected];
        let mut changed=false;
        let mut mode=self.clip.interpolation();
        ui.collapsing(lang.text("Edit selected keyframe"),|ui|{
            ui.horizontal_wrapped(|ui|{
                for (axis,v) in [("X",&mut key.transform.translation.x),("Y",&mut key.transform.translation.y),("Z",&mut key.transform.translation.z)]{
                    changed|=ui.add(egui::DragValue::new(v).speed(0.03).clamp_range(-3.0..=3.).prefix(format!("{axis} "))).changed();
                }
            });
            ui.horizontal_wrapped(|ui|{
                for (axis,v) in [("SX",&mut key.transform.scale.x),("SY",&mut key.transform.scale.y),("SZ",&mut key.transform.scale.z)]{
                    changed|=ui.add(egui::DragValue::new(v).speed(0.01).clamp_range(0.1..=1.5).prefix(format!("{axis} "))).changed();
                }
            });
            if ui.add(egui::Slider::new(&mut angle,-std::f32::consts::TAU..=std::f32::consts::TAU).text(lang.text("Rotation Z (rad)"))).changed(){
                if let Some(q)=Quat::from_axis_angle(Vec3::new(0.,0.,1.),angle){key.transform.rotation=q;changed=true;}else{angle=self.angles[self.selected];}
            }
            ui.horizontal(|ui|{
                ui.selectable_value(&mut mode,Interpolation::Linear,lang.text("Linear"));
                ui.selectable_value(&mut mode,Interpolation::Step,lang.text("Step"));
            });
        });
        if changed||mode!=self.clip.interpolation(){
            self.replace(&keys,mode,&preview.budget)?;
            self.angles[self.selected]=angle;
            self.pause();self.seek(keys[self.selected].time);
        }
        let pose=self.clip.sample(self.cursor);
        ui.horizontal_wrapped(|ui|{
            ui.label(format!("{} X {:.2} Y {:.2} Z {:.2}",lang.text("Position"),pose.translation.x,pose.translation.y,pose.translation.z));
            ui.label(format!("{} {:.2} / {:.2} / {:.2}",lang.text("Scale"),pose.scale.x,pose.scale.y,pose.scale.z));
        });
        ui.label(RichText::new(lang.text("Separate demo clip; physics scene unchanged.")).color(MUTED));
        // Reuse the bounded existing CPU raster buffer, keeping the two UI textures separate.
        let size=[preview.frame.width() as usize,preview.frame.height() as usize];
        if self.texture.as_ref().map(|t|t.size())!=Some(size){self.dirty=true;}
        if self.dirty&&focused{
            let floor=preview.draws[0];
            let mut object=preview.draws[1];object.model=pose.matrix();
            preview.frame.clear([15,20,31,255]);
            preview.frame.draw(&preview.assets,&[floor,object],preview.camera.view_projection(),6000).map_err(|e|format!("{e:?}"))?;
            let image=egui::ColorImage::from_rgba_unmultiplied(size,preview.frame.rgba());
            if let Some(t)=&mut self.texture{t.set(image,TextureOptions::LINEAR);}
            else{self.texture=Some(ui.ctx().load_texture("oe-animation-preview",image,TextureOptions::LINEAR));}
            self.renders=self.renders.saturating_add(1);self.dirty=false;
        }
        if let Some(t)=&self.texture{
            let area=Vec2::new(ui.available_width().max(1.),ui.available_width().max(1.).mul_add(9./16.,0.).min(260.));
            let fit=(area.x/size[0] as f32).min(area.y/size[1] as f32);
            let (r,_)=ui.allocate_exact_size(area,egui::Sense::hover());
            let r=egui::Rect::from_center_size(r.center(),Vec2::new(size[0] as f32,size[1] as f32)*fit);
            ui.painter().image(t.id(),r,egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.,1.)),Color32::WHITE);
            theme::viewport_border(ui,r,FIRE,false);
        }
        if focused&&self.playing{ui.ctx().request_repaint_after(period);}
        Ok(())
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn key_edit_and_budget_rollback(){
        let b=Budget::new(4096);let mut t=Timeline::new(&b);
        let before=b.used();let mut keys:[Keyframe;5]=t.clip.keys().try_into().unwrap();
        keys[1].transform.translation.x=2.;
        assert!(t.replace(&keys,Interpolation::Step,&Budget::new(0)).is_err());
        assert_eq!(t.clip.sample(Duration::from_secs(1)).translation.x,0.);
        t.replace(&keys,Interpolation::Step,&b).unwrap();
        assert_eq!(t.clip.sample(Duration::from_secs(1)).translation.x,2.);
        assert_eq!(t.clip.sample(Duration::from_millis(500)),keys[0].transform);
        assert_eq!(b.used(),before);drop(t);assert_eq!(b.used(),0);
    }
    #[test]fn project_rebuild_preserves_edited_keys(){
        let budget=Budget::new(4096);let t=Timeline::new(&budget);
        let mut p=crate::project::Project{scene:oe_core::playground::Playground::new().unwrap().snapshot(),
            keys:t.export_keys(),linear:false,looping:false};
        p.keys[2][0]=2.7;
        let loaded=Timeline::from_project(&p,&budget).unwrap();
        assert_eq!(loaded.export_keys(),p.keys);assert!(!loaded.linear());assert!(!loaded.looping());
        assert_eq!(loaded.clip.sample(Duration::from_secs(2)).translation.x,2.7);
        assert!(Timeline::from_project(&p,&Budget::new(0)).is_err());
    }
    #[test]fn timeline_cursor_and_budget(){
        let b=Budget::new(4096);
        {let mut t=Timeline::new(&b);
            assert!(b.used()>0);
            t.play();t.advance(Duration::from_millis(500));
            assert_eq!(t.cursor,Duration::from_millis(500));
            assert!((t.clip.sample(t.cursor).translation.x+0.75).abs()<1e-5);
            t.pause();t.advance(Duration::from_secs(1));assert_eq!(t.cursor,Duration::from_millis(500));
            t.seek(Duration::from_secs(3));t.play();t.advance(Duration::from_secs(2));assert_eq!(t.cursor,Duration::from_secs(1));
            t.repeat=Repeat::Once;t.advance(Duration::from_secs(10));assert_eq!(t.cursor,LENGTH);assert!(!t.playing);
            t.stop();assert_eq!(t.cursor,Duration::ZERO);
        }
        assert_eq!(b.used(),0);
    }
}
