//! Bounded scalar reverse-mode autodiff tape. Separate from tensor kernels.
use std::sync::atomic::{AtomicU64,Ordering};
static NEXT:AtomicU64=AtomicU64::new(1);
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct Var{tape:u64,index:usize}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum GradError{Capacity,Foreign,NonFinite,NoBackward}
struct Node{value:f32,grad:f32,edges:[Option<(usize,f32)>;2]}
pub struct Tape{id:u64,nodes:Vec<Node>,limit:usize,ready:bool}
impl Tape{
    pub fn new(limit:usize)->Self{
        let id=NEXT.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|n|n.checked_add(1)).expect("tape id exhausted");
        Self{id,nodes:Vec::new(),limit,ready:false}
    }
    fn node(&self,v:Var)->Result<&Node,GradError>{
        if v.tape!=self.id{return Err(GradError::Foreign);}
        self.nodes.get(v.index).ok_or(GradError::Foreign)
    }
    fn push(&mut self,value:f32,edges:[Option<(usize,f32)>;2])->Result<Var,GradError>{
        if !value.is_finite()||edges.iter().flatten().any(|(_,d)|!d.is_finite()){return Err(GradError::NonFinite);}
        if self.nodes.len()>=self.limit{return Err(GradError::Capacity);}
        self.nodes.try_reserve(1).map_err(|_|GradError::Capacity)?;
        let index=self.nodes.len();
        self.nodes.push(Node{value,grad:0.,edges});self.ready=false;
        Ok(Var{tape:self.id,index})
    }
    pub fn variable(&mut self,v:f32)->Result<Var,GradError>{self.push(v,[None,None])}
    pub fn value(&self,v:Var)->Result<f32,GradError>{Ok(self.node(v)?.value)}
    pub fn add(&mut self,a:Var,b:Var)->Result<Var,GradError>{
        self.push(self.value(a)?+self.value(b)?,[Some((a.index,1.)),Some((b.index,1.))])
    }
    pub fn mul(&mut self,a:Var,b:Var)->Result<Var,GradError>{
        let (x,y)=(self.value(a)?,self.value(b)?);
        self.push(x*y,[Some((a.index,y)),Some((b.index,x))])
    }
    pub fn tanh(&mut self,a:Var)->Result<Var,GradError>{
        let v=self.value(a)?.tanh();self.push(v,[Some((a.index,1.-v*v)),None])
    }
    pub fn backward(&mut self,output:Var)->Result<(),GradError>{
        self.node(output)?;self.ready=false;
        for n in &mut self.nodes{n.grad=0.;}
        self.nodes[output.index].grad=1.;
        for i in (0..=output.index).rev(){
            let (g,edges)=(self.nodes[i].grad,self.nodes[i].edges);
            for (parent,local) in edges.into_iter().flatten(){
                let v=self.nodes[parent].grad+g*local;
                if !v.is_finite(){return Err(GradError::NonFinite);}
                self.nodes[parent].grad=v;
            }
        }
        self.ready=true;Ok(())
    }
    pub fn gradient(&self,v:Var)->Result<f32,GradError>{
        let n=self.node(v)?;
        if !self.ready{return Err(GradError::NoBackward);}
        Ok(n.grad)
    }
}
