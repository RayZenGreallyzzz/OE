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
    clip:Clip,cursor:Duration,playing:bool,repeat:Repeat,dirty:bool,
    last:Instant,texture:Option<TextureHandle>,renders:u64,
}
impl Timeline{
    pub fn new(budget:&Budget)->Self{Self{clip:demo_clip(budget),cursor:Duration::ZERO,
        playing:false,repeat:Repeat::Loop,dirty:true,last:Instant::now(),texture:None,renders:0}}
    pub fn playing(&self)->bool{self.playing}
    pub fn renders(&self)->u64{self.renders}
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
                if ui.selectable_label(self.cursor==time,format!("{:.0} s",time.as_secs_f64())).clicked(){self.pause();self.seek(time);}
            }
        });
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
            let area=ui.available_size().max(Vec2::splat(1.));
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
