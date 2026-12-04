//! Shared clip controls for resource and scene animation previews.
use crate::locale::Language;
use eframe::egui;
use oe_core::skeletal::Rig;
use std::time::Duration;
pub struct Playback{pub clip:usize,pub time:f32,playing:bool,looping:bool,speed:f32,last:Option<f64>}
impl Default for Playback{
    fn default()->Self{Self{clip:0,time:0.,playing:false,looping:true,speed:1.,last:None}}
}
impl Playback{
    pub fn controls(&mut self,ui:&mut egui::Ui,lang:Language,rig:&Rig,period:Duration)->bool{
        let clips=rig.clips();if clips.is_empty(){ui.label(lang.text("Skeleton has no animation clips"));return false;}
        self.clip=self.clip.min(clips.len()-1);
        let mut changed=false;let previous=self.clip;
        egui::ComboBox::from_id_source("oe_rig_clip").selected_text(&clips[self.clip].name).show_ui(ui,|ui|{
            for (i,c) in clips.iter().enumerate(){ui.selectable_value(&mut self.clip,i,&c.name);}
        });
        if self.clip!=previous{self.time=0.;self.last=None;changed=true;}
        let end=clips[self.clip].duration();
        ui.horizontal_wrapped(|ui|{
            if ui.button(lang.text(if self.playing{"Pause clip"}else{"Play clip"})).clicked(){
                self.playing=!self.playing;self.last=None;
                if self.playing&&self.time>=end{self.time=0.;changed=true;}
            }
            if ui.button(lang.text("Stop clip")).clicked(){self.playing=false;self.time=0.;self.last=None;changed=true;}
            ui.checkbox(&mut self.looping,lang.text("Loop clip"));
        });
        changed|=ui.add(egui::Slider::new(&mut self.time,0.0..=end).text(lang.text("Clip time"))).changed();
        ui.add(egui::Slider::new(&mut self.speed,0.25..=2.).text(lang.text("Clip speed")));
        if self.playing{
            let now=ui.input(|i|i.time);
            if self.last.map_or(true,|t|now-t>=period.as_secs_f64()){
                let dt=self.last.replace(now).map_or(0.,|t|(now-t).clamp(0.,0.1)) as f32;
                let next=self.time+dt*self.speed;
                self.time=if self.looping&&end>0.{next.rem_euclid(end)}else{next.min(end)};
                if !self.looping&&self.time>=end||end==0.{self.playing=false;}
                changed|=dt>0.;
            }
            if self.playing{ui.ctx().request_repaint_after(period);}
        }else{self.last=None;}
        changed
    }
}
