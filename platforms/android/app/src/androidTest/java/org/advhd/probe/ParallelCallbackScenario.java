package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.os.SystemClock;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.HashMap;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONObject;

/** E6 child callback proof, then a stable source T checkpoint and external cold replay. */
final class ParallelCallbackScenario {
    static void run(Instrumentation t, Bundle args) {
        String kind=args.getString("parallel_callback_kind");
        String phase=args.getString("parallel_callback_phase");
        String version=args.getString("parallel_callback_journal_version","J6");
        boolean prepare="prepare".equals(phase), success=false;
        boolean activeSave="true".equals(args.getString("parallel_callback_active_save"));
        int slot=("immediate".equals(kind)?92:93)+(activeSave?2:0);
        SharedPreferences settings=t.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=t.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()), oldSaves=new HashMap<>(saves.getAll());
        String family=activeSave?"round110-e6-active-":"round109-e6-";
        String prefix=family+kind+"-"+phase;
        Activity activity=null; File dir=null; Bundle result=new Bundle(); JSONArray trace=new JSONArray();
        try {
            require("immediate".equals(kind)||"timer".equals(kind),"Unknown parallel callback kind");
            require(prepare||"cold".equals(phase),"Expected prepare or externally force-stopped cold phase");
            require(settings.edit().putInt("message_speed",100).putInt("effect_speed",0).putBoolean("click_voice",false).commit(),"Cannot set test speeds");
            activity=launch(t); final Activity a=activity;
            dir=fixture(t,a,family+kind+"-fixture",!prepare,
                    args.getString("parallel_callback_opening_archive"),args.getString("parallel_callback_calls_archive"));
            if(prepare||activeSave) {
                if(prepare) require(!saves.contains("slot_"+slot+"_pc"),"Parallel callback test slot occupied: "+slot);
                if(prepare) start(t,a); else load(t,a,slot);
                sourceText(t,a,2278,false);
                await(t,a,()->ready(a)&&Boolean.TRUE.equals(get(a,"parallelCheckpointPublished")),10000);
                if(!prepare) {
                    checkRestored(a,saves,dir,slot);
                    require(saves.getAll().equals(oldSaves),"Active E6 cold replay changed saves");
                    record(t,a,prefix,"cold-active-root",trace);
                }
                long rootId=waitId(a), began=SystemClock.uptimeMillis();
                // Native root T may carry an available text journal while the
                // E6 cursor is still active. Saving requires an explicitly
                // published root checkpoint, independently of callback guards.
                await(t,a,()->Boolean.TRUE.equals(get(a,"parallelTextDisplayed")),10000);
                require(((android.view.View)get(a,"saveButton")).isEnabled(),"Published E6 root T did not enable boundary saving");
                record(t,a,prefix,"active-root-published",trace);
                final String rootJournal=journal(a);
                final int rootHash=hash((Bitmap)get(a,"checkpointImage"));
                // CPU oracle/fixture completes the original four-second child wait
                // at tick250. Keep the root message on screen beyond that time;
                // Active saves retain the published root boundary, not the later live frame.
                for(int i=0;i<32;i++) {
                    Thread.sleep(250);
                    t.runOnMainSync(()->require(Integer.valueOf(2278).equals(get(a,"currentPc"))&&waitId(a)==rootId,
                            "Child callback consumed the root text without input"));
                    if(i==11&&activeSave&&prepare) {
                        require(journal(a).equals(rootJournal)&&hash((Bitmap)get(a,"checkpointImage"))==rootHash,"Live E6 activity changed the frozen root checkpoint");
                        save(t,a,saves,dir,slot,"T",version);
                        record(t,a,prefix,"active-root-saved",trace);
                    }
                }
                trace.put(new JSONObject().put("root_retained_ms",SystemClock.uptimeMillis()-began)
                        .put("e6_pc",1256).put("child_pc",1265).put("split_pc",1322).put("tail_capture_pc",1338)
                        .put("proof","callback sets temporary flag950; original01 at1322 traps at1351 unless callback actually ran"));
                clickText(t,a);
                sourceText(t,a,2323,true);
                require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==1,"Root gesture was not consumed exactly once");
                // Reaching this T also proves the original01 callback flag gate
                // and the child tail ran; an absent callback executes the trap.
                if(!activeSave) save(t,a,saves,dir,slot,"T",version);
                record(t,a,prefix,activeSave?"returned-source":"stable-source-saved",trace);
            } else {
                load(t,a,slot); sourceText(t,a,2323,true);
                checkRestored(a,saves,dir,slot);
                require(saves.getAll().equals(oldSaves),"Cold replay changed saved records");
                record(t,a,prefix,"cold-stable-source",trace);
            }
            exact(a,"T",version);
            long stableId=waitId(a); Thread.sleep(300);
            require(waitId(a)==stableId,"Source T advanced without a gesture");
            clickText(t,a); sourceText(t,a,3301,true);
            require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==2,"Stable source gesture count differs after replay");
            long nextId=waitId(a); Thread.sleep(300);
            require(waitId(a)==nextId,"One stable source gesture advanced two pages");
            record(t,a,prefix,"next-source-3301",trace);
            result.putString("stream","PARALLEL_CALLBACK "+kind+" "+phase+" passed callback flag gate, retained root T, "+(activeSave?"active root T2278 save/replay":"stable T2323 save/replay")+" and next T3301.\n");
            success=true;
        } catch(Throwable e) {
            result.putString("error",e.toString()); result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));
        } finally {
            try { Files.write(new File(t.getTargetContext().getExternalFilesDir(null),prefix+".json").toPath(),trace.toString(2).getBytes(StandardCharsets.UTF_8)); }
            catch(Exception e) { throw new RuntimeException(e); }
            if(activity!=null)finish(t,activity);
            AutoSaveMarkerScenario.restore(settings,oldSettings);
            if(!prepare||!success)AutoSaveMarkerScenario.restore(saves,oldSaves);
            if(prepare&&!success)try { remove(dir); } catch(java.io.IOException e) { throw new RuntimeException(e); }
        }
        t.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }

    private static void sourceText(Instrumentation t,Activity a,int pc,boolean published)throws Exception {
        await(t,a,()->Integer.valueOf(pc).equals(get(a,"currentPc"))&&"CO_01".equals(get(a,"currentScript"))
                &&get(a,"waitId")!=null&&get(a,"checkpointImage")!=null&&get(a,"textReveal")==null
                &&(!published||(ready(a)&&!Boolean.TRUE.equals(get(a,"parallelTextDisplayed")))),120000);
        require(!Boolean.TRUE.equals(get(a,"animationWait")),"Source text became a picture input");
        if(published)require(!Boolean.TRUE.equals(get(a,"parallelCheckpointPublished")),"Previous E6 checkpoint capability leaked into a new source T");
    }

    private static void record(Instrumentation t,Activity a,String prefix,String label,JSONArray trace)throws Exception {
        Bitmap frozen=(Bitmap)get(a,"checkpointImage");
        trace.put(new JSONObject().put("label",label).put("script",get(a,"currentScript")).put("pc",get(a,"currentPc"))
                .put("wait_id",waitId(a)).put("callback_checkpoint_blocked",get(a,"callbackCheckpointBlocked"))
                .put("parallel_text_displayed",get(a,"parallelTextDisplayed"))
                .put("parallel_checkpoint_published",get(a,"parallelCheckpointPublished"))
                .put("save_button_enabled",((android.view.View)get(a,"saveButton")).isEnabled())
                .put("frozen_hash",hash(frozen)).put("live_hash",hash(live(a))).put("journal",journal(a)));
        try(FileOutputStream out=new FileOutputStream(new File(t.getTargetContext().getExternalFilesDir(null),prefix+"-"+label+"-frozen.png"))) {
            require(frozen.compress(Bitmap.CompressFormat.PNG,100,out),"Cannot save frozen frame");
        }
        Bitmap screen=t.getUiAutomation().takeScreenshot();
        try(FileOutputStream out=new FileOutputStream(new File(t.getTargetContext().getExternalFilesDir(null),prefix+"-"+label+"-screen.png"))) {
            require(screen.compress(Bitmap.CompressFormat.PNG,100,out),"Cannot save screenshot");
        }
        screen.recycle();
    }
}
