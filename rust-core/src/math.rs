//! Right-handed spatial math; matrices are column-major, column vectors.
use std::ops::{Add, Sub, Mul};

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Vec2 { pub x: f32, pub y: f32 }
impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self { Self { x, y } }
    pub fn dot(self, b: Self) -> f32 { self.x*b.x + self.y*b.y }
}
impl Add for Vec2 { type Output = Self; fn add(self,b:Self)->Self { Self::new(self.x+b.x,self.y+b.y) } }
impl Sub for Vec2 { type Output = Self; fn sub(self,b:Self)->Self { Self::new(self.x-b.x,self.y-b.y) } }
impl Mul<f32> for Vec2 { type Output = Self; fn mul(self,b:f32)->Self { Self::new(self.x*b,self.y*b) } }

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Vec3 { pub x: f32, pub y: f32, pub z: f32 }
impl Vec3 {
    pub const ZERO: Self = Self::new(0.0,0.0,0.0);
    pub const ONE: Self = Self::new(1.0,1.0,1.0);
    pub const fn new(x:f32,y:f32,z:f32)->Self { Self{x,y,z} }
    pub fn dot(self,b:Self)->f32 { self.x*b.x+self.y*b.y+self.z*b.z }
    pub fn cross(self,b:Self)->Self {
        Self::new(self.y*b.z-self.z*b.y,self.z*b.x-self.x*b.z,self.x*b.y-self.y*b.x)
    }
    pub fn length(self)->f32 { self.x.hypot(self.y).hypot(self.z) }
    pub fn normalized(self)->Option<Self> {
        let l=self.length();
        if !l.is_finite() || l<=0.0 { return None; }
        Some(Self::new(self.x/l,self.y/l,self.z/l))
    }
}
impl Add for Vec3 { type Output=Self; fn add(self,b:Self)->Self { Self::new(self.x+b.x,self.y+b.y,self.z+b.z) } }
impl Sub for Vec3 { type Output=Self; fn sub(self,b:Self)->Self { Self::new(self.x-b.x,self.y-b.y,self.z-b.z) } }
impl Mul<f32> for Vec3 { type Output=Self; fn mul(self,b:f32)->Self { Self::new(self.x*b,self.y*b,self.z*b) } }

