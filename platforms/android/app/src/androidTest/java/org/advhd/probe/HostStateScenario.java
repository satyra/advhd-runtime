package org.advhd.probe;

import static org.advhd.probe.AfterScenario.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.widget.TextView;
import android.view.View;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.*;

/** Independent legacy poll-handler oracle; never starts a story or plays fixture audio. */
final class HostStateScenario {
    private static final String[] MAPS = {"loopOrdinals", "voiceOrdinals", "replayedGainBases", "restoredSounds"};
    static void run(Instrumentation test, Bundle args) {
        Bundle result = new Bundle();
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll());
        Map<String, ?> oldSaves = new HashMap<>(saves.getAll());
        Activity activity = null;
        Throwable failure = null;
        int[] checks = {0};
        Map<String, Object> oldCollections = new HashMap<>();
        try {
            require(!oldSettings.isEmpty(), "Use an initialized app");
            activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity a = activity;
            await(() -> (Boolean) main(test, () -> get(get(a, "titleMenu"), "inputEnabled")), 120000);
            main(test, () -> {
                for (String field : collectionFields()) {
                    Object value = get(a, field);
                    oldCollections.put(field, value instanceof Map ? new LinkedHashMap<>((Map<?, ?>) value)
                        : value instanceof Set ? new LinkedHashSet<>((Set<?>) value) : new ArrayList<>((Collection<?>) value));
                }
                return null;
            });
            List<Fixture> fixtures = new ArrayList<>();
            fixtures.add(handwritten());
            String external = args.getString("host_state_fixture", "");
            if (!external.isEmpty()) fixtures.add(readFixture(new File(test.getTargetContext().getExternalFilesDir(null), external)));
            for (Fixture fixture : fixtures) for (boolean pan : new boolean[]{true, false}) for (boolean seen : new boolean[]{false, true}) {
                require(settings.edit().putBoolean("enable_pan", pan).commit(), "Cannot set isolated pan case");
                Map<String, ?> beforeSettings = new HashMap<>(settings.getAll());
                main(test, () -> {
                    require(!(Boolean) get(a, "running") && !(Boolean) get(a, "ownsNativeSession"), "Requires idle title");
                    seed(a, seen);
                    Map<String, Object> untouched = sideEffects(a);
                    Object poll = get(a, "poll");
                    StringBuilder batch = new StringBuilder("EVENT_BATCH\t");
                    for (String event : fixture.events) batch.append(event.length()).append(':').append(event);
                    set(poll, "batch", batch.toString()); set(poll, "batchCursor", "EVENT_BATCH\t".length());
                    set(a, "running", true);
                    try {
                        int polls = 0;
                        while (get(poll, "batch") != null) {
                            require(++polls < 10000, "Legacy batch did not drain");
                            ((Runnable) poll).run();
                            String status = ((TextView) get(a, "status")).getText().toString();
                            require(!status.contains("失败") && !status.contains("Probe failed"), status);
                        }
                    } finally { invoke(a, "cancelPoll"); set(a, "running", false); }
                    Map<String, Object> legacy = state(a);
                    require(sideEffects(a).equals(untouched), "Legacy fixture touched devices/seen progress");
                    seed(a, seen);
                    invoke(a, "installHostState", new Class<?>[]{String.class}, fixture.wire);
                    require(state(a).equals(legacy), "Host state differs from real legacy handler: expected=" + legacy + " actual=" + state(a));
                    require(sideEffects(a).equals(untouched), "Host state touched devices/seen progress");
                    checks[0]++;
                    // These must fail after full parsing and before any state installation.
                    for (String bad : Arrays.asList(fixture.wire.replaceFirst("2:V1", "2:V9"), fixture.wire.substring(0, fixture.wire.length() - 1), fixture.wire + "tail", fixture.wire.replaceFirst("\\t-1\\t", "\txx\t"))) {
                        reject(a, bad); checks[0]++;
                    }
                    set(a, "restorePc", null);
                    reject(a, fixture.wire); checks[0]++;
                    return null;
                });
                require(settings.getAll().equals(beforeSettings), "Host state changed settings");
                require(saves.getAll().equals(oldSaves), "Host state changed saves");
            }
            // Validation failure and cancellation cannot publish pending progress.
            for (Fixture fixture : fixtures) {
                main(test, () -> { failedAudioCommit(a, settings, fixture); checks[0]++; return null; });
                main(test, () -> { cancelledCommit(a, settings, fixture); checks[0]++; return null; });
            }
            // Only an empty audio scene may reach finishRestore in this synthetic test.
            for (boolean seen : new boolean[]{false, true}) {
                main(test, () -> { successfulProgressCommit(a, settings, seen); checks[0]++; return null; });
                require(saves.getAll().equals(oldSaves), "Progress commit touched save records");
            }
        } catch (Throwable error) { failure = error; }
        finally {
            if (activity != null) {
                final Activity a = activity;
                try { main(test, () -> {
                    try { invoke(a, "cancelPoll"); set(a, "running", false); invoke(a, "clearOpening"); }
                    finally { try { restoreCollections(a, oldCollections); } finally { a.finish(); } }
                    return null;
                }); test.waitForIdleSync(); }
                catch (Throwable error) { if (failure == null) failure = error; else failure.addSuppressed(error); }
            }
            try { AutoSaveMarkerScenario.restore(settings, oldSettings); AutoSaveMarkerScenario.restore(saves, oldSaves); }
            catch (Throwable error) { if (failure == null) failure = error; else failure.addSuppressed(error); }
        }
        if (failure != null) result.putString("error", android.util.Log.getStackTraceString(failure));
        result.putString("stream", failure == null ? "HOST_STATE passed checks=" + checks[0] + " legacy_poll_oracle=true pan_modes=true seen_preserved=true finish_commit_atomic=true cancel_uncommitted=true saves_unchanged=true\n" : "HOST_STATE FAILED " + android.util.Log.getStackTraceString(failure));
        test.finish(failure == null ? Activity.RESULT_OK : Activity.RESULT_CANCELED, result);
    }

    private static void failedAudioCommit(Activity a, SharedPreferences settings, Fixture fixture) throws Exception {
        seed(a, false);
        set(a, "restoredAudio", null);
        Map<String, ?> before = new HashMap<>(settings.getAll());
        Map<String, Object> audio = audioEffects(a);
        invoke(a, "installHostState", new Class<?>[]{String.class}, fixture.wire);
        require(!((Map<?, ?>) get(a, "replayedGainBases")).isEmpty(), "Audio failure fixture must have explicit gain validation");
        Object gallery = new HashSet<>((Set<?>) get(a, "pendingRestoreGalleryFlags"));
        Object pages = new HashSet<>((Set<?>) get(a, "pendingRestoreSeenPages"));
        boolean rejected = false;
        try { invoke(a, "finishRestore"); }
        catch (java.lang.reflect.InvocationTargetException expected) {
            require(expected.getCause() instanceof IllegalStateException
                && expected.getCause().getMessage().contains("读档音量状态缺失"), "Unexpected failure before audio validation: " + expected.getCause());
            rejected = true;
        }
        require(rejected, "Missing saved audio gain did not prevent finishRestore");
        require(settings.getAll().equals(before), "Failed audio validation committed GAL/seen progress");
        require(Integer.valueOf(123).equals(get(a, "restorePc")), "Failed restore cleared its pending target");
        require(gallery.equals(get(a, "pendingRestoreGalleryFlags")) && pages.equals(get(a, "pendingRestoreSeenPages")), "Failed restore consumed pending progress");
        require(audioEffects(a).equals(audio), "Failed audio validation started/stopped fixture audio");
        invoke(a, "discardRestore");
    }

    private static void cancelledCommit(Activity a, SharedPreferences settings, Fixture fixture) throws Exception {
        seed(a, false);
        set(a, "restoredAudio", null);
        Map<String, ?> before = new HashMap<>(settings.getAll());
        Map<String, Object> audio = audioEffects(a);
        invoke(a, "installHostState", new Class<?>[]{String.class}, fixture.wire);
        require(!((Set<?>) get(a, "pendingRestoreGalleryFlags")).isEmpty(), "Cancellation has no pending gallery progress");
        invoke(a, "discardRestore");
        require(settings.getAll().equals(before), "Cancelled restore committed progress");
        require(get(a, "restorePc") == null && ((Set<?>) get(a, "pendingRestoreGalleryFlags")).isEmpty()
            && ((Set<?>) get(a, "pendingRestoreSeenPages")).isEmpty(), "Cancellation retained pending restore progress");
        require(((Map<?, ?>) get(a, "restoredSounds")).isEmpty() && ((Map<?, ?>) get(a, "replayedGainBases")).isEmpty(), "Cancellation retained fixture audio candidates");
        require(audioEffects(a).equals(audio), "Cancellation touched audio devices");
    }

    @SuppressWarnings("unchecked") private static void successfulProgressCommit(Activity a, SharedPreferences settings, boolean seen) throws Exception {
        seed(a, false);
        set(a, "restoredAudio", null);
        set(a, "currentScript", "CO_01");
        set(a, "seenIdentity", "host-state-qa-identity");
        Set<String> oldPages = new LinkedHashSet<>(Arrays.asList("already seen😀", "999"));
        if (seen) oldPages.add("123");
        Set<String> oldGallery = new LinkedHashSet<>(Arrays.asList("1008", "1030"));
        require(settings.edit().putString("seen_identity", "host-state-qa-identity")
            .putStringSet("seen_pages", new HashSet<>(oldPages)).putStringSet("gallery_flags_v1", new HashSet<>(oldGallery)).commit(), "Cannot seed QA progress");
        set(a, "seenPages", new LinkedHashSet<>(oldPages));
        ((Set<?>) get(a, "pendingRestoreSeenPages")).clear();
        ((Set<?>) get(a, "pendingRestoreGalleryFlags")).clear();
        set(a, "displayedWasSeen", !seen);
        Map<String, ?> before = new HashMap<>(settings.getAll());
        Map<String, Object> audio = audioEffects(a);
        String wire = wire(Arrays.asList("V1", "恢复姓名", "true", "2", "恢复回看😀\n\t\0", "",
            "false", "false", "false", "2", "1030", "1500", "0", "0", "0", "0"));
        invoke(a, "installHostState", new Class<?>[]{String.class}, wire);
        require(((List<?>) get(a, "dialogueHistory")).size() == 2, "Valid state omitted restored history");
        Set<String> pendingGallery = new HashSet<>((Set<String>) get(a, "pendingRestoreGalleryFlags"));
        // Real I handler clears only history/name, preserving pending global discoveries.
        Object poll = get(a, "poll");
        set(poll, "batch", "EVENT_BATCH\t1:I"); set(poll, "batchCursor", "EVENT_BATCH\t".length());
        set(a, "running", true);
        try { ((Runnable) poll).run(); require(get(poll, "batch") == null, "I batch did not drain"); }
        finally { invoke(a, "cancelPoll"); set(a, "running", false); }
        require(((List<?>) get(a, "dialogueHistory")).isEmpty() && "".equals(get(a, "currentSpeaker")), "I did not clear history and name");
        require(pendingGallery.equals(get(a, "pendingRestoreGalleryFlags")), "I cleared pending GAL discoveries");
        invoke(a, "noteDisplayedPage", new Class<?>[]{int.class}, 123);
        require(Boolean.valueOf(seen).equals(get(a, "displayedWasSeen")), "Displayed page read status ignored existing progress");
        require(settings.getAll().equals(before), "noteDisplayedPage committed before restore validation");
        invoke(a, "finishRestore");
        Set<String> expectedPages = new HashSet<>(oldPages); expectedPages.add("123");
        Set<String> expectedGallery = new HashSet<>(oldGallery); expectedGallery.add("1500");
        Map<String, Object> expected = new HashMap<>(before);
        expected.put("seen_pages", expectedPages); expected.put("gallery_flags_v1", expectedGallery);
        require(settings.getAll().equals(expected), "Successful restore did not union exact gallery/seen progress");
        require(expectedPages.equals(get(a, "seenPages")), "In-memory seen pages lost original progress");
        require(get(a, "restorePc") == null && ((Set<?>) get(a, "pendingRestoreSeenPages")).isEmpty()
            && ((Set<?>) get(a, "pendingRestoreGalleryFlags")).isEmpty(), "Successful restore did not clear pending state");
        require(audioEffects(a).equals(audio), "Empty audio state created/stopped audio devices");
    }

    private static Map<String, Object> audioEffects(Activity a) throws Exception {
        Map<String, Object> value = sideEffects(a);
        value.remove("seenPages"); value.remove("pendingRestoreSeenPages");
        return value;
    }
    private static String wire(List<String> tokens) {
        StringBuilder value = new StringBuilder("HOST_STATE\t");
        for (String token : tokens) value.append(token.length()).append(':').append(token);
        return value.toString();
    }

    @SuppressWarnings("unchecked") private static void seed(Activity a, boolean seen) throws Exception {
        set(a, "restorePc", 123); set(a, "restoringJournal", false); set(a, "waitId", 7L);
        set(a, "animationWait", false); set(a, "sessionRequiresJournal", false);
        set(a, "callbackRequiresJournal", false); set(a, "callbackCheckpointBlocked", false);
        set(a, "checkpointJournal", ""); set(a, "parallelTextDisplayed", false);
        set(a, "gesturesDisabled", false); set(a, "dataActionsDisabled", false);
        set(a, "currentSpeaker", "seed"); ((TextView) get(a, "speaker")).setAlpha(0.25f);
        ((TextView) get(a, "speaker")).setText("visible seed");
        ((View) get(a, "saveButton")).setEnabled(false); ((View) get(a, "loadButton")).setEnabled(true);
        set(a, "storyResources", "seed-resources");
        ((List<Object>) get(a, "dialogueHistory")).clear();
        ((Set<Object>) get(a, "pendingRestoreGalleryFlags")).clear();
        ((Set<Object>) get(a, "pendingRestoreGalleryFlags")).add("preexisting");
        for (String field : MAPS) ((Map<?, ?>) get(a, field)).clear();
        set(a, "lastVoiceEvent", play("previousVoice", "Voice.arc", 1, 0, 0, 0));
        set(a, "seenPages", new LinkedHashSet<String>(seen ? Arrays.asList("CO_01@55", "already seen😀") : Collections.emptyList()));
        ((Set<Object>) get(a, "pendingRestoreSeenPages")).clear();
        ((Set<Object>) get(a, "pendingRestoreSeenPages")).add("pending before import");
        ((TextView) get(a, "status")).setText("host-state fixture");
    }
    private static Map<String, Object> state(Activity a) throws Exception {
        Map<String, Object> value = new LinkedHashMap<>();
        for (String field : new String[]{"currentSpeaker", "gesturesDisabled", "dataActionsDisabled", "callbackRequiresJournal", "callbackCheckpointBlocked", "storyResources", "lastVoiceEvent", "restorePc", "running"}) value.put(field, get(a, field));
        value.put("speakerAlpha", ((TextView) get(a, "speaker")).getAlpha());
        value.put("speakerText", ((TextView) get(a, "speaker")).getText().toString());
        value.put("speakerVisibility", ((TextView) get(a, "speaker")).getVisibility());
        value.put("messageMenuEnabled", ((View) get(a, "messageMenu")).isEnabled());
        value.put("saveEnabled", ((View) get(a, "saveButton")).isEnabled());
        value.put("loadEnabled", ((View) get(a, "loadButton")).isEnabled());
        value.put("history", new ArrayList<>((List<?>) get(a, "dialogueHistory")));
        value.put("gallery", new HashSet<>((Set<?>) get(a, "pendingRestoreGalleryFlags")));
        for (String field : MAPS) value.put(field, field.equals("restoredSounds") ? pairs((Map<?, ?>) get(a, field)) : new HashMap<>((Map<?, ?>) get(a, field)));
        value.putAll(sideEffects(a));
        return value;
    }
    private static List<List<Object>> pairs(Map<?, ?> map) {
        List<List<Object>> values = new ArrayList<>();
        for (Map.Entry<?, ?> entry : map.entrySet()) values.add(Arrays.asList(entry.getKey(), entry.getValue()));
        return values;
    }
    private static String[] collectionFields() {
        return new String[]{"loopOrdinals", "voiceOrdinals", "replayedGainBases", "restoredSounds", "dialogueHistory", "pendingRestoreGalleryFlags", "pendingRestoreSeenPages", "seenPages"};
    }
    @SuppressWarnings({"rawtypes", "unchecked"}) private static void restoreCollections(Activity a, Map<String, Object> originals) throws Exception {
        for (Map.Entry<String, Object> row : originals.entrySet()) {
            Object destination = get(a, row.getKey());
            if (destination instanceof Map) { ((Map) destination).clear(); ((Map) destination).putAll((Map) row.getValue()); }
            else { ((Collection) destination).clear(); ((Collection) destination).addAll((Collection) row.getValue()); }
        }
    }
    private static Map<String, Object> sideEffects(Activity a) throws Exception {
        Map<String, Object> value = new HashMap<>();
        for (String field : new String[]{"seenPages", "pendingRestoreSeenPages"}) value.put(field, new HashSet<>((Set<?>) get(a, field)));
        for (String field : new String[]{"audioSlots", "registeredVoiceSlots", "failedAudioLoops"}) value.put(field, new HashMap<>((Map<?, ?>) get(a, field)));
        value.put("audioVoices", new ArrayList<>((Collection<?>) get(a, "audioVoices")));
        value.put("lastVoiceEvent", get(a, "lastVoiceEvent"));
        return value;
    }
    private static void reject(Activity a, String wire) throws Exception {
        Map<String, Object> before = state(a);
        boolean rejected = false;
        try { invoke(a, "installHostState", new Class<?>[]{String.class}, wire); }
        catch (java.lang.reflect.InvocationTargetException expected) { rejected = true; }
        require(rejected, "Malformed/out-of-session host state was accepted");
        require(state(a).equals(before), "Rejected host state partially installed");
    }
    private static String play(String slot, String archive, int offset, int repeats, int pan, int associated) {
        return "A\t" + slot + "\t" + archive + "\t" + offset + "\t20\t" + repeats + "\t800\t0\t0\t" + pan + "\t2\t" + associated;
    }
    private static Fixture handwritten() {
        String voice = play("qaVoice", "Voice.arc", 31, 0, -300, 0);
        String loop = play("qaLoop", "Bgm.arc", 11, -1, -500, 0);
        List<String> events = Arrays.asList("N\tinitial名字😀", "H\tdiscard", "GAL\t1008,1008",
            "AV\tqaLoop\t111\t30", play("qaLoop", "Bgm.arc", 10, -1, 100, 1), "AV\tqaLoop\t600\t30", "P\tqaLoop\t700\t0",
            play("qaVoice", "Voice.arc", 30, 0, 100, 1), play("qaVoice", "Voice.arc", 31, 0, 100, 1), "AV\tqaVoice\t200\t0", "P\tqaVoice\t-300\t0",
            play("qaSe", "Se.arc", 40, -1, 0, 0), "AV\tqaSe\t400\t0", play("qaSe", "Se.arc", 41, 0, 0, 0),
            play("qaStop", "Voice.arc", 50, 0, 0, 0), "F\tqaStop\t100", play("qaLoop", "Bgm.arc", 11, -1, 0, 0), "AV\tqaLoop\t700\t10",
            "P\tqaLoop\t200\t1", "P\tqaLoop\t-500\t0", "G\ttrue\ttrue", "L\tfalse", "RESOURCE\told", "I", "N\t", "H\t",
            "N\t末尾😀\t\n\0", "H\t逐字\t回看\n\0🚀", "GAL\t1100,1008", "G\tfalse\tfalse", "L\ttrue", "RESOURCE\tresources😀");
        List<String> tokens = new ArrayList<>(Arrays.asList("V1", "末尾😀\t\n\0", "true", "2", "", "逐字\t回看\n\0🚀",
            "true", "false", "false", "true", "true", "true", "resources😀", "2", "1008", "1100",
            "2", "qaLoop", "2", "qaSe", "1", "2", "qaVoice", "2", "qaStop", "1", "1", "qaLoop", "700", "2", voice, "0", loop, "0"));
        StringBuilder wire = new StringBuilder("HOST_STATE\t");
        for (String token : tokens) wire.append(token.length()).append(':').append(token);
        return new Fixture(events, wire.toString());
    }
    private static Fixture readFixture(File file) throws Exception {
        Fields fields = new Fields(new String(Files.readAllBytes(file.toPath()), StandardCharsets.UTF_8));
        int count = Integer.parseInt(fields.next());
        require(count > 0 && count <= 100000, "Invalid external fixture event count");
        List<String> events = new ArrayList<>();
        for (int i = 0; i < count; i++) events.add(fields.next());
        String wire = fields.next();
        require(fields.atEnd(), "External fixture trailing data");
        return new Fixture(events, wire);
    }
    private static final class Fields {
        final String value; int cursor;
        Fields(String value) { this.value = value; }
        String next() {
            int colon = value.indexOf(':', cursor);
            require(colon >= cursor, "Fixture missing field length");
            int length = Integer.parseInt(value.substring(cursor, colon));
            require(length >= 0 && length <= value.length() - colon - 1, "Fixture field length");
            cursor = colon + 1 + length;
            return value.substring(colon + 1, cursor);
        }
        boolean atEnd() { return cursor == value.length(); }
    }
    private static final class Fixture {
        final List<String> events; final String wire;
        Fixture(List<String> events, String wire) { this.events = events; this.wire = wire; }
    }
}
