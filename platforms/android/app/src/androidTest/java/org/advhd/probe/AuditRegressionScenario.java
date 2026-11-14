package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import android.os.SystemClock;
import android.widget.Button;
import android.widget.TextView;
import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStreamReader;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.nio.charset.StandardCharsets;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

/** Two-process replay of constructed instructions in isolated copies of licensed archives. */
final class AuditRegressionScenario {
    private static final int SLOT = 128;
    private static final String SLOT_KEY = "slot_128_";
    private static final String COMPLETE = "Audit complete";
    private static final String COMPLETE_SCRIPT = "AUDIT_ROOT";

    static void run(Instrumentation test, Bundle args) {
        String name = args.getString("audit_name", "");
        String stage = args.getString("stage", "prepare");
        boolean prepare = "prepare".equals(stage);
        boolean skip = Boolean.parseBoolean(args.getString("skip", "false"));
        boolean flagCase = name.equals("e6-skip") || name.equals("e6-normal");
        boolean longParallel = name.equals("long-e6");
        long completionTimeout = longParallel ? 300_000 : 180_000;
        boolean cacheFailure = Boolean.parseBoolean(args.getString("cache_failure", "false"));
        boolean cancelFingerprint = Boolean.parseBoolean(args.getString("cancel_fingerprint", "false"));
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll());
        Map<String, ?> oldSaves = new HashMap<>(saves.getAll());
        Activity activity = null;
        File root = null;
        boolean ownsFixture = false;
        boolean success = false;
        Bundle result = new Bundle();
        try {
            require(name.matches("[a-z0-9-]+"), "Invalid audit fixture name");
            require(prepare || "cold".equals(stage), "Unknown audit stage");
            require(!skip || flagCase, "SkipAll requires the E6 flag fixture");
            require(!cancelFingerprint || cacheFailure && !prepare, "Fingerprint cancellation needs a cold cache-failure fixture");
            root = new File(test.getTargetContext().getFilesDir(), "audit-round116-" + name);
            File owner = new File(root, ".audit-round116-owner");
            File expectedFrame = new File(root, ".audit-checkpoint.png");
            byte[] fixtureIdentity = (name + "\n" + skip + "\n" + cacheFailure).getBytes(StandardCharsets.UTF_8);
            if (prepare) {
                require(!saves.contains(SLOT_KEY + "pc"), "Audit slot 128 is occupied");
                Files.createDirectory(root.toPath());
                ownsFixture = true;
                Files.write(owner.toPath(), fixtureIdentity);
            } else {
                require(java.util.Arrays.equals(Files.readAllBytes(owner.toPath()), fixtureIdentity),
                        "Cold stage does not own the prepared fixture");
                require(saves.contains(SLOT_KEY + "pc") && expectedFrame.isFile(), "Prepare output missing");
                ownsFixture = true;
            }
            Set<String> flags = new HashSet<>(settings.getStringSet("gallery_flags_v1", Collections.emptySet()));
            flags.remove("3500");
            flags.remove("3501");
            require(settings.edit().putStringSet("gallery_flags_v1", flags)
                    .putInt("message_speed", 100).putInt("effect_speed", 0)
                    .putBoolean("click_voice", false).putBoolean("skip_all", skip).commit(),
                    "Cannot configure audit playback");
            activity = launch(test);
            final Activity current = activity;
            if (prepare) {
                populate(root, (File) get(current, "gameRoot"), args);
                if (cacheFailure) Files.createDirectory(new File(root, ".advhd-resource-fingerprint-v1").toPath());
            }
            field("gameRoot").set(current, root);
            if (prepare) {
                start(test, current);
                await(test, current, () -> atText(current, "CO_01", 2278), 180_000);
                long started = SystemClock.uptimeMillis();
                test.runOnMainSync(() -> {
                    if (skip) toggleSkip(current);
                    ((TextView) get(current, "subtitle")).performClick();
                });
                if (name.equals("child-text")) {
                    await(test, current, () -> atText(current, "AUDIT_CHILD", null)
                            && "Child".equals(text(current, "subtitle")), 60_000);
                    clickText(test, current);
                }
                awaitComplete(test, current, skip, completionTimeout);
                long elapsed = SystemClock.uptimeMillis() - started;
                if (name.startsWith("long-")) require(elapsed >= (longParallel ? 170_000 : 17_000), "Long wait completed in " + elapsed + " ms");
                result.putLong("elapsed_ms", elapsed);
                test.runOnMainSync(() -> invoke(current, "saveCheckpoint", new Class<?>[]{int.class}, SLOT));
                await(test, current, () -> saves.contains(SLOT_KEY + "pc")
                        && get(current, "pendingPhaseSave") == null, 30_000);
                Bitmap bitmap = frame(test, current);
                try (FileOutputStream output = new FileOutputStream(expectedFrame)) {
                    assertThumbnail(bitmap, saves);
                    require(bitmap.compress(Bitmap.CompressFormat.PNG, 100, output), "Cannot save full-frame evidence");
                } finally {
                    bitmap.recycle();
                }
            } else {
                load(test, current, SLOT);
                awaitComplete(test, current, false, completionTimeout);
                Bitmap expected = BitmapFactory.decodeFile(expectedFrame.getAbsolutePath());
                Bitmap actual = frame(test, current);
                try {
                    require(expected != null && expected.sameAs(actual), "Cold full RGBA differs");
                    assertThumbnail(actual, saves);
                } finally {
                    if (expected != null) expected.recycle();
                    actual.recycle();
                }
                require(saves.getAll().equals(oldSaves), "Cold replay rewrote save records");
            }
            require(saves.getInt(SLOT_KEY + "pc", -1) == (Integer) get(current, "currentPc"), "Saved PC differs");
            require(COMPLETE_SCRIPT.equals(saves.getString(SLOT_KEY + "script", "")), "Saved script differs");
            require(saves.getString(SLOT_KEY + "preview", "").endsWith(COMPLETE), "Saved text differs");
            String savedJournal = saves.getString(SLOT_KEY + "journal", "");
            if (skip) require(savedJournal.startsWith("J11;"), "SkipAll save requires J11 replay");
            if (!savedJournal.isEmpty()) require(savedJournal.equals(journal(current)), "Published and saved journals differ");
            if (flagCase) {
                Set<String> observed = settings.getStringSet("gallery_flags_v1", Collections.emptySet());
                require(observed.contains("3501"), "E6 tail did not execute");
                require(observed.contains("3500") != skip, "E6 prefix flag does not match playback mode");
                if (skip) require(CheckpointJournalAssertions.decisionCount(savedJournal, "e6-skip", "true") == 1,
                        "SkipAll decision was not recorded exactly once");
                else if (!savedJournal.isEmpty()) require(CheckpointJournalAssertions.decisionCount(savedJournal, "e6-skip", "true") == 0,
                        "Manual playback unexpectedly recorded SkipAll");
            }
            if (cancelFingerprint) {
                cancelDuringFingerprint(test, current, savedJournal);
                require(saves.getAll().equals(oldSaves), "Cancelling restore rewrote save records");
            }
            result.putString("stream", "AUDIT " + name + " " + stage + " PC" + get(current, "currentPc")
                    + " journal=" + (savedJournal.isEmpty() ? "PC-only" : savedJournal.substring(0, savedJournal.indexOf(';')))
                    + " skip=" + skip + " cache_failure=" + cacheFailure + " passed.\n");
            success = true;
        } catch (Throwable error) {
            result.putString("error", error.toString());
            result.putString("stream", "FAILED: " + android.util.Log.getStackTraceString(error) + "\n");
        } finally {
            try {
                if (activity != null) finish(test, activity);
                AutoSaveMarkerScenario.restore(settings, oldSettings);
                if (prepare && !success) AutoSaveMarkerScenario.restore(saves, oldSaves);
                if (ownsFixture && (!prepare || !success)) remove(root);
            } catch (Exception error) {
                result.putString("error", error.toString());
                result.putString("stream", result.getString("stream", "") + "CLEANUP FAILED: " + error + "\n");
            }
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }

