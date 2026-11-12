package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.drawable.BitmapDrawable;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.widget.TextView;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

final class IdleAnimationScenario {
    private static final int TARGET=0x1b995;
    private static final int[] pixels=new int[1280*720];
    static void run(Instrumentation test,Bundle args) {
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        boolean prepare=args.containsKey("idle_prepare_only"),restore=args.containsKey("idle_restore");
        Activity activity=null;Bundle result=new Bundle();
        try {
            if(prepare)require(!saves.contains("slot_90_pc"),"Test slot90 is occupied");
            activity=test.startActivitySync(new Intent(test.getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity current=activity;
            test.runOnMainSync(()->{
                if(restore)invoke(current,"loadCheckpoint",new Class<?>[]{int.class},90);
                else invoke(current,"startOpening",new Class<?>[]{Integer.class,String.class,String.class,int.class},TARGET,"CO_01","",0);
            });
            await(()->{
                boolean[] ready=new boolean[1];test.runOnMainSync(()->ready[0]=Integer.valueOf(TARGET).equals(get(current,"currentPc"))&&get(current,"waitId")!=null);
                return ready[0];
            },180000);
            require(!field("parallelTextDisplayed").getBoolean(current),"Ordinary animated text was classified as script parallel");
            Object[] inputWait=new Object[1];test.runOnMainSync(()->inputWait[0]=get(current,"waitId"));Object wait=inputWait[0];
            Thread.sleep(2000); // Let initial text/scene events drain before measuring wall time.
            Bitmap[] captures=new Bitmap[2];int[][] capturePixels=new int[1][];
            if(args.containsKey("capture_isolation"))test.runOnMainSync(()->{
                captures[0]=(Bitmap)get(current,"capturedFrame");
                Bitmap source=((BitmapDrawable)((android.widget.ImageView)get(current,"background")).getDrawable()).getBitmap();
                int[] raw=new int[source.getWidth()*source.getHeight()+2];raw[0]=source.getWidth();raw[1]=source.getHeight();
                source.getPixels(raw,2,source.getWidth(),0,0,source.getWidth(),source.getHeight());
                captures[1]=(Bitmap)invoke(current,"nativeBitmap",new Class<?>[]{int[].class},(Object)raw);
                try{field("capturedFrame").set(current,captures[1]);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}
                require(captures[1]!=source,"Transition capture aliases the live scene bitmap");
                capturePixels[0]=Arrays.copyOfRange(raw,2,raw.length);
            });
            android.util.Log.i("AdvHDQA","idle benchmark begin");
            Set<Integer> moving;
            if(args.containsKey("idle_perf_quiet")) {
                // Keep the animation oracle outside the measured interval. Full-frame
                // reads/hashing on the UI thread otherwise perturb the pacing sample.
                Thread.sleep(8000);
                android.util.Log.i("AdvHDQA","idle benchmark end");
                moving=frames(test,current,8,100);
            } else {
                moving=frames(test,current,80,100);
                android.util.Log.i("AdvHDQA","idle benchmark end");
            }
            if(args.containsKey("capture_isolation"))test.runOnMainSync(()->{
                Bitmap capture=captures[1];int[] after=new int[capturePixels[0].length];
                capture.getPixels(after,0,capture.getWidth(),0,0,capture.getWidth(),capture.getHeight());
                require(Arrays.equals(capturePixels[0],after),"Live scene updates overwrote the transition capture");
                try{field("capturedFrame").set(current,captures[0]);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}
                android.util.Log.i("AdvHDQA","Constructed independent C-path transition capture remained unchanged across animated scene updates");
            });
            require(moving.size()>1,"Original MANPU_IKARI_S remained frozen during the text wait");
            captureSceneFrames(test,current,restore?"cold":"live");
            for(int index=0;index<2;index++) {
                try(java.io.FileOutputStream out=new java.io.FileOutputStream(test.getTargetContext().getExternalFilesDir(null)+"/idle-"+(restore?"cold":"live")+"-"+index+".png")) {
                    test.getUiAutomation().takeScreenshot().compress(Bitmap.CompressFormat.PNG,100,out);
                }
                Thread.sleep(90);
            }
            require(wait.equals(field("waitId").get(current)),"Animation consumed the text input wait");
            if(!restore) {
                test.runOnMainSync(()->invoke(current,"showSettings",new Class<?>[]{int.class},1));
                await(()->field("settingsOpen").getBoolean(current),10000);
                int paused=settledAfterPause(test,current);Thread.sleep(500);
                require(paused==signature(test,current),"Settings did not suspend the scene clock");
                test.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK);
                await(()->!field("settingsOpen").getBoolean(current),10000);
                require(frames(test,current,8,85).size()>1,"Closing settings did not resume the original loop");
                for(boolean background:new boolean[]{false,true}) {
                    require(settings.edit().putBoolean("play_in_background",background).commit(),"Cannot set background test preference");
                    require(test.getUiAutomation().performGlobalAction(android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_HOME),"Cannot put the QA Activity in background");
                    await(()->!field("activityResumed").getBoolean(current),10000);
                    if(!background)settledAfterPause(test,current);
                    Set<Integer> hidden=frames(test,current,8,85);
                    require(background ? hidden.size()>1 : hidden.size()==1,"Background clock policy mismatch: "+background+" frames="+hidden.size());
                    test.getTargetContext().startActivity(new Intent(test.getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK|Intent.FLAG_ACTIVITY_REORDER_TO_FRONT));
                    await(()->field("activityResumed").getBoolean(current),10000);
                    require(frames(test,current,8,85).size()>1,"Foreground resume did not restart the loop");
                }
            }
            require(Integer.valueOf(TARGET).equals(field("currentPc").get(current)),"An idle frame advanced the script");
            if(prepare) {
                test.runOnMainSync(()->invoke(current,"saveCheckpoint",new Class<?>[]{int.class},90));
                require(saves.getInt("slot_90_pc",-1)==TARGET,"Ordinary animated page could not be saved");
                result.putString("stream","Original CO_01 PC113045 held the same text/input wait while MANPU_IKARI_S produced "+moving.size()+" sampled frames. Settings paused/resumed the scene; background OFF froze and ON kept animating. Slot90 prepared for external force-stop.\n");
            } else {
                test.runOnMainSync(()->((TextView)get(current,"subtitle")).performClick());
                await(()->Integer.valueOf(113302).equals(field("currentPc").get(current)),10000);
                Thread.sleep(250);require(Integer.valueOf(113302).equals(field("currentPc").get(current)),"One click advanced more than one page");
                if(restore)require(saves.getAll().equals(oldSaves),"Cold animated-text restore changed save records");
                result.putString("stream",(restore?"After external force-stop, slot90 restored":"Original page held")+" CO_01 PC113045 with "+moving.size()+" sampled frames, unchanged wait/PC, and one click continued exactly to PC113302.\n");
            }
        }catch(Throwable e){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));result.putString("error",e.toString());}
        finally {
            if(activity!=null){final Activity current=activity;test.runOnMainSync(current::finish);test.waitForIdleSync();}
            if(!prepare){AutoSaveMarkerScenario.restore(settings,oldSettings);AutoSaveMarkerScenario.restore(saves,oldSaves);require(settings.getAll().equals(oldSettings)&&saves.getAll().equals(oldSaves),"Idle QA did not restore player data");}
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    static Set<Integer> frames(Instrumentation test,Activity activity,int count,long interval)throws Exception {
        Set<Integer> values=new HashSet<>();for(int i=0;i<count;i++){values.add(signature(test,activity));Thread.sleep(interval);}return values;
    }
    private static int settledAfterPause(Instrumentation test,Activity activity)throws Exception {
        // Native has four queued events and at most one in-flight rendered frame.
        // Observe this bounded drain instead of assuming a fixed UI transition time.
        long start=SystemClock.uptimeMillis(),stable=start;int previous=signature(test,activity),changes=0;
        while(SystemClock.uptimeMillis()-start<5000) {
            Thread.sleep(60);int next=signature(test,activity);long now=SystemClock.uptimeMillis();
            if(next!=previous){changes++;previous=next;stable=now;require(changes<=5,"Scene kept producing frames beyond the bounded pause queue");}
            if(now-stable>=350){android.util.Log.i("AdvHDQA","pause queue drained changes="+changes+" elapsedMs="+(now-start));return previous;}
        }
        throw new AssertionError("Scene did not settle after pausing");
    }
    static int signature(Instrumentation test,Activity activity) {
        int[] hash=new int[1];test.runOnMainSync(()->{
            Bitmap image=((BitmapDrawable)((android.widget.ImageView)get(activity,"background")).getDrawable()).getBitmap();
            image.getPixels(pixels,0,1280,0,0,1280,720);hash[0]=Arrays.hashCode(pixels);
        });return hash[0];
    }
    static void captureSceneFrames(Instrumentation test,Activity activity,String name)throws Exception {
        Integer first=null;long end=SystemClock.uptimeMillis()+5000;
        for(int index=0;index<2;) {
            Bitmap[] snapshot=new Bitmap[1];test.runOnMainSync(()->snapshot[0]=((BitmapDrawable)((android.widget.ImageView)get(activity,"background")).getDrawable()).getBitmap().copy(Bitmap.Config.ARGB_8888,false));
            snapshot[0].getPixels(pixels,0,1280,0,0,1280,720);int hash=Arrays.hashCode(pixels);
            if(first==null||hash!=first) {
                try(java.io.FileOutputStream out=new java.io.FileOutputStream(test.getTargetContext().getExternalFilesDir(null)+"/idle-"+name+"-scene-"+index+".png")) {snapshot[0].compress(Bitmap.CompressFormat.PNG,100,out);}
                if(first==null)first=hash;index++;
            }
            snapshot[0].recycle();require(SystemClock.uptimeMillis()<end,"Could not capture two distinct original animation frames");Thread.sleep(60);
        }
    }
    private static Object get(Activity activity,String name){try{return field(name).get(activity);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}}
    private static Object invoke(Activity activity,String name,Class<?>[] types,Object...args){try{Method m=MainActivity.class.getDeclaredMethod(name,types);m.setAccessible(true);return m.invoke(activity,args);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}}
    private static Field field(String name)throws ReflectiveOperationException{Field f=MainActivity.class.getDeclaredField(name);f.setAccessible(true);return f;}
    private interface Check{boolean get()throws Exception;}
    private static void await(Check check,long timeout)throws Exception{long end=SystemClock.uptimeMillis()+timeout;while(!check.get()){if(SystemClock.uptimeMillis()>end)throw new AssertionError("Timed out waiting for idle-scene QA");Thread.sleep(30);}}
    private static void require(boolean value,String message){if(!value)throw new AssertionError(message);}
}
