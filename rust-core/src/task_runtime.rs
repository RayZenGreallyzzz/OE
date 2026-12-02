//! Host-polled asynchronous jobs over ResourceController. No async executor,
//! blocking wait, detached ECS mutation, or unbounded completion queue.
use crate::{budget::{BudgetExceeded,Reservation},jobs::{ControlledJob,JobContext,JobError,Priority},
    resources::{ResourceController,ResourceSubmitError}};
use std::{mem::size_of,time::Instant};

#[derive(Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub struct TaskId(u64);
impl TaskId{pub fn value(self)->u64{self.0}}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum TaskError{
    Capacity,IdExhausted,Overflow,Allocation,Memory(BudgetExceeded),Submit(ResourceSubmitError),
}
/// Successful output retains caller-declared result bytes until dropped.
/// This is logical accounting; dynamic allocations require honest estimates.
pub struct TaskValue<T>{value:T,_reservation:Reservation}
impl<T> TaskValue<T>{pub fn value(&self)->&T{&self.value}}
pub struct Completion<T>{pub id:TaskId,pub result:Result<TaskValue<T>,JobError>}
struct Pending<T>{id:TaskId,job:ControlledJob<TaskValue<T>>,discard:bool}
#[derive(Debug,Default,Clone,Copy,PartialEq,Eq)]
pub struct PollReport{pub scanned:usize,pub completed:usize,pub pending:usize}
/// A homogeneous, bounded task group local to one host consumer. IDs are
/// unique within this group, never reused. Results are delivered once, in
/// rotating slot order, not necessarily submission or finish order.
/// The controller must outlive desired work; its shutdown may block.
pub struct TaskRuntime<'a,T>{
    controller:&'a ResourceController,
    slots:Vec<Option<Pending<T>>>,
    next_id:u64,
    cursor:usize,
    pending:usize,
    _reservation:Reservation,
}
impl<'a,T:Send+'static> TaskRuntime<'a,T>{
    pub fn new(controller:&'a ResourceController,capacity:usize)->Result<Self,TaskError>{
        if capacity==0||capacity>65_536{return Err(TaskError::Capacity);}
        let bytes=capacity.checked_mul(size_of::<Option<Pending<T>>>()).ok_or(TaskError::Overflow)?;
        let reservation=controller.budget().reserve(bytes).map_err(TaskError::Memory)?;
        let mut slots=Vec::new();
        slots.try_reserve_exact(capacity).map_err(|_|TaskError::Allocation)?;
        slots.resize_with(capacity,||None);
        Ok(Self{controller,slots,next_id:1,cursor:0,pending:0,_reservation:reservation})
    }
    pub fn pending(&self)->usize{self.pending}
    pub fn capacity(&self)->usize{self.slots.len()}
    /// Reserve output bytes before admission, including queued work and
    /// finished-but-unconsumed results; the controller reserves working bytes
    /// separately. Submission failure leaves slots and IDs unchanged.
    pub fn submit<F>(&mut self,priority:Priority,working_bytes:usize,result_bytes:usize,
        deadline:Option<Instant>,f:F)->Result<TaskId,TaskError>
    where F:FnOnce(&JobContext)->Result<T,JobError>+Send+'static{
        let slot=self.slots.iter().position(Option::is_none).ok_or(TaskError::Capacity)?;
        let next=self.next_id.checked_add(1).ok_or(TaskError::IdExhausted)?;
        let id=TaskId(self.next_id);
        let reservation=self.controller.budget().reserve(result_bytes).map_err(TaskError::Memory)?;
        let job=self.controller.submit_priority(priority,working_bytes,deadline,move|ctx|{
            let value=f(ctx)?;
            Ok(TaskValue{value,_reservation:reservation})
        }).map_err(TaskError::Submit)?;
        self.slots[slot]=Some(Pending{id,job,discard:false});
        self.next_id=next;self.pending+=1;
        Ok(id)
    }
    /// Suppress even an already-published success if not yet delivered.
    /// Work may continue until a checkpoint; the slot remains occupied.
    pub fn cancel(&mut self,id:TaskId)->bool{
        if let Some(p)=self.slots.iter_mut().flatten().find(|p|p.id==id){
            p.discard=true;p.job.cancel();true
        }else{false}
    }
    pub fn cancel_all(&mut self){
        for p in self.slots.iter_mut().flatten(){p.discard=true;p.job.cancel();}
    }
    /// Scan at most one full slot cycle, capped by max_scan and max_results.
    /// Never wait for a worker or allocate an output list. Host callback
    /// runs on the caller's thread, after the completed slot is released.
    pub fn poll(&mut self,max_scan:usize,max_results:usize,
        mut deliver:impl FnMut(Completion<T>))->PollReport{
        let mut report=PollReport::default();
        let limit=max_scan.min(self.slots.len());
        while self.pending>0&&report.scanned<limit&&report.completed<max_results{
            let i=self.cursor;
            self.cursor=(i+1)%self.slots.len();
            report.scanned+=1;
            let ready=self.slots[i].as_ref().and_then(|p|p.job.try_take());
            if let Some(result)=ready{
                let p=self.slots[i].take().expect("polled slot");
                self.pending-=1;report.completed+=1;
                let result=if p.discard{Err(JobError::Cancelled)}else{result};
                deliver(Completion{id:p.id,result});
            }
        }
        report.pending=self.pending;
        report
    }
}
impl<T> Drop for TaskRuntime<'_,T>{
    fn drop(&mut self){
        // Request cancellation, drop receivers; do not join worker threads.
        for p in self.slots.iter().flatten(){p.job.cancel();}
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::{resources::{ResourceLimits,Workload},jobs::SubmitError};
    use std::{sync::mpsc,thread,time::Duration};
    fn controller()->ResourceController{
        ResourceController::new_prioritized(ResourceLimits::for_workload(Workload::Hybrid,64*1024,1)).unwrap()
    }
    fn drain<T:Send+'static>(r:&mut TaskRuntime<'_,T>,mut f:impl FnMut(Completion<T>)){
        let until=Instant::now()+Duration::from_secs(5);
        while r.pending()>0{
            r.poll(1,1,&mut f);
            assert!(Instant::now()<until,"task completion timeout");
            thread::yield_now();
        }
    }
    #[test]
    fn pending_capacity_and_nonblocking_poll(){
        let c=controller();let mut r=TaskRuntime::new(&c,1).unwrap();
        let (tx,rx)=mpsc::channel();
        let id=r.submit(Priority::Background,8,8,None,move|_|{
            rx.recv_timeout(Duration::from_secs(5)).map_err(|_|JobError::Disconnected)?;
            Ok(42)
        }).unwrap();
        assert!(matches!(r.submit(Priority::Normal,0,0,None,|_|Ok(0)),Err(TaskError::Capacity)));
        assert_eq!(r.poll(1,1,|_|panic!("pending")).completed,0);
        tx.send(()).unwrap();
        drain(&mut r,|v|{assert_eq!(v.id,id);assert_eq!(*v.result.unwrap().value(),42);});
        let newer=r.submit(Priority::Normal,0,0,None,|_|Ok(9)).unwrap();
        assert_ne!(newer,id);assert!(!r.cancel(id));
        drain(&mut r,|v|assert_eq!(*v.result.unwrap().value(),9));
    }
    #[test]
    fn result_budget_survives_delivery(){
        let c=controller();let budget=c.budget();let mut r=TaskRuntime::new(&c,2).unwrap();
        let baseline=budget.used();let mut output=None;
        r.submit(Priority::Normal,64,128,None,|_|Ok(7)).unwrap();
        drain(&mut r,|v|output=Some(v.result.unwrap()));
        assert_eq!(budget.used(),baseline+128);
        drop(output);assert_eq!(budget.used(),baseline);
        drop(r);assert_eq!(budget.used(),0);
    }
    #[test]
    fn cancellation_suppresses_success_and_deadline_propagates(){
        let c=controller();let mut r=TaskRuntime::new(&c,2).unwrap();
        let id=r.submit(Priority::Normal,0,16,None,|_|Ok(1)).unwrap();
        assert!(r.cancel(id));
        let expired=r.submit(Priority::Normal,0,16,Some(Instant::now()),|_|Ok(2)).unwrap();
        drain(&mut r,|v|assert_eq!(v.result.err(),Some(if v.id==id{JobError::Cancelled}
            else{assert_eq!(v.id,expired);JobError::DeadlineExceeded})));
    }
    #[test]
    fn bounded_scan_and_result_delivery(){
        let c=controller();let mut r=TaskRuntime::new(&c,4).unwrap();
        for i in 0..4{r.submit(Priority::Normal,0,0,None,move |_|Ok(i)).unwrap();}
        assert_eq!(r.poll(0,4,|_|panic!()).scanned,0);
        assert_eq!(r.poll(4,0,|_|panic!()).scanned,0);
        let mut values=Vec::new();
        let until=Instant::now()+Duration::from_secs(5);
        while r.pending()>0{
            let p=r.poll(2,1,|v|values.push(*v.result.unwrap().value()));
            assert!(p.scanned<=2&&p.completed<=1);
            assert!(Instant::now()<until);thread::yield_now();
        }
        values.sort();assert_eq!(values,[0,1,2,3]);
    }
    #[test]
    fn rejection_and_panic_release_reservations(){
        let c=controller();let budget=c.budget();let mut r=TaskRuntime::new(&c,1).unwrap();
        let baseline=budget.used();
        assert!(matches!(r.submit(Priority::Normal,0,budget.limit(),None,|_|Ok(())),Err(TaskError::Memory(_))));
        assert!(matches!(r.submit(Priority::Normal,budget.limit(),16,None,|_|Ok(())),Err(TaskError::Submit(ResourceSubmitError::Memory(_)))));
        assert_eq!(budget.used(),baseline);assert_eq!(r.pending(),0);
        r.submit(Priority::Normal,32,16,None,|_|->Result<(),JobError>{panic!("test panic")}).unwrap();
        drain(&mut r,|v|assert_eq!(v.result.err(),Some(JobError::Panicked)));
        assert_eq!(budget.used(),baseline);
    }
    #[test]
    fn closed_controller_rejects_without_leak(){
        let mut c=controller();c.close();
        let budget=c.budget();let mut r=TaskRuntime::new(&c,1).unwrap();
        let baseline=budget.used();
        assert!(matches!(r.submit(Priority::Normal,32,16,None,|_|Ok(())),
            Err(TaskError::Submit(ResourceSubmitError::Queue(SubmitError::Closed)))));
        assert_eq!(r.pending(),0);assert_eq!(budget.used(),baseline);
    }
}
