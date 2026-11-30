//! Small binary classifier: dense/tanh/dense/logit, analytic backprop and SGD.
//! Intended for small experiments, not LLM training.
use crate::{budget::Budget,buffer::{BufferError,FloatBuffer}};
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum NeuralError{Shape,NonFinite,LearningRate,Buffer(BufferError)}
impl From<BufferError> for NeuralError{fn from(e:BufferError)->Self{Self::Buffer(e)}}
pub struct BinaryNet{inputs:usize,hidden:usize,params:FloatBuffer,scratch:FloatBuffer}
fn sigmoid(x:f32)->f32{if x>=0.{1./(1.+(-x).exp())}else{let e=x.exp();e/(1.+e)}}
fn bce(logit:f32,target:f32)->f32{logit.max(0.)-logit*target+(-logit.abs()).exp().ln_1p()}
impl BinaryNet{
    /// Parameters: W1 (hidden x inputs), b1, W2 (hidden), b2.
    /// Scratch holds hidden activations and candidate parameter updates.
    pub fn new(inputs:usize,hidden:usize,seed:u64,budget:&Budget)->Result<Self,NeuralError>{
        if inputs==0||hidden==0||inputs>4096||hidden>4096{return Err(NeuralError::Shape);}
        let weights=inputs.checked_mul(hidden).ok_or(NeuralError::Shape)?;
        let count=weights.checked_add(2*hidden+1).ok_or(NeuralError::Shape)?;
        let mut params=FloatBuffer::zeros(count,budget)?;
        let scratch=FloatBuffer::zeros(count+hidden,budget)?;
        let mut state=seed.max(1);
        let mut rand=||{state^=state<<13;state^=state>>7;state^=state<<17;
            ((state>>40) as f32/16777216.)*2.-1.};
        let w1_scale=(6./(inputs+hidden) as f32).sqrt();
        let w2_scale=(6./(hidden+1) as f32).sqrt();
        for p in &mut params.as_mut_slice()[..weights]{*p=rand()*w1_scale;}
        for p in &mut params.as_mut_slice()[weights+hidden..weights+2*hidden]{*p=rand()*w2_scale;}
        Ok(Self{inputs,hidden,params,scratch})
    }
    pub fn parameters(&self)->&[f32]{self.params.as_slice()}
    pub fn load_parameters(&mut self,values:&[f32])->Result<(),NeuralError>{
        if values.len()!=self.params.len(){return Err(NeuralError::Shape);}
        if values.iter().any(|v|!v.is_finite()){return Err(NeuralError::NonFinite);}
        self.params.write(values)?;Ok(())
    }
    fn forward(&mut self,x:&[f32])->Result<f32,NeuralError>{
        if x.len()!=self.inputs{return Err(NeuralError::Shape);}
        if x.iter().any(|v|!v.is_finite()){return Err(NeuralError::NonFinite);}
        let n=self.inputs;let h=self.hidden;let w=n*h;
        let p=self.params.as_slice();
        let a=&mut self.scratch.as_mut_slice()[..h];
        for j in 0..h{
            let z=p[w+j]+p[j*n..(j+1)*n].iter().zip(x).map(|(&w,&x)|w*x).sum::<f32>();
            if !z.is_finite(){return Err(NeuralError::NonFinite);}
            a[j]=z.tanh();
        }
        let z=p[w+2*h]+a.iter().zip(&p[w+h..w+2*h]).map(|(&a,&w)|a*w).sum::<f32>();
        if !z.is_finite(){return Err(NeuralError::NonFinite);}
        Ok(z)
    }
    pub fn predict(&mut self,x:&[f32])->Result<f32,NeuralError>{Ok(sigmoid(self.forward(x)?))}
    pub fn loss(&mut self,x:&[f32],target:f32)->Result<f32,NeuralError>{
        validate_target(target)?;Ok(bce(self.forward(x)?,target))
    }
    /// One SGD sample. Compute all candidates before committing any updates.
    pub fn train(&mut self,x:&[f32],target:f32,lr:f32)->Result<f32,NeuralError>{
        validate_target(target)?;
        if !lr.is_finite()||lr<=0.{return Err(NeuralError::LearningRate);}
        let z=self.forward(x)?;let dz=sigmoid(z)-target;
        let n=self.inputs;let h=self.hidden;let w=n*h;
        let p=self.params.as_slice();
        let (a,next)=self.scratch.as_mut_slice().split_at_mut(h);
        next.copy_from_slice(p);
        next[w+2*h]-=lr*dz;
        for j in 0..h{
            let dh=dz*p[w+h+j]*(1.-a[j]*a[j]);
            next[w+h+j]-=lr*dz*a[j];
            next[w+j]-=lr*dh;
            for i in 0..n{next[j*n+i]-=lr*dh*x[i];}
        }
        if next.iter().any(|v|!v.is_finite()){return Err(NeuralError::NonFinite);}
        self.params.write(next)?;
        Ok(bce(z,target))
    }
}
fn validate_target(t:f32)->Result<(),NeuralError>{
    if (0.0..=1.0).contains(&t){Ok(())}else{Err(NeuralError::Shape)}
}
