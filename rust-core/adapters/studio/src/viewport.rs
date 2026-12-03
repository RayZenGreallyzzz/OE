//! Screen-space editor overlays and bounded transform-only history.
//! No renderer or project codec dependency.
use eframe::egui::{self,Pos2,Rect,Vec2,Color32,Stroke};
use oe_core::{camera::Camera,math::Vec3};
use std::collections::VecDeque;

#[derive(Debug,Clone,Copy,PartialEq,Eq,Default)]
pub enum Tool{#[default] Orbit,Move,Rotate,Scale}
#[derive(Debug,Clone,Copy,PartialEq)]
pub struct Pose{pub position:[f32;3],pub yaw:f32,pub scale:[f32;3]}
#[derive(Debug,Clone,Copy,PartialEq)]
pub struct Edit{pub id:u64,pub before:Pose,pub after:Pose}
#[derive(Default)]
pub struct History{undo:VecDeque<Edit>,redo:VecDeque<Edit>}
impl History{
    pub fn record(&mut self,e:Edit){
        if e.before==e.after{return;}
        if self.undo.len()>=64{self.undo.pop_front();}
        self.undo.push_back(e);self.redo.clear();
    }
    pub fn can_undo(&self)->bool{!self.undo.is_empty()}
    pub fn can_redo(&self)->bool{!self.redo.is_empty()}
    pub fn undo(&mut self)->Option<Edit>{let e=self.undo.pop_back()?;self.redo.push_back(e);Some(e)}
    pub fn redo(&mut self)->Option<Edit>{let e=self.redo.pop_back()?;self.undo.push_back(e);Some(e)}
    pub fn remove(&mut self,id:u64){self.undo.retain(|e|e.id!=id);self.redo.retain(|e|e.id!=id);}
}
pub fn project(camera:Camera,rect:Rect,p:Vec3)->Option<Pos2>{
    let [x,y,z,w]=camera.view_projection().transform([p.x,p.y,p.z,1.]);
    if ![x,y,z,w].iter().all(|v|v.is_finite())||w<=1e-5||z<0.||z>w{return None;}
    let x=x/w;let y=y/w;
    if x.abs()>100.||y.abs()>100.{return None;}
    Some(Pos2::new(rect.left()+(x*0.5+0.5)*rect.width(),rect.top()+(0.5-y*0.5)*rect.height()))
}
pub fn axes()->[Vec3;3]{[Vec3::new(1.,0.,0.),Vec3::new(0.,1.,0.),Vec3::new(0.,0.,1.)]}
pub const COLORS:[Color32;3]=[Color32::from_rgb(240,80,80),Color32::from_rgb(85,220,125),Color32::from_rgb(90,150,255)];
#[derive(Debug,Clone,Copy)]
pub struct Handle{pub axis:usize,pub start:Pos2,pub end:Pos2,pub world_len:f32}
pub fn handles(camera:Camera,rect:Rect,position:Vec3,axes:[Vec3;3])->[Option<Handle>;3]{
    let len=((position-camera.position).length()*0.13).clamp(0.2,5.);
    std::array::from_fn(|axis|{
        let start=project(camera,rect,position)?;
        let end=project(camera,rect,position+axes[axis]*len)?;
        ((end-start).length()>=8.).then_some(Handle{axis,start,end,world_len:len})
    })
}
pub fn hit(handles:&[Option<Handle>;3],point:Pos2)->Option<Handle>{
    handles.iter().flatten().filter_map(|h|{
        let v=h.end-h.start;
        let t=((point-h.start).dot(v)/v.length_sq()).clamp(0.25,1.);
        let dist=(point-(h.start+v*t)).length();
        (dist<=18.).then_some((dist,*h))
    }).min_by(|a,b|a.0.total_cmp(&b.0).then(a.1.axis.cmp(&b.1.axis))).map(|(_,h)|h)
}
pub fn draw_handles(p:&egui::Painter,handles:&[Option<Handle>;3],scale:bool){
    for h in handles.iter().flatten(){
        let c=COLORS[h.axis];p.line_segment([h.start,h.end],Stroke::new(3.,c));
        if scale{p.rect_filled(Rect::from_center_size(h.end,Vec2::splat(10.)),1.,c);}
        else{p.circle_filled(h.end,5.,c);}
        p.text(h.end+Vec2::new(8.,-8.),egui::Align2::LEFT_BOTTOM,["X","Y","Z"][h.axis],egui::FontId::proportional(12.),c);
    }
}
pub fn grid(p:&egui::Painter,camera:Camera,rect:Rect,center:Vec3){
    let cx=center.x.round();let cz=center.z.round();
    for i in -10..=10{
        let n=i as f32;
        for (a,b) in [(Vec3::new(cx+n,0.,cz-10.),Vec3::new(cx+n,0.,cz+10.)),
            (Vec3::new(cx-10.,0.,cz+n),Vec3::new(cx+10.,0.,cz+n))]{
            if let (Some(a),Some(b))=(project(camera,rect,a),project(camera,rect,b)){
                p.line_segment([a,b],Stroke::new(1.,Color32::from_white_alpha(if i==0{85}else{35})));
            }
        }
    }
}
pub fn snap(v:f32,step:f32)->f32{if step>0.{(v/step).round()*step}else{v}}
pub fn axis_delta(h:Handle,delta:Vec2)->f32{
    let v=h.end-h.start;delta.dot(v)/v.length_sq()*h.world_len
}
pub fn angle_delta(center:Pos2,start:Pos2,now:Pos2)->f32{
    let a=start-center;let b=now-center;
    let delta=b.y.atan2(b.x)-a.y.atan2(a.x);
    (delta+std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)-std::f32::consts::PI
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn axis_projection_and_snap(){
        let h=Handle{axis:0,start:Pos2::ZERO,end:Pos2::new(50.,0.),world_len:2.};
        assert_eq!(axis_delta(h,Vec2::new(25.,10.)),1.);
        assert_eq!(snap(-0.74,0.5),-0.5);
        assert_eq!(hit(&[Some(h),None,None],Pos2::new(45.,4.)).unwrap().axis,0);
        assert!(hit(&[Some(h),None,None],Pos2::new(45.,40.)).is_none());
    }
    #[test]fn history_bounded_and_redo_invalidated(){
        let before=Pose{position:[0.;3],yaw:0.,scale:[1.;3]};
        let after=Pose{yaw:1.,..before};
        let mut h=History::default();
        for id in 0..70{h.record(Edit{id,before,after});}
        assert_eq!(h.undo.len(),64);
        assert_eq!(h.undo().unwrap().id,69);assert!(h.can_redo());
        assert_eq!(h.redo().unwrap().id,69);
        h.undo();h.record(Edit{id:99,before,after});assert!(!h.can_redo());
        h.remove(99);assert_eq!(h.undo().unwrap().id,68);
    }
}
