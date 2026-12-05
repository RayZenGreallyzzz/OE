//! Bounded, platform-neutral pointer gestures for interactive 3D previews.
//! Physical coordinates normalized by the shorter viewport dimension.
use crate::math::{Vec2,Vec3,Quat};
use std::time::Duration;

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum PointerPhase {Start,Move,End,Cancel}
#[derive(Debug,Clone,Copy)]
struct Contact{id:u64,pos:Vec2}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum InputError {InvalidPosition,Capacity,UnknownPointer,DuplicatePointer}
/// Two active pointers, fixed storage; a third is rejected.
pub struct OrbitInput {
    contacts:[Option<Contact>;2],
    rotation:Quat,
    distance:f32,
}
impl Default for OrbitInput{
    fn default()->Self{Self{contacts:[None;2],rotation:Quat::IDENTITY,distance:3.0}}
}
impl OrbitInput{
    pub fn rotation(&self)->Quat{self.rotation}
    pub fn distance(&self)->f32{self.distance}
    pub fn active_count(&self)->usize{self.contacts.iter().flatten().count()}
    /// Clear gestures on focus loss, surface resize, or suspension without
    /// changing the view. Unknown subsequent move/end events are rejected.
    pub fn cancel_all(&mut self){self.contacts=[None;2];}
    pub fn reset(&mut self){*self=Self::default();}
    /// Idle animation stops while either finger is held down. Clamp large
    /// frame gaps so pause/resume never causes a large angular jump.
    pub fn advance(&mut self,dt:Duration){
        if self.active_count()==0{
            let angle=dt.as_secs_f32().min(0.1);
            self.rotation=Quat::from_axis_angle(Vec3::new(0.4,1.,0.),angle)
                .expect("finite angle").compose(self.rotation);
        }
    }
    pub fn pointer(&mut self,id:u64,phase:PointerPhase,position:Vec2,viewport:Vec2)
        ->Result<(),InputError>{
        let slot=self.contacts.iter().position(|c|c.is_some_and(|p|p.id==id));
        if matches!(phase,PointerPhase::End|PointerPhase::Cancel){
            let i=slot.ok_or(InputError::UnknownPointer)?;
            self.contacts[i]=None;
            return Ok(());
        }
        if ![position.x,position.y,viewport.x,viewport.y].iter().all(|x|x.is_finite())
            ||viewport.x<=0.||viewport.y<=0.{
            return Err(InputError::InvalidPosition);
        }
        let unit=viewport.x.min(viewport.y);
        let pos=Vec2::new(position.x/unit,position.y/unit);
        // Bound pathological coordinates, including tiny viewport divisions.
        if ![pos.x,pos.y].iter().all(|x|x.is_finite()&&x.abs()<=16.){
            return Err(InputError::InvalidPosition);
        }
        if phase==PointerPhase::Start{
            if slot.is_some(){return Err(InputError::DuplicatePointer);}
            let i=self.contacts.iter().position(Option::is_none).ok_or(InputError::Capacity)?;
            self.contacts[i]=Some(Contact{id,pos});
            return Ok(());
        }
        let i=slot.ok_or(InputError::UnknownPointer)?;
        let old=self.contacts[i].expect("active pointer").pos;
        if let Some(other)=self.contacts[1-i]{
            let a=(old.x-other.pos.x).hypot(old.y-other.pos.y);
            let b=(pos.x-other.pos.x).hypot(pos.y-other.pos.y);
            // Avoid jumps for coincident contacts. Clamp distance, not scale.
            if a>=0.005&&b>=0.005{self.distance=(self.distance*a/b).clamp(1.6,10.);}
        }else{
            let d=pos-old;
            let yaw=Quat::from_axis_angle(Vec3::new(0.,1.,0.),d.x*3.0).unwrap();
            let pitch=Quat::from_axis_angle(Vec3::new(1.,0.,0.),d.y*3.0).unwrap();
            self.rotation=yaw.compose(pitch).compose(self.rotation);
        }
        self.contacts[i]=Some(Contact{id,pos});
        Ok(())
    }
}

