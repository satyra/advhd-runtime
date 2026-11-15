package org.advhd.probe;

import static org.advhd.probe.AfterScenario.get;
import static org.advhd.probe.AfterScenario.invoke;
import static org.advhd.probe.AfterScenario.main;
import static org.advhd.probe.AfterScenario.require;
import static org.advhd.probe.AfterScenario.set;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Context;
import android.content.SharedPreferences;
import android.os.Build;
import android.os.Bundle;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import java.io.File;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import kotlin.LazyKt;
import org.json.JSONArray;
import org.json.JSONObject;

/** Drives the same MainActivity handlers as replay GAL, text, and completion events. */
final class RestoreAtomicityScenario {
    private static final String NAME = "round119-restore-atomicity";
    private static final String FLAGS = "gallery_flags_v1";
    private static final String SEEN = "seen_pages";
    private static final String SEEN_ID = "seen_identity";
    private static final String IDENTITY = "round119-restore-test-identity";
    private static final String VALID_G1 = "G1\tfalse\t1000";
    private static final String G1_MISSING_LOOP = VALID_G1 +
            "\nL\tq119_loop\tSe.arc\t0\t16\t1\t700\t700\t0\t0\t700\ttrue";
    private static final Class<?>[] START_PARAMETERS = {
        String.class, String.class, int.class, int.class, String.class, boolean.class,
        String.class, String.class, String.class, String.class, String.class
    };

    static void run(Instrumentation test, Bundle args) {
        Context context = test.getTargetContext();
        Bundle result = new Bundle();
        JSONObject evidence = new JSONObject();
        Throwable failure = null;
        try {
            evidence.put("android_sdk", Build.VERSION.SDK_INT);
            SharedPreferences realSettings = context.getSharedPreferences("player_settings", Context.MODE_PRIVATE);
            SharedPreferences realSaves = context.getSharedPreferences("opening_checkpoint_v1", Context.MODE_PRIVATE);
            Map<String, ?> settingsBefore = realSettings.getAll();
            Map<String, ?> savesBefore = realSaves.getAll();
            try {
                File game = new File(context.getExternalFilesDir(null), "game");
                require(!settingsBefore.isEmpty() || !new File(game, "Script.arc").isFile(),
                        "Activity launch would initialize real app preferences");
                try (PrivateSettings fixture = new PrivateSettings(context)) {
                    runCases(test, fixture, evidence);
                }
            } finally {
                boolean settingsIntact = settingsBefore.equals(realSettings.getAll());
                boolean savesIntact = savesBefore.equals(realSaves.getAll());
                evidence.put("real_settings_preferences_unchanged", settingsIntact)
                        .put("real_save_preferences_unchanged", savesIntact);
                require(settingsIntact && savesIntact, "Real app preference maps changed");
            }
        } catch (Throwable error) {
            failure = error;
        }
        try {
            evidence.put("passed", failure == null);
            if (failure != null) evidence.put("error", stackTrace(failure));
            File output = new File(context.getExternalFilesDir(null), NAME + ".json");
            Files.write(output.toPath(), evidence.toString(2).getBytes(StandardCharsets.UTF_8));
        } catch (Exception reportError) {
            if (failure == null) failure = reportError;
            else failure.addSuppressed(reportError);
        }
        if (failure != null) result.putString("error", stackTrace(failure));
        result.putString("stream", "RESTORE_ATOMICITY" + (failure == null ? " passed\n" : " failed: " + failure + "\n"));
        test.finish(failure == null ? Activity.RESULT_OK : Activity.RESULT_CANCELED, result);
    }

