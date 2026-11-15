package org.advhd.probe;

import static org.advhd.probe.AfterScenario.main;
import static org.advhd.probe.AnimationCheckpointTestSupport.*;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Message;
import android.os.SystemClock;
import android.util.Log;
import android.widget.TextView;
import java.io.File;
import java.lang.reflect.Field;
import java.util.HashMap;
import java.util.Map;
import java.util.Objects;

/** Holds the live PF/PX queued click until a second Activity owns the same VM wait ID. */
final class PhaseSessionIsolationScenario {
    private static final int SLOT = 129;
    private static final String FIXTURE = "round119-phase-session-isolation";
    private static final long SAFE_INPUT_PHASE_MS = 8_800;

    static void run(Instrumentation test, Bundle args) {
        Bundle result = new Bundle();
        String branch = args.getString("phase_session_isolation", "pf");
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> previousSettings = new HashMap<>(settings.getAll());
        Map<String, ?> previousSaves = new HashMap<>(saves.getAll());
        File dir = new File(test.getTargetContext().getFilesDir(), FIXTURE);
        boolean ownsFixture = false;
        Activity oldActivity = null;
        Activity newActivity = null;
        Throwable failure = null;
        try {
            require(branch.equals("pf") || branch.equals("px"), "Expected phase_session_isolation=pf or px");
            require(!dir.exists() && !saves.contains("slot_" + SLOT + "_pc"), "Phase isolation fixture or slot is occupied");
            String opening = args.getString("phase_save_opening_archive");
            String calls = args.getString("phase_save_calls_archive");
            require(opening != null && new File(opening).isFile() && calls != null && new File(calls).isFile(),
                    "The round111 phase timer opening and calls archives are required");
            require(settings.edit().putInt("message_speed", 100).putInt("effect_speed", 0)
                    .putBoolean("click_voice", false).commit(), "Cannot configure phase fixture");
            oldActivity = launch(test);
            ownsFixture = true;
            fixture(test, oldActivity, FIXTURE, false, opening, calls);
            start(test, oldActivity);
            PhaseCheckpointScenario.root(test, oldActivity, false);
            long oldWait = waitId(oldActivity);
            long oldEpoch = (Long) get(oldActivity, "phaseCheckpointEpoch");
            long oldSession = (Long) get(oldActivity, "nativeSessionId");
            Runnable deferred = capture(test, oldActivity, branch);
            if (branch.equals("pf")) {
                String journal = saves.getString("slot_" + SLOT + "_journal", "");
                require(journal.substring(journal.lastIndexOf(';') + 1).startsWith("1,P:CO_01:2278:" + oldWait + ":"),
                        "PF did not commit the requested phase boundary");
            } else {
                require(saves.getAll().equals(previousSaves) && text(oldActivity, "status").contains("无法保存"),
                        "PX did not reject the stale epoch without publishing a save");
            }

            finishWithoutReset(test, oldActivity);
            require(Long.valueOf(0).equals(get(oldActivity, "nativeSessionId")), "Closed Activity retained its native session");
            Object closedWait = get(oldActivity, "waitId");

            newActivity = launch(test);
            fixture(test, newActivity, FIXTURE, true, null, null);
            start(test, newActivity);
            PhaseCheckpointScenario.root(test, newActivity, false);
            long newSession = (Long) get(newActivity, "nativeSessionId");
            long newEpoch = (Long) get(newActivity, "phaseCheckpointEpoch");
            require(waitId(newActivity) == oldWait && newSession != oldSession && newEpoch != oldEpoch,
                    "Replacement session did not reuse only the VM wait ID");

            main(test, () -> { deferred.run(); return null; });
            if (!Objects.equals(closedWait, get(oldActivity, "waitId"))) {
                Activity current = newActivity;
                boolean advanced = waitUntil(test, () -> Integer.valueOf(2323).equals(get(current, "currentPc")), 20_000);
                throw new AssertionError(branch + " click consumed the closed Activity wait; replacement_advanced=" + advanced
                        + " old_session=" + oldSession + " new_session=" + newSession + " shared_wait=" + oldWait);
            }
            require(waitId(newActivity) == oldWait && Integer.valueOf(2278).equals(get(newActivity, "currentPc")),
                    "Replacement advanced without its own click");
            long inputPhase = awaitInputPhase(test, newActivity, saves, oldWait);
            clickText(test, newActivity);
            Activity current = newActivity;
            await(test, current, () -> Integer.valueOf(2323).equals(get(current, "currentPc"))
                    && "CO_01".equals(get(current, "currentScript")) && ready(current), 30_000);
            exact(current, "T", "J11");
            result.putString("stream", "PHASE_SESSION_ISOLATION " + branch + " passed shared_wait=" + oldWait
                    + " old_session=" + oldSession + " new_session=" + newSession + " input_phase_ms=" + inputPhase + "\n");
        } catch (Throwable error) {
            failure = error;
        } finally {
            try {
                if (newActivity != null) finishWithoutReset(test, newActivity);
                if (oldActivity != null && !oldActivity.isDestroyed()) finishWithoutReset(test, oldActivity);
                AutoSaveMarkerScenario.restore(settings, previousSettings);
                AutoSaveMarkerScenario.restore(saves, previousSaves);
                if (ownsFixture) remove(dir);
            } catch (Throwable error) {
                if (failure == null) failure = error;
                else failure.addSuppressed(error);
            }
        }
        if (failure != null) {
            result.putString("error", failure.toString());
            result.putString("stream", "PHASE_SESSION_ISOLATION " + branch + " failed\n" + Log.getStackTraceString(failure));
        }
        test.finish(failure == null ? Activity.RESULT_OK : Activity.RESULT_CANCELED, result);
    }

