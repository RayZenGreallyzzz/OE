//! Tracked host buffers. Accounting covers requested payload bytes only.
use crate::budget::{Budget,BudgetExceeded,Reservation};

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum BufferError { SizeOverflow, Budget(BudgetExceeded), Allocation, LengthMismatch }

pub struct FloatBuffer {
    data:Vec<f32>,
    _reservation:Reservation,
}
impl FloatBuffer {
    pub fn zeros(len:usize,budget:&Budget)->Result<Self,BufferError> {
        let bytes=len.checked_mul(std::mem::size_of::<f32>()).ok_or(BufferError::SizeOverflow)?;
        let reservation=budget.reserve(bytes).map_err(BufferError::Budget)?;
        let mut data=Vec::new();
        data.try_reserve_exact(len).map_err(|_|BufferError::Allocation)?;
        data.resize(len,0.0);
        Ok(Self{data,_reservation:reservation})
    }
    pub fn from_slice(values:&[f32],budget:&Budget)->Result<Self,BufferError> {
        let mut b=Self::zeros(values.len(),budget)?;
        b.data.copy_from_slice(values);
        Ok(b)
    }
    pub fn len(&self)->usize {self.data.len()}
    pub fn is_empty(&self)->bool {self.data.is_empty()}
    pub fn as_slice(&self)->&[f32] {&self.data}
    pub fn as_mut_slice(&mut self)->&mut [f32] {&mut self.data}
    pub fn write(&mut self,values:&[f32])->Result<(),BufferError> {
        if values.len()!=self.len() {return Err(BufferError::LengthMismatch);}
        self.data.copy_from_slice(values);
        Ok(())
    }
}
