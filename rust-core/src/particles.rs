//! Bounded deterministic CPU particle simulation; independent of renderer and ECS.
//! A host advances a pool once per tick, then calls any number of emitters.
use crate::{math::Vec3,budget::{Budget,Reservation}};
use std::mem::size_of;
pub const MAX_PARTICLES:usize=65_536;
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum ParticleError{Invalid,Capacity,Budget,Allocation}
#[derive(Debug,Clone,Copy,PartialEq)]
pub struct Effect{
    pub origin:Vec3,pub velocity:Vec3,pub spread:f32,pub acceleration:Vec3,
    pub rate:f32,pub lifetime:f32,pub start_size:f32,pub end_size:f32,
    pub start_color:[u8;4],pub end_color:[u8;4],
}
impl Effect{
    pub fn valid(self)->bool{
        [self.origin,self.velocity,self.acceleration].iter().all(|v|[v.x,v.y,v.z].iter().all(|x|x.is_finite()&&x.abs()<=10000.))
            &&(0.0..=1000.).contains(&self.spread)&&(0.0..=10000.).contains(&self.rate)
            &&(0.05..=30.).contains(&self.lifetime)&&(0.001..=100.).contains(&self.start_size)
            &&(0.001..=100.).contains(&self.end_size)
    }
}
#[derive(Debug,Clone,Copy,PartialEq)]
pub struct Particle{
    pub position:Vec3,pub velocity:Vec3,pub age:f32,pub lifetime:f32,
    acceleration:Vec3,start_size:f32,end_size:f32,start_color:[u8;4],end_color:[u8;4],
}
impl Particle{
    pub fn progress(self)->f32{(self.age/self.lifetime).clamp(0.,1.)}
    pub fn size(self)->f32{self.start_size+(self.end_size-self.start_size)*self.progress()}
    pub fn color(self)->[u8;4]{let t=self.progress();std::array::from_fn(|i|{
        (f32::from(self.start_color[i])*(1.-t)+f32::from(self.end_color[i])*t).round() as u8
    })}
}
pub struct ParticlePool{
    particles:Vec<Particle>,capacity:usize,limit:usize,dropped:u64,_memory:Reservation,
}
fn valid_dt(dt:f32)->bool{(0.0..=0.1).contains(&dt)}
impl ParticlePool{
    pub fn new(budget:&Budget,capacity:usize)->Result<Self,ParticleError>{
        if capacity==0||capacity>MAX_PARTICLES{return Err(ParticleError::Capacity);}
        let bytes=capacity.checked_mul(size_of::<Particle>()).ok_or(ParticleError::Capacity)?;
        let memory=budget.reserve(bytes).map_err(|_|ParticleError::Budget)?;
        let mut particles=Vec::new();particles.try_reserve_exact(capacity).map_err(|_|ParticleError::Allocation)?;
        Ok(Self{particles,capacity,limit:capacity,dropped:0,_memory:memory})
    }
    pub fn particles(&self)->&[Particle]{&self.particles}
    pub fn limit(&self)->usize{self.limit}
    pub fn dropped(&self)->u64{self.dropped}
    pub fn clear(&mut self){self.particles.clear();self.dropped=0;}
    pub fn set_limit(&mut self,limit:usize){
        self.limit=limit.min(self.capacity);
        self.dropped=self.dropped.saturating_add(self.particles.len().saturating_sub(self.limit) as u64);
        self.particles.truncate(self.limit);
    }
    /// Analytic constant acceleration for a bounded time step. Invalid
    /// input leaves state unchanged. Dead particles are reclaimed in place.
    pub fn advance(&mut self,dt:f32)->Result<(),ParticleError>{
        if !valid_dt(dt){return Err(ParticleError::Invalid);}
        self.particles.retain_mut(|p|{
            p.age+=dt;
            if p.age>=p.lifetime{return false;}
            p.position=p.position+p.velocity*dt+p.acceleration*(0.5*dt*dt);
            p.velocity=p.velocity+p.acceleration*dt;true
        });
        Ok(())
    }
}
#[derive(Debug,Clone)]
pub struct Emitter{state:u64,carry:f64}
impl Emitter{
    pub fn new(seed:u64)->Self{Self{state:seed.max(1),carry:0.}}
    fn random(&mut self)->f32{
        let mut x=self.state;x^=x<<13;x^=x>>7;x^=x<<17;self.state=x;
        ((x>>40) as f32/16_777_215.)*2.-1.
    }
    /// Fractional emission carry is per emitter. No deferred backlog on
    /// saturation; excess particles are counted and discarded.
    pub fn emit(&mut self,pool:&mut ParticlePool,effect:Effect,dt:f32)->Result<usize,ParticleError>{
        if !effect.valid()||!valid_dt(dt){return Err(ParticleError::Invalid);}
        let n=self.carry+f64::from(effect.rate)*f64::from(dt);
        let count=n.floor() as usize;self.carry=n-count as f64;
        self.burst(pool,effect,count)
    }
    pub fn burst(&mut self,pool:&mut ParticlePool,effect:Effect,count:usize)->Result<usize,ParticleError>{
        if !effect.valid(){return Err(ParticleError::Invalid);}
        let accepted=count.min(pool.limit.saturating_sub(pool.particles.len()));
        pool.dropped=pool.dropped.saturating_add(count.saturating_sub(accepted) as u64);
        for _ in 0..accepted{
            let jitter=Vec3::new(self.random(),self.random(),self.random())*effect.spread;
            pool.particles.push(Particle{position:effect.origin,velocity:effect.velocity+jitter,
                age:0.,lifetime:effect.lifetime,acceleration:effect.acceleration,
                start_size:effect.start_size,end_size:effect.end_size,start_color:effect.start_color,end_color:effect.end_color});
        }
        Ok(accepted)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn effect()->Effect{Effect{origin:Vec3::ZERO,velocity:Vec3::new(2.,0.,0.),spread:0.,
        acceleration:Vec3::new(0.,-2.,0.),rate:20.,lifetime:1.,start_size:1.,end_size:2.,
        start_color:[255,0,0,255],end_color:[0,0,255,0]}}
    #[test]fn bounded_lifecycle_and_interpolation(){
        let budget=Budget::new(4096);
        let mut pool=ParticlePool::new(&budget,4).unwrap();let mut e=Emitter::new(42);
        assert_eq!(e.burst(&mut pool,effect(),usize::MAX).unwrap(),4);
        assert_eq!(pool.dropped(),(usize::MAX-4) as u64);
        for _ in 0..5{pool.advance(0.1).unwrap();}
        let p=pool.particles()[0];assert!((p.position.x-1.).abs()<1e-5);
        assert!((p.position.y+0.25).abs()<1e-5);assert!((p.size()-1.5).abs()<1e-5);
        assert_eq!(p.color(),[128,0,128,128]);
        let prior=p;assert!(pool.advance(f32::NAN).is_err());assert_eq!(pool.particles()[0],prior);
        pool.set_limit(2);assert_eq!(pool.particles().len(),2);
        for _ in 0..6{pool.advance(0.1).unwrap();}assert!(pool.particles().is_empty());
        drop(pool);assert_eq!(budget.used(),0);
    }
    #[test]fn seeded_multiple_emitters_and_capacity(){
        let budget=Budget::new(4096);
        let mut a=ParticlePool::new(&budget,10).unwrap();let mut b=ParticlePool::new(&budget,10).unwrap();
        let mut x=Emitter::new(8);let mut y=Emitter::new(8);let mut fx=effect();fx.spread=1.;
        for _ in 0..4{a.advance(0.025).unwrap();b.advance(0.025).unwrap();x.emit(&mut a,fx,0.025).unwrap();y.emit(&mut b,fx,0.025).unwrap();}
        assert_eq!(a.particles(),b.particles());assert_eq!(a.particles().len(),2);
        let mut other=Emitter::new(9);assert_eq!(other.burst(&mut a,fx,20).unwrap(),8);
        fx.lifetime=f32::INFINITY;assert!(x.emit(&mut a,fx,0.1).is_err());
        assert_eq!(a.particles().len(),10);
        assert!(ParticlePool::new(&Budget::new(1),10).is_err());
    }
}