    private static void runCases(Instrumentation test, PrivateSettings fixture, JSONObject evidence) throws Exception {
        SharedPreferences prefs = open(fixture.xml);
        require(prefs.edit().putStringSet(FLAGS, keys("1008")).putStringSet(SEEN, keys("23"))
                .putString(SEEN_ID, IDENTITY).putInt("volume_318", 1000).commit(), "Cannot seed private settings");
        Map<String, ?> baseline = prefs.getAll();
        byte[] diskBefore = Files.readAllBytes(fixture.xml.toPath());
        Activity activity = AnimationCheckpointTestSupport.launch(test);
        try {
            checkNativeBoundary(test, activity, fixture, evidence);
            Field delegate = AnimationCheckpointTestSupport.field("settings$delegate");
            Object[] original = (Object[]) main(test, () -> new Object[]{delegate.get(activity),
                    get(activity, "seenIdentity"), get(activity, "seenPages"), get(activity, "displayedWasSeen")});
            List<Map<String, ?>> notifications = new ArrayList<>();
            SharedPreferences.OnSharedPreferenceChangeListener listener = (store, key) -> notifications.add(store.getAll());
            prefs.registerOnSharedPreferenceChangeListener(listener);
            try {
                main(test, () -> {
                    delegate.set(activity, LazyKt.lazyOf(prefs));
                    set(activity, "seenIdentity", IDENTITY);
                    set(activity, "seenPages", keys("23"));
                    return null;
                });
                checkFailure(test, activity, fixture, prefs, baseline, diskBefore, notifications, evidence);
                checkCancellation(test, activity, fixture, prefs, baseline, diskBefore, notifications, evidence);
                Map<String, ?> restored = checkSuccess(test, activity, fixture, prefs, baseline, diskBefore, notifications, evidence);
                checkLive(test, activity, fixture, prefs, restored, evidence);
            } finally {
                prefs.unregisterOnSharedPreferenceChangeListener(listener);
                main(test, () -> {
                    try {
                        invoke(activity, "discardRestore");
                    } finally {
                        delegate.set(activity, original[0]);
                        set(activity, "seenIdentity", original[1]);
                        set(activity, "seenPages", original[2]);
                        set(activity, "displayedWasSeen", original[3]);
                    }
                    require(delegate.get(activity) == original[0], "Could not restore the original settings delegate");
                    return null;
                });
            }
        } finally {
            AnimationCheckpointTestSupport.finish(test, activity);
        }
    }

    private static void checkNativeBoundary(Instrumentation test, Activity activity, PrivateSettings fixture,
                                            JSONObject evidence) throws Exception {
        JSONArray rejections = new JSONArray();
        evidence.put("native_boundary_rejections", rejections);
        File checkpointRoot = new File(fixture.directory, "movie-checkpoints");
        main(test, () -> {
            Object session = get(activity, "nativeSessionId");
            Object ownsSession = get(activity, "ownsNativeSession");
            require(Long.valueOf(0L).equals(session) && Boolean.FALSE.equals(ownsSession),
                    "Boundary validation requires an idle activity");
            rejections.put(rejectBoundary(activity, fixture.directory, checkpointRoot, "OTHER", 42, 0));
            rejections.put(rejectBoundary(activity, fixture.directory, checkpointRoot, "ROOT", 43, 0));
            rejections.put(rejectBoundary(activity, fixture.directory, checkpointRoot, "ROOT", 42, 1));
            require(session.equals(get(activity, "nativeSessionId")) && ownsSession.equals(get(activity, "ownsNativeSession")),
                    "Rejected JNI restore changed session ownership");
            require(!checkpointRoot.exists(), "Rejected JNI restore created its movie checkpoint directory");
            return null;
        });
        evidence.put("native_session_unchanged", true);
    }

    private static String rejectBoundary(Activity activity, File root, File checkpointRoot,
                                         String script, int pc, int marker) throws Exception {
        try {
            invoke(activity, "nativeStart", START_PARAMETERS, root.getAbsolutePath(), script, pc, marker,
                    "", true, "J1;1,T:ROOT:42:3=", checkpointRoot.getAbsolutePath(), "S1:opening", "", "");
        } catch (InvocationTargetException error) {
            Throwable cause = error.getCause();
            String expected = "Checkpoint journal boundary T at ROOT:42 marker=0 differs from slot " +
                    script + ":" + pc + " marker=" + marker;
            require(cause instanceof IllegalStateException && expected.equals(cause.getMessage()),
                    "JNI failed outside boundary validation: " + cause);
            return expected;
        }
        throw new AssertionError("JNI accepted a journal for the wrong checkpoint slot");
    }

    private static void checkFailure(Instrumentation test, Activity activity, PrivateSettings fixture,
                                     SharedPreferences prefs, Map<String, ?> baseline, byte[] diskBefore,
                                     List<Map<String, ?>> notifications, JSONObject evidence) throws Exception {
        main(test, () -> {
            beginReplay(activity, G1_MISSING_LOOP);
            recordGallery(activity, "1009");
            recordPage(activity, "CO_01", 240);
            requirePending(activity, keys("1009"), keys("240"));
            return null;
        });
        requireUntouched(prefs, fixture, baseline, diskBefore, notifications, "G1 replay");
        Throwable rejected = finishExpectingFailure(test, activity);
        require(rejected instanceof IllegalStateException && rejected.getMessage() != null &&
                        rejected.getMessage().contains("q119_loop=700"),
                "Expected the G1 replayed-gain mismatch, got " + rejected);
        requireUntouched(prefs, fixture, baseline, diskBefore, notifications, "G1 failure");
        main(test, () -> {
            invoke(activity, "discardRestore");
            requireCleared(activity);
            return null;
        });
        requireUntouched(prefs, fixture, baseline, diskBefore, notifications, "G1 cleanup");
        evidence.put("g1_failure", new JSONObject().put("message", rejected.getMessage())
                .put("memory_unchanged", true).put("disk_unchanged", true)
                .put("pending_state_cleared", true));
    }

