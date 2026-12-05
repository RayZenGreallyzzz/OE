package game.oe.core;

/** Optional JNI runtime wrapper; not yet installed in EditorActivity. */
public final class RustRuntime implements AutoCloseable {
    static { System.loadLibrary("oe_rust_bridge"); }
    private long handle;
    public RustRuntime(int maxSlots) {
        handle = nativeCreate(maxSlots);
        if (handle == 0) throw new IllegalStateException("OE runtime creation failed");
    }
    public synchronized void tick(long deltaMicros) {
        checkOpen();
        if (nativeTick(handle, deltaMicros) != 0)
            throw new IllegalStateException("OE tick failed");
    }
    public synchronized long frame() {
        checkOpen();
        long result = nativeFrame(handle);
        if (result == -1) throw new IllegalStateException("OE frame failed");
        return result;
    }
    private void checkOpen() {
        if (handle == 0) throw new IllegalStateException("OE runtime closed");
    }
    @Override public synchronized void close() {
        if (handle != 0) {
            long old = handle;
            handle = 0;
            if (nativeDestroy(old) != 0) throw new IllegalStateException("OE close failed");
        }
    }
    /** Independent bounded diagnostic; invoke from a background thread. */
    public static void smokeTest() {
        if (nativeSmokeTest() != 0) throw new IllegalStateException("OE core smoke failed");
    }
    private static native int nativeSmokeTest();
    private static native long nativeCreate(int maxSlots);
    private static native int nativeTick(long handle, long deltaMicros);
    private static native long nativeFrame(long handle);
    private static native int nativeDestroy(long handle);
}