/// Unit quaternion. Private fields preserve normalization invariant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat { x:f32,y:f32,z:f32,w:f32 }
impl Default for Quat { fn default()->Self { Self::IDENTITY } }
impl Quat {
    pub const IDENTITY:Self=Self{x:0.0,y:0.0,z:0.0,w:1.0};
    pub fn from_xyzw(x:f32,y:f32,z:f32,w:f32)->Option<Self> {
        let l=x.hypot(y).hypot(z).hypot(w);
        if !l.is_finite() || l<=0.0 {return None;}
        Some(Self{x:x/l,y:y/l,z:z/l,w:w/l})
    }
    pub fn from_axis_angle(axis:Vec3,radians:f32)->Option<Self> {
        let a=axis.normalized()?;
        if !radians.is_finite() {return None;}
        let (s,c)=(radians*0.5).sin_cos();
        Self::from_xyzw(a.x*s,a.y*s,a.z*s,c)
    }
    pub fn xyzw(self)->[f32;4] {[self.x,self.y,self.z,self.w]}
    pub fn rotate(self,v:Vec3)->Vec3 {
        let q=Vec3::new(self.x,self.y,self.z);
        let t=q.cross(v)*2.0;
        v+t*self.w+q.cross(t)
    }
    /// Apply b first, then self.
    pub fn compose(self,b:Self)->Self {
        let a=Vec3::new(self.x,self.y,self.z);
        let v=Vec3::new(b.x,b.y,b.z);
        let xyz=v*self.w+a*b.w+a.cross(v);
        Self::from_xyzw(xyz.x,xyz.y,xyz.z,self.w*b.w-a.dot(v))
            .expect("product of unit quaternions")
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4 { pub cols:[[f32;4];4] }
impl Mat4 {
    pub const IDENTITY:Self=Self{cols:[[1.,0.,0.,0.],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]]};
    pub fn transform(self,v:[f32;4])->[f32;4] {
        std::array::from_fn(|r| (0..4).map(|c| self.cols[c][r]*v[c]).sum())
    }
    pub fn transform_point(self,v:Vec3)->Option<Vec3> {
        let [x,y,z,w]=self.transform([v.x,v.y,v.z,1.0]);
        if !w.is_finite() || w==0.0 {return None;}
        let result=Vec3::new(x/w,y/w,z/w);
        if [result.x,result.y,result.z].iter().all(|v|v.is_finite()) {Some(result)} else {None}
    }
    /// Transform a normal with the inverse transpose of the linear part.
    /// Translation does not affect normals. Zero is the missing-normal sentinel.
    pub fn transform_normal(self,n:Vec3)->Vec3{
        let a=Vec3::new(self.cols[0][0],self.cols[0][1],self.cols[0][2]);
        let b=Vec3::new(self.cols[1][0],self.cols[1][1],self.cols[1][2]);
        let c=Vec3::new(self.cols[2][0],self.cols[2][1],self.cols[2][2]);
        let x=b.cross(c);let y=c.cross(a);let z=a.cross(b);
        let det=a.dot(x);
        if !det.is_finite()||det==0.{return Vec3::ZERO;}
        ((x*n.x+y*n.y+z*n.z)*det.signum()).normalized().unwrap_or(Vec3::ZERO)
    }
    /// Transform an authored tangent with the linear matrix, not the
    /// inverse transpose. Orthogonalize to the transformed normal;
    /// reflected transforms reverse tangent-frame handedness.
    /// Zero w marks absent or degenerate tangent data.
    pub fn transform_tangent(self,t:[f32;4],normal:Vec3)->[f32;4]{
        if t[3]==0.{return [0.;4];}
        let a=Vec3::new(self.cols[0][0],self.cols[0][1],self.cols[0][2]);
        let b=Vec3::new(self.cols[1][0],self.cols[1][1],self.cols[1][2]);
        let c=Vec3::new(self.cols[2][0],self.cols[2][1],self.cols[2][2]);
        let det=a.dot(b.cross(c));if !det.is_finite()||det==0.{return [0.;4];}
        let v=a*t[0]+b*t[1]+c*t[2];
        let Some(v)=(v-normal*normal.dot(v)).normalized()else{return [0.;4];};
        [v.x,v.y,v.z,t[3]*det.signum()]
    }
    /// Right-handed projection, depth range 0..1 (Vulkan/WebGPU convention).
    pub fn perspective(fov_y:f32,aspect:f32,near:f32,far:f32)->Option<Self> {
        if ![fov_y,aspect,near,far].iter().all(|v|v.is_finite()) ||
            fov_y<=0.0 || fov_y>=std::f32::consts::PI || aspect<=0.0 || near<=0.0 || far<=near {return None;}
        let f=1.0/(fov_y*0.5).tan();
        let a=far/(near-far);
        let m=Self{cols:[[f/aspect,0.,0.,0.],[0.,f,0.,0.],[0.,0.,a,-1.],[0.,0.,near*a,0.]]};
        if m.cols.iter().flatten().all(|v|v.is_finite()) {Some(m)} else {None}
    }
}
impl Mul for Mat4 {type Output=Self;fn mul(self,b:Self)->Self {Self{cols:b.cols.map(|c|self.transform(c))}}}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {pub translation:Vec3,pub rotation:Quat,pub scale:Vec3}
impl Default for Transform {
    fn default()->Self {Self{translation:Vec3::ZERO,rotation:Quat::IDENTITY,scale:Vec3::ONE}}
}
impl Transform {
    pub fn matrix(self)->Mat4 {
        let x=self.rotation.rotate(Vec3::new(self.scale.x,0.,0.));
        let y=self.rotation.rotate(Vec3::new(0.,self.scale.y,0.));
        let z=self.rotation.rotate(Vec3::new(0.,0.,self.scale.z));
        let t=self.translation;
        Mat4{cols:[[x.x,x.y,x.z,0.],[y.x,y.y,y.z,0.],[z.x,z.y,z.z,0.],[t.x,t.y,t.z,1.]]}
    }
    /// Matrix composition preserves shear from rotated nonuniform scales.
    pub fn world_matrix(self,parent:Mat4)->Mat4 {parent*self.matrix()}
}
