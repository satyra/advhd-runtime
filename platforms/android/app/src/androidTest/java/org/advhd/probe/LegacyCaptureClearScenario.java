package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.Bundle;
import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.HashMap;
import java.util.Map;

/** Cold replay of a journal and frame emitted by the HEAD Android bridge. */
final class LegacyCaptureClearScenario {
    private static final int SLOT = 129;
    private static final String SLOT_KEY = "slot_129_";
    private static final String SCRIPT = "AUDIT_ROOT";
    private static final int PC = 67;
    private static final String BODY = "HEAD zero-duration text";
    private static final String RESOURCE_ID = "a3956500e8a08215921a7216c189c46be6e71cd8b219efdcd4d6558b7a99181a";
    private static final String[] ORIGINAL_ARCHIVES = {
        "Bgm.arc", "Chip1.arc", "Chip2.arc", "Chip3.arc", "Chip4.arc", "Chip5.arc", "Chip6.arc",
        "Chip7.arc", "Chip9.arc", "ED_01.cmv", "OP.cmv", "Rio.arc", "Script.arc", "Se.arc",
        "SysGraphic.arc", "SysVoice.arc", "Voice.arc"
    };

    static void run(Instrumentation test, Bundle args) {
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll());
        Map<String, ?> oldSaves = new HashMap<>(saves.getAll());
        File root = new File(test.getTargetContext().getFilesDir(), "round117-legacy-clear");
        boolean ownsRoot = false;
        Activity activity = null;
        Bitmap golden = null;
        Bundle result = new Bundle();
        try {
            require(oldSaves.keySet().stream().noneMatch(key -> key.startsWith(SLOT_KEY)), "Legacy clear slot 129 is occupied");
            File archive = new File(args.getString("legacy_clear_opening_archive", ""));
            require(archive.isFile(), "HEAD opening archive input is missing");
            String recorded = new String(Files.readAllBytes(new File(args.getString("legacy_clear_journal", "")).toPath()),
                    StandardCharsets.US_ASCII);
            CheckpointJournalAssertions.boundary(recorded, "J10", "T:" + SCRIPT + ":" + PC + ":1");
            require(CheckpointJournalAssertions.decisionCount(recorded, "transition-start:2", "") == 1,
                    "HEAD journal lacks the zero-duration capture observation");
            require(CheckpointJournalAssertions.decisionCount(recorded, "resources:" + RESOURCE_ID, "") == 1,
                    "HEAD journal names a different resource fixture");
            BitmapFactory.Options options = new BitmapFactory.Options();
            options.inPreferredConfig = Bitmap.Config.ARGB_8888;
            golden = BitmapFactory.decodeFile(args.getString("legacy_clear_frame", ""), options);
            require(golden != null && golden.getWidth() == 1280 && golden.getHeight() == 720, "Invalid HEAD frame");

            Files.createDirectory(root.toPath());
            ownsRoot = true;
            require(settings.edit().putInt("message_speed", 100).putInt("effect_speed", 0)
                    .putBoolean("click_voice", false).commit(), "Cannot configure legacy clear replay");
            activity = launch(test);
            final Activity current = activity;
            File original = (File) get(current, "gameRoot");
            for (String name : ORIGINAL_ARCHIVES) {
                File source = new File(original, name);
                require(source.isFile(), "Missing original HEAD fixture resource " + name);
                Files.createSymbolicLink(new File(root, name).toPath(), source.toPath());
            }
            Files.copy(archive.toPath(), new File(root, "AdvHD.cmv").toPath(), StandardCopyOption.COPY_ATTRIBUTES);
            field("gameRoot").set(current, root);

            // Wrap the original journal in the preference fields consumed by the normal loader.
            require(saves.edit().putInt(SLOT_KEY + "pc", PC).putInt(SLOT_KEY + "marker", 0)
                    .putString(SLOT_KEY + "script", SCRIPT).putString(SLOT_KEY + "entry", "S1:opening")
                    .putString(SLOT_KEY + "choices", "").putString(SLOT_KEY + "preview", BODY)
                    .putString(SLOT_KEY + "journal", recorded).commit(), "Cannot install HEAD checkpoint");
            Map<String, ?> installed = new HashMap<>(saves.getAll());
            load(test, current, SLOT);
            await(test, current, () -> ready(current) && SCRIPT.equals(get(current, "currentScript"))
                    && Integer.valueOf(PC).equals(get(current, "currentPc")) && get(current, "restorePc") == null
                    && get(current, "textReveal") == null && recorded.equals(journal(current))
                    && get(current, "checkpointImage") != null, 180_000);
            final Bitmap expected = golden;
            test.runOnMainSync(() -> {
                require(waitId(current) == 1 && BODY.equals(text(current, "subtitle")), "HEAD text boundary differs");
                require(recorded.equals(journal(current)), "Restored J10 journal differs from the HEAD journal");
                require(expected.sameAs((Bitmap) get(current, "checkpointImage")), "Restored checkpoint pixels differ from HEAD");
                require(expected.sameAs(live(current)), "Presented pixels differ from HEAD");
            });
            require(saves.getAll().equals(installed), "Cold replay rewrote the checkpoint preferences");
            result.putString("stream", "LEGACY_CAPTURE_CLEAR restored HEAD J10 at AUDIT_ROOT PC67 with identical journal and pixels.\n");
        } catch (Throwable error) {
            result.putString("error", error.toString());
            result.putString("stream", "FAILED: " + android.util.Log.getStackTraceString(error) + "\n");
        } finally {
            if (golden != null) golden.recycle();
            try {
                try {
                    if (activity != null) finish(test, activity);
                } finally {
                    if (ownsRoot) {
                        try {
                            AutoSaveMarkerScenario.restore(settings, oldSettings);
                            AutoSaveMarkerScenario.restore(saves, oldSaves);
                            require(settings.getAll().equals(oldSettings) && saves.getAll().equals(oldSaves),
                                    "Legacy clear replay did not restore player data");
                        } finally {
                            remove(root);
                        }
                    }
                }
            } catch (Throwable error) {
                result.putString("error", error.toString());
                result.putString("stream", result.getString("stream", "") + "CLEANUP FAILED: " + error + "\n");
            }
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }
}
