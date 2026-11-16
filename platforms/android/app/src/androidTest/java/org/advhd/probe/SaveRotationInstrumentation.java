package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.media.MediaPlayer;
import android.os.Bundle;
import android.os.SystemClock;
import android.widget.ImageView;
import android.widget.TextView;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.Map;

/** Runs against the real Android preference store and restores its test slots. */
public final class SaveRotationInstrumentation extends Instrumentation {
    private Bundle arguments;
    @Override public void onCreate(Bundle arguments) { super.onCreate(arguments); this.arguments = arguments; start(); }

    @Override public void onStart() {
        if (arguments != null && arguments.containsKey("restore_latency")) { RestoreLatencyScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("frame_transport")) { FrameTransportScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("motion_pacing")) { MotionPacingScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("host_load")) { HostStateLoadScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("host_state")) { HostStateScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("transition_restore")) { TransitionInputRestoreScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("event_batch")) { EventBatchScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("original_confirmation")) { ConfirmationScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("state_snapshot")) { StateSnapshotScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("engine_startup")) { EngineStartupScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("phase_session_isolation")) { PhaseSessionIsolationScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("audio_lifecycle")) { AudioLifecycleScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("storage_atomicity")) { StorageAtomicityScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("restore_atomicity")) { RestoreAtomicityScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("iyo_ed02")) { IyoMovieScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("movie_lifecycle")) { MovieLifecycleScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("iyo_phase")) { IyoStoryScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("legacy_clear_journal")) { LegacyCaptureClearScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("audit_name")) { AuditRegressionScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("original_transition_timer_stage")) { OriginalTransitionTimerScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("phase_capability_stage")) { PhaseCapabilityScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("scene_phase_kind")) { ScenePhaseCheckpointScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("phase_save_stage")) { PhaseCheckpointScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("callback_parallel_kind")) { CallbackParallelScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("window_clock_kind")) { WindowClockScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("parallel_callback_opening_archive")) { ParallelCallbackScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("marker_journal_phase")) { MarkerJournalScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("cross_wait_callback")) { CrossWaitScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("callback_pna_wait_opening_archive")) { CallbackPnaWaitScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("scene_phase")) { SceneReplayScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("after_phase")) { AfterScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("gallery_animation")) { GalleryScenario.runAnimation(this); return; }
        if (arguments != null && arguments.containsKey("gallery_phase")) { GalleryScenario.run(this, arguments); return; }
        if (arguments != null && arguments.containsKey("pure_pna_opening_archive")) { PurePnaInputScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("pna_input_opening_archive")) { PnaInputScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("scene_frame_perf")) { SceneFramePerformanceScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("natural_text_opening_archive")) { NaturalTextScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("timer_only_opening_archive")) { TimerOnlyInputScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("mixed_opening_archive")) { MixedAnimationTimerScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("multi_opening_archive")) { MultiAnimationScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("natural_marker_opening_archive")) { NaturalAnimationMarkerScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("pure_opening_archive")) { PureAnimationScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("callback_opening_archive")) { CallbackInputScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("scene_tiles")) { SceneFrameScenario.run(this); return; }
        if (arguments != null && arguments.containsKey("scene_tiles_gpu")) { SceneFrameScenario.runGpu(this); return; }
        if (arguments != null && (arguments.containsKey("idle_prepare_only") || arguments.containsKey("idle_restore") || arguments.containsKey("idle_animation"))) { IdleAnimationScenario.run(this,arguments); return; }
        if (arguments != null && (arguments.containsKey("text_style") || arguments.containsKey("text_style_prepare_only") || arguments.containsKey("text_style_restore"))) { TextStyleScenario.run(this,arguments); return; }
        if (arguments != null && arguments.containsKey("marker_cold_restore")) { AutoSaveMarkerColdScenario.run(this); return; }
        if (arguments != null && arguments.containsKey("associated_pan")) { PanAudioScenario.run(this); return; }
        if (arguments != null && arguments.containsKey("mouse_cursor")) { MouseCursorScenario.run(this); return; }
        if (arguments != null && (arguments.containsKey("marker_archive") || arguments.containsKey("pna_idle_archive"))) { AutoSaveMarkerScenario.run(this, arguments); return; }
        Bundle result = new Bundle();
        boolean gainRotation = arguments != null && arguments.containsKey("audio_gain_rotation");
        SharedPreferences saves = getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> before = new HashMap<>(saves.getAll());
        Activity activity = null;
        try {
            activity = startActivitySync(new Intent(getTargetContext(), MainActivity.class)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity target = activity;
            ArrayList<Map<String, Object>> records = new ArrayList<>();
            ArrayList<Map<String, Object>> quickRecords = new ArrayList<>();
            AfterScenario.main(this, () -> {
                MediaPlayer gainPlayer = null;
                Map<?, ?> audioSlots = null;
                try {
                    Field background = MainActivity.class.getDeclaredField("background");
                    background.setAccessible(true);
                    ((ImageView) background.get(target)).setImageBitmap(
                            Bitmap.createBitmap(1280, 720, Bitmap.Config.ARGB_8888));
                    Method write = MainActivity.class.getDeclaredMethod("writeCheckpoint",
                            int.class, int.class, String.class, String.class, boolean.class, int.class);
                    write.setAccessible(true);
                    Object gainVoice = null;
                    if (gainRotation) {
                        checkGainCodec();
                        checkBgmDuckController(target);
                        checkGainIdentity(target);
                        checkFailedGainSave(target, saves, write);
                        gainPlayer = new MediaPlayer();
                        gainVoice = createGainVoice(gainPlayer);
                        @SuppressWarnings("unchecked")
                        Map<String, Object> slots = (Map<String, Object>) AfterScenario.get(target, "audioSlots");
                        audioSlots = slots;
                        slots.put("qa_loop", gainVoice);
                    }
                    for (int index = 0; index < 6; index++) {
                        if (gainRotation) setGainRamp(gainVoice, index);
                        write.invoke(target, 201, 169, "CO_11_SELECT", "Rotation QA " + index, true, index + 1);
                        records.add(record(saves.getAll(), 201));
                        if (gainRotation) requireGainRecord(records.get(index), index);
                    }
                    for (int index = 0; index < 6; index++) {
                        if (gainRotation) setGainRamp(gainVoice, index + 6);
                        write.invoke(target, 0, 169, "CO_11_SELECT", "Quick rotation QA " + index, true, 0);
                        quickRecords.add(record(saves.getAll(), 0));
                        if (gainRotation) requireGainRecord(quickRecords.get(index), index + 6);
                    }
                } finally {
                    if (audioSlots != null) audioSlots.remove("qa_loop");
                    if (gainPlayer != null) gainPlayer.release();
                }
                return null;
            });
            Map<String, ?> after = saves.getAll();
            for (int index = 0; index < 5; index++) {
                require(record(after, 201 + index).equals(records.get(5 - index)),
                        "Automatic slot " + index + " did not preserve all fields");
            }
            for (int index = 0; index < 5; index++) {
                require(record(after, index == 0 ? 0 : 100 + index).equals(quickRecords.get(5 - index)),
                        "Quick slot " + index + " did not preserve all fields");
            }
            require(record(after, 105).equals(record(before, 105)), "A quick sixth slot was created");
            require(record(after, 206).equals(record(before, 206)), "An automatic sixth slot was created");
            require(withoutAutomatic(after).equals(withoutAutomatic(before)), "Other save records changed");
            result.putString("stream", gainRotation
                    ? "AUDIO_GAIN_ROTATION verified BGM duck retarget, G1 rotation, and invalid save rejection.\n"
                    : "Six automatic and six quick writes each retained exactly the newest five complete records; other saves were unchanged.\n");
        } catch (Throwable error) {
            result.putString("stream", "FAILED: " + error + "\n");
            result.putString("error", error.toString());
        } finally {
            SharedPreferences.Editor restore = saves.edit();
            for (String key : saves.getAll().keySet()) if (automatic(key)) restore.remove(key);
            for (Map.Entry<String, ?> entry : before.entrySet()) {
                if (!automatic(entry.getKey())) continue;
                Object value = entry.getValue();
                if (value instanceof String) restore.putString(entry.getKey(), (String) value);
                else if (value instanceof Integer) restore.putInt(entry.getKey(), (Integer) value);
                else if (value instanceof Long) restore.putLong(entry.getKey(), (Long) value);
                else throw new AssertionError("Unexpected automatic save field type: " + entry.getKey());
            }
            require(restore.commit(), "Could not restore automatic records after test");
            require(saves.getAll().equals(before), "Save records differed after cleanup");
            if (activity != null) { final Activity target = activity; runOnMainSync(target::finish); }
        }
        finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }

    private static Object createAudioVoice(MediaPlayer player, int channel) throws Exception {
        Class<?> type = Class.forName("org.advhd.probe.MainActivity$AudioVoice");
        Constructor<?> constructor = type.getDeclaredConstructor(MediaPlayer.class, boolean.class, int.class, int.class);
        constructor.setAccessible(true);
        return constructor.newInstance(player, false, channel, 0);
    }

    private static Object createGainVoice(MediaPlayer player) throws Exception {
        Object voice = createAudioVoice(player, 312);
        AfterScenario.set(voice, "volumeAdjusted", true);
        AfterScenario.set(voice, "loopIdentity", new AudioSourceIdentity("Se.arc", 16L, 32L, 2));
        return voice;
    }

    @SuppressWarnings("unchecked")
    private static void checkBgmDuckController(Activity target) throws Exception {
        SharedPreferences settings = target.getSharedPreferences("player_settings", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll());
        Map<String, Object> slots = (Map<String, Object>) AfterScenario.get(target, "audioSlots");
        Map<String, Object> oldSlots = new java.util.LinkedHashMap<>(slots);
        Object oldDuck = AfterScenario.get(target, "bgmDuck");
        MediaPlayer player = new MediaPlayer();
        try {
            Object voice = createAudioVoice(player, 310);
            BgmDuckState ducked = new BgmDuckState(true, 800);
            AfterScenario.set(target, "bgmDuck", ducked);
            AfterScenario.set(voice, "bgmDuck", ducked);
            AfterScenario.set(voice, "scriptBase", 1000);
            AfterScenario.set(voice, "sourceBase", 0);
            slots.clear();
            slots.put("qa_bgm", voice);
            require(settings.edit().putInt("volume_318", 800).commit(), "Cannot configure BGM duck fixture");

            AfterScenario.invoke(target, "requestAudioGain",
                    new Class<?>[]{voice.getClass(), int.class, long.class}, voice, 800, 500L);
            AudioGainRamp original = (AudioGainRamp) AfterScenario.get(voice, "gainRamp");
            require(original != null && original.getBase() == 0 && original.getTarget() == 800
                            && original.getDurationMs() == 500,
                    "Controller did not start the script BGM ramp");
            long originalStart = SystemClock.elapsedRealtime() - 50L;
            AfterScenario.set(voice, "gainRamp", new AudioGainRamp(
                    original.getBase(), original.getTarget(), original.getDurationMs(), originalStart));
            Class<?>[] switchParameter = {boolean.class};
            AfterScenario.invoke(target, "setBgmDuck", switchParameter, false);
            AudioGainRamp unducked = (AudioGainRamp) AfterScenario.get(voice, "gainRamp");
            require(unducked != null, "Controller release did not publish a replacement ramp");
            long elapsed = (Long) AfterScenario.get(unducked, "startedAtMs") - originalStart;
            require(elapsed >= 50 && elapsed < 500 && unducked.getDurationMs() == 100
                    && unducked.getTarget() == 1000 && unducked.getBase() == 8 * Math.min(elapsed, 100),
                    "Controller release did not replace the live 20 ramp with the original 100 ms envelope");

            AfterScenario.invoke(target, "setBgmDuck", switchParameter, true);
            Object sameRateRamp = AfterScenario.get(voice, "gainRamp");
            require(sameRateRamp != null, "Controller did not start the normal duck envelope");
            AfterScenario.invoke(target, "setBgmDuck", switchParameter, true);
            require(AfterScenario.get(voice, "gainRamp") == sameRateRamp,
                    "Unchanged BGM duck state and rate restarted its envelope");
            require(settings.edit().putInt("volume_318", 650).commit(), "Cannot change BGM duck fixture rate");
            AfterScenario.invoke(target, "setBgmDuck", switchParameter, true);
            require(AfterScenario.get(voice, "gainRamp") == null
                    && Integer.valueOf(650).equals(AfterScenario.get(voice, "sourceBase"))
                    && Float.valueOf(0.65f).equals(AfterScenario.get(voice, "gain")),
                    "Same-state BGM duck rate change was not immediate");
        } finally {
            try {
                slots.clear();
                slots.putAll(oldSlots);
                AfterScenario.set(target, "bgmDuck", oldDuck);
            } finally {
                try {
                    player.release();
                } finally {
                    AutoSaveMarkerScenario.restore(settings, oldSettings);
                    require(settings.getAll().equals(oldSettings), "BGM duck fixture changed player settings");
                }
            }
        }
    }

    private static void setGainRamp(Object voice, int index) throws Exception {
        long elapsed = 100 + index * 10;
        AfterScenario.set(voice, "gainRamp", new AudioGainRamp(900 - index, 400 + index,
                5000, SystemClock.elapsedRealtime() - elapsed));
        AfterScenario.set(voice, "scriptBase", 400 + index);
    }

    private static void requireGainRecord(Map<String, Object> record, int index) {
        AudioGainCheckpoint gain = AudioSceneCheckpoint.Companion.decode((String) record.get("gain_state")).getGains().get("qa_loop");
        require(gain != null && gain.getAudio().equals(new AudioSourceIdentity("Se.arc", 16, 32, 2))
                && gain.getBase() == 900 - index && gain.getTarget() == 400 + index
                && gain.getScriptBase() == 400 + index && gain.getExplicit() && gain.getDuck() == null
                && gain.getDurationMs() == 5000 && gain.getElapsedMs() >= 100 + index * 10
                && gain.getElapsedMs() < gain.getDurationMs(), "G1 fields differ for write " + index);
    }

    private static void checkGainCodec() {
        require(AudioSceneCheckpoint.Companion.decode(null) == null, "Legacy save gained an audio attachment");
        AudioSceneCheckpoint inactive = AudioSceneCheckpoint.Companion.decode("G1\tfalse\t800");
        require(inactive != null && !inactive.getDuck().getActive() && inactive.getVoices().isEmpty()
                && inactive.getGains().isEmpty(), "Explicit inactive BGM state became a legacy save");
        rejectGain("G2\tfalse\t800");
        rejectGain("G1\tfalse\t800\nL\tqa_loop\tSe.arc\t16\t32\t2\t900\t400\t5000\t5000\t400\ttrue");
        rejectGain("G1\tfalse\t800\nL\tqa_loop\tSe.arc\tbad\t32\t2\t900\t400\t100\t5000\t400\ttrue");
        rejectGain("G1\tfalse\t800\nL\tqa_loop\tSe.arc\t16\t32\t2\t900\t400\t100\t5000\t400\tfalse");

        AudioGainRamp ramp = new AudioGainRamp(1000, 600, 1000, 0xffff_fff0L);
        require(ramp.gainAt(0xffff_fff1L) == 1000 && ramp.gainAt(234) == 900,
                "Original signed truncation or wrapping source clock differs");
        require(ramp.baseForRetarget(284, 500L) == 760 && ramp.baseForRetarget(784, 500L) == 600,
                "Original retarget did not use new duration and its clamp");

        AudioSourceIdentity id = new AudioSourceIdentity("Se.arc", 16, 32, 2);
        AudioGainCheckpoint stored = AudioGainCheckpoint.Companion.sample(id, 1000, ramp, 234, 600, null, true);
        AudioGainRamp restored = stored.restore(10_000);
        require(stored.getElapsedMs() == 250 && stored.getDurationMs() == 1000
                && restored.gainAt(10_000) == 900 && restored.gainAt(10_500) == 700
                && restored.gainAt(10_750) == 600, "G1 lost active playback phase on restore");
        AudioGainCheckpoint muted = new AudioGainCheckpoint(id, 1000, 0, 250, 1000, 0, null, true);
        AudioGainRamp restoredMute = muted.restore(10_000);
        require(muted.getBase() == 1000 && restoredMute.getBase() == 0
                        && restoredMute.elapsed(10_000) == 250 && restoredMute.gainAt(10_000) == 0,
                "Restoring a zero target did not apply the original zero-base rule");

        BgmDuckState open = new BgmDuckState(false, 800);
        BgmDuckState ducked = new BgmDuckState(true, 800);
        BgmDuckState newRate = new BgmDuckState(true, 650);
        require(ducked.target(1000) == 800 && newRate.target(1000) == 650
                        && ducked.transitionMs(open, false) == 100 && ducked.transitionMs(open, true) == 0
                        && newRate.transitionMs(ducked, false) == 0 && ducked.transitionMs(ducked, false) == null,
                "Original voice/SE duck state transition differs");
        AudioGainRamp scriptRise = new AudioGainRamp(0, ducked.target(1000), 500, 100);
        AudioGainRamp unduck = new AudioGainRamp(scriptRise.baseForRetarget(150, open.transitionMs(ducked, false)),
                open.target(1000), 100, 150);
        require(unduck.getBase() == 400 && unduck.gainAt(200) == 700 && unduck.gainAt(250) == 1000,
                "Voice slot release did not replace the active script 20 ramp");
        AudioSourceIdentity bgm = new AudioSourceIdentity("Bgm.arc", 16, 32, 2);
        AudioGainCheckpoint duckOnly = AudioGainCheckpoint.Companion.sample(bgm, 400, unduck, 200, 1000, open, false);
        String codec = new AudioSceneCheckpoint(open, java.util.Collections.emptyMap(),
                java.util.Collections.singletonMap("qa_bgm", duckOnly)).encode();
        AudioGainCheckpoint read = AudioSceneCheckpoint.Companion.decode(codec).getGains().get("qa_bgm");
        require(duckOnly.equals(read) && !read.getExplicit() && read.restore(10_000).gainAt(10_000) == 700,
                "Implicit BGM duck ramp did not survive checkpoint encoding");
        AudioGainCheckpoint beforeRate = AudioGainCheckpoint.Companion.sample(bgm, 1000,
                new AudioGainRamp(1000, 800, 500, 0), 100, 1000, ducked, true);
        AudioGainRamp afterRate = beforeRate.restore(10_000, newRate.target(1000));
        require(afterRate.getBase() == 812 && afterRate.getTarget() == 650 && afterRate.elapsed(10_000) == 100,
                "Changed duck configuration did not scale the saved source base");
    }

    @SuppressWarnings("unchecked")
    private static void checkGainIdentity(Activity target) throws Exception {
        Map<String, String> sounds = (Map<String, String>) AfterScenario.get(target, "restoredSounds");
        Map<String, Integer> ordinals = (Map<String, Integer>) AfterScenario.get(target, "loopOrdinals");
        Map<String, Integer> bases = (Map<String, Integer>) AfterScenario.get(target, "replayedGainBases");
        Map<String, Integer> voiceOrdinals = (Map<String, Integer>) AfterScenario.get(target, "voiceOrdinals");
        Map<String, AudioSourceIdentity> voices =
                (Map<String, AudioSourceIdentity>) AfterScenario.get(target, "registeredVoiceSlots");
        try {
            sounds.put("qa_loop", "A\tqa_loop\tSe.arc\t16\t32\t-1\t1000\t0\t0\t0\t1\t0");
            AfterScenario.set(target, "restorePc", 169);
            AfterScenario.invoke(target, "updateAudioGain", new Class<?>[]{String.class}, "AV\tqa_loop\t200\t1000");
            AfterScenario.invoke(target, "updateAudioGain", new Class<?>[]{String.class}, "AV\tqa_loop\t400\t1000");
            AfterScenario.set(target, "restorePc", null);
            require(bases.get("qa_loop") == 400, "Historical AV did not keep its latest value");
            requireGainRestoreError(target, "脚本值");
            AfterScenario.set(target, "restoredAudio", AudioSceneCheckpoint.Companion.decode(
                    "G1\tfalse\t800\nL\tqa_loop\tSe.arc\t16\t32\t2\t900\t200\t100\t5000\t200\ttrue"));
            ordinals.put("qa_loop", 2);
            requireGainRestoreError(target, "脚本值");
            AfterScenario.set(target, "restoredAudio", AudioSceneCheckpoint.Companion.decode(
                    "G1\tfalse\t800\nL\tqa_loop\tSe.arc\t16\t32\t2\t900\t400\t100\t5000\t400\ttrue"));
            ordinals.put("qa_loop", 3);
            requireGainRestoreError(target, "身份");
            sounds.clear();
            bases.clear();
            sounds.put("qa_voice", "A\tqa_voice\tVoice.arc\t33\t44\t0\t1000\t0\t0\t0\t1\t0");
            voiceOrdinals.put("qa_voice", 2);
            AfterScenario.set(target, "restoredAudio", AudioSceneCheckpoint.Companion.decode(
                    "G1\ttrue\t800\nV\tqa_voice\t33\t44\t1"));
            requireGainRestoreError(target, "语音音源身份");
            AfterScenario.set(target, "restoredAudio", AudioSceneCheckpoint.Companion.decode("G1\tfalse\t800"));
            AfterScenario.invoke(target, "playRestoredSounds");
            require(voices.isEmpty() && !((BgmDuckState) AfterScenario.get(target, "bgmDuck")).getActive()
                    && !((Map<?, ?>) AfterScenario.get(target, "audioSlots")).containsKey("qa_voice"),
                    "A finished historical voice restarted and restored BGM duck");
        } finally {
            AfterScenario.set(target, "restorePc", null);
            sounds.clear();
            ordinals.clear();
            bases.clear();
            voiceOrdinals.clear();
            voices.clear();
            AfterScenario.set(target, "restoredAudio", null);
        }
    }

    private static void requireGainRestoreError(Activity target, String message) throws Exception {
        try {
            AfterScenario.invoke(target, "playRestoredSounds");
        } catch (java.lang.reflect.InvocationTargetException rejected) {
            Throwable cause = rejected.getCause();
            require(cause instanceof IllegalStateException && cause.getMessage().contains(message),
                    "Wrong playback identity rejection " + cause);
            return;
        }
        throw new AssertionError("A stale or incomplete audio association was restored");
    }

    @SuppressWarnings("unchecked")
    private static void checkFailedGainSave(Activity target, SharedPreferences saves, Method write) throws Exception {
        Map<String, Object> slots = (Map<String, Object>) AfterScenario.get(target, "audioSlots");
        Map<String, String> restored = (Map<String, String>) AfterScenario.get(target, "restoredSounds");
        Map<String, Integer> ordinals = (Map<String, Integer>) AfterScenario.get(target, "loopOrdinals");
        Object originalRestorePc = AfterScenario.get(target, "restorePc");
        final String play = "A\tqa_loop\tSe.arc\t16\t32\t-1\t1000\t0\t0\t0\t1\t0";
        try {
            // An original gain event was applied before the player reported its error.
            failLoop(target, slots, true);
            requireGainSaveBlocked(target, saves, write, 101);
            AfterScenario.invoke(target, "stopAudio", new Class<?>[]{String.class}, "F\tqa_loop\t0");
            write.invoke(target, 201, 169, "CO_11_SELECT", "Gain failure QA", true, 102);
            require(saves.getInt("slot_201_marker", -1) == 102, "Stop did not retire failed gain identity");

            // A player error by itself has no AV on replay. The later AV makes the save incomplete.
            failLoop(target, slots, false);
            write.invoke(target, 201, 169, "CO_11_SELECT", "Gain failure QA", true, 103);
            require(saves.getInt("slot_201_marker", -1) == 103, "Unadjusted audio error unexpectedly blocked the checkpoint");
            AfterScenario.invoke(target, "updateAudioGain", new Class<?>[]{String.class}, "AV\tqa_loop\t400\t1000");
            requireGainSaveBlocked(target, saves, write, 104);

            // A new A for this slot is dispatched through the replay queue so it needs no test media.
            AfterScenario.set(target, "restorePc", 169);
            AfterScenario.invoke(target, "playAudio",
                    new Class<?>[]{String.class, boolean.class, int.class, boolean.class, AudioGainCheckpoint.class},
                    play, false, 0, false, null);
            require(play.equals(restored.get("qa_loop")), "Replacement play was not accepted");
            AfterScenario.set(target, "restorePc", null);
            write.invoke(target, 201, 169, "CO_11_SELECT", "Gain failure QA", true, 105);
            require(saves.getInt("slot_201_marker", -1) == 105, "Replacement did not retire failed gain identity");
        } finally {
            AfterScenario.set(target, "restorePc", originalRestorePc);
            restored.remove("qa_loop");
            ordinals.remove("qa_loop");
            AfterScenario.invoke(target, "stopAudio", new Class<?>[]{String.class}, "F\tqa_loop\t0");
        }
    }

    private static void failLoop(Activity target, Map<String, Object> slots, boolean adjust) throws Exception {
        Object voice = createGainVoice(new MediaPlayer());
        AfterScenario.set(voice, "volumeAdjusted", false);
        slots.put("qa_loop", voice);
        if (adjust) AfterScenario.invoke(target, "updateAudioGain", new Class<?>[]{String.class}, "AV\tqa_loop\t400\t0");
        AfterScenario.invoke(target, "audioPlaybackFailed", new Class<?>[]{String.class, voice.getClass(), int.class, int.class},
                "qa_loop", voice, 1, 0);
        require(!slots.containsKey("qa_loop"), "Failed player still owns its slot");
    }

    private static void requireGainSaveBlocked(Activity target, SharedPreferences saves, Method write, int marker) throws Exception {
        Map<String, Object> before = record(saves.getAll(), 201);
        write.invoke(target, 201, 169, "CO_11_SELECT", "Gain failure QA", true, marker);
        String status = ((TextView) AfterScenario.get(target, "status")).getText().toString();
        require(record(saves.getAll(), 201).equals(before) && status.contains("无法保存音量状态：qa_loop"),
                "A playback error produced a checkpoint that cannot be loaded");
    }

    private static void rejectGain(String value) {
        try {
            AudioSceneCheckpoint.Companion.decode(value);
        } catch (IllegalStateException | NumberFormatException expected) {
            return;
        }
        throw new AssertionError("Invalid G1 attachment was accepted");
    }

    private static boolean automatic(String key) { return key.matches("slot_(20[1-5]|0|10[1-4])_.*"); }
    private static Map<String, Object> record(Map<String, ?> all, int slot) {
        Map<String, Object> record = new HashMap<>();
        String prefix = "slot_" + slot + "_";
        for (Map.Entry<String, ?> entry : all.entrySet()) {
            if (entry.getKey().startsWith(prefix)) record.put(entry.getKey().substring(prefix.length()), entry.getValue());
        }
        return record;
    }
    private static Map<String, Object> withoutAutomatic(Map<String, ?> all) {
        Map<String, Object> result = new HashMap<>();
        for (Map.Entry<String, ?> entry : all.entrySet()) if (!automatic(entry.getKey())) result.put(entry.getKey(), entry.getValue());
        return result;
    }
    private static void require(boolean condition, String message) { if (!condition) throw new AssertionError(message); }
}
