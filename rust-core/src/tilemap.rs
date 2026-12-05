//! Bounded 2D tile layer rendered as quads. No atlas, animation, or collision.
use crate::{budget::{Budget,Reservation},ecs::Entity,math::{Mat4,Transform,Vec3},render::{Draw,MeshId,MaterialId}};
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum TileError{Dimensions,Bounds,Budget,Allocation}
pub struct TileMap{width:usize,height:usize,tiles:Vec<Option<MaterialId>>,_reservation:Reservation}
impl TileMap{
    pub fn new(width:usize,height:usize,budget:&Budget)->Result<Self,TileError>{
        if width==0||height==0{return Err(TileError::Dimensions);}
        let n=width.checked_mul(height).ok_or(TileError::Dimensions)?;
        let bytes=n.checked_mul(std::mem::size_of::<Option<MaterialId>>()).ok_or(TileError::Dimensions)?;
        let reservation=budget.reserve(bytes).map_err(|_|TileError::Budget)?;
        let mut tiles=Vec::new();tiles.try_reserve_exact(n).map_err(|_|TileError::Allocation)?;tiles.resize(n,None);
        Ok(Self{width,height,tiles,_reservation:reservation})
    }
    pub fn set(&mut self,x:usize,y:usize,material:Option<MaterialId>)->Result<(),TileError>{
        if x>=self.width||y>=self.height{return Err(TileError::Bounds);}
        self.tiles[y*self.width+x]=material;Ok(())
    }
    /// Appends tiles with unit dimensions; output length never exceeds limit.
    /// Returns true if a nonempty tile was omitted.
    pub fn append_draws(&self,entity:Entity,mesh:MeshId,parent:Mat4,limit:usize,out:&mut Vec<Draw>)->bool{
        for (i,tile) in self.tiles.iter().enumerate(){
            let Some(material)=*tile else{continue;};
            if out.len()>=limit{return true;}
            let model=parent*Transform{translation:Vec3::new((i%self.width) as f32,-((i/self.width) as f32),0.),
                ..Transform::default()}.matrix();
            out.push(Draw{entity,mesh,material,model});
        }
        false
    }
}