    private static long awaitInputPhase(Instrumentation test, Activity activity, SharedPreferences saves, long wait)
            throws Exception {
        // The fixture's E6 child must finish its eight-second timer before input.
        // Measure logical ticks at a real P boundary instead of assuming wall time equals VM time.
        String key = "slot_" + SLOT + "_journal";
        long expires = SystemClock.uptimeMillis() + 30_000;
        long elapsed = 0;
        do {
            SystemClock.sleep(Math.max(250, SAFE_INPUT_PHASE_MS - elapsed));
            String previous = saves.getString(key, "");
            main(test, () -> {
                require(Long.valueOf(wait).equals(get(activity, "waitId"))
                                && Integer.valueOf(2278).equals(get(activity, "currentPc")),
                        "Replacement advanced before its own click");
                invoke(activity, "saveCheckpoint", new Class<?>[]{int.class}, SLOT);
                require(get(activity, "pendingPhaseSave") != null, "Replacement phase save was not pending");
                return null;
            });
            await(test, activity, () -> get(activity, "pendingPhaseSave") == null
                    && !previous.equals(saves.getString(key, "")), 10_000);
            String journal = saves.getString(key, "");
            require(journal.substring(journal.lastIndexOf(';') + 1).startsWith("1,P:CO_01:2278:" + wait + ":"),
                    "Replacement did not save the held text phase");
            elapsed = PhaseCheckpointScenario.elapsed(journal);
        } while (elapsed < SAFE_INPUT_PHASE_MS && SystemClock.uptimeMillis() < expires);
        require(elapsed >= SAFE_INPUT_PHASE_MS, "Replacement did not reach the safe input phase: " + elapsed);
        return elapsed;
    }

    private static Runnable capture(Instrumentation test, Activity activity, String branch) throws Exception {
        Field handler = field("handler");
        Handler original = (Handler) handler.get(activity);
        DeferredHandler deferred = new DeferredHandler(activity);
        try {
            main(test, () -> {
                handler.set(activity, deferred);
                // Present a stale request epoch to the real native worker to obtain PX.
                if (branch.equals("px")) field("phaseCheckpointEpoch").set(activity, Long.MAX_VALUE);
                invoke(activity, "saveCheckpoint", new Class<?>[]{int.class}, SLOT);
                require(get(activity, "pendingPhaseSave") != null, "Native phase save was not pending");
                ((TextView) get(activity, "subtitle")).performClick();
                require(Boolean.TRUE.equals(get(activity, "phaseAdvanceQueued")), "Phase click was not queued");
                deferred.armed = true;
                return null;
            });
            await(test, activity, () -> deferred.advance != null, 15_000);
            return deferred.advance;
        } finally {
            main(test, () -> {
                handler.set(activity, original);
                deferred.removeCallbacksAndMessages(null);
                return null;
            });
        }
    }

    private static final class DeferredHandler extends Handler {
        final Activity activity;
        boolean armed;
        Runnable advance;

        DeferredHandler(Activity activity) {
            super(Looper.getMainLooper());
            this.activity = activity;
        }

        @Override public boolean sendMessageAtTime(Message message, long uptimeMillis) {
            Runnable callback = message.getCallback();
            if (armed && callback != null && callback != get(activity, "poll") && callback != get(activity, "automaticAdvance")
                    && get(activity, "pendingPhaseSave") == null && !Boolean.TRUE.equals(get(activity, "phaseAdvanceQueued"))) {
                armed = false;
                advance = callback;
                return true;
            }
            return super.sendMessageAtTime(message, uptimeMillis);
        }
    }

    private static void finishWithoutReset(Instrumentation test, Activity activity) {
        // Exercise actual onDestroy, without clearOpening's explicit cleanup first.
        main(test, () -> { activity.finish(); return null; });
        require(waitUntil(test, activity::isDestroyed, 10_000), "Activity did not destroy");
    }

    private static boolean waitUntil(Instrumentation test, Check condition, long timeout) {
        long end = SystemClock.uptimeMillis() + timeout;
        do {
            if (Boolean.TRUE.equals(main(test, condition::ready))) return true;
            SystemClock.sleep(25);
        } while (SystemClock.uptimeMillis() < end);
        return false;
    }
}
