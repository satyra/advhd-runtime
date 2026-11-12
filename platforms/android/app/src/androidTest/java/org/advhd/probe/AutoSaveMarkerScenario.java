package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Bundle;
import java.io.File;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.HashMap;
import java.util.Map;
import java.util.Set;

/** Constructed opcode fixture; original commercial resources are never modified. */
final class AutoSaveMarkerScenario {
    static void run(Instrumentation test, Bundle arguments) {
        Bundle result = new Bundle();
        boolean prepareOnly = arguments.containsKey("marker_prepare_only");
        boolean pnaIdle = arguments.containsKey("pna_idle_archive");
        boolean pnaCalls = pnaIdle && arguments.containsKey("pna_calls_archive");
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        Map<String, ?> originalSaves = new HashMap<>(saves.getAll());
        Map<String, ?> originalSettings = new HashMap<>(settings.getAll());
        Activity activity = null;
        File fixture = new File(test.getTargetContext().getFilesDir(), "autosave-marker-fixture");
        try {
            require(!fixture.exists(), "Fixture directory is already present");
            activity = launch(test);
            Field root = field("gameRoot");
            File original = (File) root.get(activity);
            Files.createDirectories(fixture.toPath());
            for (File resource : original.listFiles()) {
                if (resource.isFile() && !resource.getName().equals("AdvHD.cmv") && ((pnaIdle && !pnaCalls) || !resource.getName().equals("Rio.arc"))) {
                    Files.createSymbolicLink(new File(fixture, resource.getName()).toPath(), resource.toPath());
                }
            }
            Files.copy(new File(arguments.getString(pnaIdle ? "pna_idle_archive" : "marker_archive")).toPath(),
                    new File(fixture, "AdvHD.cmv").toPath(), StandardCopyOption.COPY_ATTRIBUTES);
            if (!pnaIdle || pnaCalls) {
                Files.copy(new File(arguments.getString(pnaCalls ? "pna_calls_archive" : "marker_calls_archive")).toPath(),
                        new File(fixture, "Rio.arc").toPath(), StandardCopyOption.COPY_ATTRIBUTES);
            }
            root.set(activity, fixture);
            final Activity first = activity;
            test.runOnMainSync(() -> invoke(first, "startOpening", new Class<?>[] {Integer.class, String.class, String.class, int.class},
                    new Object[] {null, "CO_01", "", 0}));
            if (pnaIdle) {
                await(() -> {
                    boolean[] ready = new boolean[1];
                    test.runOnMainSync(() -> { try { ready[0] = Integer.valueOf(2278).equals(field("currentPc").get(first)) && field("waitId").get(first) != null; } catch (ReflectiveOperationException error) { throw new RuntimeException(error); } });
                    return ready[0];
                },60000);
                Object inputWait=field("waitId").get(first);
                IdleAnimationScenario.captureSceneFrames(test,first,"pna");
                java.util.Set<Integer> frames=IdleAnimationScenario.frames(test,first,18,100);
                require(frames.size()>1,"Constructed mode0 PNA did not animate on the APK");
                int terminal=IdleAnimationScenario.signature(test,first);
                require(terminal==Integer.parseInt(arguments.getString("expected_pna_final_hash")),"APK PNA terminal pixels differ from the CPU reference: "+terminal);
                Thread.sleep(400);require(terminal==IdleAnimationScenario.signature(test,first),"PNA continued changing after completion");
                require(inputWait.equals(field("waitId").get(first)) && Integer.valueOf(2278).equals(field("currentPc").get(first)),"PNA completion consumed text input");
                await(() -> get(first,"textReveal")==null,30000);
                test.runOnMainSync(() -> ((android.widget.TextView)get(first,"subtitle")).performClick());
                await(() -> Integer.valueOf(2323).equals(field("currentPc").get(first)),10000);
                result.putString("stream","Constructed original PNA mode0 played through the final APK while text PC2278/input stayed pending; sampled frames="+frames.size()+", terminal hash="+terminal+" matched the CPU reference and stayed stable; one click continued to PC2323.\n");
            } else {
                await(() -> saves.getInt("slot_201_pc", -1) == 1 && saves.getInt("slot_201_marker", 0) == 2, 60000);
                require(saves.getInt("slot_201_marker", 0) == 2 && saves.getInt("slot_202_marker", 0) == 1, "Marker ordinal was not saved atomically");
                require("CO_01".equals(saves.getString("slot_201_script", "")), "Marker save script differs");
                await(() -> Integer.valueOf(2278).equals(field("currentPc").get(first)), 60000);
                Map<String, ?> generated = new HashMap<>(saves.getAll());
                if (prepareOnly) {
                    result.putString("stream", "Constructed nested marker fixture and ordinal2 checkpoint prepared for an external force-stop test.\n");
                } else {
                    test.runOnMainSync(() -> { invoke(first, "clearOpening", new Class<?>[0], new Object[0]); first.finish(); });
                    test.waitForIdleSync();
                    await(first::isDestroyed, 10000);
                    activity = launch(test);
                    root.set(activity, fixture);
                    final Activity restored = activity;
                    test.runOnMainSync(() -> invoke(restored, "loadCheckpoint", new Class<?>[] {int.class}, new Object[] {201}));
                    try {
                        await(() -> Integer.valueOf(2278).equals(field("currentPc").get(restored))
                                && field("restorePc").get(restored) == null, 60000);
                    } catch (AssertionError error) {
                        throw new AssertionError("Marker restore failed, status=" + ((android.widget.TextView) field("status").get(restored)).getText()
                                + ", pc=" + field("currentPc").get(restored) + ", target=" + field("restorePc").get(restored), error);
                    }
                    require(saves.getAll().equals(generated), "Restoring a marker generated another save");
                    result.putString("stream", "Constructed nested 0x19 calls saved the same resume PC1 with distinct ordinals1/2, restored ordinal2 in a new Activity, continued to original text PC2278, and did not duplicate the auto saves.\n");
                }
            }
        } catch (Throwable error) {
            result.putString("stream", "FAILED: " + error + "\n");
            error.printStackTrace();
            result.putString("error", error.toString());
        } finally {
            if (activity != null) {
                final Activity closing = activity;
                test.runOnMainSync(() -> { invoke(closing, "clearOpening", new Class<?>[0], new Object[0]); closing.finish(); });
                test.waitForIdleSync();
            }
            if (!prepareOnly) {
                restore(saves, originalSaves);
                restore(settings, originalSettings);
                require(saves.getAll().equals(originalSaves), "Original saves were not restored");
                require(settings.getAll().equals(originalSettings), "Original settings were not restored");
                require(fixture.getParentFile().equals(test.getTargetContext().getFilesDir()), "Fixture cleanup escaped files directory");
                File[] children = fixture.listFiles();
                if (children != null) for (File child : children) require(child.delete(), "Could not remove fixture child");
                if (fixture.exists()) require(fixture.delete(), "Could not remove fixture directory");
            }
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }
    private static Object get(Activity activity,String name) {try{return field(name).get(activity);}catch(ReflectiveOperationException error){throw new RuntimeException(error);}}
    private static Activity launch(Instrumentation test) {
        return test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }
    private static Field field(String name) throws ReflectiveOperationException {
        Field result = MainActivity.class.getDeclaredField(name); result.setAccessible(true); return result;
    }
    private static void invoke(Activity activity, String name, Class<?>[] types, Object[] arguments) {
        try { Method method = MainActivity.class.getDeclaredMethod(name, types); method.setAccessible(true); method.invoke(activity, arguments); }
        catch (ReflectiveOperationException error) { throw new RuntimeException(error); }
    }
    private interface Check { boolean get() throws Exception; }
    private static void await(Check check, long timeout) throws Exception {
        long end = android.os.SystemClock.uptimeMillis() + timeout;
        while (android.os.SystemClock.uptimeMillis() < end) { if (check.get()) return; Thread.sleep(100); }
        throw new AssertionError("Timed out waiting for marker pipeline");
    }
    @SuppressWarnings("unchecked")
    static void restore(SharedPreferences preferences, Map<String, ?> values) {
        SharedPreferences.Editor edit = preferences.edit().clear();
        for (Map.Entry<String, ?> entry : values.entrySet()) {
            String key = entry.getKey(); Object value = entry.getValue();
            if (value instanceof String) edit.putString(key, (String) value);
            else if (value instanceof Integer) edit.putInt(key, (Integer) value);
            else if (value instanceof Long) edit.putLong(key, (Long) value);
            else if (value instanceof Boolean) edit.putBoolean(key, (Boolean) value);
            else if (value instanceof Float) edit.putFloat(key, (Float) value);
            else if (value instanceof Set) edit.putStringSet(key, (Set<String>) value);
            else throw new AssertionError("Unexpected preference type: " + key);
        }
        require(edit.commit(), "Could not restore test preferences");
    }
    private static void require(boolean condition, String message) { if (!condition) throw new AssertionError(message); }
}