/// Single-contact short tap recognizer. Caller cancels when another pointer
/// starts, focus changes or viewport resizes. Coordinates are physical pixels.
#[derive(Default)]
pub struct TapTracker{
    candidate:Option<(u64,Vec2,f32,Duration)>,
}
impl TapTracker{
    pub fn cancel(&mut self){self.candidate=None;}
    pub fn start(&mut self,id:u64,p:Vec2,viewport:Vec2,at:Duration){
        self.cancel();
        if [p.x,p.y,viewport.x,viewport.y].iter().all(|x|x.is_finite())
            &&viewport.x>0.&&viewport.y>0.&&p.x>=0.&&p.y>=0.
            &&p.x<viewport.x&&p.y<viewport.y{
            self.candidate=Some((id,p,viewport.x.min(viewport.y)*0.015,at));
        }
    }
    pub fn moved(&mut self,id:u64,p:Vec2){
        if let Some((active,start,tolerance,_))=self.candidate{
            if active==id{
                let distance=(p.x-start.x).hypot(p.y-start.y);
                if !distance.is_finite()||distance>tolerance{self.cancel();}
            }
        }
    }
    pub fn finish(&mut self,id:u64,p:Vec2,at:Duration)->Option<Vec2>{
        self.moved(id,p);
        let (active,_,_,started)=self.candidate?;
        if active!=id{return None;}
        self.cancel();
        let elapsed=at.checked_sub(started)?;
        (elapsed<=Duration::from_millis(300)).then_some(p)
    }
}

