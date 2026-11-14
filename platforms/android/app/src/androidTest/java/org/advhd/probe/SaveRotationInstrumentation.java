package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.widget.ImageView;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Map;

/** Runs against the real Android preference store and restores its test slots. */
public final class SaveRotationInstrumentation extends Instrumentation {
    private Bundle arguments;
    @Override public void onCreate(Bundle arguments) { super.onCreate(arguments); this.arguments = arguments; start(); }

    @Override public void onStart() {
        if (arguments != null && arguments.containsKey("legacy_clear_journal")) { LegacyCaptureClearScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("audit_name")) { AuditRegressionScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("original_transition_timer_stage")) { OriginalTransitionTimerScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("phase_capability_stage")) { PhaseCapabilityScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("scene_phase_kind")) { ScenePhaseCheckpointScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("phase_save_stage")) { PhaseCheckpointScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("callback_parallel_kind")) { CallbackParallelScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("window_clock_kind")) { WindowClockScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("parallel_callback_opening_archive")) { ParallelCallbackScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("marker_journal_phase")) { MarkerJournalScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("cross_wait_callback")) { CrossWaitScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("callback_pna_wait_opening_archive")) { CallbackPnaWaitScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("after_phase")) { AfterScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("gallery_animation")) { GalleryScenario.runAnimation(this); return; }
        if (arguments != null && arguments.containsKey("gallery_phase")) { GalleryScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("pure_pna_opening_archive")) { PurePnaInputScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("pna_input_opening_archive")) { PnaInputScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("scene_frame_perf")) { SceneFramePerformanceScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("natural_text_opening_archive")) { NaturalTextScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("timer_only_opening_archive")) { TimerOnlyInputScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("mixed_opening_archive")) { MixedAnimationTimerScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("multi_opening_archive")) { MultiAnimationScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("natural_marker_opening_archive")) { NaturalAnimationMarkerScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("pure_opening_archive")) { PureAnimationScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("callback_opening_archive")) { CallbackInputScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("scene_tiles")) { SceneFrameScenario.run(this); return; }
        if (arguments != null && arguments.containsKey("scene_tiles_gpu")) { SceneFrameScenario.runGpu(this); return; }
        if (arguments != null && (arguments.containsKey("idle_prepare_only") || arguments.containsKey("idle_restore") || arguments.containsKey("idle_animation"))) { IdleAnimationScenario.run(this,arguments); return; }
        if (arguments != null && (arguments.containsKey("text_style") || arguments.containsKey("text_style_prepare_only") || arguments.containsKey("text_style_restore"))) { TextStyleScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("marker_cold_restore")) { AutoSaveMarkerColdScenario.run(this); return; }
        if (arguments != null && arguments.containsKey("associated_pan")) { PanAudioScenario.run(this); return; }
        if (arguments != null && arguments.containsKey("mouse_cursor")) { MouseCursorScenario.run(this); return; }
        if (arguments != null && (arguments.containsKey("marker_archive") || arguments.containsKey("pna_idle_archive"))) { AutoSaveMarkerScenario.run(this, arguments); return; }
        Bundle result = new Bundle();
        SharedPreferences saves = getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> before = new HashMap<>(saves.getAll());
        Activity activity = null;
        try {
            activity = startActivitySync(new Intent(getTargetContext(), MainActivity.class)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity target = activity;
            ArrayList<Map<String, Object>> records = new ArrayList<>();
            ArrayList<Map<String, Object>> quickRecords = new ArrayList<>();
            runOnMainSync(() -> {
                try {
                    Field background = MainActivity.class.getDeclaredField("background");
                    background.setAccessible(true);
                    ((ImageView) background.get(target)).setImageBitmap(
                            Bitmap.createBitmap(1280, 720, Bitmap.Config.ARGB_8888));
                    Method write = MainActivity.class.getDeclaredMethod("writeCheckpoint",
                            int.class, int.class, String.class, String.class, boolean.class, int.class);
                    write.setAccessible(true);
                    for (int index = 0; index < 6; index++) {
                        write.invoke(target, 201, 169, "CO_11_SELECT", "Rotation QA " + index, true, index + 1);
                        records.add(record(saves.getAll(), 201));
                    }
                    for (int index = 0; index < 6; index++) {
                        write.invoke(target, 0, 169, "CO_11_SELECT", "Quick rotation QA " + index, true, 0);
                        quickRecords.add(record(saves.getAll(), 0));
                    }
                } catch (ReflectiveOperationException error) { throw new RuntimeException(error); }
            });
            Map<String, ?> after = saves.getAll();
            for (int index = 0; index < 5; index++) {
                require(record(after, 201 + index).equals(records.get(5 - index)),
                        "Automatic slot " + index + " did not preserve all fields");
            }
            for (int index = 0; index < 5; index++) {
                require(record(after, index == 0 ? 0 : 100 + index).equals(quickRecords.get(5 - index)),
                        "Quick slot " + index + " did not preserve all fields");
            }
            require(record(after, 105).equals(record(before, 105)), "A quick sixth slot was created");
            require(record(after, 206).equals(record(before, 206)), "An automatic sixth slot was created");
            require(withoutAutomatic(after).equals(withoutAutomatic(before)), "Other save records changed");
            result.putString("stream", "Six automatic and six quick writes each retained exactly the newest five complete records; other saves were unchanged.\n");
        } catch (Throwable error) {
            result.putString("stream", "FAILED: " + error + "\n");
            result.putString("error", error.toString());
        } finally {
            SharedPreferences.Editor restore = saves.edit();
            for (String key : saves.getAll().keySet()) if (automatic(key)) restore.remove(key);
            for (Map.Entry<String, ?> entry : before.entrySet()) {
                if (!automatic(entry.getKey())) continue;
                Object value = entry.getValue();
                if (value instanceof String) restore.putString(entry.getKey(), (String) value);
                else if (value instanceof Integer) restore.putInt(entry.getKey(), (Integer) value);
                else if (value instanceof Long) restore.putLong(entry.getKey(), (Long) value);
                else throw new AssertionError("Unexpected automatic save field type: " + entry.getKey());
            }
            require(restore.commit(), "Could not restore automatic records after test");
            require(saves.getAll().equals(before), "Save records differed after cleanup");
            if (activity != null) { final Activity target = activity; runOnMainSync(target::finish); }
        }
        finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }

    private static boolean automatic(String key) { return key.matches("slot_(20[1-5]|0|10[1-4])_.*"); }
    private static Map<String, Object> record(Map<String, ?> all, int slot) {
        Map<String, Object> record = new HashMap<>();
        String prefix = "slot_" + slot + "_";
        for (Map.Entry<String, ?> entry : all.entrySet()) {
            if (entry.getKey().startsWith(prefix)) record.put(entry.getKey().substring(prefix.length()), entry.getValue());
        }
        return record;
    }
    private static Map<String, Object> withoutAutomatic(Map<String, ?> all) {
        Map<String, Object> result = new HashMap<>();
        for (Map.Entry<String, ?> entry : all.entrySet()) if (!automatic(entry.getKey())) result.put(entry.getKey(), entry.getValue());
        return result;
    }
    private static void require(boolean condition, String message) { if (!condition) throw new AssertionError(message); }
}
