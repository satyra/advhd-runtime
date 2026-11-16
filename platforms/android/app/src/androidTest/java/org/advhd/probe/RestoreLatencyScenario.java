package org.advhd.probe;

import static org.advhd.probe.AfterScenario.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.view.ViewTreeObserver;
import android.widget.ImageView;
import android.widget.TextView;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.HashMap;
import java.util.Map;
import org.json.JSONObject;

/** Measures the first target draw without screenshots, pixel copies or frame hashes. */
final class RestoreLatencyScenario {
    static void run(Instrumentation test, Bundle args) {
        Bundle result = new Bundle();
        JSONObject evidence = new JSONObject();
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll()), oldSaves = new HashMap<>(saves.getAll());
        Activity activity = null;
        ImageView[] view = {null};
        ViewTreeObserver.OnDrawListener[] listener = {null};
        Throwable[] drawError = {null};
        long[] began = {0}, drawn = {0};
        Throwable failure = null;
        try {
            int slot = Integer.parseInt(args.getString("restore_latency"));
            String script = saves.getString(slot == 1 ? "script" : "slot_" + slot + "_script", "CO_01");
            activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            Activity a = activity;
            await(() -> (Boolean) main(test, () -> get(get(a, "titleMenu"), "inputEnabled")), 120000);
            main(test, () -> {
                Integer pc = (Integer) invoke(a, "checkpointPc", new Class<?>[]{int.class}, slot);
                require(pc != null, "Missing save slot " + slot);
                evidence.put("slot", slot).put("script", script).put("pc", pc);
                view[0] = (ImageView) get(a, "background");
                listener[0] = () -> {
                    if (drawn[0] != 0 || drawError[0] != null) return;
                    try {
                        String status = ((TextView) get(a, "status")).getText().toString();
                        if (status.startsWith("真实脚本") && pc.equals(get(a, "currentPc"))
                            && script.equals(get(a, "currentScript"))) drawn[0] = System.nanoTime();
                    } catch (Throwable error) { drawError[0] = error; }
                };
                view[0].getViewTreeObserver().addOnDrawListener(listener[0]);
                began[0] = System.nanoTime();
                invoke(a, "loadCheckpoint", new Class<?>[]{int.class}, slot);
                return null;
            });
            await(() -> (Boolean) main(test, () -> {
                if (drawError[0] != null) throw new AssertionError(drawError[0]);
                String status = ((TextView) get(a, "status")).getText().toString();
                require(!status.contains("失败") && !status.contains("Probe failed"), status);
                return drawn[0] != 0 && get(a, "restorePc") == null;
            }), 60000);
            evidence.put("first_draw_ms", (drawn[0] - began[0]) / 1_000_000.0)
                .put("limit", "First target View OnDraw after loadCheckpoint; excludes title startup and confirmation, not physical display timestamp");
            require(saves.getAll().equals(oldSaves), "Load changed saves");
        } catch (Throwable error) { failure = error; }
        finally {
            if (activity != null) {
                Activity a = activity;
                try { main(test, () -> {
                    if (view[0] != null && listener[0] != null && view[0].getViewTreeObserver().isAlive())
                        view[0].getViewTreeObserver().removeOnDrawListener(listener[0]);
                    invoke(a, "clearOpening"); a.finish(); return null;
                }); test.waitForIdleSync(); }
                catch (Throwable error) { if (failure == null) failure = error; else failure.addSuppressed(error); }
            }
            try {
                AutoSaveMarkerScenario.restore(settings, oldSettings);
                AutoSaveMarkerScenario.restore(saves, oldSaves);
                evidence.put("passed", failure == null);
                if (failure != null) evidence.put("error", android.util.Log.getStackTraceString(failure));
                Files.write(new File(test.getTargetContext().getExternalFilesDir(null), args.getString("latency_prefix") + ".json").toPath(), evidence.toString(2).getBytes(StandardCharsets.UTF_8));
            } catch (Throwable error) { if (failure == null) failure = error; else failure.addSuppressed(error); }
        }
        result.putString("stream", failure == null ? "RESTORE_LATENCY passed\n" : "RESTORE_LATENCY FAILED: " + android.util.Log.getStackTraceString(failure));
        test.finish(failure == null ? Activity.RESULT_OK : Activity.RESULT_CANCELED, result);
    }
}
