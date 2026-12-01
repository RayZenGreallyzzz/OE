#include <jni.h>
#include "oe_core.h"

extern "C" JNIEXPORT jlong JNICALL
Java_game_oe_core_RustRuntime_nativeCreate(JNIEnv*, jclass, jint max_slots) {
    if (max_slots <= 0) return 0;
    return static_cast<jlong>(oe_create(static_cast<uint32_t>(max_slots)));
}
extern "C" JNIEXPORT jint JNICALL
Java_game_oe_core_RustRuntime_nativeTick(JNIEnv*, jclass, jlong handle, jlong delta_us) {
    if (delta_us < 0) return -1;
    return oe_tick(static_cast<uint64_t>(handle), static_cast<uint64_t>(delta_us));
}
extern "C" JNIEXPORT jlong JNICALL
Java_game_oe_core_RustRuntime_nativeFrame(JNIEnv*, jclass, jlong handle) {
    return static_cast<jlong>(oe_frame(static_cast<uint64_t>(handle)));
}
extern "C" JNIEXPORT jint JNICALL
Java_game_oe_core_RustRuntime_nativeDestroy(JNIEnv*, jclass, jlong handle) {
    return oe_destroy(static_cast<uint64_t>(handle));
}

extern "C" JNIEXPORT jint JNICALL
Java_game_oe_core_RustRuntime_nativeSmokeTest(JNIEnv*, jclass) {
    return oe_smoke_test();
}
