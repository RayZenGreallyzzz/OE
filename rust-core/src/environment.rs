//! Linear equirectangular HDR radiance and derived image-based lighting.
//! Original pixels are retained at source resolution. Derived convolution
//! resolution and sample count are explicit caller choices.
use crate::{budget::{Budget,Reservation},math::Vec3};
use std::f32::consts::{PI,TAU};
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum EnvironmentError{Invalid,Budget,Allocation,Overflow}
pub struct Radiance{width:u32,height:u32,pixels:Vec<[f32;4]>,_memory:Reservation}
impl Radiance{
    pub fn generate(width:u32,height:u32,budget:&Budget,mut f:impl FnMut(u32,u32)->[f32;4])->Result<Self,EnvironmentError>{
        if width==0||height==0{return Err(EnvironmentError::Invalid);}
        let n=(width as usize).checked_mul(height as usize).ok_or(EnvironmentError::Overflow)?;
        let memory=budget.reserve(n.checked_mul(16).ok_or(EnvironmentError::Overflow)?).map_err(|_|EnvironmentError::Budget)?;
        let mut pixels=Vec::new();pixels.try_reserve_exact(n).map_err(|_|EnvironmentError::Allocation)?;
        for y in 0..height{for x in 0..width{
            let p=f(x,y);if p.iter().any(|x|!x.is_finite()||*x<0.){return Err(EnvironmentError::Invalid);}
            pixels.push(p);
        }}
        Ok(Self{width,height,pixels,_memory:memory})
    }
    pub fn width(&self)->u32{self.width}
    pub fn height(&self)->u32{self.height}
    pub fn pixels(&self)->&[[f32;4]]{&self.pixels}
    pub fn direction(x:u32,y:u32,w:u32,h:u32)->Vec3{
        let phi=((x as f32+0.5)/w as f32-0.5)*TAU;
        let theta=(y as f32+0.5)/h as f32*PI;
        Vec3::new(theta.sin()*phi.cos(),theta.cos(),theta.sin()*phi.sin())
    }
    pub fn sample(&self,d:Vec3)->[f32;4]{
        let d=d.normalized().unwrap_or(Vec3::new(1.,0.,0.));
        let u=(d.z.atan2(d.x)/TAU+0.5).rem_euclid(1.);
        let v=d.y.clamp(-1.,1.).acos()/PI;
        let x=u*self.width as f32-0.5;let y=v*self.height as f32-0.5;
        let a=x.floor() as i64;let b=y.floor() as i64;
        let at=|x:i64,y:i64|self.pixels[y.clamp(0,self.height as i64-1) as usize*self.width as usize+x.rem_euclid(self.width as i64) as usize];
        let p=at(a,b);let q=at(a+1,b);let r=at(a,b+1);let s=at(a+1,b+1);
        let u=x-x.floor();let v=y-y.floor();
        std::array::from_fn(|i|(p[i]*(1.-u)+q[i]*u)*(1.-v)+(r[i]*(1.-u)+s[i]*u)*v)
    }
}
pub struct IblMaps{pub specular:Vec<Radiance>,pub diffuse:Radiance}
impl IblMaps{
    /// Cosine-weighted diffuse irradiance / pi and GGX importance-sampled
    /// reflection levels. Split-sum BRDF integration is done in the shader.
    pub fn bake(source:&Radiance,width:u32,height:u32,samples:u32,budget:&Budget)->Result<Self,EnvironmentError>{
        if width==0||height==0||samples==0{return Err(EnvironmentError::Invalid);}
        let levels=u32::BITS-width.max(height).leading_zeros();
        let mut specular=Vec::new();specular.try_reserve_exact(levels as usize).map_err(|_|EnvironmentError::Allocation)?;
        for level in 0..levels{
            let w=(width>>level).max(1);let h=(height>>level).max(1);
            let rough=level as f32/(levels-1).max(1) as f32;
            specular.push(Radiance::generate(w,h,budget,|x,y|{
                let n=Radiance::direction(x,y,w,h);
                if level==0{return source.sample(n);}
                convolve(source,n,rough,samples,false)
            })?);
        }
        let w=(width/4).max(1);let h=(height/4).max(1);
        let diffuse=Radiance::generate(w,h,budget,|x,y|convolve(source,Radiance::direction(x,y,w,h),1.,samples,true))?;
        Ok(Self{specular,diffuse})
    }
}
fn convolve(source:&Radiance,n:Vec3,rough:f32,samples:u32,diffuse:bool)->[f32;4]{
    let axis=if n.y.abs()>0.99{Vec3::new(1.,0.,0.)}else{Vec3::new(0.,1.,0.)};
    let t=axis.cross(n).normalized().unwrap();let b=n.cross(t);
    let mut sum=[0.0f64;3];let mut weight=0.0f64;
    for i in 0..samples{
        let u=(i as f32+0.5)/samples as f32;
        let v=(i.reverse_bits() as f64/4294967296.0) as f32;
        let phi=TAU*v;
        let a=rough*rough;
        let z=if diffuse{(1.-u).sqrt()}else{((1.-u)/(1.+(a*a-1.)*u)).sqrt()};
        let r=(1.-z*z).max(0.).sqrt();
        let h=t*(r*phi.cos())+b*(r*phi.sin())+n*z;
        let l=if diffuse{h}else{h*(2.*n.dot(h))-n};
        let w=if diffuse{1.}else{n.dot(l).max(0.)};
        if w>0.{let p=source.sample(l);for j in 0..3{sum[j]+=f64::from(p[j])*f64::from(w);}weight+=f64::from(w);}
    }
    if weight==0.{return source.sample(n);}
    [(sum[0]/weight) as f32,(sum[1]/weight) as f32,(sum[2]/weight) as f32,1.]
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn constant_hdr_energy_and_budget(){
        let b=Budget::new(65536);
        let source=Radiance::generate(16,8,&b,|_,_|[4.,2.,0.5,1.]).unwrap();
        let maps=IblMaps::bake(&source,16,8,32,&b).unwrap();
        for map in maps.specular.iter().chain(std::iter::once(&maps.diffuse)){
            assert!(map.pixels().iter().all(|p|(p[0]-4.).abs()<1e-5&&(p[1]-2.).abs()<1e-5));
        }
        drop(maps);drop(source);assert_eq!(b.used(),0);
    }
}
