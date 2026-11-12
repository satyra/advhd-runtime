package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.media.MediaPlayer;
import android.os.Bundle;
import android.os.SystemClock;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.HashMap;
import java.util.Map;

/** Original character playback plus exact host output-command assertions. */
final class PanAudioScenario {
    private static final class OutputPlayer extends MediaPlayer {
        float left, right;
        @Override public void setVolume(float left, float right) { this.left = left; this.right = right; }
    }
    static void run(Instrumentation test) {
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll()), oldSaves = new HashMap<>(saves.getAll());
        Activity activity = null;
        Bundle result = new Bundle();
        try {
            for (boolean enabled : new boolean[] {true, false}) {
                require(settings.edit().putBoolean("enable_pan", enabled).putInt("volume_308", 1000).putInt("volume_312", 800).commit(), "Cannot set test preferences");
                activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                final Activity current = activity;
                require(settings.getBoolean("enable_pan", !enabled) == enabled, "Pan setting did not survive a new Activity");
                test.runOnMainSync(() -> verifyOutput(current, settings));
                test.runOnMainSync(() -> invoke(current, "startOpening", new Class<?>[] {Integer.class, String.class, String.class, int.class}, 23146, "CO_01", "", 0));
                await(() -> onMain(test, () -> Integer.valueOf(23146).equals(field(MainActivity.class, "currentPc").get(current))), 180000);
                long textReadyAt = SystemClock.uptimeMillis();
                await(() -> onMain(test, () -> {
                    Map<?, ?> slots = (Map<?, ?>) field(MainActivity.class, "audioSlots").get(current);
                    Object voice = slots.get("charHIN");
                    return voice != null && field(voice.getClass(), "ready").getBoolean(voice);
                }), 10000);
                onMain(test, () -> {
                    Object voice = ((Map<?, ?>) field(MainActivity.class, "audioSlots").get(current)).get("charHIN");
                    int actualPan = field(voice.getClass(), "pan").getInt(voice);
                    String panContext = "enabled=" + enabled + " actual=" + actualPan + " pc=" + field(MainActivity.class,"currentPc").get(current) + " script=" + field(MainActivity.class,"currentScript").get(current) + " uptime=" + SystemClock.uptimeMillis() + " sinceTextMs=" + (SystemClock.uptimeMillis()-textReadyAt) + " voice=" + field(MainActivity.class,"lastVoiceEvent").get(current);
                    android.util.Log.i("AdvHDQA", "Original charHIN pan observation " + panContext);
                    // ST_QUAKE remains active after T23146. Original 424050 and
                    // PAN2 yield 65/66/67 before its 256ms endpoint returns to 66.
                    require(actualPan == 65 || actualPan == 66 || actualPan == 67, "Original charHIN live pan differs from native idle oracle: " + panContext);
                    String[] originalReplay = ((String) field(MainActivity.class,"lastVoiceEvent").get(current)).split("\t");
                    require(originalReplay[1].equals("charHIN") && Integer.parseInt(originalReplay[9]) == actualPan, "Live pan and original click replay differ: " + panContext);
                    require(field(voice.getClass(), "sourceChannels").getInt(voice) == 1, "Original voice is not mono");
                    require(field(voice.getClass(), "associatedPan").getBoolean(voice), "Original voice lost its layer binding");
                    require(((MediaPlayer) field(voice.getClass(), "player").get(voice)).isPlaying(), "Original voice did not reach device playback");
                    invoke(current, "updateAudioPan", new Class<?>[] {String.class}, "P\tcharHIN\t-300\t1");
                    require(field(voice.getClass(), "pan").getInt(voice) == -300, "Dynamic pan event did not reach the live voice");
                    String replay = (String) field(MainActivity.class, "lastVoiceEvent").get(current);
                    require(replay.split("\t")[9].equals("-300"), "Click replay retained stale pan");
                    return true;
                });
                test.runOnMainSync(current::finish); await(current::isDestroyed, 10000); activity = null;
            }
            result.putString("stream", "Original CO_01 text PC23146 charHIN mono Voice.arc offset202373217 played with associated live pan in original ST_QUAKE range65/66/67 and matching click replay in two new Activities (setting ON/OFF). A constructed live P event updated the voice and click replay. Output-command capture verified mono pan600=.16/.64 at gain.8, OFF=.4/.4, fixed pan survives OFF, stereo=.8/.8.\n");
        } catch (Throwable error) {
            result.putString("stream", "FAILED: " + android.util.Log.getStackTraceString(error) + "\n"); result.putString("error", error.toString());
        } finally {
            if (activity != null) { final Activity closing = activity; test.runOnMainSync(closing::finish); try { await(closing::isDestroyed, 10000); } catch (Exception e) { throw new RuntimeException(e); } }
            test.waitForIdleSync(); AutoSaveMarkerScenario.restore(settings, oldSettings); AutoSaveMarkerScenario.restore(saves, oldSaves);
            require(settings.getAll().equals(oldSettings) && saves.getAll().equals(oldSaves), "Pan test did not restore player data");
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }
    private static void verifyOutput(Activity activity, SharedPreferences settings) {
        OutputPlayer output = new OutputPlayer();
        try {
            boolean old = settings.getBoolean("enable_pan", true);
            Class<?> type = Class.forName("org.advhd.probe.MainActivity$AudioVoice");
            Constructor<?> ctor = type.getDeclaredConstructor(MediaPlayer.class, boolean.class, int.class, int.class); ctor.setAccessible(true);
            Object voice = ctor.newInstance(output, false, 312, 0);
            field(type,"gain").setFloat(voice,.8f); field(type,"pan").setInt(voice,600);
            field(type,"sourceChannels").setInt(voice,1); field(type,"associatedPan").setBoolean(voice,true);
            field(type,"ready").setBoolean(voice,true);
            Method apply = MainActivity.class.getDeclaredMethod("applyVolume",type); apply.setAccessible(true);
            settings.edit().putBoolean("enable_pan",true).commit(); apply.invoke(activity,voice); gains(output,.16f,.64f);
            settings.edit().putBoolean("enable_pan",false).commit(); apply.invoke(activity,voice); gains(output,.4f,.4f);
            field(type,"associatedPan").setBoolean(voice,false); apply.invoke(activity,voice); gains(output,.16f,.64f);
            field(type,"sourceChannels").setInt(voice,2); apply.invoke(activity,voice); gains(output,.8f,.8f);
            @SuppressWarnings("unchecked") Map<String,Object> slots = (Map<String,Object>) field(MainActivity.class,"audioSlots").get(activity);
            slots.put("pan_output_test",voice);
            try {
                field(type,"sourceChannels").setInt(voice,1); field(type,"associatedPan").setBoolean(voice,true);
                settings.edit().putBoolean("enable_pan",false).commit();
                invoke(activity,"updateAudioPan",new Class<?>[]{String.class},"P\tpan_output_test\t600\t0"); gains(output,.4f,.4f);
                settings.edit().putBoolean("enable_pan",true).commit(); apply.invoke(activity,voice); gains(output,.4f,.4f);
                field(type,"pan").setInt(voice,600); field(type,"associatedPan").setBoolean(voice,true);
                apply.invoke(activity,voice); gains(output,.16f,.64f);
                invoke(activity,"updateAudioPan",new Class<?>[]{String.class},"P\tpan_output_test\t600\t0");
                settings.edit().putBoolean("enable_pan",false).commit(); apply.invoke(activity,voice); gains(output,.16f,.64f);
            } finally { slots.remove("pan_output_test"); }
            settings.edit().putBoolean("enable_pan",old).commit();
        } catch (ReflectiveOperationException error) { throw new RuntimeException(error); }
        finally { output.release(); }
    }
    private static void gains(OutputPlayer output,float left,float right) { require(Math.abs(output.left-left)<.00001 && Math.abs(output.right-right)<.00001,"Unexpected MediaPlayer volume command "+output.left+","+output.right); }
    private static Field field(Class<?> type,String name) throws ReflectiveOperationException { Field f=type.getDeclaredField(name);f.setAccessible(true);return f; }
    private static void invoke(Activity activity,String name,Class<?>[] types,Object... arguments) {
        try { Method method=MainActivity.class.getDeclaredMethod(name,types);method.setAccessible(true);method.invoke(activity,arguments); }
        catch (ReflectiveOperationException e) { throw new RuntimeException(e); }
    }
    private interface Check { boolean get() throws ReflectiveOperationException; }
    private static boolean onMain(Instrumentation test, Check check) {
        boolean[] value = {false};
        AssertionError[] assertion = {null};
        ReflectiveOperationException[] reflection = {null};
        test.runOnMainSync(() -> {
            try { value[0] = check.get(); }
            catch (AssertionError error) { assertion[0] = error; }
            catch (ReflectiveOperationException error) { reflection[0] = error; }
        });
        if (assertion[0] != null) throw assertion[0];
        if (reflection[0] != null) throw new RuntimeException(reflection[0]);
        return value[0];
    }
    private static void await(Check check,long timeout) throws Exception { long end=SystemClock.uptimeMillis()+timeout;while(SystemClock.uptimeMillis()<end){if(check.get())return;Thread.sleep(30);}throw new AssertionError("Timed out waiting for original pan playback"); }
    private static void require(boolean value,String message) {if(!value)throw new AssertionError(message);}
}
