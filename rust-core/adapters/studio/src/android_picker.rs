//! Narrow JNI bridge to the current NativeActivity instance.
#![allow(unsafe_code)]
use jni::{JavaVM,objects::JObject,sys::jobject};
pub fn open()->Result<(),String>{
    let ctx=ndk_context::android_context();
    if ctx.vm().is_null()||ctx.context().is_null(){return Err("Android activity unavailable".into());}
    // Runtime owns the VM and a global activity reference during this callback.
    let vm=unsafe{JavaVM::from_raw(ctx.vm().cast())}.map_err(|e|e.to_string())?;
    let mut env=vm.attach_current_thread().map_err(|e|e.to_string())?;
    let raw=env.get_native_interface();
    // Make a local reference on this attached thread; do not own/delete the
    // runtime's global reference.
    let local=unsafe{((**raw).NewLocalRef.ok_or("JNI NewLocalRef unavailable")?)(raw,ctx.context() as jobject)};
    if local.is_null(){let _=env.exception_clear();return Err("Android activity reference unavailable".into());}
    let obj=unsafe{JObject::from_raw(local)};
    let result=env.call_method(&obj,"pickAssets","()V",&[]).map(|_|()).map_err(|e|e.to_string());
    if env.exception_check().unwrap_or(false){let _=env.exception_clear();}
    let _=env.delete_local_ref(obj);
    result
}
