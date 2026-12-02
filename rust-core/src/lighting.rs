//! Minimal ambient + directional diffuse lighting, independent of graphics backend.
use crate::math::Vec3;

#[derive(Debug,Clone,Copy,PartialEq)]
pub struct DirectionalLight {
    toward_light:Vec3,
    ambient:f32,
}
impl DirectionalLight {
    /// Direction from the surface toward the light, in world coordinates.
    /// Ambient is the minimum brightness (0..=1).
    pub fn new(toward_light:Vec3,ambient:f32)->Option<Self>{
        if !ambient.is_finite()||!(0.0..=1.0).contains(&ambient){return None;}
        Some(Self{toward_light:toward_light.normalized()?,ambient})
    }
    pub fn toward_light(self)->Vec3{self.toward_light}
    pub fn ambient(self)->f32{self.ambient}
    /// Lambert diffuse plus ambient; zero/invalid normals are rejected.
    pub fn brightness(self,normal:Vec3)->Option<f32>{
        let n=normal.normalized()?;
        Some(self.ambient+(1.0-self.ambient)*n.dot(self.toward_light).clamp(0.0,1.0))
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn directional_reference(){
        let light=DirectionalLight::new(Vec3::new(0.,0.,5.),0.25).unwrap();
        assert_eq!(light.toward_light(),Vec3::new(0.,0.,1.));
        assert_eq!(light.brightness(Vec3::new(0.,0.,4.)),Some(1.));
        assert_eq!(light.brightness(Vec3::new(0.,0.,-1.)),Some(0.25));
        assert_eq!(light.brightness(Vec3::new(1.,0.,0.)),Some(0.25));
    }
    #[test]
    fn invalid_direction_and_ambient(){
        for v in [Vec3::ZERO,Vec3::new(f32::NAN,0.,1.),Vec3::new(f32::INFINITY,0.,1.)]{
            assert!(DirectionalLight::new(v,0.5).is_none());
        }
        for a in [-0.1,1.1,f32::NAN]{
            assert!(DirectionalLight::new(Vec3::ONE,a).is_none());
        }
        assert_eq!(DirectionalLight::new(Vec3::ONE,0.5).unwrap().brightness(Vec3::ZERO),None);
    }
}
