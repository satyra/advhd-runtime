package org.advhd.probe;

import static org.advhd.probe.AfterScenario.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.widget.TextView;
import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;

/** Real slot0 motion exercises JNI ownership; this is not a timing benchmark. */
final class FrameTransportScenario {
    static void run(Instrumentation test, Bundle args) {
        Bundle result = new Bundle();
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll());
        Map<String, ?> oldSaves = new HashMap<>(saves.getAll());
        Activity activity = null;
        Throwable failure = null;
        try {
            activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity a = activity;
            await(() -> (Boolean) main(test, () -> { checkStatus(a); return get(get(a, "titleMenu"), "inputEnabled"); }), 120000);
            load(test, a);
            int[] first = observeMotion(test, a, null);
            main(test, () -> {
                invoke(a, "clearOpening");
                require(get(a, "frameScratch") == null, "Stopped session retained frame scratch");
                return null;
            });
            load(test, a);
            observeMotion(test, a, first);
            require(saves.getAll().equals(oldSaves), "Frame transport test changed saved records");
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
        }
        if (failure != null) result.putString("error", android.util.Log.getStackTraceString(failure));
        result.putString("stream", failure == null
            ? "FRAME_TRANSPORT passed: slot0 wrong-length buffer was replaced without mutation, distinct motion frames reused one array, independent snapshot copy stayed exact (existing checkpoint additionally checked when present), restart allocated a new scratch.\n"
            : "FRAME_TRANSPORT FAILED: " + android.util.Log.getStackTraceString(failure));
        test.finish(failure == null ? Activity.RESULT_OK : Activity.RESULT_CANCELED, result);
    }

    private static void load(Instrumentation test, Activity a) throws Exception {
        main(test, () -> invoke(a, "loadCheckpoint", new Class<?>[]{int.class}, 0));
        await(() -> (Boolean) main(test, () -> {
            checkStatus(a);
            return "CO_01".equals(get(a, "currentScript")) && Integer.valueOf(20846).equals(get(a, "currentPc"))
                && get(a, "waitId") != null && !(Boolean) get(a, "animationWait")
                && get(a, "restorePc") == null && !(Boolean) get(a, "restoringJournal");
        }), 120000);
        main(test, () -> invoke(a, "finishTextReveal"));
        awaitCheckpoint(test, a);
        int[] wrong = {0x13579bdf, 0x2468ace0, 0x10203040};
        int[] untouched = wrong.clone();
        main(test, () -> { set(a, "frameScratch", wrong); return null; });
        await(() -> (Boolean) main(test, () -> {
            checkStatus(a);
            require(Arrays.equals(wrong, untouched), "JNI modified rejected wrong-length buffer");
            int[] replacement = (int[]) get(a, "frameScratch");
            if (replacement == wrong) return false;
            require(replacement != null && replacement.length > 2
                && replacement.length == replacement[0] * replacement[1] + 2, "JNI returned incomplete replacement array");
            return true;
        }), 30000);
    }

    private static int[] observeMotion(Instrumentation test, Activity a, int[] previousSession) throws Exception {
        Object[] start = (Object[]) main(test, () -> {
            int[] scratch = (int[]) get(a, "frameScratch");
            Bitmap checkpoint = (Bitmap) get(a, "checkpointImage");
            require(scratch != null && scratch.length == scratch[0] * scratch[1] + 2, "Missing complete frame scratch");
            require(scratch != previousSession, "New session reused stopped session scratch");
            // Ordinary snapshot saves may legitimately use the live CPU bitmap.
            // Freeze an independent save-style copy without changing app state.
            Bitmap copy = checkpointFrame(a).copy(Bitmap.Config.ARGB_8888, false);
            android.util.Log.i("AdvHDQA", "FRAME_TRANSPORT snapshot_copy=true existing_checkpoint=" + (checkpoint != null));
            return new Object[]{scratch, scratch.clone(), checkpoint, checkpoint == null ? null : pixels(checkpoint), copy, pixels(copy)};
        });
        int[] scratch = (int[]) start[0];
        int[][] last = {(int[]) start[1]};
        Bitmap checkpoint = (Bitmap) start[2];
        int[] frozen = (int[]) start[3];
        Bitmap copy = (Bitmap) start[4];
        int[] copied = (int[]) start[5];
        int[] changes = {0};
        await(() -> (Boolean) main(test, () -> {
            checkStatus(a);
            require(Integer.valueOf(20846).equals(get(a, "currentPc")), "Motion test advanced page");
            require(get(a, "frameScratch") == scratch, "Same-size motion allocated a different array");
            require(Arrays.equals(copied, pixels(copy)), "Independent snapshot copy changed during motion");
            if (checkpoint != null) require(get(a, "checkpointImage") == checkpoint
                && Arrays.equals(frozen, pixels(checkpoint)), "Existing frozen checkpoint changed during motion");
            if (!Arrays.equals(last[0], scratch)) {
                last[0] = scratch.clone();
                changes[0]++;
            }
            return changes[0] >= 3;
        }), 30000);
        copy.recycle();
        return scratch;
    }

    private static int[] pixels(Bitmap bitmap) {
        int[] result = new int[bitmap.getWidth() * bitmap.getHeight()];
        bitmap.getPixels(result, 0, bitmap.getWidth(), 0, 0, bitmap.getWidth(), bitmap.getHeight());
        return result;
    }
    private static void checkStatus(Activity a) throws Exception {
        String status = ((TextView) get(a, "status")).getText().toString();
        require(!status.contains("失败") && !status.contains("Probe failed"), status);
    }
}
