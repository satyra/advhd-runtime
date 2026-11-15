package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.os.SystemClock;
import android.widget.TextView;
import java.io.File;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.HashMap;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONObject;

/** Exercises real subtitle clicks after loading the unchanged user slot 7. */
final class TransitionInputRestoreScenario {
    private static final int[] PAGES = {28782, 28859, 29193, 29790, 29899, 30020};

    static void run(Instrumentation test, Bundle args) {
        Bundle result = new Bundle();
        String mode = args.getString("transition_restore");
        String prefix = args.getString("transition_prefix", "round124-transition");
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll());
        Map<String, ?> oldSaves = new HashMap<>(saves.getAll());
        JSONObject evidence = new JSONObject();
        JSONArray pages = new JSONArray();
        boolean[] clicked = {false};
        boolean[] animationObserved = {false};
        long started = SystemClock.elapsedRealtime();
        long deadline = started + 120000;
        Activity activity = null;
        try {
            AfterScenario.require("click".equals(mode) || "natural".equals(mode), "Unknown transition_restore: " + mode);
            AfterScenario.require(saves.getInt("slot_7_pc", -1) == 28024 && "CO_01".equals(saves.getString("slot_7_script", "CO_01")), "Slot 7 must remain CO_01:28024");
            activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity a = activity;
            while (true) {
                checkDeadline(deadline);
                boolean ready = (Boolean) AfterScenario.main(test, () -> {
                    checkStatus(a);
                    return AfterScenario.get(AfterScenario.get(a, "titleMenu"), "inputEnabled");
                });
                if (ready) break;
                Thread.sleep(5);
            }
            AfterScenario.main(test, () -> AfterScenario.invoke(a, "loadCheckpoint", new Class<?>[]{int.class}, 7));
            pages.put(awaitPage(test, a, 28024, mode, clicked, animationObserved, deadline));
            clickText(test, a);
            for (int pc : PAGES) {
                pages.put(awaitPage(test, a, pc, mode, clicked, animationObserved, deadline));
                if (pc != PAGES[PAGES.length - 1]) clickText(test, a);
            }
            AfterScenario.require(!"click".equals(mode) || clicked[0], "Missed the real CO_01:28456 animation input boundary");
            AfterScenario.require(saves.getAll().equals(oldSaves), "Loading/advancing changed original save preferences");
            evidence.put("passed", true);
            result.putString("stream", "TRANSITION_RESTORE passed mode=" + mode + " pages=" + pages.length() + " animation_clicked=" + clicked[0] + "\n");
        } catch (Throwable error) {
            fail(result, "mode=" + mode, error);
        } finally {
            if (activity != null) {
                final Activity a = activity;
                try { AfterScenario.main(test, () -> { AfterScenario.invoke(a, "clearOpening"); return null; }); }
                catch (Throwable error) { fail(result, "clearOpening", error); }
                try { AfterScenario.main(test, () -> { a.finish(); return null; }); test.waitForIdleSync(); }
                catch (Throwable error) { fail(result, "finish", error); }
            }
            try { AutoSaveMarkerScenario.restore(settings, oldSettings); }
            catch (Throwable error) { fail(result, "restore settings", error); }
            try { AutoSaveMarkerScenario.restore(saves, oldSaves); }
            catch (Throwable error) { fail(result, "restore saves", error); }
            try {
                evidence.put("mode", mode).put("pages", pages).put("animation_clicked", clicked[0])
                    .put("animation_observed", animationObserved[0]).put("total_ms", SystemClock.elapsedRealtime() - started)
                    .put("passed", !result.containsKey("error"));
                if (result.containsKey("error")) evidence.put("error", result.getString("error"));
                Files.write(new File(test.getTargetContext().getExternalFilesDir(null), prefix + ".json").toPath(), evidence.toString(2).getBytes(StandardCharsets.UTF_8));
            } catch (Throwable error) { fail(result, "write evidence", error); }
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }

    private static JSONObject awaitPage(Instrumentation test, Activity a, int expectedPc, String mode,
            boolean[] clicked, boolean[] animationObserved, long deadline) throws Exception {
        while (true) {
            checkDeadline(deadline);
            JSONObject page = (JSONObject) AfterScenario.main(test, () -> {
                checkStatus(a);
                boolean targetAnimation = "CO_01".equals(AfterScenario.get(a, "currentScript"))
                    && Integer.valueOf(28456).equals(AfterScenario.get(a, "currentPc"))
                    && (Boolean) AfterScenario.get(a, "animationWait") && AfterScenario.get(a, "waitId") != null;
                if (targetAnimation) {
                    animationObserved[0] = true;
                    if ("click".equals(mode) && !clicked[0]) {
                        clicked[0] = true;
                        ((TextView) AfterScenario.get(a, "subtitle")).performClick();
                        checkStatus(a);
                    }
                }
                if (!Integer.valueOf(expectedPc).equals(AfterScenario.get(a, "currentPc"))
                        || AfterScenario.get(a, "waitId") == null || (Boolean) AfterScenario.get(a, "animationWait")
                        || AfterScenario.get(a, "restorePc") != null || (Boolean) AfterScenario.get(a, "restoringJournal")
                        || (Boolean) AfterScenario.get(a, "callbackCheckpointBlocked")) return null;
                AfterScenario.require("CO_01".equals(AfterScenario.get(a, "currentScript")), "Different script at expected text PC");
                if ((Boolean) AfterScenario.get(a, "sessionRequiresJournal")
                        && (AfterScenario.get(a, "checkpointImage") == null
                            || !((String) AfterScenario.get(a, "checkpointJournal")).contains("T:CO_01:" + expectedPc + ":"))) return null;
                AfterScenario.invoke(a, "finishTextReveal");
                String text = ((TextView) AfterScenario.get(a, "subtitle")).getText().toString();
                AfterScenario.require(!text.isEmpty(), "Empty text at CO_01:" + expectedPc);
                Bitmap frame = AfterScenario.checkpointFrame(a);
                AfterScenario.require(frame.getWidth() == 1280 && frame.getHeight() == 720, "Unexpected checkpoint dimensions");
                int[] pixels = new int[frame.getWidth() * frame.getHeight()];
                frame.getPixels(pixels, 0, frame.getWidth(), 0, 0, frame.getWidth(), frame.getHeight());
                ByteBuffer bytes = ByteBuffer.allocate(pixels.length * 4).order(ByteOrder.LITTLE_ENDIAN);
                bytes.asIntBuffer().put(pixels);
                return new JSONObject().put("script", "CO_01").put("pc", expectedPc).put("text", text)
                    .put("argb_sha256", sha(bytes.array())).put("frame_source", "checkpointFrame");
            });
            if (page != null) return page;
            Thread.sleep(5);
        }
    }

    private static void clickText(Instrumentation test, Activity a) {
        AfterScenario.main(test, () -> {
            checkStatus(a);
            AfterScenario.invoke(a, "finishTextReveal");
            AfterScenario.require(((TextView) AfterScenario.get(a, "subtitle")).performClick(), "Subtitle click was not handled");
            checkStatus(a);
            return null;
        });
    }
    private static void checkStatus(Activity a) throws Exception {
        String status = ((TextView) AfterScenario.get(a, "status")).getText().toString();
        AfterScenario.require(!status.contains("失败") && !status.contains("Probe failed"), status);
    }
    private static void checkDeadline(long deadline) {
        AfterScenario.require(SystemClock.elapsedRealtime() < deadline, "Transition restore exceeded total 120s deadline");
    }
    private static String sha(byte[] bytes) throws Exception {
        StringBuilder out = new StringBuilder();
        for (byte value : MessageDigest.getInstance("SHA-256").digest(bytes)) out.append(String.format(java.util.Locale.ROOT, "%02x", value & 255));
        return out.toString();
    }
    private static void fail(Bundle result, String stage, Throwable error) {
        String detail = stage + ": " + android.util.Log.getStackTraceString(error);
        result.putString("error", detail);
        result.putString("stream", "TRANSITION_RESTORE FAILED " + detail);
    }
}