    private static void cancelDuringFingerprint(Instrumentation test, Activity activity, String savedJournal) throws Exception {
        require(!savedJournal.isEmpty(), "Fingerprint cancellation requires a persisted journal");
        String marker = "Closing while restoring resource fingerprint " + SystemClock.elapsedRealtimeNanos();
        load(test, activity, SLOT);
        await(test, activity, () -> {
            String status = text(activity, "status");
            if (!Boolean.TRUE.equals(get(activity, "restoringJournal"))
                    || !status.startsWith("正在校验游戏资源… ") || status.endsWith(" 100%")) return false;
            android.util.Log.i("AdvHDAudit", marker + ": " + status);
            invoke(activity, "clearOpening", new Class<?>[0]);
            return true;
        }, 30_000);
        require(!Boolean.TRUE.equals(get(activity, "ownsNativeSession")), "Cancelled restore still owns a native session");
        long deadline = SystemClock.uptimeMillis() + 30_000;
        String command = "logcat -d --pid=" + Process.myPid() + " -v brief -s AdvHDAudit:I AdvHDNative:D";
        do {
            try (BufferedReader logs = new BufferedReader(new InputStreamReader(
                    new ParcelFileDescriptor.AutoCloseInputStream(test.getUiAutomation().executeShellCommand(command)),
                    StandardCharsets.UTF_8))) {
                boolean cancelled = false;
                for (String line; (line = logs.readLine()) != null; ) {
                    if (line.contains(marker)) cancelled = true;
                    if (cancelled && line.contains("worker outcome ")) {
                        require(line.contains("worker outcome D\t已停止"), "Unexpected outcome after cancellation: " + line);
                        return;
                    }
                }
            }
            SystemClock.sleep(100);
        } while (SystemClock.uptimeMillis() < deadline);
        throw new AssertionError("Cancelled fingerprint worker did not report a stop");
    }

