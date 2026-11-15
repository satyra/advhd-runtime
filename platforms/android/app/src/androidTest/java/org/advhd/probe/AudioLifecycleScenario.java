package org.advhd.probe;

import static org.advhd.probe.AfterScenario.get;
import static org.advhd.probe.AfterScenario.invoke;
import static org.advhd.probe.AfterScenario.main;
import static org.advhd.probe.AfterScenario.require;
import static org.advhd.probe.AfterScenario.set;

import android.app.Activity;
import android.app.Instrumentation;
import android.media.MediaPlayer;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;
import android.widget.TextView;
import java.io.File;
import java.io.FileNotFoundException;
import java.lang.reflect.InvocationTargetException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Map;
import java.util.Set;

final class AudioLifecycleScenario {
    private static final String SLOT = "audit_audio";
    private static final String ARCHIVE = "Bgm.arc";
    private static final Class<?>[] PLAY_PARAMETERS = {
        String.class, boolean.class, int.class, boolean.class, AudioGainCheckpoint.class
    };

    static void run(Instrumentation test, Bundle args) {
        Bundle result = new Bundle();
        String selected = args.getString("audio_lifecycle", "all");
        StringBuilder report = new StringBuilder();
        File root = null;
        Activity activity = null;
        boolean passed = false;
        try {
            root = Files.createTempDirectory(test.getTargetContext().getCacheDir().toPath(),
                    "audio-lifecycle-").toFile();
            File wave = new File(root, ARCHIVE);
            writeWave(wave);
            activity = AnimationCheckpointTestSupport.launch(test);
            Activity target = activity;
            File fixture = root;
            main(test, () -> {
                invoke(target, "clearOpening");
                set(target, "gameRoot", fixture);
                return null;
            });
            test.waitForIdleSync();

            Map<String, AfterScenario.Work> cases = new java.util.LinkedHashMap<>();
            cases.put("preparing-stop", () -> { checkStopWhilePreparing(test, target, wave.length()); return null; });
            cases.put("delayed-stop", () -> { checkStopDuringDelay(test, target, wave.length()); return null; });
            cases.put("background-stop", () -> { checkBackgroundStart(test, target, wave.length(), true); return null; });
            cases.put("background-resume", () -> { checkBackgroundStart(test, target, wave.length(), false); return null; });
            cases.put("old-error", () -> { checkReplacedSlot(test, target, wave.length()); return null; });
            cases.put("setup-error", () -> { checkSetupFailure(test, target); return null; });
            require(selected.equals("all") || cases.containsKey(selected), "Unknown audio lifecycle case " + selected);
            passed = true;
            for (Map.Entry<String, AfterScenario.Work> entry : cases.entrySet()) {
                if (!selected.equals("all") && !selected.equals(entry.getKey())) continue;
                try {
                    entry.getValue().run();
                    report.append(entry.getKey()).append(" passed\n");
                } catch (Throwable failure) {
                    passed = false;
                    report.append(entry.getKey()).append(" failed\n").append(Log.getStackTraceString(failure));
                } finally {
                    main(test, () -> invoke(target, "releaseAudio"));
                }
            }
        } catch (Throwable failure) {
            passed = false;
            report.append(Log.getStackTraceString(failure));
        } finally {
            try {
                if (activity != null) AnimationCheckpointTestSupport.finish(test, activity);
                if (root != null) {
                    Files.deleteIfExists(new File(root, ARCHIVE).toPath());
                    Files.delete(root.toPath());
                }
            } catch (Throwable failure) {
                passed = false;
                report.append("cleanup failed\n").append(Log.getStackTraceString(failure));
            }
        }
        result.putString("stream", "AUDIO_LIFECYCLE\n" + report);
        if (!passed) result.putString("error", "Audio lifecycle regression");
        test.finish(passed ? Activity.RESULT_OK : Activity.RESULT_CANCELED, result);
    }

    private static void checkStopWhilePreparing(Instrumentation test, Activity activity, long length) {
        Object old = main(test, () -> {
            Object voice = play(activity, ARCHIVE, length, 200, 200);
            require(!flag(voice, "ready"), "Play and stop must execute before the queued onPrepared callback");
            stop(activity, 300);
            return voice;
        });
        // This outlives both envelopes, so an old voice still registered here missed its release.
        SystemClock.sleep(1000);
        main(test, () -> {
            require(!flag(old, "started") && !voices(activity).contains(old) && !slots(activity).containsKey(SLOT),
                    "Stopped preparing voice was started or retained: ready=" + flag(old, "ready")
                            + " started=" + flag(old, "started") + " retained=" + voices(activity).contains(old));
            return null;
        });
    }

    private static void checkStopDuringDelay(Instrumentation test, Activity activity, long length) {
        Object old = main(test, () -> play(activity, ARCHIVE, length, 200, 60_000));
        awaitReady(test, old);
        main(test, () -> {
            require(get(old, "fade") != null && !flag(old, "started"), "Startup delay was not active");
            stop(activity, 300);
            require(!flag(old, "started"), "Canceling the delayed start invoked playback");
            require(!voices(activity).contains(old), "Stopped unstarted voice was retained");
            return null;
        });
    }

