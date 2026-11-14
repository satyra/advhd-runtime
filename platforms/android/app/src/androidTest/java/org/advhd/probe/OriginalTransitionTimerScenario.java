package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.Bundle;
import android.os.SystemClock;
import android.widget.ImageView;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONObject;

/** Unmodified opening from its real entry: naturally wait before the original timer gesture. */
final class OriginalTransitionTimerScenario {
    private static final long TIMER_ID=(1L<<62)|6;
    static void run(Instrumentation t,Bundle args) {
        String stage=args.getString("original_transition_timer_stage");
        boolean prepare="prepare".equals(stage),success=false;
        String prefix=args.getString("original_transition_timer_prefix","round114-original-transition-timer");
        int slot=Integer.parseInt(args.getString("original_transition_timer_slot","125"));
        SharedPreferences settings=t.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=t.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        Activity activity=null;Bundle result=new Bundle();JSONArray trace=new JSONArray();
        List<Frozen> frames=new ArrayList<>();
        try {
            require(prepare||"cold".equals(stage),"Unknown original transition timer stage");
            require(prefix.matches("[A-Za-z0-9_-]+"),"Invalid evidence prefix");
            require(slot>0,"Invalid original transition slot");
            require(settings.edit().putInt("message_speed",100).putInt("effect_speed",0).putBoolean("click_voice",false).commit(),"Cannot configure original opening test");
            activity=launch(t);final Activity a=activity;
            File original=(File)get(a,"gameRoot");
            require(original.getCanonicalFile().equals(new File(t.getTargetContext().getExternalFilesDir(null),"game").getCanonicalFile()),"Opening must use the unchanged user resource root");
            trace.put(new JSONObject().put("label","original-resources").put("game_root",original.getCanonicalPath())
                    .put("AdvHD.cmv_sha256",sha(new File(original,"AdvHD.cmv")))
                    .put("Rio.arc_sha256",sha(new File(original,"Rio.arc"))));
            File evidence=new File(t.getTargetContext().getFilesDir(),prefix+"-evidence");
            if(prepare) {
                require(!saves.contains("slot_"+slot+"_pc"),"Original transition test slot occupied");
                require(!evidence.exists()&&evidence.mkdir(),"Evidence directory already exists or cannot be created");
                start(t,a);advanceToOriginalTimer(t,a,trace);
                long observed=SystemClock.uptimeMillis();
                Thread.sleep(208);
                String[] published={null};t.runOnMainSync(()->published[0]=journal(a));
                String before=published[0];require(before.startsWith("J11;"),"New original opening did not select J11");
                int beforePictures=CheckpointJournalAssertions.trueFamilyCount(before,"ap");
                t.runOnMainSync(()->{
                    require(atTimer(a),"Original timer ended before the intended gesture");
                    require(waitId(a)==TIMER_ID,"Original timer opaque input token differs");
                    ((ImageView)get(a,"background")).performClick();
                });
                trace.put(new JSONObject().put("label","original-timer-gesture").put("script","CO_01").put("pc",10057)
                        .put("wait_id",TIMER_ID).put("observed_to_click_wall_ms",SystemClock.uptimeMillis()-observed)
                        .put("before_journal",before).put("previous_picture_inputs",beforePictures));
                textAt(t,a,10116);
                require(CheckpointJournalAssertions.decisionCount(journal(a),"ap:"+TIMER_ID,"true")==1,"Original timer gesture was not recorded exactly once");
                require(CheckpointJournalAssertions.trueFamilyCount(journal(a),"ap")==beforePictures+1,"Opening consumed another animation gesture");
                awaitHealthy(t,a,()->crossfadeEnded(a),30000);
                trace.put(new JSONObject().put("label","crossfade-ended-before-save").put("crossfade_null",true)
                        .put("transition_overlay_empty",true).put("phase_available",get(a,"parallelPhaseAvailable")));
                Frozen saved=saveFrozen(t,a,saves,slot);frames.add(saved);
                writePng(saved.image,new File(evidence,"saved-full.png"));
                Files.write(new File(evidence,"saved.json").toPath(),saved.row.toString(2).getBytes(StandardCharsets.UTF_8));
            } else {
                require(evidence.isDirectory(),"Original prepare evidence is absent");
                load(t,a,slot);textAt(t,a,10116);
                Frozen restored=freeze(t,a,"restored",saves,slot);frames.add(restored);
                JSONObject saved=new JSONObject(new String(Files.readAllBytes(new File(evidence,"saved.json").toPath()),StandardCharsets.UTF_8));
                require(saved.getString("journal").equals(restored.row.getString("journal")),"Original cold journal differs");
                require(saved.getString("jpeg").equals(restored.row.getString("jpeg")),"Original cold thumbnail differs");
                Bitmap expected=BitmapFactory.decodeFile(new File(evidence,"saved-full.png").getAbsolutePath());
                require(expected!=null&&expected.sameAs(restored.image),"Original cold full RGBA differs");expected.recycle();
                require(saved.getString("subtitle").equals(restored.row.getString("subtitle")),"Original cold text differs");
                require(saves.getAll().equals(oldSaves),"Original cold replay rewrote records");
            }
            int beforeText=MixedAnimationTimerScenario.textDecisionCount(journal(a));
            int beforePictures=CheckpointJournalAssertions.trueFamilyCount(journal(a),"ap");
            clickText(t,a);textAt(t,a,10181);
            long nextId=waitId(a);Thread.sleep(208);
            require(waitId(a)==nextId,"Timer gesture or completion consumed the following text");
            require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==beforeText+1,"Continuation consumed an extra text gesture");
            require(CheckpointJournalAssertions.trueFamilyCount(journal(a),"ap")==beforePictures,"Continuation added another animation gesture");
            Frozen next=freeze(t,a,"next-text",saves,-1);frames.add(next);
            if(prepare)Files.write(new File(evidence,"next-text.json").toPath(),next.row.toString(2).getBytes(StandardCharsets.UTF_8));
            else {
                JSONObject expected=new JSONObject(new String(Files.readAllBytes(new File(evidence,"next-text.json").toPath()),StandardCharsets.UTF_8));
                require(expected.getString("subtitle").equals(next.row.getString("subtitle"))&&expected.getString("speaker").equals(next.row.getString("speaker")),"Cold continuation T10181 content differs");
                require(saves.getAll().equals(oldSaves),"Original cold continuation rewrote records");
            }
            result.putString("stream","ORIGINAL_TRANSITION_TIMER "+stage+" original entry B10057 tagged timer gesture -> T10116, slot"+slot+" exact cold checkpoint and T10181 continuation passed.\n");
            success=true;
        } catch(Throwable error) {
            result.putString("error",error.toString());result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(error));
            if(activity!=null)trace.put(state(t,activity,"failure-ui-state"));
        } finally {
            try {
                File external=t.getTargetContext().getExternalFilesDir(null);
                for(Frozen frame:frames){trace.put(frame.row);writePng(frame.image,new File(external,prefix+"-"+stage+"-"+frame.row.getString("label")+"-frozen.png"));frame.image.recycle();}
                Files.write(new File(external,prefix+"-"+stage+".json").toPath(),trace.toString(2).getBytes(StandardCharsets.UTF_8));
                Bitmap screen=t.getUiAutomation().takeScreenshot();writePng(screen,new File(external,prefix+"-"+stage+"-screen.png"));screen.recycle();
            } catch(Exception error){throw new RuntimeException(error);}
            finally {
                if(activity!=null)finish(t,activity);
                AutoSaveMarkerScenario.restore(settings,oldSettings);
                if(!prepare||!success)AutoSaveMarkerScenario.restore(saves,oldSaves);
            }
        }
        t.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }

    private static boolean atTimer(Activity a) {
        return "CO_01".equals(get(a,"currentScript"))&&Integer.valueOf(10057).equals(get(a,"currentPc"))
                &&Boolean.TRUE.equals(get(a,"animationWait"))&&get(a,"waitId")!=null&&!Boolean.TRUE.equals(get(a,"restoringJournal"));
    }
    /** Every pre-target B is observed and left to finish naturally; only visible T is clicked. */
    private static void advanceToOriginalTimer(Instrumentation t,Activity a,JSONArray trace)throws Exception {
        long deadline=SystemClock.uptimeMillis()+600000;Long lastClicked=null;String previous="";
        while(SystemClock.uptimeMillis()<deadline) {
            long[] click={-1};boolean[] reached={false};JSONObject[] observation={null};
            t.runOnMainSync(()->{
                reached[0]=atTimer(a);String location=get(a,"currentScript")+":"+get(a,"currentPc")+":"+get(a,"waitId")+":"+get(a,"animationWait");
                Map<String,Object> fields=new HashMap<>();fields.put("location",location);fields.put("status",text(a,"status"));observation[0]=new JSONObject(fields);
                require(!("CO_01".equals(get(a,"currentScript"))&&get(a,"currentPc")!=null&&(Integer)get(a,"currentPc")>10057),"Opening passed B10057 without observing its timer input");
                if(!reached[0]&&get(a,"waitId")!=null&&!Boolean.TRUE.equals(get(a,"animationWait"))
                        &&get(a,"textReveal")==null&&!Boolean.TRUE.equals(get(a,"restoringJournal"))
                        &&((android.view.View)get(a,"subtitle")).isShown()&&((android.view.View)get(a,"subtitle")).isClickable())click[0]=waitId(a);
            });
            String location=observation[0].getString("location");if(!location.equals(previous)){trace.put(observation[0]);previous=location;}
            String status=observation[0].getString("status");require(!failedStatus(status),status);
            if(reached[0]){require(waitId(a)==TIMER_ID,"Original timer id differs");return;}
            if(click[0]>=0&&(lastClicked==null||lastClicked.longValue()!=click[0])) {
                final long expected=click[0];
                t.runOnMainSync(()->{require(waitId(a)==expected&&!Boolean.TRUE.equals(get(a,"animationWait")),"Opening text changed before gesture");((android.widget.TextView)get(a,"subtitle")).performClick();});
                lastClicked=expected;
            }
            Thread.sleep(16);
        }
        throw new AssertionError("Original opening did not reach timer B10057 naturally");
    }
    private static boolean crossfadeEnded(Activity a) {
        return get(a,"crossfade")==null&&((ImageView)get(a,"transitionOverlay")).getDrawable()==null;
    }
    private static void textAt(Instrumentation t,Activity a,int pc)throws Exception {
        awaitHealthy(t,a,()->{
            return "CO_01".equals(get(a,"currentScript"))&&Integer.valueOf(pc).equals(get(a,"currentPc"))
                    &&ready(a)&&get(a,"restorePc")==null&&get(a,"textReveal")==null&&!Boolean.TRUE.equals(get(a,"animationWait"));
        },180000);
        require(journal(a).startsWith("J10;")||journal(a).startsWith("J11;"),"Original checkpoint did not use J10 or J11");
    }
    private static Frozen saveFrozen(Instrumentation t,Activity a,SharedPreferences saves,int slot)throws Exception {
        Frozen[] saved={null};String key="slot_"+slot+"_journal";
        SharedPreferences.OnSharedPreferenceChangeListener listener=(prefs,k)->{if(key.equals(k))saved[0]=frozen(a,"saved",saves,slot);};
        saves.registerOnSharedPreferenceChangeListener(listener);
        try {
            t.runOnMainSync(()->{
                boolean phase=Boolean.TRUE.equals(get(a,"parallelPhaseAvailable"));
                invoke(a,"saveCheckpoint",new Class<?>[]{int.class},slot);
                if(phase)require(get(a,"pendingPhaseSave")!=null&&!saves.contains(key),"Phase save did not wait for PF");
            });
            awaitHealthy(t,a,()->saved[0]!=null&&get(a,"pendingPhaseSave")==null,30000);
        } finally{saves.unregisterOnSharedPreferenceChangeListener(listener);}
        require(saves.getInt("slot_"+slot+"_pc",-1)==10116,"Saved original T location differs");return saved[0];
    }
    private static final class Frozen {
        final Bitmap image;final JSONObject row;
        Frozen(Bitmap image,JSONObject row){this.image=image;this.row=row;}
    }
    private static Frozen freeze(Instrumentation t,Activity a,String label,SharedPreferences saves,int slot){Frozen[] f={null};t.runOnMainSync(()->f[0]=frozen(a,label,saves,slot));return f[0];}
    private static Frozen frozen(Activity a,String label,SharedPreferences saves,int slot) {
        try {
            Bitmap image=((Bitmap)get(a,"checkpointImage")).copy(Bitmap.Config.ARGB_8888,false);
            JSONObject row=new JSONObject().put("label",label).put("script",get(a,"currentScript")).put("pc",get(a,"currentPc"))
                    .put("wait_id",waitId(a)).put("journal",journal(a)).put("subtitle",text(a,"subtitle")).put("speaker",text(a,"speaker"))
                    .put("phase_available",get(a,"parallelPhaseAvailable")).put("crossfade_ended",crossfadeEnded(a)).put("uptime_ms",SystemClock.uptimeMillis());
            if(slot>=0){require(journal(a).equals(saves.getString("slot_"+slot+"_journal","")),"Saved original journal differs from frame");thumbnail(a,saves,slot);row.put("slot",slot).put("jpeg",saves.getString("slot_"+slot+"_thumbnail",""));}
            return new Frozen(image,row);
        }catch(org.json.JSONException e){throw new RuntimeException(e);}
    }
    private static JSONObject state(Instrumentation t,Activity a,String label) {
        JSONObject[] value={null};t.runOnMainSync(()->{
            Map<String,Object> fields=new HashMap<>();fields.put("label",label);
            for(String name:new String[]{"currentScript","currentPc","waitId","restorePc","restoringJournal","animationWait","parallelPhaseAvailable","callbackCheckpointBlocked","sessionRequiresJournal","checkpointJournal"})fields.put(name,get(a,name));
            fields.put("checkpoint_image_present",get(a,"checkpointImage")!=null);fields.put("status",text(a,"status"));value[0]=new JSONObject(fields);
        });return value[0];
    }
    private static boolean failedStatus(String status) {
        return status.contains("Probe failed")||status.startsWith("运行失败：")||status.startsWith("输入失败：");
    }
    private static void awaitHealthy(Instrumentation t,Activity a,Check condition,long timeout)throws Exception {
        await(t,a,()->failedStatus(text(a,"status"))||condition.ready(),timeout);
        String[] status={null};t.runOnMainSync(()->status[0]=text(a,"status"));
        require(!failedStatus(status[0]),status[0]);
    }
    private static void writePng(Bitmap image,File file)throws Exception {try(FileOutputStream out=new FileOutputStream(file)){require(image.compress(Bitmap.CompressFormat.PNG,100,out),"Cannot save original opening PNG");}}
    private static String sha(File file)throws Exception {MessageDigest digest=MessageDigest.getInstance("SHA-256");try(java.io.InputStream in=Files.newInputStream(file.toPath())){byte[] block=new byte[65536];int n;while((n=in.read(block))!=-1)digest.update(block,0,n);}StringBuilder out=new StringBuilder();for(byte value:digest.digest())out.append(String.format("%02x",value&255));return out.toString();}
}