    private static void populate(File root, File original, Bundle args) throws Exception {
        File opening = new File(args.getString("opening_archive", ""));
        File calls = new File(args.getString("calls_archive", ""));
        require(opening.isFile() && calls.isFile(), "Fixture archives missing");
        for (File resource : original.listFiles()) {
            String name = resource.getName();
            if (resource.isFile() && !name.startsWith(".") && !name.equals("AdvHD.cmv") && !name.equals("Rio.arc")) {
                Files.createSymbolicLink(new File(root, name).toPath(), resource.toPath());
            }
        }
        Files.copy(opening.toPath(), new File(root, "AdvHD.cmv").toPath(), StandardCopyOption.COPY_ATTRIBUTES);
        Files.copy(calls.toPath(), new File(root, "Rio.arc").toPath(), StandardCopyOption.COPY_ATTRIBUTES);
    }

    private static boolean atText(Activity current, String script, Integer pc) {
        return script.equals(get(current, "currentScript")) && (pc == null || pc.equals(get(current, "currentPc")))
                && get(current, "waitId") != null && get(current, "textReveal") == null
                && !Boolean.TRUE.equals(get(current, "animationWait"))
                && !Boolean.TRUE.equals(get(current, "restoringJournal")) && get(current, "restorePc") == null;
    }

    private static void awaitComplete(Instrumentation test, Activity current, boolean skip, long timeout) throws Exception {
        boolean[] stopped = {!skip};
        await(test, current, () -> {
            if (!atText(current, COMPLETE_SCRIPT, null) || !COMPLETE.equals(text(current, "subtitle"))) return false;
            if (!stopped[0]) {
                toggleSkip(current);
                stopped[0] = true;
            }
            return ((Button) get(current, "saveButton")).isEnabled();
        }, timeout);
    }

    private static void toggleSkip(Activity current) {
        invoke(current, "messageAction", new Class<?>[]{int.class}, 2);
    }

    private static Bitmap frame(Instrumentation test, Activity current) {
        Bitmap[] copy = {null};
        test.runOnMainSync(() -> {
            Bitmap frozen = (Bitmap) get(current, "checkpointImage");
            copy[0] = (frozen == null ? live(current) : frozen).copy(Bitmap.Config.ARGB_8888, false);
        });
        return copy[0];
    }

    private static void assertThumbnail(Bitmap frame, SharedPreferences saves) {
        Bitmap thumbnail = Bitmap.createScaledBitmap(frame, 160, 90, true);
        ByteArrayOutputStream jpeg = new ByteArrayOutputStream();
        try {
            require(thumbnail.compress(Bitmap.CompressFormat.JPEG, 80, jpeg), "Cannot encode audit thumbnail");
            String expected = android.util.Base64.encodeToString(jpeg.toByteArray(), android.util.Base64.NO_WRAP);
            require(expected.equals(saves.getString(SLOT_KEY + "thumbnail", null)), "Saved thumbnail differs");
        } finally {
            thumbnail.recycle();
        }
    }
}
