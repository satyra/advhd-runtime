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
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONObject;

/** Cold processes are owned by the external QA driver; this class never force-stops the app. */
final class StateSnapshotScenario {
    private static final String LEGACY_SHA = "68ed1ab41e7c24e46d346b9e6f8ee7754efcbb5629ee1928ee1e2738c94277d2";

    static void run(Instrumentation test, Bundle args) {
        Bundle result = new Bundle();
        String phase = args.getString("state_snapshot");
        if (phase.equals("lifecycle")) { lifecycle(test, args); return; }
        String prefix = args.getString("state_prefix", "round122-state");
        boolean openingInput = Boolean.parseBoolean(args.getString("state_opening_input", "false"));
        int testSlot = Integer.parseInt(args.getString("state_slot", "93"));
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll());
        Map<String, ?> oldSaves = new HashMap<>(saves.getAll());
        JSONObject evidence = new JSONObject();
        JSONArray pages = new JSONArray();
        Activity activity = null;
        boolean preserveNewSlot = false;
        long started = 0;
        try {
            boolean continuation = phase.startsWith("continuation-") || phase.equals("new-save") || phase.equals("new-hit");
            boolean create = phase.equals("legacy-create") || phase.equals("continuation-create"), newSave = phase.equals("new-save");
            boolean newHit = phase.equals("new-hit"), fault = phase.endsWith("-fault");
            evidence.put("opening_input", newSave && openingInput);
            AfterScenario.require(create || newSave || newHit || fault || phase.equals("legacy-hit") || phase.equals("continuation-hit") || phase.equals("continuation-fault"), "Unknown snapshot phase " + phase);
            AfterScenario.require(testSlot >= 91 && testSlot <= 94, "Use an isolated QA slot 91..94");
            if (newSave) AfterScenario.require(record(oldSaves, testSlot).isEmpty(), "QA slot occupied: " + testSlot);
            int slot = newHit ? testSlot : phase.startsWith("continuation-") ? Integer.parseInt(args.getString("state_source_slot", "0")) : 6;
            String key = slot == 1 ? "" : "slot_" + slot + "_";
            int expectedPc = saves.getInt(key + "pc", -1);
            String expectedScript = saves.getString(key + "script", "CO_01");
            AfterScenario.require(newSave || (expectedPc >= 0 && !expectedScript.isEmpty()), "Missing checkpoint " + slot);
            if (!newHit && !continuation) AfterScenario.require(expectedPc == 16036 && expectedScript.equals("ANNA_1_11"), "Original slot6 target changed");
            if (newHit) {
                AfterScenario.require(saves.contains(key + "cache_id"), "New save has no snapshot identity");
                evidence.put("saved_journal_empty", saves.getString(key + "journal", "").isEmpty());
            }
            activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity a = activity;
            AfterScenario.await(() -> (Boolean) AfterScenario.main(test, () -> AfterScenario.get(AfterScenario.get(a, "titleMenu"), "inputEnabled")), 120000);
            started = SystemClock.elapsedRealtime();
            long timeout = Long.parseLong(args.getString("state_timeout_ms", create || fault ? "1200000" : "60000"));
            AfterScenario.main(test, () -> newSave ? AfterScenario.invoke(a, "startGame") : AfterScenario.invoke(a, "loadCheckpoint", new Class<?>[]{int.class}, slot));
            Sample target = awaitPage(test, a, null, started + timeout, newSave && openingInput);
            if (newSave) { expectedPc = target.row.getInt("pc"); expectedScript = target.row.getString("script"); }
            evidence.put("restore_ms", SystemClock.elapsedRealtime() - started);
            AfterScenario.require(target.row.getInt("pc") == expectedPc && target.row.getString("script").equals(expectedScript), "Restore exposed a different first T: " + target.row);
            if (!newHit && !continuation) AfterScenario.require(target.row.getString("argb_sha256").equals(LEGACY_SHA), "Original slot6 atomic frame differs: " + target.row);
            File output = test.getTargetContext().getExternalFilesDir(null);
            Files.write(new File(output, prefix + "-" + phase + "-target.argb").toPath(), target.raw);
            pages.put(target.row);
            List<String> restoreEvents = events(test, a);
            evidence.put("restore_events", new JSONArray(restoreEvents));
            if (create || fault) {
                AfterScenario.require(!has(restoreEvents, "SNAPSHOT_HIT"), "Expected full replay, but cache was hit");
                if (fault) AfterScenario.require(has(restoreEvents, "CACHE_ERROR"), "Missing explicit corrupt-cache fallback event");
            } else if (!newSave) {
                AfterScenario.require(has(restoreEvents, "SNAPSHOT_HIT"), "Cold restore did not report SNAPSHOT_HIT");
                for (String event : restoreEvents) if (event.startsWith("SNAPSHOT_HIT\t")) AfterScenario.require(event.split("\\t")[1].equals(expectedScript), "Snapshot resumed from a different script instead of the deep target: " + event);
            }
            if (create || fault) waitReady(test, a, 0, 60000, evidence, fault);
            if (newSave) {
                AfterScenario.awaitCheckpoint(test, a);
                AfterScenario.await(() -> (Boolean) AfterScenario.main(test, () -> ((String) AfterScenario.get(a, "checkpointJournal")).startsWith("J11;")), 10000);
                String freshJournal = (String) AfterScenario.main(test, () -> AfterScenario.get(a, "checkpointJournal"));
                AfterScenario.require(freshJournal.startsWith("J11;"), "Fresh session did not produce a current J11 scope: " + freshJournal);
                evidence.put("fresh_scope", freshJournal);
                final int before = events(test, a).size();
                AfterScenario.main(test, () -> { AfterScenario.invoke(a, "finishTextReveal"); AfterScenario.invoke(a, "saveCheckpoint", new Class<?>[]{int.class}, testSlot); return null; });
                AfterScenario.require(saves.getInt("slot_" + testSlot + "_pc", -1) == expectedPc, "QA checkpoint was not saved");
                String id = saves.getString("slot_" + testSlot + "_cache_id", "");
                java.util.UUID.fromString(id);
                String savedJournal = saves.getString("slot_" + testSlot + "_journal", "");
                evidence.put("saved_journal_empty", savedJournal.isEmpty());
                AfterScenario.require(savedJournal.isEmpty() || savedJournal.startsWith("J11;"), "New save retained an obsolete journal scope");
                waitReady(test, a, before, 60000, evidence, false);
                evidence.put("new_record", new JSONObject(record(saves.getAll(), testSlot)));

            }
            if (newHit) {
                JSONArray savedPages = new JSONArray(new String(Files.readAllBytes(new File(output, prefix + "-new-baseline.json").toPath()), StandardCharsets.UTF_8));
                JSONObject baseline = savedPages.getJSONObject(0);
                compare(baseline, target.row);
                compareWindowExact(baseline, target.row);
            }
            if (continuation) {
                Integer previous = expectedPc;
                // New J11 saves cover six verified stable text boundaries; slot0 covers nine.
                int advances = newSave || newHit ? 5 : 8;
                for (int page = 1; page <= advances; page++) {
                    AfterScenario.main(test, () -> { AfterScenario.invoke(a, "finishTextReveal"); ((TextView) AfterScenario.get(a, "subtitle")).performClick(); return null; });
                    Sample next = awaitPage(test, a, previous, SystemClock.elapsedRealtime() + 60000);
                    pages.put(next.row); previous = next.row.getInt("pc");
                }
            } else {
                // The verified slot6 target is ANNA's final text, followed directly by TITLE.
                AfterScenario.main(test, () -> { AfterScenario.invoke(a, "finishTextReveal"); ((TextView) AfterScenario.get(a, "subtitle")).performClick(); return null; });
                AfterScenario.await(() -> (Boolean) AfterScenario.main(test, () -> ((android.view.View) AfterScenario.get(a, "titleMenu")).getVisibility() == android.view.View.VISIBLE && (Boolean) AfterScenario.get(AfterScenario.get(a, "titleMenu"), "inputEnabled")), 60000);
                pages.put(new JSONObject().put("event", "TITLE"));
            }
            File baselineFile = new File(output, prefix + (continuation ? "-continuation-" + slot : "") + "-baseline.json");
            if (newSave) Files.write(new File(output, prefix + "-new-baseline.json").toPath(), pages.toString().getBytes(StandardCharsets.UTF_8));
            if (newSave || newHit) baselineFile = new File(output, prefix + "-new-baseline.json");
            if (create) Files.write(baselineFile.toPath(), pages.toString().getBytes(StandardCharsets.UTF_8));
            else {
                JSONArray baseline = new JSONArray(new String(Files.readAllBytes(baselineFile.toPath()), StandardCharsets.UTF_8));
                AfterScenario.require(baseline.length() == pages.length(), "Baseline page count differs");
                for (int i = 0; i < pages.length(); i++) compare(baseline.getJSONObject(i), pages.getJSONObject(i));
                if (!newSave && !fault) compareWindowExact(baseline.getJSONObject(0), pages.getJSONObject(0));
                if (fault) Files.write(baselineFile.toPath(), pages.toString().getBytes(StandardCharsets.UTF_8));
            }
            AfterScenario.require(record(saves.getAll(), 6).equals(record(oldSaves, 6)), "Original slot6 changed");
            if (!newSave) AfterScenario.require(saves.getAll().equals(oldSaves), "Loading/advancing changed original save preferences");
            int activePixelSamples = 0; for (int i = 0; i < pages.length(); i++) if (pages.getJSONObject(i).has("pixel_comparison")) activePixelSamples++;
            evidence.put("active_pixels_not_compared", activePixelSamples);
            preserveNewSlot = newSave;
            evidence.put("passed", true);
            result.putString("stream", "STATE_SNAPSHOT passed phase=" + phase + " restore_ms=" + evidence.getLong("restore_ms") + " pages=" + pages.length() + " active_pixels_not_compared=" + activePixelSamples + "\n");
        } catch (Throwable error) {
            result.putString("error", error.toString());
            result.putString("stream", "STATE_SNAPSHOT FAILED phase=" + phase + ": " + android.util.Log.getStackTraceString(error));
        } finally {
            try {
                if (activity != null) { final Activity a = activity; evidence.put("snapshot_events", new JSONArray(events(test, a))); AfterScenario.main(test, () -> { AfterScenario.invoke(a, "clearOpening"); a.finish(); return null; }); test.waitForIdleSync(); }
                evidence.put("phase", phase).put("pages", pages).put("total_ms", started == 0 ? 0 : SystemClock.elapsedRealtime() - started);
                Files.write(new File(test.getTargetContext().getExternalFilesDir(null), prefix + "-" + phase + ".json").toPath(), evidence.toString(2).getBytes(StandardCharsets.UTF_8));
            } catch (Throwable error) { result.putString("error", error.toString()); result.putString("stream", "STATE_SNAPSHOT FAILED during evidence/cleanup: " + error); }
            AutoSaveMarkerScenario.restore(settings, oldSettings);
            if (preserveNewSlot && !result.containsKey("error")) {
                Map<String, Object> retained = new HashMap<>(oldSaves);
                for (Map.Entry<String, ?> row : saves.getAll().entrySet()) if (row.getKey().startsWith("slot_" + testSlot + "_")) retained.put(row.getKey(), row.getValue());
                AutoSaveMarkerScenario.restore(saves, retained);
            } else AutoSaveMarkerScenario.restore(saves, oldSaves);
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }

