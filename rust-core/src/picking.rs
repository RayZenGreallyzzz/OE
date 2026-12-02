//! Perspective screen rays and bounded analytic sphere picking.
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
