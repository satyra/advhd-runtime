package org.advhd.probe;

import static org.advhd.probe.AfterScenario.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.widget.TextView;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.HashMap;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONObject;

/** Real story measurements; no hashes, screenshots, device polling or input during the window. */
final class MotionPacingScenario {
    static void run(Instrumentation test, Bundle args) {
        Bundle result = new Bundle();
        String mode = args.getString("motion_pacing");
        String prefix = args.getString("motion_prefix", "round126-motion-" + mode);
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll());
        Map<String, ?> oldSaves = new HashMap<>(saves.getAll());
        JSONObject output = new JSONObject();
        Activity activity = null;
        Throwable failure = null;
        try {
            require("idle".equals(mode) || "advance".equals(mode) || "opening".equals(mode), "Unknown motion mode: " + mode);
            activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity a = activity;
            await(() -> (Boolean) main(test, () -> { checkStatus(a); return get(get(a, "titleMenu"), "inputEnabled"); }), 120000);
            if (!"opening".equals(mode)) {
                int slot = "idle".equals(mode) ? 0 : 7;
                int target = "idle".equals(mode) ? 20846 : 28024;
                main(test, () -> invoke(a, "loadCheckpoint", new Class<?>[]{int.class}, slot));
                await(() -> (Boolean) main(test, () -> {
                    checkStatus(a);
                    return "CO_01".equals(get(a, "currentScript")) && Integer.valueOf(target).equals(get(a, "currentPc"))
                        && get(a, "waitId") != null && !(Boolean) get(a, "animationWait")
                        && get(a, "restorePc") == null && !(Boolean) get(a, "restoringJournal");
                }), 120000);
                main(test, () -> invoke(a, "finishTextReveal"));
            }
            if ("idle".equals(mode)) Thread.sleep(2000);
            output.put("mode", mode).put("prefix", prefix)
                .put("requested_window_ms", "advance".equals(mode) ? 4000 : 8000)
                .put("clock", "System.nanoTime; FrameMetrics intended-vsync nanoseconds")
                .put("frame_metrics_row", "callback_nanoTime, callbackDroppedSinceLast, metrics[0..11]")
                .put("frame_metrics_ids", new JSONArray().put(0).put(1).put(2).put(3).put(4).put(5).put(6).put(7).put(8).put(9).put(10).put(11))
                .put("limits", "FrameMetrics samples only actual window drawing; callback count is not animation FPS or physical presentation. SF is collected externally after the end marker.");
            output.put("before", main(test, () -> observation(a)));
            output.put("refresh_rate_hz", main(test, () -> (double) a.getWindowManager().getDefaultDisplay().getRefreshRate()));
            int effectMode = settings.getInt("effect_speed", 0);
            int nativeEffectMode = effectMode & 255;
            output.put("effect_speed_present", settings.contains("effect_speed")).put("effect_speed_setting", effectMode)
                .put("effect_speed_native_u8", nativeEffectMode)
                .put("effect_rate", nativeEffectMode == 1 ? 0.33 : nativeEffectMode == 2 ? 1e-6 : 1.0)
                .put("effect_rate_source", "scene_effect_rate(nativeEffectSpeed u8 mode); settings unchanged");
            try (SceneFramePerformanceScenario.Metrics metrics = new SceneFramePerformanceScenario.Metrics(a)) {
                main(test, () -> {
                    output.put("runtime_stats_begin", new JSONObject(android.os.Debug.getRuntimeStats()));
                    metrics.begin = System.nanoTime();
                    android.util.Log.i("AdvHDQA", "round126 motion begin name=" + prefix + " ns=" + metrics.begin);
                    if ("opening".equals(mode)) invoke(a, "startGame");
                    else if ("advance".equals(mode)) require(((TextView) get(a, "subtitle")).performClick(), "Real subtitle click was not handled");
                    return null;
                });
                Thread.sleep("advance".equals(mode) ? 4000 : 8000);
                main(test, () -> {
                    metrics.end = System.nanoTime();
                    android.util.Log.i("AdvHDQA", "round126 motion end name=" + prefix + " ns=" + metrics.end);
                    output.put("runtime_stats_end", new JSONObject(android.os.Debug.getRuntimeStats()));
                    return null;
                });
                // Keep the real surface alive for the host's one SF tail capture.
                Thread.sleep(1000);
                output.put("window", metrics.json(prefix));
                output.put("after_window", main(test, () -> observation(a)));
                main(test, () -> {
                    checkStatus(a);
                    if ("idle".equals(mode)) require(Integer.valueOf(20846).equals(get(a, "currentPc")), "Idle window advanced the text page");
                    return null;
                });
            }
            if ("advance".equals(mode)) {
                long[] reached = {0};
                // The measured window remains fixed even when slow rendering
                // makes the natural sequence take longer. No extra input.
                await(() -> (Boolean) main(test, () -> {
                    checkStatus(a);
                    boolean done = "CO_01".equals(get(a, "currentScript"))
                        && Integer.valueOf(28782).equals(get(a, "currentPc")) && get(a, "waitId") != null
                        && !(Boolean) get(a, "animationWait");
                    if (done) reached[0] = System.nanoTime();
                    return done;
                }), 30000);
                output.put("natural_arrival_ns", reached[0])
                    .put("natural_elapsed_from_begin_ms", (reached[0] - output.getJSONObject("window").getLong("begin_ns")) / 1_000_000.0)
                    .put("natural_arrival_observation", "First detected outside measured window; polling interval 100ms");
            }
            output.put("after", main(test, () -> observation(a)));
            require(saves.getAll().equals(oldSaves), "Motion measurement changed saved records");
        } catch (Throwable error) { failure = error; }
        finally {
            if (activity != null) {
                final Activity a = activity;
                try { main(test, () -> { try { invoke(a, "clearOpening"); } finally { a.finish(); } return null; }); test.waitForIdleSync(); }
                catch (Throwable error) { if (failure == null) failure = error; else failure.addSuppressed(error); }
            }
            try { AutoSaveMarkerScenario.restore(settings, oldSettings); }
            catch (Throwable error) { if (failure == null) failure = error; else failure.addSuppressed(error); }
            try { AutoSaveMarkerScenario.restore(saves, oldSaves); }
            catch (Throwable error) { if (failure == null) failure = error; else failure.addSuppressed(error); }
            try {
                output.put("passed", failure == null);
                if (failure != null) output.put("error", android.util.Log.getStackTraceString(failure));
                Files.write(new File(test.getTargetContext().getExternalFilesDir(null), prefix + ".json").toPath(), output.toString(2).getBytes(StandardCharsets.UTF_8));
            } catch (Throwable error) { if (failure == null) failure = error; else failure.addSuppressed(error); }
        }
        if (failure != null) result.putString("error", android.util.Log.getStackTraceString(failure));
        result.putString("stream", failure == null ? "MOTION_PACING passed mode=" + mode + " prefix=" + prefix + "\n"
            : "MOTION_PACING FAILED mode=" + mode + ": " + android.util.Log.getStackTraceString(failure));
        test.finish(failure == null ? Activity.RESULT_OK : Activity.RESULT_CANCELED, result);
    }
    private static JSONObject observation(Activity a) throws Exception {
        return new JSONObject().put("script", get(a, "currentScript")).put("pc", get(a, "currentPc"))
            .put("status", ((TextView) get(a, "status")).getText().toString())
            .put("animation_wait", get(a, "animationWait")).put("restore_pc", get(a, "restorePc"))
            .put("wait_id", get(a, "waitId"));
    }
    private static void checkStatus(Activity a) throws Exception {
        String status = ((TextView) get(a, "status")).getText().toString();
        require(!status.contains("失败") && !status.contains("Probe failed"), status);
    }
}
