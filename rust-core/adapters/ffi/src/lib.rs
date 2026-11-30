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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lifecycle(){
        let h=oe_create(100);assert_ne!(h,0);
        assert_eq!(oe_frame(h),0);assert_eq!(oe_tick(h,16_000),0);
        assert_eq!(oe_frame(h),1);assert_eq!(oe_tick(h,1_000_001),-1);
        assert_eq!(oe_destroy(h),0);assert_eq!(oe_tick(h,0),-1);
        assert_eq!(oe_frame(h),u64::MAX);assert_eq!(oe_destroy(h),-1);
    }
}
