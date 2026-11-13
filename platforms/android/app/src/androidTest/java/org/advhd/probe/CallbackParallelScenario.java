package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.View;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONObject;

/** Original callback creates E6, completes both flag gates and returns under an older timer. */
final class CallbackParallelScenario {
    private static final String CALLBACK="CALLBACK_TEST";

    static void run(Instrumentation t,Bundle args) {
        String kind=args.getString("callback_parallel_kind"),phase=args.getString("callback_parallel_phase");
        boolean prepare="prepare".equals(phase),text="text".equals(kind),success=false;
        int callbackSlot=97,returnSlot=text?98:96;
        String prefix="round110-callback-e6-"+kind+"-"+phase;
        SharedPreferences settings=t.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=t.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        Activity activity=null;File dir=null;JSONArray trace=new JSONArray();Bundle result=new Bundle();
        try {
            require(text||"timer".equals(kind),"Unknown callback E6 fixture kind");
            require(prepare||"cold_return".equals(phase)||(text&&"cold_callback".equals(phase)),"Unknown callback E6 phase");
            require(settings.edit().putInt("message_speed",100).putInt("effect_speed",0).putBoolean("click_voice",false).commit(),"Cannot set callback E6 test speeds");
            activity=launch(t);final Activity a=activity;
            dir=fixture(t,a,"round110-callback-e6-"+kind+"-fixture",!prepare,
                    args.getString("callback_parallel_opening_archive"),args.getString("callback_parallel_calls_archive"));
            long began=SystemClock.uptimeMillis();
            if(prepare) {
                require(!saves.contains("slot_"+returnSlot+"_pc"),"Callback E6 return slot occupied");
                if(text)require(!saves.contains("slot_"+callbackSlot+"_pc"),"Callback E6 text slot occupied");
                start(t,a);
                if(text) {
                    callbackText(t,a);hold(t,a,CALLBACK,109,1000);
                    saveBoundary(t,a,saves,dir,callbackSlot,prefix,"callback-saved",trace);
                    returnFromCallback(t,a,trace);
                } else {
                    // The callback's 0.6s root and 0.3/0.4s E6 must not release
                    // the older eight-second source timer.
                    while(SystemClock.uptimeMillis()-began<5000) {
                        t.runOnMainSync(()->require(!"CO_01".equals(get(a,"currentScript"))||!Integer.valueOf(2278).equals(get(a,"currentPc")),"Callback E6 released older root timer early"));
                        Thread.sleep(25);
                    }
                }
                sourceText(t,a,2278);require(SystemClock.uptimeMillis()-began>=7000,"Older eight-second root timer completed too early");
                hold(t,a,"CO_01",2278,1000);
                saveBoundary(t,a,saves,dir,returnSlot,prefix,"returned-source-saved",trace);
            } else {
                int slot="cold_callback".equals(phase)?callbackSlot:returnSlot;
                load(t,a,slot);
                if(slot==callbackSlot)callbackText(t,a);else sourceText(t,a,2278);
                checkRestored(a,saves,dir,slot);fullRestored(a,dir,slot);
                record(t,a,prefix,slot==callbackSlot?"cold-callback":"cold-returned-source",trace);
                trace.put(new JSONObject().put("label","cold-persisted").put("slot",slot)
                        .put("journal",saves.getString("slot_"+slot+"_journal",""))
                        .put("jpeg",saves.getString("slot_"+slot+"_thumbnail","")));
                require(saves.getAll().equals(oldSaves),"Cold callback E6 replay changed saves");
                if(slot==callbackSlot) {hold(t,a,CALLBACK,109,1000);returnFromCallback(t,a,trace);sourceText(t,a,2278);}
                hold(t,a,"CO_01",2278,1000);
            }
            // One input per source page; the callback gesture must not consume
            // either of the two source waits after its ordinary return.
            int decisions=text?1:0;
            require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==decisions,"Unexpected input before source return T");
            clickText(t,a);sourceText(t,a,2323);hold(t,a,"CO_01",2323,1000);
            require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==decisions+1,"Root source gesture consumed incorrectly");
            record(t,a,prefix,"source-2323",trace);
            clickText(t,a);sourceText(t,a,3301);hold(t,a,"CO_01",3301,1000);
            require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==decisions+2,"Single source gesture advanced multiple pages");
            record(t,a,prefix,"next-source-3301",trace);
            if(!prepare)require(saves.getAll().equals(oldSaves),"Cold continuation rewrote saves");
            trace.put(new JSONObject().put("label","fixture-proof").put("e6_pc",0).put("child_pc",9).put("split_pc",36).put("end_pc",77)
                    .put("tail_capture_pc",71).put("prefix_flag",950).put("tail_flag",951).put("proof","Original conditional gates require both unique child flag writes before tail capture and callback return"));
            result.putString("stream","CALLBACK_PARALLEL kind="+kind+" phase="+phase+" exact J6/full RGBA/JPEG, E6 flag gates, old timer ownership and single source inputs passed.\n");success=true;
        } catch(Throwable e) {result.putString("error",e.toString());result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));}
        finally {
            try {Files.write(new File(t.getTargetContext().getExternalFilesDir(null),prefix+".json").toPath(),trace.toString(2).getBytes(StandardCharsets.UTF_8));}
            catch(Exception e) {result.putString("error",e.toString());result.putString("stream","FAILED writing callback E6 evidence: "+e);success=false;}
            finally {
                if(activity!=null)finish(t,activity);
                AutoSaveMarkerScenario.restore(settings,oldSettings);
                if(!prepare||!success)AutoSaveMarkerScenario.restore(saves,oldSaves);
                if((prepare&&!success)||("cold_return".equals(phase)&&success))try {remove(dir);}catch(java.io.IOException e) {throw new RuntimeException(e);}
            }
        }
        t.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }

    private static void boundary(Instrumentation t,Activity a,String script,int pc)throws Exception {
        await(t,a,()->script.equals(get(a,"currentScript"))&&Integer.valueOf(pc).equals(get(a,"currentPc"))&&ready(a)&&get(a,"textReveal")==null,120000);
        exact(a,"T","J6");require(!Boolean.TRUE.equals(get(a,"animationWait")),"Callback E6 text became picture input");
    }
    private static void callbackText(Instrumentation t,Activity a)throws Exception {
        boundary(t,a,CALLBACK,109);
        await(t,a,()->Boolean.TRUE.equals(get(a,"parallelCheckpointPublished")),10000);
        require(Boolean.TRUE.equals(get(a,"parallelTextDisplayed")),"Callback E6 root T lost parallel identity");
        require(((View)get(a,"saveButton")).isEnabled(),"Callback E6 root T did not enable saving");
    }
    private static void sourceText(Instrumentation t,Activity a,int pc)throws Exception {
        boundary(t,a,"CO_01",pc);
        require(!Boolean.TRUE.equals(get(a,"parallelCheckpointPublished")),"Callback E6 PS leaked into returned source T");
        require(!Boolean.TRUE.equals(get(a,"parallelTextDisplayed")),"Returned source still marked parallel");
        require(((View)get(a,"saveButton")).isEnabled(),"Returned source save disabled");
    }
    private static void hold(Instrumentation t,Activity a,String script,int pc,long ms)throws Exception {
        long id=waitId(a),end=SystemClock.uptimeMillis()+ms;
        while(SystemClock.uptimeMillis()<end) {
            t.runOnMainSync(()->require(script.equals(get(a,"currentScript"))&&Integer.valueOf(pc).equals(get(a,"currentPc"))&&get(a,"waitId")!=null&&waitId(a)==id,"Text advanced without its own input"));
            Thread.sleep(25);
        }
    }
    private static void returnFromCallback(Instrumentation t,Activity a,JSONArray trace)throws Exception {
        clickText(t,a);long began=SystemClock.uptimeMillis();
        // At logical ~3s, callback input cannot complete the older 8s timer.
        while(SystemClock.uptimeMillis()-began<1000) {
            t.runOnMainSync(()->require(!"CO_01".equals(get(a,"currentScript"))||!Integer.valueOf(2278).equals(get(a,"currentPc")),"Callback gesture cancelled older root timer"));
            Thread.sleep(25);
        }
        sourceText(t,a,2278);
        trace.put(new JSONObject().put("label","callback-return-timer").put("after_callback_input_ms",SystemClock.uptimeMillis()-began));
    }
    private static void saveBoundary(Instrumentation t,Activity a,SharedPreferences saves,File dir,int slot,String prefix,String label,JSONArray trace)throws Exception {
        save(t,a,saves,dir,slot,"T","J6");
        png((Bitmap)get(a,"checkpointImage"),new File(dir,"slot-"+slot+"-full.png"));
        record(t,a,prefix,label,trace);
        trace.put(new JSONObject().put("label",label+"-persisted").put("slot",slot).put("journal",saves.getString("slot_"+slot+"_journal",""))
                .put("jpeg",saves.getString("slot_"+slot+"_thumbnail","")));
    }
    private static void fullRestored(Activity a,File dir,int slot) {
        Bitmap expected=BitmapFactory.decodeFile(new File(dir,"slot-"+slot+"-full.png").getAbsolutePath()),actual=(Bitmap)get(a,"checkpointImage");
        require(expected!=null&&expected.getWidth()==actual.getWidth()&&expected.getHeight()==actual.getHeight(),"Saved full image missing or wrong size");
        int[] before=new int[expected.getWidth()*expected.getHeight()],after=new int[before.length];
        expected.getPixels(before,0,expected.getWidth(),0,0,expected.getWidth(),expected.getHeight());actual.getPixels(after,0,actual.getWidth(),0,0,actual.getWidth(),actual.getHeight());
        require(Arrays.equals(before,after),"Cold callback E6 RGBA differs");expected.recycle();
    }
    private static void png(Bitmap bitmap,File path)throws Exception {try(FileOutputStream out=new FileOutputStream(path)){require(bitmap.compress(Bitmap.CompressFormat.PNG,100,out),"Cannot write checkpoint PNG");}}
    private static void record(Instrumentation t,Activity a,String prefix,String label,JSONArray trace)throws Exception {
        Bitmap frozen=(Bitmap)get(a,"checkpointImage");
        trace.put(new JSONObject().put("label",label).put("script",get(a,"currentScript")).put("pc",get(a,"currentPc")).put("wait_id",waitId(a))
                .put("journal",journal(a)).put("frozen_hash",hash(frozen)).put("live_hash",hash(live(a))).put("width",frozen.getWidth()).put("height",frozen.getHeight())
                .put("parallel_text_displayed",get(a,"parallelTextDisplayed")).put("parallel_checkpoint_published",get(a,"parallelCheckpointPublished"))
                .put("callback_checkpoint_blocked",get(a,"callbackCheckpointBlocked")).put("save_button_enabled",((View)get(a,"saveButton")).isEnabled()));
        File root=t.getTargetContext().getExternalFilesDir(null);png(frozen,new File(root,prefix+"-"+label+"-frozen.png"));
        Bitmap screen=t.getUiAutomation().takeScreenshot();png(screen,new File(root,prefix+"-"+label+"-screen.png"));screen.recycle();
    }
}