    private static void checkCancellation(Instrumentation test, Activity activity, PrivateSettings fixture,
                                          SharedPreferences prefs, Map<String, ?> baseline, byte[] diskBefore,
                                          List<Map<String, ?>> notifications, JSONObject evidence) throws Exception {
        main(test, () -> {
            beginReplay(activity, VALID_G1);
            recordGallery(activity, "1010");
            recordPage(activity, "CO_01", 241);
            requirePending(activity, keys("1010"), keys("241"));
            invoke(activity, "clearOpening");
            requireCleared(activity);
            return null;
        });
        requireUntouched(prefs, fixture, baseline, diskBefore, notifications, "Cancelled replay");
        evidence.put("cancellation", new JSONObject().put("memory_unchanged", true).put("disk_unchanged", true)
                .put("pending_state_cleared", true));
    }

    private static Map<String, ?> checkSuccess(Instrumentation test, Activity activity, PrivateSettings fixture,
                                               SharedPreferences prefs, Map<String, ?> baseline, byte[] diskBefore,
                                               List<Map<String, ?>> notifications, JSONObject evidence) throws Exception {
        main(test, () -> {
            beginReplay(activity, VALID_G1);
            recordGallery(activity, "1011");
            recordPage(activity, "CO_01", 242);
            recordPage(activity, "QA_ROUTE", 243);
            requirePending(activity, keys("1011"), keys("242", "QA_ROUTE@243"));
            return null;
        });
        requireUntouched(prefs, fixture, baseline, diskBefore, notifications, "Successful replay before completion");
        try {
            fixture.blockWrites();
            Throwable rejected = finishExpectingFailure(test, activity);
            require(rejected instanceof IllegalStateException &&
                            "\u8bfb\u6863\u8fdb\u5ea6\u4fdd\u5b58\u5931\u8d25".equals(rejected.getMessage()),
                    "Expected the restore preference write failure, got " + rejected);
            requireUnchangedMaps(prefs, fixture, baseline, diskBefore, "Blocked restore preference write");
            main(test, () -> {
                require(keys("23").equals(get(activity, "seenPages")), "Failed commit published the in-memory seen set");
                requirePending(activity, keys("1011"), keys("242", "QA_ROUTE@243"));
                notifications.clear();
                return null;
            });
            evidence.put("blocked_restore_commit", new JSONObject().put("rename_errno", "EACCES")
                    .put("memory_unchanged", true).put("disk_unchanged", true));
        } finally {
            fixture.allowWrites();
        }
        main(test, () -> {
            invoke(activity, "finishRestore");
            requireCleared(activity);
            return null;
        });
        Map<String, Object> expected = new HashMap<>(baseline);
        expected.put(FLAGS, keys("1008", "1011"));
        expected.put(SEEN, keys("23", "242", "QA_ROUTE@243"));
        require(expected.equals(prefs.getAll()) && expected.equals(open(fixture.xml).getAll()),
                "Successful restore did not persist exactly its own GAL and seen updates");
        require(notifications.size() == 2 && notifications.stream().allMatch(expected::equals),
                "A preference listener observed a partial restore publication: " + notifications);
        evidence.put("successful_restore", new JSONObject().put("gallery_flags", new JSONArray(prefs.getStringSet(FLAGS, null)))
                .put("seen_pages", new JSONArray(prefs.getStringSet(SEEN, null))).put("preference_notifications", notifications.size())
                .put("all_notifications_saw_both_updates", true));
        return expected;
    }

    private static Throwable finishExpectingFailure(Instrumentation test, Activity activity) {
        return (Throwable) main(test, () -> {
            try {
                invoke(activity, "finishRestore");
            } catch (InvocationTargetException error) {
                return error.getCause();
            }
            throw new AssertionError("The restore unexpectedly completed");
        });
    }

    private static void checkLive(Instrumentation test, Activity activity, PrivateSettings fixture,
                                  SharedPreferences prefs, Map<String, ?> restored, JSONObject evidence) throws Exception {
        main(test, () -> {
            recordGallery(activity, "1012");
            recordPage(activity, "CO_01", 244);
            requirePending(activity, keys(), keys());
            require(Boolean.FALSE.equals(get(activity, "displayedWasSeen")), "New live page was treated as read");
            recordPage(activity, "CO_01", 244);
            require(Boolean.TRUE.equals(get(activity, "displayedWasSeen")), "Repeated live page was treated as unread");
            return null;
        });
        require(prefs.edit().commit(), "Could not await the live seen apply write");
        Map<String, Object> expected = new HashMap<>(restored);
        expected.put(FLAGS, keys("1008", "1011", "1012"));
        expected.put(SEEN, keys("23", "242", "QA_ROUTE@243", "244"));
        require(expected.equals(prefs.getAll()) && expected.equals(open(fixture.xml).getAll()),
                "Normal live GAL or seen progress was not persisted");
        evidence.put("live", new JSONObject().put("gallery_flags", new JSONArray(prefs.getStringSet(FLAGS, null)))
                .put("seen_pages", new JSONArray(prefs.getStringSet(SEEN, null))).put("repeated_page_reported_seen", true));
    }

