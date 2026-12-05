//! Bounded-name aggregate timing; no per-frame sample history.
use std::{collections::BTreeMap,time::{Duration,Instant}};

#[derive(Debug,Default,Clone,Copy)]
pub struct Stats {pub samples:u64,pub total:Duration,pub max:Duration,pub last:Duration}
pub struct Profiler {limit:usize,stats:BTreeMap<&'static str,Stats>,dropped:u64}
impl Profiler {
    pub fn new(max_names:usize)->Self {Self{limit:max_names,stats:BTreeMap::new(),dropped:0}}
    pub fn record(&mut self,name:&'static str,elapsed:Duration) {
        if !self.stats.contains_key(name) && self.stats.len()>=self.limit {
            self.dropped=self.dropped.saturating_add(1);return;
        }
        let s=self.stats.entry(name).or_default();
        s.samples=s.samples.saturating_add(1);
        s.total=s.total.saturating_add(elapsed);
        s.max=s.max.max(elapsed);
        s.last=elapsed;
    }
    pub fn measure<T>(&mut self,name:&'static str,f:impl FnOnce()->T)->T {
        let t=Instant::now();let result=f();self.record(name,t.elapsed());result
    }
    pub fn get(&self,name:&str)->Option<Stats> {self.stats.get(name).copied()}
    pub fn dropped(&self)->u64 {self.dropped}
    pub fn reset(&mut self) {self.stats.clear();self.dropped=0;}
}
