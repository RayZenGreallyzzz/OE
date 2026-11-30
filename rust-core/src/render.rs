//! Graphics-neutral scene extraction. A renderer owns actual mesh/material data.
use crate::{ecs::{Entity,World},math::{Mat4,Transform}};
#[derive(Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub struct MeshId(pub u64);
#[derive(Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub struct MaterialId(pub u64);
#[derive(Debug,Clone,Copy)]
pub struct Renderable {pub mesh:MeshId,pub material:MaterialId,pub visible:bool}
#[derive(Debug,Clone,Copy)]
pub struct Draw {pub entity:Entity,pub mesh:MeshId,pub material:MaterialId,pub model:Mat4}
/// Extract up to max_draws in deterministic ECS order. Returns whether truncated.
/// Caller owns and can reuse the output allocation.
pub fn extract(world:&World,max_draws:usize,out:&mut Vec<Draw>)->bool {
    out.clear();
    for (entity,t,r) in world.query2::<Transform,Renderable>() {
        if !r.visible {continue;}
        if out.len()==max_draws {return true;}
        out.push(Draw{entity,mesh:r.mesh,material:r.material,model:t.matrix()});
    }
    false
}
