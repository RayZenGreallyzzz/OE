//! Dense row-major f32 tensor reference kernels, no autodiff yet.
use crate::{budget::Budget,buffer::{BufferError,FloatBuffer}};

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum TensorError { Shape, Overflow, Buffer(BufferError) }
impl From<BufferError> for TensorError {fn from(e:BufferError)->Self {Self::Buffer(e)}}

pub struct Tensor {shape:Vec<usize>,data:FloatBuffer}
impl Tensor {
    fn count(shape:&[usize])->Result<usize,TensorError> {
        if shape.len()>8 || shape.contains(&0) {return Err(TensorError::Shape);}
        shape.iter().try_fold(1usize,|n,&d|n.checked_mul(d).ok_or(TensorError::Overflow))
    }
    pub fn zeros(shape:&[usize],budget:&Budget)->Result<Self,TensorError> {
        Ok(Self{shape:shape.to_vec(),data:FloatBuffer::zeros(Self::count(shape)?,budget)?})
    }
    pub fn from_slice(shape:&[usize],values:&[f32],budget:&Budget)->Result<Self,TensorError> {
        if Self::count(shape)?!=values.len() {return Err(TensorError::Shape);}
        Ok(Self{shape:shape.to_vec(),data:FloatBuffer::from_slice(values,budget)?})
    }
    pub fn shape(&self)->&[usize] {&self.shape}
    pub fn values(&self)->&[f32] {self.data.as_slice()}
    pub fn values_mut(&mut self)->&mut [f32] {self.data.as_mut_slice()}
    pub fn add(&self,b:&Self,budget:&Budget)->Result<Self,TensorError> {
        if self.shape!=b.shape {return Err(TensorError::Shape);}
        let mut out=Self::zeros(&self.shape,budget)?;
        for ((v,&a),&b) in out.values_mut().iter_mut().zip(self.values()).zip(b.values()) {*v=a+b;}
        Ok(out)
    }
    pub fn relu_in_place(&mut self) {
        for v in self.values_mut() {if *v<0.0 {*v=0.0;}}
    }
    /// Reference rank-2 matrix multiply. No broadcasting or batch dimensions.
    pub fn matmul(&self,b:&Self,budget:&Budget)->Result<Self,TensorError> {
        let [m,k]=self.shape.as_slice() else {return Err(TensorError::Shape);};
        let [bk,n]=b.shape.as_slice() else {return Err(TensorError::Shape);};
        if k!=bk {return Err(TensorError::Shape);}
        let (m,k,n)=(*m,*k,*n);
        let mut out=Self::zeros(&[m,n],budget)?;
        for i in 0..m {
            for p in 0..k {
                let a=self.values()[i*k+p];
                for j in 0..n {out.values_mut()[i*n+j]+=a*b.values()[p*n+j];}
            }
        }
        Ok(out)
    }
}
