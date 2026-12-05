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
/// Leave a dedicated inspector region below the fixed viewport.
pub fn viewport_height(available:f32,large:bool)->f32{
    if large{(available-26.).max(24.)}else{(available-90.).max(24.)}
}
/// Exact physical pixel dimensions, independent of the device profile.
pub fn native_pixels(size:Vec2,pixels_per_point:f32)->(u32,u32){
    ((size.x*pixels_per_point).round().max(1.) as u32,(size.y*pixels_per_point).round().max(1.) as u32)
}
pub fn preview_pixels(size:Vec2,ppp:f32,quality:Option<crate::state::Profile>)->(u32,u32){
    let native=native_pixels(size,ppp);
    let Some(q)=quality else{return native;};
    let (_,height)=q.dimensions();
    let h=height.min(native.1).max(1);
    (((h as f64*native.0 as f64/native.1 as f64).round() as u32).max(1),h)
}
pub const MIN_DISTANCE:f32=0.00001;
pub const MAX_DISTANCE:f32=1_000_000.;
pub fn zoom_distance(distance:f32,factor:f32)->f32{
    if !factor.is_finite()||factor<=0.{return distance;}
    (distance/factor.clamp(0.1,10.)).clamp(MIN_DISTANCE,MAX_DISTANCE)
}
pub fn grid_step(distance:f32)->f32{
    let raw=(distance/5.).clamp(0.000001,1_000_000.);
    10f32.powf(raw.log10().floor())
}
pub fn fit_bounds(bounds:oe_core::assets::Bounds,t:oe_core::math::Transform)->Option<(Vec3,f32)>{
    let center=bounds.min*0.5+bounds.max*0.5;
    let center=t.matrix().transform_point(center)?;
    let half=bounds.max*0.5-bounds.min*0.5;
    let radius=Vec3::new(half.x*t.scale.x,half.y*t.scale.y,half.z*t.scale.z).length();
    if !radius.is_finite(){return None;}
    let d=(radius/0.45f32.sin()*1.25).max((center.length()*f32::EPSILON*16.).max(MIN_DISTANCE));
    Some((center,d.clamp(MIN_DISTANCE,MAX_DISTANCE)))
}
/// Direct manipulation: the visible front of the model follows the
/// pointer. Camera yaw/pitch move in the opposite direction.
pub fn orbit_angles(yaw:f32,pitch:f32,delta:Vec2)->(f32,f32){
    ((yaw-delta.x*0.008+std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)-std::f32::consts::PI,
     (pitch-delta.y*0.008).clamp(-1.4,1.4))
}
/// World-space bottom of transformed local bounds.
pub fn bounds_floor(bounds:oe_core::assets::Bounds,t:oe_core::math::Transform)->Option<f32>{
    let matrix=t.matrix();let mut floor=f32::INFINITY;
    for x in [bounds.min.x,bounds.max.x]{for y in [bounds.min.y,bounds.max.y]{for z in [bounds.min.z,bounds.max.z]{
        floor=floor.min(matrix.transform_point(Vec3::new(x,y,z))?.y);
    }}}
    floor.is_finite().then_some(floor)
}
pub fn pan_delta(camera:Camera,delta:Vec2,distance:f32,height:f32)->Vec3{
    let units=2.*distance*0.45f32.tan()/height.max(1.);
    camera.rotation.rotate(Vec3::new(-delta.x*units,delta.y*units,0.))
}
pub fn handles(camera:Camera,rect:Rect,position:Vec3,axes:[Vec3;3])->[Option<Handle>;3]{
    let len=((position-camera.position).length()*0.13).clamp(MIN_DISTANCE*0.1,MAX_DISTANCE*0.1);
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
// Homogeneous segment clipping: retain grid lines that cross the
// viewport even when one or both original endpoints are outside it.
fn clipped_line(camera:Camera,rect:Rect,a:Vec3,b:Vec3)->Option<[Pos2;2]>{
    let m=camera.view_projection();let a=m.transform([a.x,a.y,a.z,1.]);let b=m.transform([b.x,b.y,b.z,1.]);
    let planes=|p:[f32;4]|[p[3]+p[0],p[3]-p[0],p[3]+p[1],p[3]-p[1],p[2],p[3]-p[2],p[3]-0.000001];
    let mut lo=0f32;let mut hi=1f32;
    for (x,y) in planes(a).into_iter().zip(planes(b)){
        if !x.is_finite()||!y.is_finite()||x<0.&&y<0.{return None;}
        if x<0.||y<0.{let t=x/(x-y);if x<0.{lo=lo.max(t);}else{hi=hi.min(t);}}
    }
    if lo>hi{return None;}
    let screen=|t:f32|{let p:[f32;4]=std::array::from_fn(|i|a[i]+(b[i]-a[i])*t);
        Pos2::new(rect.left()+(p[0]/p[3]*0.5+0.5)*rect.width(),rect.top()+(0.5-p[1]/p[3]*0.5)*rect.height())};
    let points=[screen(lo),screen(hi)];
    points.iter().all(|p|p.x.is_finite()&&p.y.is_finite()).then_some(points)
}
/// Horizontal construction plane near the focused object. Retain
/// clipped lines even when the camera is looking far from world Y=0.
fn grid_segments(camera:Camera,rect:Rect,center:Vec3,floor:f32)->Vec<([Pos2;2],bool)>{
    let step=grid_step((center-camera.position).length());
    let cx=(center.x/step).round()*step;let cz=(center.z/step).round()*step;
    let count=(20.*(rect.width()/rect.height().max(1.)).max(1.)).ceil().min(200.) as i32;
    let span=count as f32*step;
    let mut lines=Vec::new();
    for i in -count..=count{
        let n=i as f32*step;
        for (a,b) in [(Vec3::new(cx+n,floor,cz-span),Vec3::new(cx+n,floor,cz+span)),
            (Vec3::new(cx-span,floor,cz+n),Vec3::new(cx+span,floor,cz+n))]{
            if let Some(points)=clipped_line(camera,rect,a,b){
                if (points[1]-points[0]).length()>1.{lines.push((points,i==0));}
            }
        }
    }
    lines
}
/// Returns true when the horizontal grid is outside the camera and
/// a view-aligned construction grid is shown instead.
pub fn grid(p:&egui::Painter,camera:Camera,rect:Rect,center:Vec3,floor:f32)->bool{
    let lines=grid_segments(camera,rect,center,floor);
    // At exactly edge-on angles a plane can project to a single line.
    let mut low=f32::INFINITY;let mut high=f32::NEG_INFINITY;
    for (points,_) in &lines{for pt in points{low=low.min(pt.y);high=high.max(pt.y);}}
    if lines.len()>=4&&high-low>rect.height()*0.04{
        for (points,major) in lines{
            p.line_segment(points,Stroke::new(1.,Color32::from_white_alpha(if major{140}else{65})));
        }
        return false;
    }
    let step=grid_step((center-camera.position).length());
    let right=camera.rotation.rotate(Vec3::new(1.,0.,0.));
    let up=camera.rotation.rotate(Vec3::new(0.,1.,0.));
    let count=(20.*(rect.width()/rect.height().max(1.)).max(1.)).ceil().min(200.) as i32;
    let span=count as f32*step;
    for i in -count..=count{
        let offset=i as f32*step;
        for (a,b) in [(center+right*offset-up*span,center+right*offset+up*span),
            (center+up*offset-right*span,center+up*offset+right*span)]{
            if let Some(points)=clipped_line(camera,rect,a,b){
                p.line_segment(points,Stroke::new(1.,Color32::from_white_alpha(if i==0{110}else{42})));
            }
        }
    }
    true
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
    #[test]fn orbit_direction_and_zoom_are_independent(){
        let (yaw,pitch)=orbit_angles(0.,0.,Vec2::new(50.,25.));
        assert!((yaw+0.4).abs()<1e-6);assert!((pitch+0.2).abs()<1e-6);
        use oe_core::math::Quat;
        let camera=|yaw,pitch|{
            let q=Quat::from_axis_angle(Vec3::new(0.,1.,0.),yaw).unwrap()
                .compose(Quat::from_axis_angle(Vec3::new(1.,0.,0.),pitch).unwrap());
            Camera::perspective(q.rotate(Vec3::new(0.,0.,4.)),q,0.9,1.6,0.01,100.).unwrap()
        };
        let rect=Rect::from_min_size(Pos2::ZERO,Vec2::new(800.,500.));
        let front=Vec3::new(0.,0.,1.);
        let before=project(camera(0.,0.),rect,front).unwrap();
        let after=project(camera(yaw,pitch),rect,front).unwrap();
        assert!(after.x>before.x&&after.y>before.y,"model must follow pointer");
        let (y,p)=orbit_angles(yaw,pitch,Vec2::new(-50.,-25.));
        assert!(y.abs()<1e-6&&p.abs()<1e-6);
        assert_eq!(zoom_distance(4.,2.),2.);
    }
    #[test]fn grid_follows_elevated_model_floor(){
        use oe_core::{assets::Bounds,math::{Transform,Quat}};
        let b=Bounds{min:Vec3::new(-1.,0.,-1.),max:Vec3::new(1.,2.,1.)};
        let t=Transform{translation:Vec3::new(0.,100.,0.),..Transform::default()};
        let floor=bounds_floor(b,t).unwrap();assert_eq!(floor,100.);
        let (center,d)=fit_bounds(b,t).unwrap();
        let q=Quat::from_axis_angle(Vec3::new(1.,0.,0.),-0.4).unwrap();
        let c=Camera::perspective(center+q.rotate(Vec3::new(0.,0.,d)),q,0.9,3.,0.001,1000.).unwrap();
        let rect=Rect::from_min_size(Pos2::ZERO,Vec2::new(1200.,400.));
        assert!(grid_segments(c,rect,center,0.).is_empty());
        assert!(grid_segments(c,rect,center,floor).len()>4);
    }
    #[test]fn native_preview_preserves_pixel_size_and_aspect(){
        assert_eq!(native_pixels(Vec2::new(1200.,400.),1.5),(1800,600));
        assert_eq!(preview_pixels(Vec2::new(1200.,400.),1.5,None),(1800,600));
        assert_eq!(preview_pixels(Vec2::new(1200.,400.),1.5,Some(crate::state::Profile::High)),(1080,360));
        assert_eq!(native_pixels(Vec2::new(400.,800.),2.),(800,1600));
    }
    #[test]fn viewport_keeps_room_for_inspector(){
        for h in [180.,300.,560.,1000.]{
            let normal=viewport_height(h,false);let large=viewport_height(h,true);
            assert!(normal>=24.&&normal<=h-70.);
            assert!(large>normal&&large<h);
        }
    }
    #[test]fn camera_fit_and_grid_cover_small_and_large_models(){
        use oe_core::{assets::Bounds,math::Transform};
        for size in [0.0001f32,0.01,1.,1000.]{
            let b=Bounds{min:Vec3::new(-size,-size,-size),max:Vec3::new(size,size,size)};
            let (center,d)=fit_bounds(b,Transform::default()).unwrap();
            assert_eq!(center,Vec3::ZERO);assert!(d>size);
            assert!(zoom_distance(d,2.)<d);
            assert!(grid_step(d*0.01)<grid_step(d));
        }
    }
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
