package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.os.SystemClock;
import android.widget.TextView;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.*;
import org.json.JSONArray;
import org.json.JSONObject;

/** The same observations run against the old event restore and the direct-state APK. */
final class HostStateLoadScenario {
    static void run(Instrumentation test, Bundle args) {
        Bundle result = new Bundle(); Activity activity = null;
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll()), oldSaves = new HashMap<>(saves.getAll());
        JSONObject evidence = new JSONObject();
        int slot = Integer.parseInt(args.getString("host_load", "6"));
        String prefix = args.getString("host_prefix");
        int saveSlot = Integer.parseInt(args.getString("host_save", "-1"));
        boolean[] saved = {false};
        try {
            activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity a = activity;
            AfterScenario.await(() -> (Boolean) AfterScenario.main(test, () -> AfterScenario.get(AfterScenario.get(a, "titleMenu"), "inputEnabled")), 120000);
            long started = SystemClock.elapsedRealtime();
            AfterScenario.main(test, () -> AfterScenario.invoke(a, "loadCheckpoint", new Class<?>[]{int.class}, slot));
            AfterScenario.await(() -> (Boolean) AfterScenario.main(test, () -> {
                String status = ((TextView) AfterScenario.get(a, "status")).getText().toString();
                AfterScenario.require(!status.contains("失败") && !status.contains("Probe failed"), status);
                return AfterScenario.get(a, "restorePc") == null && AfterScenario.get(a, "waitId") != null;
            }), 60000);
            evidence.put("observed_ms", SystemClock.elapsedRealtime() - started);
            AfterScenario.awaitCheckpoint(test, a);
            JSONObject state = (JSONObject) AfterScenario.main(test, () -> {
                AfterScenario.invoke(a, "finishTextReveal");
                JSONObject row = new JSONObject();
                for (String field : new String[]{"currentPc", "currentScript", "currentSpeaker", "storyResources", "gesturesDisabled", "dataActionsDisabled", "callbackRequiresJournal", "callbackCheckpointBlocked", "displayedWasSeen", "seenIdentity", "lastVoiceEvent"}) {
                    Object value = AfterScenario.get(a, field); row.put(field, value == null ? JSONObject.NULL : value);
                }
                row.put("speakerAlpha", ((TextView) AfterScenario.get(a, "speaker")).getAlpha());
                row.put("text", ((TextView) AfterScenario.get(a, "subtitle")).getText().toString());
                List<?> history = (List<?>) AfterScenario.get(a, "dialogueHistory");
                row.put("history_count", history.size());
                row.put("history_sha256", hash(new JSONArray(history).toString()));
                for (String field : new String[]{"loopOrdinals", "voiceOrdinals", "registeredVoiceSlots", "replayedGainBases", "restoredSounds"}) {
                    Map<?, ?> values = (Map<?, ?>) AfterScenario.get(a, field); JSONObject map = new JSONObject();
                    for (Map.Entry<?, ?> e : values.entrySet()) map.put(e.getKey().toString(), e.getValue().toString());
                    row.put(field, map);
                }
                for (String field : new String[]{"seenPages", "pendingRestoreSeenPages", "pendingRestoreGalleryFlags"}) {
                    TreeSet<String> values = new TreeSet<>();
                    for (Object v : (Collection<?>) AfterScenario.get(a, field)) values.add(v.toString());
                    row.put(field + "_count", values.size()); row.put(field + "_sha256", hash(new JSONArray(values).toString()));
                }
                JSONObject audio = new JSONObject();
                for (Map.Entry<?, ?> e : ((Map<?, ?>) AfterScenario.get(a, "audioSlots")).entrySet()) {
                    JSONObject voice = new JSONObject();
                    for (String field : new String[]{"spoken", "channel", "character", "pan", "associatedPan", "sourceChannels", "loopIdentity", "scriptBase", "volumeAdjusted"}) {
                        Object v = AfterScenario.get(e.getValue(), field); voice.put(field, v == null ? JSONObject.NULL : v.toString());
                    }
                    audio.put(e.getKey().toString(), voice);
                }
                row.put("audio", audio);
                row.put("gallery", new JSONArray(new TreeSet<>(settings.getStringSet("gallery_flags_v1", Collections.emptySet()))));
                return row;
            });
            evidence.put("state", state).put("passed", true);
            AfterScenario.require(oldSaves.equals(saves.getAll()), "Read changed user saves");
            if (saveSlot != -1) {
                AfterScenario.require(saveSlot >= 91 && saveSlot <= 94, "Use isolated save slot");
                for (String key : oldSaves.keySet()) AfterScenario.require(!key.startsWith("slot_" + saveSlot + "_"), "QA save slot occupied");
                int count = (Integer) AfterScenario.main(test, () -> ((List<?>) AfterScenario.get(a, "snapshotEvents")).size());
                AfterScenario.main(test, () -> AfterScenario.invoke(a, "saveCheckpoint", new Class<?>[]{int.class}, saveSlot));
                AfterScenario.await(() -> (Boolean) AfterScenario.main(test, () -> {
                    List<?> events = (List<?>) AfterScenario.get(a, "snapshotEvents");
                    for (int i = count; i < events.size(); i++) {
                        String event = events.get(i).toString();
                        AfterScenario.require(!event.startsWith("CACHE_ERROR"), event);
                        if (event.startsWith("CACHE_READY\t")) return true;
                    }
                    return false;
                }), 60000);
                String id = saves.getString("slot_" + saveSlot + "_cache_id", "");
                UUID.fromString(id); evidence.put("saved_uuid", id).put("saved_slot", saveSlot);
                saved[0] = true;
            }
            result.putString("stream", "HOST_LOAD passed slot=" + slot + " history=" + state.getInt("history_count") + "\n");
        } catch (Throwable e) {
            result.putString("error", android.util.Log.getStackTraceString(e));
            result.putString("stream", "HOST_LOAD FAILED " + android.util.Log.getStackTraceString(e));
        } finally {
            try {
                if (activity != null) { final Activity a = activity; AfterScenario.main(test, () -> { AfterScenario.invoke(a, "clearOpening"); a.finish(); return null; }); test.waitForIdleSync(); }
                AutoSaveMarkerScenario.restore(settings, oldSettings);
                Map<String, Object> retained = new HashMap<>(oldSaves);
                if (saved[0] && !result.containsKey("error")) {
                    for (Map.Entry<String, ?> e : saves.getAll().entrySet()) if (e.getKey().startsWith("slot_" + saveSlot + "_")) retained.put(e.getKey(), e.getValue());
                }
                AutoSaveMarkerScenario.restore(saves, retained);
                evidence.put("slot", slot).put("passed", !result.containsKey("error"));
                if (result.containsKey("error")) evidence.put("error", result.getString("error"));
                Files.write(new File(test.getTargetContext().getExternalFilesDir(null), prefix + ".json").toPath(), evidence.toString(2).getBytes(StandardCharsets.UTF_8));
            } catch (Throwable e) { result.putString("error", e.toString()); result.putString("stream", "HOST_LOAD FAILED cleanup " + e); }
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }
    private static String hash(String value) throws Exception {
        StringBuilder result = new StringBuilder();
        for (byte b : MessageDigest.getInstance("SHA-256").digest(value.getBytes(StandardCharsets.UTF_8))) result.append(String.format(Locale.ROOT, "%02x", b & 255));
        return result.toString();
    }
}
