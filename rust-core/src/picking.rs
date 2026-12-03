//! Perspective screen rays and bounded analytic sphere and box picking.
use crate::{camera::Camera,math::{Vec2,Vec3}};

#[derive(Debug,Clone,Copy,PartialEq)]
pub struct Ray{origin:Vec3,direction:Vec3}
fn finite(v:Vec3)->bool{[v.x,v.y,v.z].iter().all(|x|x.is_finite())}
impl Ray{
    pub fn new(origin:Vec3,direction:Vec3)->Option<Self>{
        if !finite(origin){return None;}
        Some(Self{origin,direction:direction.normalized()?})
    }
    pub fn origin(self)->Vec3{self.origin}
    pub fn direction(self)->Vec3{self.direction}
    /// Pixel coordinates from the top-left; centered perspective only.
    /// Reject orthographic, off-axis or malformed projection matrices.
    pub fn from_screen(camera:Camera,position:Vec2,viewport:Vec2)->Option<Self>{
        if ![position.x,position.y,viewport.x,viewport.y].iter().all(|v|v.is_finite())
            ||viewport.x<=0.||viewport.y<=0.||position.x<0.||position.y<0.
            ||position.x>=viewport.x||position.y>=viewport.y{return None;}
        let m=camera.projection.cols;
        if !m.iter().flatten().all(|v|v.is_finite())||m[0][0]<=0.||m[1][1]<=0.
            ||m[0][1..]!=[0.,0.,0.]||m[1][0]!=0.||m[1][2..]!=[0.,0.]
            ||m[2][0]!=0.||m[2][1]!=0.||m[2][3]!=-1.
            ||m[3][0]!=0.||m[3][1]!=0.||m[3][3]!=0.{return None;}
        let x=(2.*(position.x/viewport.x)-1.)/m[0][0];
        let y=(1.-2.*(position.y/viewport.y))/m[1][1];
        let local=Vec3::new(x,y,-1.).normalized()?;
        Self::new(camera.position,camera.rotation.rotate(local))
    }
    /// Intersect a local AABB under a positive-scale TRS. Parameter t
    /// remains a world distance, including under nonuniform scale.
    pub fn box_trs(self,bounds:crate::assets::Bounds,t:crate::math::Transform,max_distance:f32)->Option<f32>{
        if !max_distance.is_finite()||max_distance<0.||!finite(t.translation)||!finite(t.scale)
            ||t.scale.x<=0.||t.scale.y<=0.||t.scale.z<=0.{return None;}
        let [x,y,z,w]=t.rotation.xyzw();
        let inv=crate::math::Quat::from_xyzw(-x,-y,-z,w)?;
        let origin=inv.rotate(self.origin-t.translation);
        let direction=inv.rotate(self.direction);
        let mut near=0f64;let mut far=f64::from(max_distance);
        for (o,d,s,lo,hi) in [(origin.x,direction.x,t.scale.x,bounds.min.x,bounds.max.x),
            (origin.y,direction.y,t.scale.y,bounds.min.y,bounds.max.y),
            (origin.z,direction.z,t.scale.z,bounds.min.z,bounds.max.z)]{
            if ![o,d,s,lo,hi].iter().all(|v|v.is_finite())||lo>hi{return None;}
            let o=f64::from(o)/f64::from(s);let d=f64::from(d)/f64::from(s);
            let lo=f64::from(lo);let hi=f64::from(hi);
            if d.abs()<1e-15{if o<lo||o>hi{return None;}continue;}
            let a=(lo-o)/d;let b=(hi-o)/d;
            near=near.max(a.min(b));far=far.min(a.max(b));
            if near>far{return None;}
        }
        Some(near as f32)
    }
    /// First nonnegative surface intersection, including rays starting inside.
    pub fn sphere(self,center:Vec3,radius:f32,max_distance:f32)->Option<f32>{
        if !finite(center)||!radius.is_finite()||radius<=0.
            ||!max_distance.is_finite()||max_distance<0.{return None;}
        let xyz=|v:Vec3|[f64::from(v.x),f64::from(v.y),f64::from(v.z)];
        let o=xyz(self.origin);let c=xyz(center);let d=xyz(self.direction);
        let oc:[f64;3]=std::array::from_fn(|i|o[i]-c[i]);
        let a:f64=d.iter().map(|x|x*x).sum();
        let b:f64=(0..3).map(|i|oc[i]*d[i]).sum();
        let q=oc.iter().map(|x|x*x).sum::<f64>()-f64::from(radius).powi(2);
        let disc=b*b-a*q;
        if disc<0.{return None;}
        let near=(-b-disc.sqrt())/a;
        let far=(-b+disc.sqrt())/a;
        let t=if near>=0.{near}else{far};
        (t>=0.&&t<=f64::from(max_distance)).then_some(t as f32)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::math::Quat;
    #[test]
    fn screen_center_and_y_direction(){
        let cam=Camera::perspective(Vec3::new(1.,2.,3.),Quat::IDENTITY,1.,2.,0.1,100.).unwrap();
        let size=Vec2::new(200.,100.);
        let ray=Ray::from_screen(cam,Vec2::new(100.,50.),size).unwrap();
        assert_eq!(ray.origin(),cam.position);
        assert_eq!(ray.direction(),Vec3::new(0.,0.,-1.));
        assert!(Ray::from_screen(cam,Vec2::new(100.,0.),size).unwrap().direction().y>0.);
        assert!(Ray::from_screen(cam,Vec2::new(200.,50.),size).is_none());
        let ortho=Camera::orthographic(Vec3::ZERO,Quat::IDENTITY,1.,1.,0.1,10.).unwrap();
        assert!(Ray::from_screen(ortho,Vec2::new(100.,50.),size).is_none());
    }
    #[test]
    fn box_trs_world_distance_and_flat_sprite(){
        use crate::{assets::Bounds,math::Transform};
        let ray=Ray::new(Vec3::ZERO,Vec3::new(0.,0.,-1.)).unwrap();
        let b=Bounds{min:Vec3::new(-0.5,-0.5,-0.5),max:Vec3::new(0.5,0.5,0.5)};
        let t=Transform{translation:Vec3::new(0.,0.,-5.),scale:Vec3::new(2.,1.,4.),..Transform::default()};
        assert_eq!(ray.box_trs(b,t,100.),Some(3.));
        assert!(ray.box_trs(b,t,2.).is_none());
        let t=Transform{translation:Vec3::new(10.,0.,-5.),..t};
        assert!(ray.box_trs(b,t,100.).is_none());
        let flat=Bounds{min:Vec3::new(-0.5,-0.5,0.),max:Vec3::new(0.5,0.5,0.)};
        let t=Transform{translation:Vec3::new(0.,0.,-5.),..Transform::default()};
        assert_eq!(ray.box_trs(flat,t,100.),Some(5.));
    }
    #[test]
    fn sphere_hit_miss_inside_range(){
        let ray=Ray::new(Vec3::ZERO,Vec3::new(0.,0.,-5.)).unwrap();
        assert_eq!(ray.sphere(Vec3::new(0.,0.,-3.),1.,10.),Some(2.));
        assert_eq!(ray.sphere(Vec3::ZERO,1.,10.),Some(1.));
        assert_eq!(ray.sphere(Vec3::new(1.,0.,-3.),1.,10.),Some(3.));
        assert_eq!(ray.sphere(Vec3::new(0.,0.,3.),1.,10.),None);
        assert_eq!(ray.sphere(Vec3::new(0.,0.,-3.),1.,1.),None);
        assert_eq!(ray.sphere(Vec3::new(2.,0.,-3.),1.,10.),None);
        assert!(Ray::new(Vec3::ZERO,Vec3::ZERO).is_none());
    }
}
