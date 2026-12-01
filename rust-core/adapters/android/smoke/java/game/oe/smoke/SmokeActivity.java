package game.oe.smoke;

import android.app.Activity;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.Looper;
import android.view.Gravity;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import game.oe.core.RustRuntime;

/** All native operations are serialized on one worker, never on the UI thread. */
public final class SmokeActivity extends Activity {
    private HandlerThread thread;
    private Handler worker;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private TextView status, frames;
    private Button toggle, reset;
    private boolean destroyed, requested = true, visible;
    // Worker-owned fields.
    private RustRuntime runtime;
    private boolean running, failed;
    private long expectedFrame;
    private final Runnable loop = new Runnable() {
        @Override public void run() {
            if (!running || failed || runtime == null) return;
            try {
                runtime.tick(16_000);
                long actual = runtime.frame();
                if (actual != ++expectedFrame) throw new IllegalStateException("frame mismatch");
                if (actual == 1 || actual % 5 == 0) showFrame(actual);
                worker.postDelayed(this, 100);
            } catch (RuntimeException | LinkageError e) {
                fail(e);
            }
        }
    };

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        if (state != null) requested = state.getBoolean("requested", true);
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setGravity(Gravity.CENTER_HORIZONTAL);
        int padding = (int) (24 * getResources().getDisplayMetrics().density);
        layout.setPadding(padding, padding, padding, padding);
        layout.setFitsSystemWindows(true);
        TextView title = new TextView(this);
        title.setText("OE Universal Core\nAndroid ARM64 Smoke");
        title.setTextSize(26);
        layout.addView(title);
        status = new TextView(this);
        status.setText("Initializing Rust core...");
        status.setTextSize(18);
        layout.addView(status);
        frames = new TextView(this);
        frames.setText("Frame: 0");
        frames.setTextSize(22);
        layout.addView(frames);
        toggle = new Button(this);
        toggle.setText(requested ? "Pause" : "Resume");
        toggle.setEnabled(false);
        layout.addView(toggle);
        reset = new Button(this);
        reset.setText("Recreate runtime + run diagnostics");
        reset.setEnabled(false);
        layout.addView(reset);
        TextView note = new TextView(this);
        note.setText("Offline diagnostic. 128 entities, 10 ticks, tensor multiplication,\npriority job and adaptive admission. Frame counter is a lifecycle test, not FPS.\nHome pauses; return resumes. Reset recreates the native runtime.");
        layout.addView(note);
        ScrollView scroll = new ScrollView(this);
        scroll.setFitsSystemWindows(true);
        scroll.addView(layout);
        setContentView(scroll);
        thread = new HandlerThread("oe-rust-smoke");
        thread.start();
        worker = new Handler(thread.getLooper());
        toggle.setOnClickListener(v -> {
            requested = !requested;
            toggle.setText(requested ? "Pause" : "Resume");
            final boolean run = visible && requested;
            worker.post(() -> setRunning(run));
        });
        reset.setOnClickListener(v -> {
            reset.setEnabled(false);
            toggle.setEnabled(false);
            status.setText("Recreating and testing...");
            final boolean run = visible && requested;
            worker.post(() -> {
                initialize();
                setRunning(run);
            });
        });
        worker.post(this::initialize);
    }

    private void initialize() {
        setRunning(false);
        failed = false;
        try {
            closeRuntime();
            RustRuntime.smokeTest();
            runtime = new RustRuntime(1024);
            expectedFrame = 0;
            if (runtime.frame() != 0) throw new IllegalStateException("initial frame mismatch");
            showFrame(0);
            postUi(() -> {
                status.setText("PASS: ECS + Tensor + Jobs + Adaptive + JNI");
                toggle.setEnabled(true);
                reset.setEnabled(true);
            });
        } catch (RuntimeException | LinkageError e) {
            fail(e);
        }
    }

    private void setRunning(boolean value) {
        worker.removeCallbacks(loop);
        running = value && !failed && runtime != null;
        if (running) worker.post(loop);
    }
    private void showFrame(long frame) {
        postUi(() -> frames.setText("Frame: " + frame));
    }
    private void postUi(Runnable action) {
        ui.post(() -> { if (!destroyed) action.run(); });
    }
    private void closeRuntime() {
        RustRuntime old = runtime;
        runtime = null;
        if (old != null) old.close();
    }
    private void fail(Throwable error) {
        failed = true;
        setRunning(false);
        try { closeRuntime(); } catch (RuntimeException | LinkageError ignored) {}
        postUi(() -> {
            status.setText("FAIL: " + error.toString());
            toggle.setEnabled(false);
            reset.setEnabled(true);
        });
    }
    @Override protected void onStart() {
        super.onStart();
        visible = true;
        final boolean run = requested;
        worker.post(() -> setRunning(run));
    }
    @Override protected void onStop() {
        visible = false;
        worker.post(() -> setRunning(false));
        super.onStop();
    }
    @Override protected void onSaveInstanceState(Bundle out) {
        out.putBoolean("requested", requested);
        super.onSaveInstanceState(out);
    }
    @Override protected void onDestroy() {
        destroyed = true;
        worker.post(() -> {
            setRunning(false);
            try { closeRuntime(); }
            catch (RuntimeException | LinkageError error) {
                android.util.Log.e("OECoreSmoke", "destroy failed", error);
            } finally { thread.quitSafely(); }
        });
        super.onDestroy();
    }
}
