//! Bounded digital action mapping, independent of platform key codes.
//! Host maps physical input into device-scoped controls. No OS injection.
use crate::budget::{Budget,Reservation,BudgetExceeded};
#[derive(Debug,Clone,Copy,PartialEq,Eq,PartialOrd,Ord)]
pub struct ActionId(pub u32);
#[derive(Debug,Clone,Copy,PartialEq,Eq,PartialOrd,Ord)]
pub struct Control{pub device:u32,pub code:u32}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct Binding{pub control:Control,pub action:ActionId}
#[derive(Debug,Clone,Copy,Default,PartialEq,Eq)]
pub struct ActionState{pub held:bool,pub pressed:bool,pub released:bool}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum ActionError{Capacity,DuplicateBinding,UnknownControl,Overflow,Allocation,Budget(BudgetExceeded)}
#[derive(Clone,Copy)]
struct Entry{binding:Binding,held:bool}
#[derive(Clone,Copy)]
struct State{action:ActionId,count:usize,pressed:bool,released:bool}
/// Immutable bindings; many controls can hold the same action, and one
/// control can drive multiple actions. Counts are per control, not repeat.
pub struct Actions{
    entries:Vec<Entry>,states:Vec<State>,_reservation:Reservation,
}
impl Actions{
    pub fn new(bindings:&[Binding],max_bindings:usize,budget:&Budget)->Result<Self,ActionError>{
        if bindings.len()>max_bindings{return Err(ActionError::Capacity);}
        let bytes=bindings.len().checked_mul(std::mem::size_of::<Entry>()+std::mem::size_of::<State>())
            .ok_or(ActionError::Overflow)?;
        let reservation=budget.reserve(bytes).map_err(ActionError::Budget)?;
        let mut entries=Vec::new();let mut states=Vec::new();
        entries.try_reserve_exact(bindings.len()).map_err(|_|ActionError::Allocation)?;
        states.try_reserve_exact(bindings.len()).map_err(|_|ActionError::Allocation)?;
        entries.extend(bindings.iter().map(|&binding|Entry{binding,held:false}));
        entries.sort_unstable_by_key(|e|(e.binding.control,e.binding.action));
        if entries.windows(2).any(|w|w[0].binding==w[1].binding){return Err(ActionError::DuplicateBinding);}
        states.extend(bindings.iter().map(|b|State{action:b.action,count:0,pressed:false,released:false}));
        states.sort_unstable_by_key(|s|s.action);states.dedup_by_key(|s|s.action);
        Ok(Self{entries,states,_reservation:reservation})
    }
    pub fn state(&self,action:ActionId)->Option<ActionState>{
        let s=&self.states[self.states.binary_search_by_key(&action,|s|s.action).ok()?];
        Some(ActionState{held:s.count!=0,pressed:s.pressed,released:s.released})
    }
    /// Begin a new input sampling interval. Do not clear held state.
    pub fn begin_frame(&mut self){
        for s in &mut self.states{s.pressed=false;s.released=false;}
    }
    fn change(entry:&mut Entry,states:&mut [State],held:bool){
        if entry.held==held{return;}
        entry.held=held;
        let i=states.binary_search_by_key(&entry.binding.action,|s|s.action).expect("binding invariant");
        let s=&mut states[i];
        if held{
            if s.count==0{s.pressed=true;}
            s.count+=1;
        }else{
            s.count-=1;
            if s.count==0{s.released=true;}
        }
    }
    /// Update all bindings for one physical control; repeated events are idempotent.
    pub fn set(&mut self,control:Control,held:bool)->Result<(),ActionError>{
        let first=self.entries.partition_point(|e|e.binding.control<control);
        let end=self.entries.partition_point(|e|e.binding.control<=control);
        if first==end{return Err(ActionError::UnknownControl);}
        for e in &mut self.entries[first..end]{Self::change(e,&mut self.states,held);}
        Ok(())
    }
    /// Release a disconnected device without affecting other devices.
    pub fn release_device(&mut self,device:u32){
        for e in &mut self.entries{if e.binding.control.device==device{Self::change(e,&mut self.states,false);}}
    }
    /// Focus loss releases every held control. Release edges remain readable.
    pub fn release_all(&mut self){
        for e in &mut self.entries{Self::change(e,&mut self.states,false);}
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    const A:ActionId=ActionId(1);
    const B:ActionId=ActionId(2);
    const KEY:Control=Control{device:1,code:10};
    const PAD:Control=Control{device:2,code:10};
    fn map(budget:&Budget)->Actions{
        Actions::new(&[Binding{control:KEY,action:A},Binding{control:PAD,action:A},
            Binding{control:KEY,action:B}],3,budget).unwrap()
    }
    #[test]
    fn shared_action_releases_only_after_last_control(){
        let budget=Budget::new(4096);let mut a=map(&budget);
        a.set(KEY,true).unwrap();a.set(KEY,true).unwrap();
        assert_eq!(a.state(A),Some(ActionState{held:true,pressed:true,released:false}));
        a.begin_frame();a.set(PAD,true).unwrap();a.set(KEY,false).unwrap();
        assert_eq!(a.state(A),Some(ActionState{held:true,pressed:false,released:false}));
        assert!(a.state(B).unwrap().released);
        a.set(PAD,false).unwrap();assert!(a.state(A).unwrap().released);
        assert!(!a.state(A).unwrap().held);
        drop(a);assert_eq!(budget.used(),0);
    }
    #[test]
    fn short_pulse_keeps_both_edges(){
        let mut a=map(&Budget::new(4096));
        a.set(KEY,true).unwrap();a.set(KEY,false).unwrap();
        assert_eq!(a.state(A),Some(ActionState{held:false,pressed:true,released:true}));
        a.begin_frame();assert_eq!(a.state(A),Some(ActionState::default()));
    }
    #[test]
    fn disconnect_and_focus_loss(){
        let mut a=map(&Budget::new(4096));a.set(KEY,true).unwrap();a.set(PAD,true).unwrap();
        a.begin_frame();a.release_device(1);
        assert!(a.state(A).unwrap().held);assert!(a.state(B).unwrap().released);
        a.release_all();a.release_all();assert!(a.state(A).unwrap().released);
        assert!(!a.state(A).unwrap().held);
    }
    #[test]
    fn rejects_duplicates_capacity_unknown_and_budget(){
        let budget=Budget::new(4096);let binding=Binding{control:KEY,action:A};
        assert!(matches!(Actions::new(&[binding,binding],2,&budget),Err(ActionError::DuplicateBinding)));
        assert!(matches!(Actions::new(&[binding],0,&budget),Err(ActionError::Capacity)));
        assert!(matches!(Actions::new(&[binding],1,&Budget::new(0)),Err(ActionError::Budget(_))));
        assert_eq!(budget.used(),0);
        let mut a=map(&budget);
        assert_eq!(a.set(Control{device:99,code:10},true),Err(ActionError::UnknownControl));
        assert_eq!(a.state(ActionId(99)),None);
    }
}
