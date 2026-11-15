package org.advhd.probe;

import static org.advhd.probe.AfterScenario.invoke;
import static org.advhd.probe.AfterScenario.main;
import static org.advhd.probe.AfterScenario.require;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.drawable.Drawable;
import android.os.Build;
import android.os.Bundle;
import android.system.ErrnoException;
import android.system.Os;
import android.system.OsConstants;
import android.text.Editable;
import android.text.TextWatcher;
import android.widget.ImageView;
import android.widget.TextView;
import java.io.File;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.Collections;
import java.util.HashMap;
import java.util.Map;
import kotlin.LazyKt;
import org.json.JSONArray;
import org.json.JSONObject;

/** Exercises Android's real preference writer against an unwritable private test directory. */
final class StorageAtomicityScenario {
    private static final String NAME = "round119-storage-atomicity";
    private static final String FAILED = "\u5199\u5165\u5b58\u6863\u5931\u8d25";
    private static final String[] FIELDS = {
        "pc", "marker", "script", "entry", "choices", "journal", "gain_state", "sample",
        "date", "preview", "thumbnail"
    };
    private static final Class<?>[] WRITE_PARAMETERS = {
        int.class, int.class, String.class, String.class, boolean.class, int.class
    };

    static void run(Instrumentation test, Bundle args) {
        Bundle result = new Bundle();
        String mode = args.getString("storage_atomicity");
        Throwable failure = null;
        try {
            require("contract".equals(mode) || "checkpoint".equals(mode), "Unknown storage_atomicity mode");
            Context context = test.getTargetContext();
            SharedPreferences realSaves = context.getSharedPreferences("opening_checkpoint_v1", Context.MODE_PRIVATE);
            SharedPreferences realSettings = context.getSharedPreferences("player_settings", Context.MODE_PRIVATE);
            Map<String, ?> savesBefore = realSaves.getAll();
            Map<String, ?> settingsBefore = realSettings.getAll();
            JSONObject report = new JSONObject()
                    .put("mode", mode).put("android_sdk", Build.VERSION.SDK_INT);
            try {
                try (PrivateStore store = new PrivateStore(context)) {
                    SharedPreferences prefs = open(store.xml);
                    if (mode.equals("contract")) {
                        checkContract(store, prefs, report);
                    } else {
                        File game = new File(context.getExternalFilesDir(null), "game");
                        require(!settingsBefore.isEmpty() || !new File(game, "Script.arc").isFile(),
                                "Activity launch would initialize settings in the real preferences");
                        checkCheckpoints(test, store, prefs, report);
                    }
                }
            } catch (Throwable error) {
                failure = error;
                report.put("error", stackTrace(error));
            } finally {
                boolean savesIntact = savesBefore.equals(realSaves.getAll());
                boolean settingsIntact = settingsBefore.equals(realSettings.getAll());
                report.put("real_save_preferences_unchanged", savesIntact)
                        .put("real_settings_preferences_unchanged", settingsIntact);
                if (!savesIntact || !settingsIntact) {
                    AssertionError error = new AssertionError("Real app preference maps changed");
                    if (failure == null) failure = error;
                    else failure.addSuppressed(error);
                    report.put("error", stackTrace(failure));
                }
                report.put("passed", failure == null);
                File output = new File(context.getExternalFilesDir(null), NAME + "-" + mode + ".json");
                Files.write(output.toPath(), report.toString(2).getBytes(StandardCharsets.UTF_8));
            }
        } catch (Throwable error) {
            if (failure == null) failure = error;
            else failure.addSuppressed(error);
        }
        if (failure != null) result.putString("error", stackTrace(failure));
        result.putString("stream", "STORAGE_ATOMICITY " + mode + (failure == null ? " passed\n" : " failed: " + failure + "\n"));
        test.finish(failure == null ? Activity.RESULT_OK : Activity.RESULT_CANCELED, result);
    }