/// Constant-memory rolling telemetry of successful presentation submissions.
/// Not display refresh rate, GPU timestamps or latency to actual scanout.
#[derive(Debug,Clone,Copy,PartialEq)]
pub struct FrameReport{
    pub presented:u64,pub fps:f64,pub mean_work_ms:f64,pub max_work_ms:f64,
}
#[derive(Default)]
pub struct FrameMeter{
    count:u64,work:Duration,max:Duration,elapsed:Duration,
}
impl FrameMeter{
    pub fn reset(&mut self){*self=Self::default();}
    /// Advance active wall time even when a presentation is skipped.
    /// Report once at least one second has elapsed; reset interval after report.
    pub fn sample(&mut self,elapsed:Duration,presented_work:Option<Duration>)->Option<FrameReport>{
        self.elapsed=self.elapsed.saturating_add(elapsed);
        if let Some(work)=presented_work{
            self.count=self.count.saturating_add(1);
            self.work=self.work.saturating_add(work);
            self.max=self.max.max(work);
        }
        if self.elapsed<Duration::from_secs(1){return None;}
        let report=FrameReport{presented:self.count,fps:self.count as f64/self.elapsed.as_secs_f64(),
            mean_work_ms:if self.count==0{0.}else{self.work.as_secs_f64()*1000./self.count as f64},
            max_work_ms:self.max.as_secs_f64()*1000.};
        self.reset();Some(report)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    const VIEW:Vec2=Vec2::new(100.,200.);
    fn p(x:f32,y:f32)->Vec2{Vec2::new(x,y)}
    #[test]
    fn drag_and_idle_rotation(){
        let mut c=OrbitInput::default();
        c.pointer(1,PointerPhase::Start,p(20.,30.),VIEW).unwrap();
        let initial=c.rotation();c.advance(Duration::from_secs(1));assert_eq!(c.rotation(),initial);
        c.pointer(1,PointerPhase::Move,p(40.,30.),VIEW).unwrap();
        assert_ne!(c.rotation(),initial);
        c.pointer(1,PointerPhase::End,p(40.,30.),VIEW).unwrap();
        let r=c.rotation();c.advance(Duration::from_millis(16));assert_ne!(c.rotation(),r);
    }
    #[test]
    fn pinch_clamps_and_transition_has_no_jump(){
        let mut c=OrbitInput::default();
        c.pointer(1,PointerPhase::Start,p(30.,30.),VIEW).unwrap();
        c.pointer(2,PointerPhase::Start,p(60.,30.),VIEW).unwrap();
        let r=c.rotation();
        c.pointer(2,PointerPhase::Move,p(90.,30.),VIEW).unwrap();
        assert_eq!(c.distance(),1.6);assert_eq!(c.rotation(),r);
        c.pointer(2,PointerPhase::Move,p(31.,30.),VIEW).unwrap();
        assert_eq!(c.distance(),10.);
        c.pointer(2,PointerPhase::End,p(31.,30.),VIEW).unwrap();
        c.pointer(1,PointerPhase::Move,p(30.,30.),VIEW).unwrap();
        assert_eq!(c.rotation(),r);
    }
    #[test]
    fn bounded_contacts_and_invalid_samples(){
        let mut c=OrbitInput::default();
        assert_eq!(c.pointer(1,PointerPhase::Move,p(0.,0.),VIEW),Err(InputError::UnknownPointer));
        c.pointer(1,PointerPhase::Start,p(1.,1.),VIEW).unwrap();
        assert_eq!(c.pointer(1,PointerPhase::Start,p(1.,1.),VIEW),Err(InputError::DuplicatePointer));
        c.pointer(2,PointerPhase::Start,p(2.,2.),VIEW).unwrap();
        assert_eq!(c.pointer(3,PointerPhase::Start,p(3.,3.),VIEW),Err(InputError::Capacity));
        let before=c.distance();
        assert_eq!(c.pointer(2,PointerPhase::Move,p(f32::NAN,0.),VIEW),Err(InputError::InvalidPosition));
        assert_eq!(before,c.distance());
        c.cancel_all();assert_eq!(c.active_count(),0);
        assert_eq!(c.pointer(2,PointerPhase::End,p(0.,0.),VIEW),Err(InputError::UnknownPointer));
    }
    #[test]
    fn idle_gap_clamped(){
        let mut a=OrbitInput::default();let mut b=OrbitInput::default();
        a.advance(Duration::from_secs(30));b.advance(Duration::from_millis(100));
        assert_eq!(a.rotation(),b.rotation());
    }
    #[test]
    fn tap_not_drag_or_hold(){
        let mut t=TapTracker::default();
        let at=Duration::from_millis(10);
        let end=Duration::from_millis(150);
        t.start(1,p(20.,30.),VIEW,at);
        assert_eq!(t.finish(1,p(21.,30.),end),Some(p(21.,30.)));
        assert_eq!(t.finish(1,p(21.,30.),end),None);
        t.start(1,p(20.,30.),VIEW,at);
        t.moved(1,p(40.,30.));
        assert_eq!(t.finish(1,p(20.,30.),end),None);
        t.start(1,p(20.,30.),VIEW,at);
        assert_eq!(t.finish(1,p(20.,30.),Duration::from_secs(1)),None);
        t.start(1,p(20.,30.),VIEW,at);t.cancel();
        assert_eq!(t.finish(1,p(20.,30.),end),None);
        t.start(1,p(20.,30.),VIEW,at);
        assert_eq!(t.finish(2,p(20.,30.),end),None);
        assert_eq!(t.finish(1,p(20.,30.),end),Some(p(20.,30.)));
    }
    #[test]
    fn meter_counts_only_successes(){
        let mut m=FrameMeter::default();
        for _ in 0..9{assert!(m.sample(Duration::from_millis(100),Some(Duration::from_millis(5))).is_none());}
        let r=m.sample(Duration::from_millis(100),None).unwrap();
        assert_eq!(r.presented,9);assert_eq!(r.fps,9.);assert!((r.mean_work_ms-5.).abs()<1e-6);
        let r=m.sample(Duration::from_secs(1),None).unwrap();assert_eq!(r.fps,0.);
    }
}
