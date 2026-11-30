//! Right-handed camera, looking down local -Z. Clip depth 0..1.
use crate::math::{Mat4,Quat,Vec3};
#[derive(Debug,Clone,Copy)]
pub struct Camera {pub position:Vec3,pub rotation:Quat,pub projection:Mat4}
impl Camera {
    pub fn perspective(position:Vec3,rotation:Quat,fov:f32,aspect:f32,near:f32,far:f32)->Option<Self>{
        Some(Self{position,rotation,projection:Mat4::perspective(fov,aspect,near,far)?})
    }
    pub fn orthographic(position:Vec3,rotation:Quat,width:f32,height:f32,near:f32,far:f32)->Option<Self>{
        if ![width,height,near,far].iter().all(|v|v.is_finite()) ||
           width<=0. || height<=0. || near<0. || far<=near{return None;}
        let d=1./(near-far);
        let projection=Mat4{cols:[[2./width,0.,0.,0.],[0.,2./height,0.,0.],[0.,0.,d,0.],[0.,0.,near*d,1.]]};
        if !projection.cols.iter().flatten().all(|x|x.is_finite()){return None;}
        Some(Self{position,rotation,projection})
    }
    pub fn view(self)->Mat4{
        let [x,y,z,w]=self.rotation.xyzw();
        let inverse=Quat::from_xyzw(-x,-y,-z,w).expect("unit quaternion");
        crate::math::Transform{translation:inverse.rotate(self.position*-1.),
            rotation:inverse,scale:Vec3::ONE}.matrix()
    }
    pub fn view_projection(self)->Mat4{self.projection*self.view()}
}