    private static void checkContract(PrivateStore store, SharedPreferences prefs, JSONObject report) throws Exception {
        require(prefs.edit().putString("replace", "previous").putInt("remove", 119).commit(),
                "Cannot seed the framework commit fixture");
        Map<String, ?> before = prefs.getAll();
        String diskBefore = sha256(store.xml);
        try {
            store.blockWrites();
            boolean committed = prefs.edit().putString("replace", "candidate").remove("remove")
                    .putBoolean("insert", true).commit();
            Map<String, ?> after = prefs.getAll();
            String diskAfter = sha256(store.xml);
            report.put("rename_errno", "EACCES").put("commit_returned", committed)
                    .put("memory_before", new JSONObject(before)).put("memory_after", new JSONObject(after))
                    .put("disk_sha256_before", diskBefore).put("disk_sha256_after", diskAfter);
            require(!committed, "Blocked framework commit unexpectedly succeeded");
            require(after.size() == 2 && "candidate".equals(prefs.getString("replace", null))
                            && !prefs.contains("remove") && prefs.getBoolean("insert", false),
                    "Failed framework commit did not expose the candidate memory map");
            require(diskBefore.equals(diskAfter) && before.equals(open(store.xml).getAll()),
                    "Failed framework commit changed the previous on-disk record");
        } finally {
            store.allowWrites();
        }
    }

    private static void checkCheckpoints(Instrumentation test, PrivateStore store, SharedPreferences prefs,
                                         JSONObject report) throws Exception {
        require(prefs.edit().putBoolean("fixture_flag", true).putFloat("fixture_float", 1.25f)
                        .putStringSet("fixture_set", Collections.singleton("retain")).commit(),
                "Cannot seed unrelated preference types");
        Activity activity = AnimationCheckpointTestSupport.launch(test);
        try {
            Field delegate = AnimationCheckpointTestSupport.field("saves$delegate");
            Object original = main(test, () -> delegate.get(activity));
            try {
                main(test, () -> {
                    delegate.set(activity, LazyKt.lazyOf(prefs));
                    return null;
                });
                JSONArray cases = new JSONArray();
                report.put("checkpoints", cases);
                checkSlot(test, activity, store, prefs, cases, "manual", new int[]{1}, 100);
                checkSlot(test, activity, store, prefs, cases, "automatic", new int[]{201, 202, 203, 204, 205}, 200);
                checkSlot(test, activity, store, prefs, cases, "quick", new int[]{0, 101, 102, 103, 104}, 300);
            } finally {
                main(test, () -> {
                    delegate.set(activity, original);
                    require(delegate.get(activity) == original, "Could not restore the original saves delegate");
                    return null;
                });
            }
        } finally {
            AnimationCheckpointTestSupport.finish(test, activity);
        }
    }

    private static void checkSlot(Instrumentation test, Activity activity, PrivateStore store, SharedPreferences prefs,
                                  JSONArray cases, String name, int[] slots, int pcBase) throws Exception {
        int slot = slots[0];
        boolean automatic = slot == 201;
        for (int i = 0; i < slots.length; i++) {
            require(!writeCheckpoint(test, activity, slot, pcBase + i, name + " seed " + i, automatic, i + 1),
                    name + " seed write reported failure");
        }
        Map<String, ?> before = prefs.getAll();
        for (int i = 0; i < slots.length; i++) {
            for (String field : FIELDS) {
                require(before.containsKey(key(slots[i], field)), name + " seed record lacks field " + field);
            }
            require(before.get(key(slots[i], "pc")).equals(pcBase + slots.length - 1 - i),
                    name + " seed rotation differs at slot " + slots[i]);
        }
        String diskBefore = sha256(store.xml);
        int newPc = pcBase + slots.length;
        int marker = slots.length + 1;
        String preview = name + " retry " + newPc;
        JSONObject observation = new JSONObject().put("kind", name).put("slots", new JSONArray(slots))
                .put("disk_sha256_before", diskBefore);
        cases.put(observation);
        try {
            store.blockWrites();
            boolean failureReported = writeCheckpoint(test, activity, slot, newPc, preview, automatic, marker);
            String diskAfter = sha256(store.xml);
            boolean memoryIntact = before.equals(prefs.getAll());
            boolean reopenedIntact = before.equals(open(store.xml).getAll());
            observation.put("rename_errno", "EACCES").put("write_failure_reported", failureReported)
                    .put("disk_sha256_after_failure", diskAfter).put("memory_unchanged", memoryIntact)
                    .put("reopened_records_unchanged", reopenedIntact);
            require(failureReported, name + " blocked write did not report a commit failure");
            require(memoryIntact, name + " blocked write altered the current preference map");
            require(diskBefore.equals(diskAfter) && reopenedIntact, name + " blocked write altered persisted records");
        } finally {
            store.allowWrites();
        }
        require(!writeCheckpoint(test, activity, slot, newPc, preview, automatic, marker), name + " retry reported failure");
        Map<String, ?> after = prefs.getAll();
        require(Integer.valueOf(newPc).equals(after.get(key(slot, "pc")))
                        && Integer.valueOf(marker).equals(after.get(key(slot, "marker")))
                        && preview.equals(after.get(key(slot, "preview"))),
                name + " retry did not publish the replacement record");
        Map<String, Object> expected = new HashMap<>(before);
        for (String field : FIELDS) {
            String head = key(slot, field);
            require(after.containsKey(head), name + " retry record lacks field " + field);
            expected.put(head, after.get(head));
            for (int i = 1; i < slots.length; i++) {
                expected.put(key(slots[i], field), before.get(key(slots[i - 1], field)));
            }
        }
        require(expected.equals(after) && expected.equals(open(store.xml).getAll()),
                name + " retry changed unrelated preferences or rotated more than once");
        String diskRecovered = sha256(store.xml);
        require(!diskBefore.equals(diskRecovered), name + " retry did not change the persisted file");
        observation.put("retry_succeeded", true).put("disk_sha256_after_retry", diskRecovered);
    }

