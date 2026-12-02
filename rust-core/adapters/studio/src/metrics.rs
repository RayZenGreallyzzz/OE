//! Bounded measured history of successful CPU preview updates.
use std::time::Duration;
pub const CAPACITY:usize=64;
#[derive(Debug,Clone,Copy,Default)]
pub struct Summary{pub count:usize,pub mean_ms:f32,pub max_ms:f32,pub updates:u64}
pub struct PreviewMetrics{samples:[f32;CAPACITY],next:usize,len:usize,updates:u64}
impl Default for PreviewMetrics{
    fn default()->Self{Self{samples:[0.;CAPACITY],next:0,len:0,updates:0}}
}
impl PreviewMetrics{
    pub fn record(&mut self,duration:Duration){
        self.samples[self.next]=duration.as_secs_f32()*1000.;
        self.next=(self.next+1)%CAPACITY;
        self.len=(self.len+1).min(CAPACITY);
        self.updates=self.updates.saturating_add(1);
    }
    pub fn ordered(&self)->impl Iterator<Item=f32>+'_{
        let start=(self.next+CAPACITY-self.len)%CAPACITY;
        (0..self.len).map(move|i|self.samples[(start+i)%CAPACITY])
    }
    pub fn summary(&self)->Summary{
        let mut sum=0.;let mut max_ms=0_f32;
        for v in self.ordered(){sum+=v;max_ms=max_ms.max(v);}
        Summary{count:self.len,mean_ms:if self.len==0{0.}else{sum/self.len as f32},max_ms,updates:self.updates}
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn bounded_history_preserves_recent_order(){
        let mut m=PreviewMetrics::default();
        assert_eq!(m.summary().count,0);
        for n in 1..=70{m.record(Duration::from_millis(n));}
        assert_eq!(m.summary().count,64);
        assert_eq!(m.summary().updates,70);
        assert_eq!(m.ordered().next(),Some(7.));
        assert_eq!(m.ordered().last(),Some(70.));
        assert!((m.summary().mean_ms-38.5).abs()<0.001);
        assert!((m.summary().max_ms-70.).abs()<0.001);
    }
}
