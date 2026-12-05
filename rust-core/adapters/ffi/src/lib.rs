//! Scalar C ABI; no caller-owned raw pointers. Not a JNI binding.
use oe_core::App;
use std::{collections::HashMap,panic::{catch_unwind,AssertUnwindSafe},sync::{Mutex,OnceLock},time::Duration};
struct Registry {next:u64, apps:HashMap<u64,App>}
static REGISTRY:OnceLock<Mutex<Registry>>=OnceLock::new();
fn registry()->&'static Mutex<Registry> {
    REGISTRY.get_or_init(||Mutex::new(Registry{next:1,apps:HashMap::new()}))
}
fn guard<T>(fallback:T,f:impl FnOnce()->Option<T>)->T {
    catch_unwind(AssertUnwindSafe(f)).ok().flatten().unwrap_or(fallback)
}
#[no_mangle]
pub extern "C" fn oe_abi_version()->u32 {1}
/// Zero signals failure. Cap live apps and entity slots.
#[no_mangle]
pub extern "C" fn oe_create(max_slots:u32)->u64 {
    guard(0,||{
        if max_slots==0 || max_slots>1_000_000{return None;}
        let mut r=registry().lock().ok()?;
        if r.apps.len()>=16{return None;}
        let handle=r.next;
        r.next=r.next.checked_add(1)?;
        let mut app=oe_core::AppBuilder::with_world_limit(max_slots as usize).build();
        app.start().ok()?;
        r.apps.insert(handle,app);
        Some(handle)
    })
}
/// Status: 0 OK, -1 invalid handle/input or runtime failure.
#[no_mangle]
pub extern "C" fn oe_tick(handle:u64,delta_us:u64)->i32 {
    guard(-1,||{
        if delta_us>1_000_000{return None;}
        registry().lock().ok()?.apps.get_mut(&handle)?
            .tick(Duration::from_micros(delta_us)).ok()?;
        Some(0)
    })
}
/// u64::MAX indicates error.
#[no_mangle]
pub extern "C" fn oe_frame(handle:u64)->u64 {
    guard(u64::MAX,||Some(registry().lock().ok()?.apps.get(&handle)?.context().clock().frame()))
}
#[no_mangle]
pub extern "C" fn oe_destroy(handle:u64)->i32 {
    guard(-1,||{
        let mut app=registry().lock().ok()?.apps.remove(&handle)?;
        Some(if app.shutdown().is_empty(){0}else{-1})
    })
}
/// Bounded, independent diagnostic exercising the game/AI shared core.
/// Does not mutate the handle registry. Run on a background host thread.
/// 0 means all deterministic checks passed; -1 means failure.
#[no_mangle]
pub extern "C" fn oe_smoke_test()->i32 {
    guard(-1,||{
        use oe_core::{adaptive::{AdaptivePolicy,PolicyConfig},jobs::Priority,
            resources::{ResourceController,ResourceLimits,Workload},tensor::Tensor,Stage};
        let limits=ResourceLimits::for_workload(Workload::Hybrid,1024*1024,1);
        let controller=ResourceController::new_prioritized(limits).ok()?;
        let mut builder=controller.app_builder().ok()?;
        builder.add_system(Stage::Startup,0,"spawn",|ctx|{
            for _ in 0..128 {
                let e=ctx.world.spawn().expect("smoke entity");
                ctx.world.insert(e,0u32).expect("smoke component");
            }
            Ok(())
        }).ok()?;
        builder.add_system(Stage::Update,0,"update",|ctx|{
            ctx.world.for_each_mut::<u32>(|_,v|*v+=1);
            Ok(())
        }).ok()?;
        let mut app=builder.build();
        app.start().ok()?;
        for _ in 0..10 {app.tick(Duration::from_millis(16)).ok()?;}
        let sum:u32=app.context().world.query::<u32>().map(|(_,v)|*v).sum();
        if sum!=1280 || app.context().clock().frame()!=10{return None;}
        let mut policy=AdaptivePolicy::new(PolicyConfig::new(Duration::from_millis(16))).ok()?;
        // This tests admission, not a device-specific performance threshold.
        policy.observe_controller(&controller,None).ok()?;
        let budget=controller.budget();
        let task=policy.submit(&controller,Priority::Background,0,None,move |ctx|{
            ctx.checkpoint()?;
            let a=Tensor::from_slice(&[2,2],&[1.,2.,3.,4.],&budget).expect("smoke tensor");
            let b=Tensor::from_slice(&[2,2],&[5.,6.,7.,8.],&budget).expect("smoke tensor");
            let c=a.matmul(&b,&budget).expect("smoke matmul");
            Ok(c.values()==[19.,22.,43.,50.])
        }).ok()?;
        if !task.wait().ok()? || controller.budget().used()!=0{return None;}
        if !app.shutdown().is_empty(){return None;}
        Some(0)
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_core_smoke(){assert_eq!(oe_smoke_test(),0);}
    #[test]
    fn lifecycle(){
        let h=oe_create(100);assert_ne!(h,0);
        assert_eq!(oe_frame(h),0);assert_eq!(oe_tick(h,16_000),0);
        assert_eq!(oe_frame(h),1);assert_eq!(oe_tick(h,1_000_001),-1);
        assert_eq!(oe_destroy(h),0);assert_eq!(oe_tick(h,0),-1);
        assert_eq!(oe_frame(h),u64::MAX);assert_eq!(oe_destroy(h),-1);
    }
}