    /** All occupied quick-save records retain shadow references until the original map is restored. */
    private static void lifecycle(Instrumentation test, Bundle args) {
        Bundle result = new Bundle(); JSONObject evidence = new JSONObject();
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll()), oldSaves = new HashMap<>(saves.getAll());
        String prefix = args.getString("state_prefix", "round122-state");
        int fixture = Integer.parseInt(args.getString("state_slot", "93"));
        Activity activity = null;
        try {
            AfterScenario.require(fixture >= 91 && fixture <= 94, "Lifecycle requires a dedicated QA slot91..94");
            String oldId = saves.getString("slot_" + fixture + "_cache_id", "");
            java.util.UUID.fromString(oldId);
            Map<String, Object> staged = new HashMap<>(oldSaves);
            List<Integer> shadows = new ArrayList<>();
            for (int candidate = 9900; shadows.size() < 6 && candidate < 10000; candidate++) if (record(oldSaves, candidate).isEmpty()) shadows.add(candidate);
            AfterScenario.require(shadows.size() == 6, "No empty shadow slots for preserving occupied quick saves");
            for (int i = 0; i < 5; i++) copyRecord(staged, oldSaves, 201 + i, shadows.get(i));
            int referenceSlot = shadows.get(5);
            copyRecord(staged, oldSaves, fixture, referenceSlot);
            AutoSaveMarkerScenario.restore(saves, staged);
            activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity a = activity;
            AfterScenario.await(() -> (Boolean) AfterScenario.main(test, () -> AfterScenario.get(AfterScenario.get(a, "titleMenu"), "inputEnabled")), 120000);
            Sample originalPage = loadHit(test, a, fixture);
            java.util.Set<String> originalFiles = snapshotFiles(test, oldId);
            AfterScenario.require(!originalFiles.isEmpty(), "QA93 has no committed cache sidecar");
            AfterScenario.main(test, () -> { AfterScenario.invoke(a, "finishTextReveal"); ((TextView) AfterScenario.get(a, "subtitle")).performClick(); return null; });
            Sample replacementPage = awaitPage(test, a, originalPage.row.getInt("pc"), SystemClock.elapsedRealtime() + 60000);
            String replacement = saveReady(test, a, fixture, evidence);
            AfterScenario.require(!replacement.equals(oldId), "Overwrite reused the previous UUID");
            AfterScenario.require(snapshotFiles(test, oldId).equals(originalFiles), "Overwrite pruned a still-referenced snapshot");
            Sample restoredReplacement = loadHit(test, a, fixture);
            compare(replacementPage.row, restoredReplacement.row); compareWindowExact(replacementPage.row, restoredReplacement.row);
            // Loading the retained old UUID must still use its sidecar, rather than the replacement.
            Sample restoredOriginal = loadHit(test, a, referenceSlot);
            compare(originalPage.row, restoredOriginal.row); compareWindowExact(originalPage.row, restoredOriginal.row);
            String firstQuick = saveReady(test, a, 201, evidence);
            Map<String, Object> firstQuickRecord = record(saves.getAll(), 201);
            String secondQuick = saveReady(test, a, 201, evidence);
            AfterScenario.require(!firstQuick.equals(secondQuick), "Quick save overwrite reused UUID");
            AfterScenario.require(record(saves.getAll(), 202).equals(firstQuickRecord), "Quick-save rotation did not preserve every original record field/UUID");
            AfterScenario.require(!snapshotFiles(test, firstQuick).isEmpty(), "Rotation discarded referenced sidecar");
            Sample rotatedPage = loadHit(test, a, 202);
            compare(originalPage.row, rotatedPage.row); compareWindowExact(originalPage.row, rotatedPage.row);
            Map<String, Object> deleted = new HashMap<>(saves.getAll());
            removeRecord(deleted, referenceSlot);
            AutoSaveMarkerScenario.restore(saves, deleted);
            prune(test, a);
            AfterScenario.await(() -> snapshotFiles(test, oldId).isEmpty(), 60000);
            AfterScenario.require(!snapshotFiles(test, replacement).isEmpty(), "Deleting old reference removed replacement snapshot");
            deleted = new HashMap<>(saves.getAll()); removeRecord(deleted, 202);
            AutoSaveMarkerScenario.restore(saves, deleted);
            prune(test, a);
            AfterScenario.await(() -> snapshotFiles(test, firstQuick).isEmpty(), 60000);
            AfterScenario.require(!snapshotFiles(test, secondQuick).isEmpty(), "Deleting rotated record pruned current quick save");
            for (int i = 0; i < 5; i++) AfterScenario.require(record(saves.getAll(), shadows.get(i)).equals(record(oldSaves, 201 + i)), "Original occupied quick save lost its shadow reference");
            evidence.put("original_page", originalPage.row).put("replacement_page", replacementPage.row).put("rotated_record", new JSONObject(firstQuickRecord));
            evidence.put("old_id", oldId).put("replacement_id", replacement).put("first_quick_id", firstQuick).put("second_quick_id", secondQuick).put("old_snapshot_files", new JSONArray(originalFiles)).put("passed", true);
            result.putString("stream", "STATE_SNAPSHOT passed phase=lifecycle overwrite/rotation/reference-prune\n");
        } catch (Throwable error) {
            result.putString("error", error.toString()); result.putString("stream", "STATE_SNAPSHOT FAILED phase=lifecycle: " + android.util.Log.getStackTraceString(error));
        } finally {
            AutoSaveMarkerScenario.restore(saves, oldSaves); AutoSaveMarkerScenario.restore(settings, oldSettings);
            try {
                if (activity != null) {
                    final Activity a = activity;
                    prune(test, a);
                    evidence.put("snapshot_events", new JSONArray(events(test, a)));
                    AfterScenario.main(test, () -> { AfterScenario.invoke(a, "clearOpening"); a.finish(); return null; }); test.waitForIdleSync();
                }
                AfterScenario.require(saves.getAll().equals(oldSaves) && settings.getAll().equals(oldSettings), "Lifecycle did not restore original preference maps");
                Files.write(new File(test.getTargetContext().getExternalFilesDir(null), prefix + "-lifecycle.json").toPath(), evidence.toString(2).getBytes(StandardCharsets.UTF_8));
            } catch (Throwable error) { result.putString("error", error.toString()); result.putString("stream", "STATE_SNAPSHOT FAILED lifecycle cleanup: " + error); }
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }
    private static Sample loadHit(Instrumentation test, Activity a, int slot) throws Exception {
        AfterScenario.main(test, () -> AfterScenario.invoke(a, "loadCheckpoint", new Class<?>[]{int.class}, slot));
        Sample page = awaitPage(test, a, null, SystemClock.elapsedRealtime() + 60000);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        String key = slot == 1 ? "" : "slot_" + slot + "_";
        AfterScenario.require(page.row.getInt("pc") == saves.getInt(key + "pc", -1) && page.row.getString("script").equals(saves.getString(key + "script", "CO_01")), "Cache hit exposed another record target");
        AfterScenario.require(has(events(test, a), "SNAPSHOT_HIT"), "Referenced snapshot did not hit for slot " + slot);
        return page;
    }
    private static String saveReady(Instrumentation test, Activity a, int slot, JSONObject evidence) throws Exception {
        AfterScenario.awaitCheckpoint(test, a);
        int start = events(test, a).size();
        AfterScenario.main(test, () -> { AfterScenario.invoke(a, "finishTextReveal"); AfterScenario.invoke(a, "saveCheckpoint", new Class<?>[]{int.class}, slot); return null; });
        String id = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0).getString("slot_" + slot + "_cache_id", "");
        java.util.UUID.fromString(id);
        waitReady(test, a, start, 60000, evidence, false);
        AfterScenario.require(!snapshotFiles(test, id).isEmpty(), "New UUID cache was not published");
        return id;
    }
    private static void prune(Instrumentation test, Activity a) throws Exception {
        int start = events(test, a).size();
        AfterScenario.main(test, () -> AfterScenario.invoke(a, "pruneSnapshotCache"));
        AfterScenario.await(() -> { List<String> values = events(test, a); for (int i = start; i < values.size(); i++) if (values.get(i).startsWith("CACHE_PRUNED\t")) return true; return false; }, 60000);
    }
    private static java.util.Set<String> snapshotFiles(Instrumentation test, String id) throws Exception {
        String prefix = sha(id.getBytes(StandardCharsets.UTF_8)) + "-";
        java.util.Set<String> values = new java.util.HashSet<>();
        File directory = new File(test.getTargetContext().getFilesDir(), "engine-snapshots");
        File[] files = directory.listFiles(); AfterScenario.require(files != null, "Snapshot directory unavailable");
        for (File file : files) if (file.getName().startsWith(prefix) && file.getName().endsWith(".snapshot")) values.add(file.getName());
        return values;
    }
    private static void copyRecord(Map<String, Object> destination, Map<String, ?> source, int from, int to) { for (Map.Entry<String, Object> row : record(source, from).entrySet()) destination.put("slot_" + to + "_" + row.getKey(), row.getValue()); }
    private static void removeRecord(Map<String, Object> destination, int slot) { String prefix = "slot_" + slot + "_"; destination.keySet().removeIf(key -> key.startsWith(prefix)); }
    private static final class Sample {
        final JSONObject row; final byte[] raw;
        Sample(JSONObject row, byte[] raw) { this.row = row; this.raw = raw; }
    }

    private static Sample awaitPage(Instrumentation test, Activity a, Integer previous, long deadline) throws Exception { return awaitPage(test, a, previous, deadline, false); }
    private static Sample awaitPage(Instrumentation test, Activity a, Integer previous, long deadline, boolean advanceOpeningAnimation) throws Exception {
        java.util.Set<Integer> animationInputs = new java.util.HashSet<>();
        while (SystemClock.elapsedRealtime() < deadline) {
            Sample page = (Sample) AfterScenario.main(test, () -> {
                String status = ((TextView) AfterScenario.get(a, "status")).getText().toString();
                AfterScenario.require(!status.contains("失败") && !status.contains("Probe failed"), status);
                if (advanceOpeningAnimation && AfterScenario.get(a, "restorePc") == null && (Boolean) AfterScenario.get(a, "animationWait")) {
                    // Only this original opening animation has a verified input contract.
                    if ("CO_01".equals(AfterScenario.get(a, "currentScript")) && Integer.valueOf(396).equals(AfterScenario.get(a, "currentPc")) && animationInputs.add(396)) ((TextView) AfterScenario.get(a, "subtitle")).performClick();
                    return null;
                }
                Integer pc = (Integer) AfterScenario.get(a, "currentPc");
                if (pc == null || pc.equals(previous) || AfterScenario.get(a, "restorePc") != null || (Boolean) AfterScenario.get(a, "restoringJournal") || AfterScenario.get(a, "waitId") == null || (Boolean) AfterScenario.get(a, "animationWait")) return null;
                // Capture pixels and full T text together, before revealing or advancing that page.
                Bitmap frame = AfterScenario.checkpointFrame(a);
                AfterScenario.require(frame.getWidth() == 1280 && frame.getHeight() == 720, "Unexpected native frame dimensions");
                int[] pixels = new int[1280 * 720];
                frame.getPixels(pixels, 0, 1280, 0, 0, 1280, 720);
                ByteBuffer bytes = ByteBuffer.allocate(pixels.length * 4).order(ByteOrder.LITTLE_ENDIAN);
                bytes.asIntBuffer().put(pixels);
                String text = (AfterScenario.get(a, "textReveal") != null ? AfterScenario.get(a, "revealingText") : ((TextView) AfterScenario.get(a, "subtitle")).getText()).toString();
                JSONObject row = new JSONObject().put("script", AfterScenario.get(a, "currentScript")).put("pc", pc).put("text", text).put("speaker", ((TextView) AfterScenario.get(a, "speaker")).getText().toString()).put("argb_sha256", sha(bytes.array()));
                List<?> history = (List<?>) AfterScenario.get(a, "dialogueHistory");
                java.io.ByteArrayOutputStream historyBytes = new java.io.ByteArrayOutputStream();
                for (Object line : history) { byte[] utf8 = line.toString().getBytes(StandardCharsets.UTF_8); historyBytes.write(ByteBuffer.allocate(4).putInt(utf8.length).array()); historyBytes.write(utf8); }
                row.put("history_count", history.size()).put("history_sha256", sha(historyBytes.toByteArray()));
                Object voice = AfterScenario.get(a, "lastVoiceEvent"); row.put("last_voice_event", voice == null ? JSONObject.NULL : voice);
                JSONArray windowAlphas = new JSONArray(); for (float alpha : (float[]) AfterScenario.get(a, "windowEffectAlphas")) windowAlphas.put((double) alpha);
                row.put("window_effect_open", AfterScenario.get(a, "windowEffectOpen")).put("window_effect_active", AfterScenario.get(a, "windowEffectActive")).put("window_effect_alphas", windowAlphas).put("message_menu_enabled", ((android.view.View) AfterScenario.get(a, "messageMenu")).isEnabled());
                return new Sample(row, bytes.array());
            });
            if (page != null) return page;
            Thread.sleep(10);
        }
        throw new AssertionError("Snapshot T timeout: " + AfterScenario.main(test, () -> "script=" + AfterScenario.get(a, "currentScript") + " pc=" + AfterScenario.get(a, "currentPc") + " restore=" + AfterScenario.get(a, "restorePc") + " status=" + ((TextView) AfterScenario.get(a, "status")).getText()));
    }
    @SuppressWarnings("unchecked") private static List<String> events(Instrumentation test, Activity a) {
        return (List<String>) AfterScenario.main(test, () -> new ArrayList<>((List<String>) AfterScenario.get(a, "snapshotEvents")));
    }
    private static boolean has(List<String> events, String kind) { for (String event : events) if (event.equals(kind) || event.startsWith(kind + "\t")) return true; return false; }
    private static void waitReady(Instrumentation test, Activity a, int start, long timeout, JSONObject evidence, boolean allowReadFailure) throws Exception {
        final String[] key = {null};
        AfterScenario.await(() -> {
            List<String> observed = events(test, a);
            for (int i = start; i < observed.size(); i++) {
                String event = observed.get(i);
                AfterScenario.require(!event.startsWith("CACHE_ERROR\t") || (allowReadFailure && (event.startsWith("CACHE_ERROR\tread:") || event.startsWith("CACHE_ERROR\tvalidation:"))), event);
                if (event.startsWith("CACHE_READY\t")) { key[0] = event.substring("CACHE_READY\t".length()); return true; }
            }
            return false;
        }, timeout);
        File sidecar = new File(test.getTargetContext().getFilesDir(), "engine-snapshots/" + key[0] + ".snapshot");
        AfterScenario.require(sidecar.isFile() && sidecar.length() > 48, "CACHE_READY without committed sidecar: " + sidecar);
        evidence.put("cache_key", key[0]).put("cache_bytes", sidecar.length());
    }
    private static String sha(byte[] bytes) throws Exception { StringBuilder out = new StringBuilder(); for (byte b : MessageDigest.getInstance("SHA-256").digest(bytes)) out.append(String.format(java.util.Locale.ROOT, "%02x", b & 255)); return out.toString(); }
    private static void compare(JSONObject expected, JSONObject actual) throws Exception {
        boolean activeTimingDifference = !expected.has("event") && knownPositionMotion(actual) && (!expected.has("motion_logical_ms") || !actual.has("motion_logical_ms") || expected.getLong("motion_logical_ms") != actual.getLong("motion_logical_ms"));
        if (activeTimingDifference) actual.put("pixel_comparison", "not-compared-active-position-motion-with-unaligned-or-unobserved-logical-timing").put("baseline_argb_sha256", expected.getString("argb_sha256")).put("logical_timing_evidence", "AdvHDPerf logical_ms in device.log; round122/native-continuation-timing-audit.json");
        for (String field : expected.has("event") ? new String[]{"event"} : new String[]{"script", "pc", "text", "speaker", "argb_sha256"}) {
            if (field.equals("argb_sha256") && activeTimingDifference) continue;
            AfterScenario.require(expected.get(field).equals(actual.get(field)), "Continuation differs at " + field + ": expected=" + expected + " actual=" + actual);
        }
        for (String field : new String[]{"history_count", "history_sha256", "last_voice_event"}) if (expected.has(field)) AfterScenario.require(expected.get(field).equals(actual.get(field)), "Snapshot UI state differs at " + field + ": expected=" + expected + " actual=" + actual);
        if (expected.has("window_effect_alphas")) {
            if (!expected.getBoolean("window_effect_active") && !actual.getBoolean("window_effect_active")) {
                for (String field : new String[]{"window_effect_open", "window_effect_active", "message_menu_enabled"}) AfterScenario.require(expected.get(field).equals(actual.get(field)), "Stable window state differs at " + field + ": expected=" + expected + " actual=" + actual);
                JSONArray from = expected.getJSONArray("window_effect_alphas"), to = actual.getJSONArray("window_effect_alphas");
                AfterScenario.require(from.length() == to.length(), "Window alpha arity differs");
                for (int i = 0; i < from.length(); i++) AfterScenario.require(Double.compare(from.getDouble(i), to.getDouble(i)) == 0, "Stable window alpha differs at " + i + ": expected=" + expected + " actual=" + actual);
            } else actual.put("window_alpha_comparison", "not-compared-active-window-effect-at-unaligned-logical-timing");
        }
    }
    private static void compareWindowExact(JSONObject expected, JSONObject actual) throws Exception {
        if (!expected.has("window_effect_alphas")) return;
        for (String field : new String[]{"window_effect_open", "window_effect_active", "message_menu_enabled"}) AfterScenario.require(expected.get(field).equals(actual.get(field)), "Cold target window state differs at " + field + ": expected=" + expected + " actual=" + actual);
        JSONArray from = expected.getJSONArray("window_effect_alphas"), to = actual.getJSONArray("window_effect_alphas");
        AfterScenario.require(from.length() == to.length(), "Cold target window alpha arity differs");
        for (int i = 0; i < from.length(); i++) AfterScenario.require(Double.compare(from.getDouble(i), to.getDouble(i)) == 0, "Cold target window alpha differs at " + i + ": expected=" + expected + " actual=" + actual);
        actual.remove("window_alpha_comparison");
        actual.put("cold_target_window_comparison", "exact");
    }
    private static boolean knownPositionMotion(JSONObject row) throws Exception {
        if (!row.getString("script").equals("CO_01")) return false;
        int pc = row.getInt("pc"); return pc == 20891 || pc == 20970 || pc == 21019 || pc == 21088;
    }
    private static Map<String, Object> record(Map<String, ?> all, int slot) { Map<String, Object> result = new HashMap<>(); String prefix = "slot_" + slot + "_"; for (Map.Entry<String, ?> row : all.entrySet()) if (row.getKey().startsWith(prefix)) result.put(row.getKey().substring(prefix.length()), row.getValue()); return result; }
}