    private static void beginReplay(Activity activity, String gain) throws Exception {
        set(activity, "restorePc", 240);
        set(activity, "restoreMarker", 119);
        set(activity, "restoringJournal", true);
        set(activity, "restoredAudio", AudioSceneCheckpoint.Companion.decode(gain));
    }

    private static void recordGallery(Activity activity, String flag) throws Exception {
        invoke(activity, "recordGalleryFlags", new Class<?>[]{Collection.class}, keys(flag));
    }

    private static void recordPage(Activity activity, String script, int pc) throws Exception {
        set(activity, "currentScript", script);
        invoke(activity, "noteDisplayedPage", new Class<?>[]{int.class}, pc);
    }

    private static void requirePending(Activity activity, Set<String> flags, Set<String> seen) throws Exception {
        require(flags.equals(get(activity, "pendingRestoreGalleryFlags")), "Unexpected pending gallery flags");
        require(seen.equals(get(activity, "pendingRestoreSeenPages")), "Unexpected pending seen pages");
    }

    private static void requireCleared(Activity activity) throws Exception {
        require(get(activity, "restorePc") == null && Boolean.FALSE.equals(get(activity, "restoringJournal"))
                        && Integer.valueOf(0).equals(get(activity, "restoreMarker"))
                        && get(activity, "restoredAudio") == null, "Restore marker or audio state remained active");
        requirePending(activity, keys(), keys());
    }

    private static void requireUntouched(SharedPreferences prefs, PrivateSettings fixture, Map<String, ?> baseline,
                                         byte[] diskBefore, List<Map<String, ?>> notifications, String phase) throws Exception {
        requireUnchangedMaps(prefs, fixture, baseline, diskBefore, phase);
        require(notifications.isEmpty(), phase + " notified settings listeners");
    }

    private static void requireUnchangedMaps(SharedPreferences prefs, PrivateSettings fixture, Map<String, ?> baseline,
                                             byte[] diskBefore, String phase) throws Exception {
        require(baseline.equals(prefs.getAll()), phase + " changed the current settings map");
        require(Arrays.equals(diskBefore, Files.readAllBytes(fixture.xml.toPath()))
                        && baseline.equals(open(fixture.xml).getAll()), phase + " changed stored settings");
    }

    private static Set<String> keys(String... values) {
        return new HashSet<>(Arrays.asList(values));
    }

    private static SharedPreferences open(File xml) throws ReflectiveOperationException {
        Constructor<?> constructor = Class.forName("android.app.SharedPreferencesImpl")
                .getDeclaredConstructor(File.class, int.class);
        constructor.setAccessible(true);
        return (SharedPreferences) constructor.newInstance(xml, Context.MODE_PRIVATE);
    }

    private static final class PrivateSettings implements AutoCloseable {
        final File directory;
        final File xml;
        final File backup;
        final int originalMode;

        PrivateSettings(Context context) throws Exception {
            directory = new File(context.getFilesDir(), NAME);
            Files.createDirectory(directory.toPath());
            xml = new File(directory, "settings.xml");
            backup = new File(directory, "settings.xml.bak");
            originalMode = Os.stat(directory.getPath()).st_mode & 0777;
        }

        void blockWrites() throws ErrnoException {
            require(xml.isFile() && !backup.exists(), "Expected existing settings without a backup");
            Os.chmod(directory.getPath(), 0500);
            try {
                Os.rename(xml.getPath(), backup.getPath());
            } catch (ErrnoException error) {
                require(error.errno == OsConstants.EACCES, "Expected rename EACCES, got " + error);
                return;
            }
            throw new AssertionError("The private settings rename unexpectedly succeeded");
        }

        void allowWrites() throws ErrnoException {
            Os.chmod(directory.getPath(), originalMode);
        }

        @Override public void close() throws Exception {
            allowWrites();
            Files.deleteIfExists(backup.toPath());
            Files.deleteIfExists(xml.toPath());
            Files.delete(directory.toPath());
        }
    }

    private static String stackTrace(Throwable error) {
        StringWriter trace = new StringWriter();
        error.printStackTrace(new PrintWriter(trace));
        return trace.toString();
    }
}