    private static void checkReplacedSlot(Instrumentation test, Activity activity, long length) {
        Object old = main(test, () -> play(activity, ARCHIVE, length, 0, 0));
        awaitReady(test, old);
        main(test, () -> {
            require(flag(old, "started"), "Old voice did not start");
            stop(activity, 6000);
            require(voices(activity).contains(old) && !slots(activity).containsKey(SLOT),
                    "A started voice must remain detached while fading out");
            Object replacement = play(activity, ARCHIVE, length, 0, 0);
            TextView status = (TextView) get(activity, "status");
            String before = status.getText().toString();
            // Dispatch the same handler as MediaPlayer.OnError for the still-owned old player.
            invoke(activity, "audioPlaybackFailed", new Class<?>[]{String.class, old.getClass(), int.class, int.class},
                    SLOT, old, -1010, 7);
            require(slots(activity).get(SLOT) == replacement && voices(activity).contains(replacement)
                            && !voices(activity).contains(old), "Old callback changed the replacement ownership");
            require(status.getText().toString().equals(before), "Old callback replaced new playback status");
            return null;
        });
    }

    private static void checkBackgroundStart(Instrumentation test, Activity activity, long length, boolean stop) {
        main(test, () -> {
            // A settings pause disables background playback without changing persisted settings.
            set(activity, "settingsOpen", true);
            try {
                test.callActivityOnPause(activity);
            } finally {
                set(activity, "settingsOpen", false);
            }
            require(!flag(activity, "foreground"), "Activity did not pause its audio");
            return null;
        });
        Object voice;
        try {
            voice = main(test, () -> play(activity, ARCHIVE, length, 0, 0));
            awaitReady(test, voice);
            main(test, () -> {
                require(!player(voice).isPlaying(), "Prepared voice played while paused");
                if (stop) stop(activity, 300);
                return null;
            });
        } finally {
            main(test, () -> { test.callActivityOnResume(activity); return null; });
        }
        if (!stop) {
            long deadline = SystemClock.uptimeMillis() + 3_000;
            while (SystemClock.uptimeMillis() < deadline) {
                if (Boolean.TRUE.equals(main(test, () -> player(voice).isPlaying()))) break;
                SystemClock.sleep(20);
            }
        }
        main(test, () -> {
            if (stop) {
                require(!flag(voice, "started") && !voices(activity).contains(voice) && !slots(activity).containsKey(SLOT),
                        "Stopped background voice survived or played after resume");
            } else {
                require(flag(voice, "started") && slots(activity).get(SLOT) == voice && player(voice).isPlaying(),
                        "Prepared background voice did not play after resume");
            }
            return null;
        });
    }

    private static void checkSetupFailure(Instrumentation test, Activity activity) {
        main(test, () -> {
            Set<?> before = new java.util.HashSet<>(voices(activity));
            try {
                play(activity, "Missing.arc", 256, 0, 0);
                throw new AssertionError("Missing archive accepted");
            } catch (InvocationTargetException failure) {
                require(failure.getCause() instanceof FileNotFoundException,
                        "Unexpected audio setup error " + failure.getCause());
            }
            require(!slots(activity).containsKey(SLOT) && before.equals(voices(activity)),
                    "Failed synchronous audio setup retained a slot or player");
            return null;
        });
    }

    private static void awaitReady(Instrumentation test, Object voice) {
        long deadline = SystemClock.uptimeMillis() + 5_000;
        while (SystemClock.uptimeMillis() < deadline) {
            if (Boolean.TRUE.equals(main(test, () -> flag(voice, "ready")))) return;
            SystemClock.sleep(20);
        }
        throw new AssertionError("Player never prepared the WAV fixture");
    }

    private static Object play(Activity activity, String archive, long length, int fade, int delay) throws Exception {
        String event = "A\t" + SLOT + "\t" + archive + "\t0\t" + length + "\t-1\t1000\t" + fade + "\t"
                + delay + "\t0\t1\t0";
        invoke(activity, "playAudio", PLAY_PARAMETERS, event, false, 0, false, null);
        return slots(activity).get(SLOT);
    }

    private static void stop(Activity activity, int fade) throws Exception {
        invoke(activity, "stopAudio", new Class<?>[]{String.class}, "F\t" + SLOT + "\t" + fade);
    }

    private static boolean flag(Object voice, String name) throws Exception { return (Boolean) get(voice, name); }
    private static MediaPlayer player(Object voice) throws Exception { return (MediaPlayer) get(voice, "player"); }
    private static Map<?, ?> slots(Activity activity) throws Exception { return (Map<?, ?>) get(activity, "audioSlots"); }
    private static Set<?> voices(Activity activity) throws Exception { return (Set<?>) get(activity, "audioVoices"); }

    private static void writeWave(File target) throws Exception {
        int rate = 16_000;
        int samples = rate * 3;
        int bytes = samples * Short.BYTES;
        ByteBuffer wave = ByteBuffer.allocate(44 + bytes).order(ByteOrder.LITTLE_ENDIAN);
        wave.put("RIFF".getBytes(StandardCharsets.US_ASCII)).putInt(36 + bytes);
        wave.put("WAVEfmt ".getBytes(StandardCharsets.US_ASCII)).putInt(16).putShort((short) 1).putShort((short) 1);
        wave.putInt(rate).putInt(rate * Short.BYTES).putShort((short) Short.BYTES).putShort((short) 16);
        wave.put("data".getBytes(StandardCharsets.US_ASCII)).putInt(bytes);
        // Silent PCM still traverses the real MediaPlayer preparation and playback states.
        Files.write(target.toPath(), wave.array());
    }
}