    private static boolean writeCheckpoint(Instrumentation test, Activity activity, int slot, int pc, String preview,
                                           boolean automatic, int marker) {
        return (Boolean) main(test, () -> {
            TextView status = (TextView) AfterScenario.get(activity, "status");
            ImageView background = (ImageView) AfterScenario.get(activity, "background");
            Drawable initial = background.getDrawable();
            Bitmap frame = Bitmap.createBitmap(64, 36, Bitmap.Config.ARGB_8888);
            frame.eraseColor(Color.rgb(pc % 256, pc / 256, 119));
            FailureObserver writes = new FailureObserver();
            status.addTextChangedListener(writes);
            try {
                background.setImageBitmap(frame);
                invoke(activity, "writeCheckpoint", WRITE_PARAMETERS, slot, pc, "CO_01", preview, automatic, marker);
                return writes.reported;
            } finally {
                status.removeTextChangedListener(writes);
                background.setImageDrawable(initial);
                frame.recycle();
            }
        });
    }

    private static final class FailureObserver implements TextWatcher {
        boolean reported;

        @Override public void beforeTextChanged(CharSequence text, int start, int count, int after) {}
        @Override public void onTextChanged(CharSequence text, int start, int before, int count) {
            reported |= FAILED.contentEquals(text);
        }
        @Override public void afterTextChanged(Editable text) {}
    }

    private static SharedPreferences open(File xml) throws ReflectiveOperationException {
        Constructor<?> constructor;
        try {
            constructor = Class.forName("android.app.SharedPreferencesImpl")
                    .getDeclaredConstructor(File.class, int.class);
            constructor.setAccessible(true);
            return (SharedPreferences) constructor.newInstance(xml, Context.MODE_PRIVATE);
        } catch (ReflectiveOperationException | SecurityException error) {
            throw new ReflectiveOperationException("Framework SharedPreferencesImpl(File,int) is not accessible for the private fixture", error);
        }
    }

    private static final class PrivateStore implements AutoCloseable {
        final File directory;
        final File xml;
        final File backup;
        final int originalMode;

        PrivateStore(Context context) throws Exception {
            directory = new File(context.getFilesDir(), NAME);
            Files.createDirectory(directory.toPath());
            originalMode = Os.stat(directory.getPath()).st_mode & 0777;
            xml = new File(directory, "preferences.xml");
            backup = new File(directory, "preferences.xml.bak");
        }

        void blockWrites() throws Exception {
            require(xml.isFile() && !backup.exists(), "Expected an existing preferences file without a backup");
            Os.chmod(directory.getPath(), 0500);
            require((Os.stat(directory.getPath()).st_mode & 0777) == 0500, "Private directory is not owner read/execute only");
            try {
                Os.rename(xml.getPath(), backup.getPath());
            } catch (ErrnoException error) {
                require(error.errno == OsConstants.EACCES, "Expected rename EACCES, got " + error);
                return;
            }
            throw new AssertionError("Rename unexpectedly succeeded in the read-only directory");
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

    private static String key(int slot, String field) {
        return slot == 1 ? field : "slot_" + slot + "_" + field;
    }

    private static String sha256(File file) throws Exception {
        byte[] digest = MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(file.toPath()));
        StringBuilder hex = new StringBuilder();
        for (byte value : digest) {
            hex.append(Character.forDigit((value >>> 4) & 15, 16));
            hex.append(Character.forDigit(value & 15, 16));
        }
        return hex.toString();
    }

    private static String stackTrace(Throwable error) {
        StringWriter trace = new StringWriter();
        error.printStackTrace(new PrintWriter(trace));
        return trace.toString();
    }
}
