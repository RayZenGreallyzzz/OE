//! Parent links stored separately from the ECS. Local transforms are ECS components.
use crate::{ecs::{Entity,World},math::{Mat4,Transform}};
use std::collections::BTreeMap;

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum SceneError { DeadEntity, MissingTransform, Cycle, DepthLimit }

pub struct SceneGraph { parents:BTreeMap<Entity,Entity>, max_depth:usize }
impl SceneGraph {
    pub fn new(max_depth:usize)->Self {Self{parents:BTreeMap::new(),max_depth}}
    pub fn parent(&self,child:Entity)->Option<Entity>{self.parents.get(&child).copied()}
    pub fn set_parent(&mut self,world:&World,child:Entity,parent:Option<Entity>)->Result<(),SceneError>{
        if !world.is_alive(child){return Err(SceneError::DeadEntity);}
        if let Some(parent)=parent{
            let mut next=Some(parent);let mut depth=0;
            while let Some(e)=next{
                if e==child{return Err(SceneError::Cycle);}
                if !world.is_alive(e){return Err(SceneError::DeadEntity);}
                if depth>=self.max_depth{return Err(SceneError::DepthLimit);}
                depth+=1;next=self.parent(e);
            }
            self.parents.insert(child,parent);
        }else{self.parents.remove(&child);}
        Ok(())
    }
    /// Prune dead endpoints after despawning. Surviving children become roots.
    pub fn prune(&mut self,world:&World){
        self.parents.retain(|c,p|world.is_alive(*c)&&world.is_alive(*p));
    }
    /// Bounded iterative traversal; a later reparent can invalidate a descendant's depth.
    pub fn world_matrix(&self,world:&World,entity:Entity)->Result<Mat4,SceneError>{
        let mut result=Mat4::IDENTITY;let mut next=Some(entity);let mut depth=0;
        while let Some(e)=next{
            if !world.is_alive(e){return Err(SceneError::DeadEntity);}
            let local=world.get::<Transform>(e).ok_or(SceneError::MissingTransform)?;
            result=local.matrix()*result;
            next=self.parent(e);
            if next.is_some(){
                if depth>=self.max_depth{return Err(SceneError::DepthLimit);}
                depth+=1;
            }
        }
        Ok(result)
    }
}
