//! Host consumes background results without blocking the simulation tick.
use oe_core::{ecs::{Entity,World},jobs::Priority,resources::{ResourceController,ResourceLimits,Workload},
    task_runtime::TaskRuntime};
use std::{thread,time::{Duration,Instant}};

#[derive(Debug)]
struct Score(u64);
fn main(){
    let controller=ResourceController::new_prioritized(
        ResourceLimits::for_workload(Workload::Hybrid,64*1024,2)).unwrap();
    let budget=controller.budget();
    let mut runtime=TaskRuntime::<(Entity,u64)>::new(&controller,8).unwrap();
    let mut world=World::new(8);
    let mut entities=Vec::new();
    for i in 0..8u64{
        let entity=world.spawn().unwrap();
        world.insert(entity,Score(0)).unwrap();
        entities.push(entity);
        runtime.submit(if i%2==0{Priority::Interactive}else{Priority::Background},
            64,std::mem::size_of::<(Entity,u64)>(),None,move|ctx|{
                let mut sum=0;
                for n in 0..256u64{
                    ctx.checkpoint()?;
                    sum+=n+i;
                }
                Ok((entity,sum))
            }).unwrap();
    }
    // Simulate a scene change while work is in flight: reject stale entity
    // handles even if their slot is reused before the result is delivered.
    world.despawn(entities[0]).unwrap();
    let replacement=world.spawn().unwrap();
    world.insert(replacement,Score(123)).unwrap();
    let mut applied=0;
    let mut stale=0;
    let mut ticks=0;
    let until=Instant::now()+Duration::from_secs(5);
    while runtime.pending()>0{
        ticks+=1;
        let report=runtime.poll(4,2,|completion|{
            let value=completion.result.unwrap();
            let &(entity,score)=value.value();
            if let Some(s)=world.get_mut::<Score>(entity){s.0=score;applied+=1;}
            else{stale+=1;}
        });
        assert!(report.scanned<=4&&report.completed<=2);
        assert!(Instant::now()<until,"task runtime smoke timed out");
        thread::yield_now();
    }
    assert_eq!(applied,7);assert_eq!(stale,1);
    assert_eq!(world.get::<Score>(replacement).unwrap().0,123);
    for (i,&entity) in entities.iter().enumerate().skip(1){
        assert_eq!(world.get::<Score>(entity).unwrap().0,32640+256*i as u64);
    }
    drop(runtime);assert_eq!(budget.used(),0);
    println!("Task runtime smoke passed: 8 completions, 7 applied, 1 stale rejected, {ticks} host polls, budget released.");
}
