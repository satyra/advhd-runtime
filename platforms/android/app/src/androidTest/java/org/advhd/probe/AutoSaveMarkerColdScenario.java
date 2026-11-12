package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.os.SystemClock;
import java.io.File;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.HashMap;
import java.util.Map;

/** Phase two only; the external driver force-stops between phases and restores backups. */
final class AutoSaveMarkerColdScenario {
    static void run(Instrumentation test) {
        Bundle result = new Bundle(); Activity activity = null;
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> before = new HashMap<>(saves.getAll());
        try {
            if (saves.getInt("slot_201_marker",0)!=2) throw new AssertionError("Missing prepared marker checkpoint");
            File fixture = new File(test.getTargetContext().getFilesDir(),"autosave-marker-fixture");
            if (!new File(fixture,"AdvHD.cmv").isFile()) throw new AssertionError("Missing prepared fixture");
            activity = test.startActivitySync(new Intent(test.getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            field("gameRoot").set(activity,fixture); final Activity current=activity;
            Method load=MainActivity.class.getDeclaredMethod("loadCheckpoint",int.class);load.setAccessible(true);
            test.runOnMainSync(()->{try{load.invoke(current,201);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}});
            long end=SystemClock.uptimeMillis()+60000;
            while (!(Integer.valueOf(2278).equals(field("currentPc").get(current)) && field("restorePc").get(current)==null)) {
                if(SystemClock.uptimeMillis()>end) throw new AssertionError("Cold marker restore failed: "+field("currentPc").get(current));
                Thread.sleep(30);
            }
            if (!saves.getAll().equals(before)) throw new AssertionError("Cold marker restore duplicated saves");
            result.putString("stream","After external force-stop, a fresh process restored constructed nested marker ordinal2 at local PC1, continued to original CO_01 text PC2278, and left all generated save fields unchanged.\n");
        } catch(Throwable error) {result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(error));result.putString("error",error.toString());}
        finally {if(activity!=null){final Activity current=activity;test.runOnMainSync(current::finish);test.waitForIdleSync();}}
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static Field field(String name)throws ReflectiveOperationException {Field f=MainActivity.class.getDeclaredField(name);f.setAccessible(true);return f;}
}
