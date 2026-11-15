package org.advhd.probe;

import static org.advhd.probe.AfterScenario.get;
import static org.advhd.probe.AfterScenario.invoke;
import static org.advhd.probe.AfterScenario.main;
import static org.advhd.probe.AfterScenario.require;
import static org.advhd.probe.AfterScenario.set;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Bundle;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.lang.reflect.Method;
import java.util.Map;

/** Exercises the actual poll.nextEvent decoder and lifecycle; no story or save is started. */
final class EventBatchScenario {
    private static final String HEADER = "EVENT_BATCH\t";

    static void run(Instrumentation test, Bundle args) {
        Bundle result = new Bundle();
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll());
        Map<String, ?> oldSaves = new HashMap<>(saves.getAll());
        Activity activity = null;
        Throwable failure = null;
        int[] checks = {0};
        try {
            require(!oldSettings.isEmpty(), "Use an initialized app so launch cannot initialize real preferences");
            activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity target = activity;
            main(test, () -> {
                require(!(Boolean) get(target, "running") && !(Boolean) get(target, "ownsNativeSession"),
                        "Batch transport regression requires an idle title activity");
                Object poll = get(target, "poll");
                List<String> mixed = new ArrayList<>();
                mixed.add("N\t中文名字😀");
                mixed.add("H\t冒号:123\t制表\n第二行\0末尾🚀");
                mixed.add("H\tEVENT_BATCH\t9:inside");
                mixed.add("I");
                mixed.add("H\t");
                mixed.add("N\t末尾");
                checkDecode(poll, mixed, checks);

                // Exact native batch payload limit, then an oversized indivisible event.
                StringBuilder edgeBuilder = new StringBuilder("H\t");
                for (int index = 0; index < 32767; index++) edgeBuilder.append("😀");
                String edge = edgeBuilder.toString();
                require(edge.length() == 65536, "Bad UTF-16 boundary fixture");
                checkDecode(poll, java.util.Arrays.asList(edge), checks);
                checkDecode(poll, java.util.Arrays.asList(edge + "尾"), checks);
                List<String> full = new ArrayList<>();
                for (int index = 0; index < 256; index++) full.add("H\t" + index + ":中文😀\n\t");
                checkDecode(poll, full, checks);
                List<String> large = new ArrayList<>();
                for (int index = 0; index < 1024; index++) large.add("H\t" + index + ":中文😀\n\t");
                checkDecode(poll, large, checks);

                // Consume only the first event. Pause/resume must retain the cursor,
                // including the suffix before the final non-BMP code point.
                inject(poll, mixed);
                require(mixed.get(0).equals(next(poll)), "First lifecycle event differs");
                Object encoded = get(poll, "batch");
                Object cursor = get(poll, "batchCursor");
                Object settingsOpen = get(target, "settingsOpen");
                // Force the real pause branch even when background playback is enabled.
                set(target, "settingsOpen", true);
                try {
                    test.callActivityOnPause(target);
                    require(encoded.equals(get(poll, "batch")) && cursor.equals(get(poll, "batchCursor")),
                            "onPause discarded or rewound pending batch");
                    checks[0]++;
                } finally {
                    try { test.callActivityOnResume(target); }
                    finally { set(target, "settingsOpen", settingsOpen); }
                }
                require(encoded.equals(get(poll, "batch")) && cursor.equals(get(poll, "batchCursor")),
                        "onResume discarded or rewound pending batch");
                checks[0]++;
                for (int index = 1; index < mixed.size(); index++) {
                    require(mixed.get(index).equals(next(poll)),
                            "Lifecycle suffix changed at event " + index);
                    checks[0]++;
                }
                require(get(poll, "batch") == null && Integer.valueOf(0).equals(get(poll, "batchCursor")),
                        "Completed batch retained stale transport state");

                inject(poll, full);
                next(poll);
                require(get(poll, "batch") != null, "Missing pending cancellation batch");
                invoke(target, "stopOwnedSession");
                require(get(poll, "batch") == null && Integer.valueOf(0).equals(get(poll, "batchCursor")),
                        "stopOwnedSession did not clear pending batch");
                require(!(Boolean) get(target, "ownsNativeSession"), "Transport test unexpectedly acquired a session");
                checks[0]++;
                return null;
            });
        } catch (Throwable error) {
            failure = error;
        } finally {
            if (activity != null) {
                final Activity target = activity;
                try {
                    main(test, () -> { invoke(target, "stopOwnedSession"); target.finish(); return null; });
                    test.waitForIdleSync();
                } catch (Throwable error) {
                    if (failure == null) failure = error; else failure.addSuppressed(error);
                }
            }
            try {
                require(oldSettings.equals(settings.getAll()), "Batch regression changed player preferences");
                require(oldSaves.equals(saves.getAll()), "Batch regression changed saved records");
            } catch (Throwable error) {
                if (failure == null) failure = error; else failure.addSuppressed(error);
            }
        }
        if (failure != null) result.putString("error", android.util.Log.getStackTraceString(failure));
        result.putString("stream", failure == null
                ? "EVENT_BATCH passed checks=" + checks[0] + " unicode_utf16=true lifecycle_preserved=true stop_cleared=true saves_unchanged=true\n"
                : "EVENT_BATCH failed: " + android.util.Log.getStackTraceString(failure));
        test.finish(failure == null ? Activity.RESULT_OK : Activity.RESULT_CANCELED, result);
    }

    private static Object next(Object poll) throws Exception {
        Method next = poll.getClass().getDeclaredMethod("nextEvent");
        next.setAccessible(true);
        return next.invoke(poll);
    }

    private static void inject(Object poll, List<String> expected) throws Exception {
        require(get(poll, "batch") == null, "Previous batch was not exhausted");
        StringBuilder payload = new StringBuilder(HEADER);
        // Input encoding follows the native transport contract: UTF-16 unit length,
        // colon, then the complete event. Assertions call production nextEvent only.
        for (String event : expected) payload.append(event.length()).append(':').append(event);
        set(poll, "batch", payload.toString());
        set(poll, "batchCursor", HEADER.length());
    }

    private static void checkDecode(Object poll, List<String> expected, int[] checks) throws Exception {
        inject(poll, expected);
        for (int index = 0; index < expected.size(); index++) {
            require(expected.get(index).equals(next(poll)), "Decoded event differs at index " + index);
            checks[0]++;
            if (index + 1 < expected.size()) require(get(poll, "batch") != null, "Decoder ended batch early");
        }
        require(get(poll, "batch") == null && Integer.valueOf(0).equals(get(poll, "batchCursor")),
                "Decoder did not stop exactly at final event boundary");
    }
}
