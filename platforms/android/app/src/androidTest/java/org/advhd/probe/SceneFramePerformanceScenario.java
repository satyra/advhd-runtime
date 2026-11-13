package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.view.Choreographer;
import android.view.FrameMetrics;
import android.view.View;
import android.view.Window;
import android.widget.ImageView;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.File;
import java.io.FileOutputStream;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** Opt-in diagnostics. No screenshots, dumpsys, or per-frame logs in measured windows. */
final class SceneFramePerformanceScenario {
    private static final long WINDOW_NS = 8_000_000_000L;
    private static final String[] COUNTERS = {"updates","update_ns","draws","draw_ns",
        "changed_tiles","tile_write_bytes","cpu_bitmap_write_bytes","arraycopy_bytes","unchanged_updates"};

    static void run(Instrumentation test, Bundle args) {
        Activity activity = null;
        Bundle result = new Bundle();
        try {
            activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            JSONObject output = new JSONObject();
            String mode = args.getString("scene_frame_perf", "real");
            output.put("mode", mode);
            output.put("clock", "System.nanoTime / Choreographer / FrameMetrics intended-vsync; nanoseconds");
            output.put("frame_metrics_ids", new JSONArray().put(0).put(1).put(2).put(3).put(4)
                .put(5).put(6).put(7).put(8).put(9).put(10).put(11));
            output.put("frame_metrics_row", "callback_nanoTime, callbackDroppedSinceLast, metrics[0..11]");
            output.put("limits", "draw_ns is UI recording time; tile_write_bytes is CPU bitmap mutation, not measured GPU transfer; FrameMetrics completion is not display presentation");
            if (mode.equals("real")) output.put("windows", real(test, activity));
            else if (mode.equals("ab")) output.put("windows", synthetic(test, activity));
            else throw new IllegalArgumentException("scene_frame_perf must be real or ab");
            JSONObject first = output.getJSONArray("windows").getJSONObject(0);
            int counterCount = first.has("counters") ? first.getJSONArray("counters").length()
                : first.getJSONArray("counters_by_drawable").getJSONArray(0).length();
            output.put("counter_fields", new JSONArray(Arrays.asList(Arrays.copyOf(COUNTERS,counterCount))));
            output.put("counter_schema_version", counterCount == 9 ? 2 : 1);
            output.put("unchanged_updates_available", counterCount == 9);
            File file = new File(test.getTargetContext().getExternalFilesDir(null), "scene-frame-perf-" + mode + ".json");
            try (FileOutputStream stream = new FileOutputStream(file)) {
                stream.write(output.toString().getBytes(StandardCharsets.UTF_8));
            }
            result.putString("stream", "Scene frame diagnostics saved: " + file + "\n");
        } catch (Throwable error) {
            result.putString("stream", "FAILED: " + android.util.Log.getStackTraceString(error));
            result.putString("error", error.toString());
        } finally {
            if (activity != null) { Activity target = activity; test.runOnMainSync(target::finish); test.waitForIdleSync(); }
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }

    private static JSONArray real(Instrumentation test, Activity activity) throws Exception {
        test.runOnMainSync(() -> invoke(activity, "startOpening",
            new Class<?>[]{Integer.class,String.class,String.class,int.class}, 0x1b995,"CO_01","",0));
        long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(180);
        boolean[] ready = {false};
        while (!ready[0] && System.nanoTime() < deadline) {
            test.runOnMainSync(() -> ready[0] = Integer.valueOf(0x1b995).equals(get(activity,"currentPc")) && get(activity,"waitId") != null);
            if (!ready[0]) Thread.sleep(100);
        }
        require(ready[0], "Original scene did not become ready");
        boundary("ready", "real-original-scene", System.nanoTime());
        Thread.sleep(2000);
        SceneFrameDrawable[] scene = new SceneFrameDrawable[1];
        test.runOnMainSync(() -> {
            scene[0] = (SceneFrameDrawable)((ImageView)get(activity,"background")).getDrawable();
            scene[0].setDiagnosticsEnabled(true);
            scene[0].resetDiagnostics();
        });
        JSONObject window;
        long[][] counts = new long[1][];
        try (Metrics capture = new Metrics(activity)) {
            test.runOnMainSync(() -> {
                capture.begin = System.nanoTime();
                boundary("begin", "real-original-scene", capture.begin);
            });
            Thread.sleep(8000);
            test.runOnMainSync(() -> {
                capture.end = System.nanoTime();
                counts[0] = scene[0].diagnosticsSnapshot();
                scene[0].setDiagnosticsEnabled(false);
                boundary("end", "real-original-scene", capture.end);
            });
            Thread.sleep(500); // Collect delayed callbacks; intended-vsync filters the window.
            window = capture.json("real-original-scene");
        }
        window.put("counters", longs(counts[0]));
        return new JSONArray().put(window);
    }

    private static JSONArray synthetic(Instrumentation test, Activity activity) throws Exception {
        JSONArray windows = new JSONArray();
        int windowIndex = 0;
        // ABBA order controls warmup/order effects. Every run gets new prewarmed images.
        for (String mode : new String[]{"mutable","immutable","immutable","mutable"}) {
            String name = "ab-" + (++windowIndex) + "-" + mode;
            int[][] pixels = {pattern(false), pattern(true)};
            SceneFrameDrawable[] scenes = new SceneFrameDrawable[2];
            SceneFrameDrawable[] selected = new SceneFrameDrawable[1];
            View[] view = new View[1];
            test.runOnMainSync(() -> {
                scenes[0] = new SceneFrameDrawable(activity.getResources(), pixels[0]);
                scenes[1] = new SceneFrameDrawable(activity.getResources(), pixels[1]);
                selected[0] = scenes[0];
                view[0] = new View(activity) {
                    @Override protected void onDraw(Canvas canvas) {
                        canvas.drawColor(0xff235785);
                        selected[0].setBounds(0,0,getWidth(),getHeight());
                        selected[0].draw(canvas);
                    }
                };
                activity.setContentView(view[0]);
            });
            // CPU pixel oracle stays outside the timed window, including the same mutable path.
            test.runOnMainSync(() -> {
                check(scenes[0], pixels[0]); check(scenes[1], pixels[1]);
                scenes[0].update(pixels[1]); check(scenes[0],pixels[1]);
                scenes[0].update(pixels[0]); check(scenes[0],pixels[0]);
            });
            CountDownLatch done = new CountDownLatch(1);
            long[][] ticks = new long[2048][3];
            int[] tickCount = {0};
            boolean[] overflow = {false};
            JSONObject window;
            try (Metrics capture = new Metrics(activity)) {
                boundary("ready", name, System.nanoTime());
                test.runOnMainSync(() -> Choreographer.getInstance().postFrameCallback(new Choreographer.FrameCallback() {
                    long start = -1;
                    int phase;
                    @Override public void doFrame(long frameTime) {
                        if (start < 0) start = frameTime;
                        long elapsed = frameTime - start;
                        boolean measured = elapsed >= 2_000_000_000L;
                        if (measured && capture.begin == Long.MAX_VALUE) {
                            capture.begin = frameTime;
                            for (SceneFrameDrawable scene : scenes) { scene.setDiagnosticsEnabled(true); scene.resetDiagnostics(); }
                            boundary("begin", name, capture.begin);
                        }
                        if (measured && frameTime - capture.begin >= WINDOW_NS) {
                            capture.end = frameTime;
                            for (SceneFrameDrawable scene : scenes) scene.setDiagnosticsEnabled(false);
                            boundary("end", name, capture.end);
                            done.countDown(); return;
                        }
                        int state = phase++ & 1;
                        if (mode.equals("mutable")) { scenes[0].update(pixels[state]); selected[0] = scenes[0]; }
                        else selected[0] = scenes[state];
                        view[0].invalidate();
                        if (measured) {
                            if (tickCount[0] == ticks.length) { overflow[0] = true; done.countDown(); return; }
                            long[] row = ticks[tickCount[0]++]; row[0] = frameTime; row[1] = System.nanoTime(); row[2] = state;
                        }
                        Choreographer.getInstance().postFrameCallback(this);
                    }
                }));
                require(done.await(20, TimeUnit.SECONDS), "Synthetic window timeout");
                require(!overflow[0], "Synthetic tick buffer overflow");
                Thread.sleep(500);
                window = capture.json(name);
            }
            long[][] count = new long[2][];
            test.runOnMainSync(() -> { count[0] = scenes[0].diagnosticsSnapshot(); count[1] = scenes[1].diagnosticsSnapshot(); });
            JSONArray tickRows = new JSONArray();
            for (int i = 0; i < tickCount[0]; i++) tickRows.put(longs(ticks[i]));
            window.put("ticks_frameTime_callbackEnd_state", tickRows);
            window.put("counters_by_drawable",new JSONArray().put(longs(count[0])).put(longs(count[1])));
            windows.put(window);
        }
        return windows;
    }

    private static int[] pattern(boolean alternate) {
        int[] pixels = new int[1280*720+2]; pixels[0] = 1280; pixels[1] = 720;
        Arrays.fill(pixels,2,pixels.length,0xff274a68);
        for(int y=254;y<259;y++) for(int x=254;x<259;x++) pixels[2+y*1280+x] = alternate ? 0xffe8179a : 0xff43bd21;
        return pixels;
    }
    private static void check(SceneFrameDrawable scene, int[] pixels) {
        Bitmap bitmap = scene.getBitmap(); int[] actual = new int[pixels.length-2];
        bitmap.getPixels(actual,0,1280,0,0,1280,720);
        require(Arrays.equals(actual,Arrays.copyOfRange(pixels,2,pixels.length)),"Synthetic CPU image mismatch");
    }

    private static final class Metrics implements AutoCloseable {
        final Window window;
        final HandlerThread thread = new HandlerThread("AdvHDFrameMetricsQA");
        final long[][] rows = new long[4096][14];
        int count;
        boolean overflow;
        volatile long begin = Long.MAX_VALUE, end = Long.MAX_VALUE;
        final Window.OnFrameMetricsAvailableListener listener = (window, metrics, dropped) -> {
            if (count == rows.length) { overflow = true; return; }
            long[] row = rows[count++]; row[0] = System.nanoTime(); row[1] = dropped;
            for (int id=0; id<=11; id++) row[id+2] = metrics.getMetric(id);
        };
        Metrics(Activity activity) {
            window = activity.getWindow(); thread.start();
            window.addOnFrameMetricsAvailableListener(listener,new Handler(thread.getLooper()));
        }
        JSONObject json(String name) throws Exception {
            // Barrier ensures callback writes preceding serialization are visible.
            CountDownLatch barrier = new CountDownLatch(1);
            int[] capturedCount = new int[1];
            boolean[] capturedOverflow = new boolean[1];
            new Handler(thread.getLooper()).post(() -> {
                capturedCount[0] = count; capturedOverflow[0] = overflow; barrier.countDown();
            });
            require(barrier.await(5,TimeUnit.SECONDS),"FrameMetrics barrier timeout");
            require(!capturedOverflow[0],"FrameMetrics buffer overflow");
            JSONArray selected = new JSONArray();
            for (int i=0;i<capturedCount[0];i++) if (rows[i][12]>=begin && rows[i][12]<end) selected.put(longs(rows[i]));
            require(selected.length()>0,"No FrameMetrics in intended-vsync window");
            return new JSONObject().put("name",name).put("begin_ns",begin).put("end_ns",end).put("frame_metrics",selected);
        }
        @Override public void close() throws Exception {
            window.removeOnFrameMetricsAvailableListener(listener); thread.quitSafely();
            thread.join(5000); require(!thread.isAlive(),"FrameMetrics thread did not stop");
        }
    }
    private static JSONArray longs(long[] values) { JSONArray out = new JSONArray(); for(long value:values) out.put(value); return out; }
    private static void boundary(String stage,String name,long timestamp) {
        android.util.Log.i("AdvHDQA", "scene frame benchmark " + stage + " name=" + name + " ns=" + timestamp);
    }
    private static Object get(Object target,String name) {
        try { Field field=MainActivity.class.getDeclaredField(name); field.setAccessible(true); return field.get(target); }
        catch(ReflectiveOperationException error) { throw new RuntimeException(error); }
    }
    private static Object invoke(Object target,String name,Class<?>[] types,Object... args) {
        try { Method method=MainActivity.class.getDeclaredMethod(name,types); method.setAccessible(true); return method.invoke(target,args); }
        catch(ReflectiveOperationException error) { throw new RuntimeException(error); }
    }
    private static void require(boolean ok,String message) { if(!ok) throw new AssertionError(message); }
}
