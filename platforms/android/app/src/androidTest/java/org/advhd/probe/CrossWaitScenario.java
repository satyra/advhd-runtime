package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.View;
import android.widget.ImageView;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import org.json.JSONArray;
import org.json.JSONObject;

/** Verified effect waits share the callback scheduler and published J5 checkpoints. */
final class CrossWaitScenario {
    private static String evidencePrefix;
    private static long nestedPublishedAt;
    private static boolean sourceHasText,windowNoYield;
    private static final String CALLBACK="CALLBACK_TEST";
    private static String journalVersion;
    private static int PNA_WAIT_PC,CALLBACK_TEXT_PC;
    static void run(Instrumentation t,Bundle args) {
        journalVersion=args.getString("cross_wait_journal_version","J5");
        SharedPreferences settings=t.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=t.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        String kind=args.getString("cross_wait_kind"),path=args.getString("cross_wait_path"),phase=args.getString("cross_wait_phase");
        nestedPublishedAt=0;
        evidencePrefix=(kind.contains("shake-stop")?"round108":"round107")+"-cross-wait-"+kind+"-"+path+"-"+phase;
        boolean oldEffect=kind.equals("old-shake")||kind.equals("old-transition")||kind.equals("old-shake-stop");
        sourceHasText=!oldEffect;windowNoYield=kind.equals("window-no-yield")||kind.equals("shake-stop-text");
        PNA_WAIT_PC=kind.contains("shake-stop")?31:kind.equals("new-shake")?55:kind.equals("new-transition")?70:(kind.equals("window")||kind.equals("window-no-yield"))?32:29;
        CALLBACK_TEXT_PC=PNA_WAIT_PC+24;
        boolean withText=sourceHasText,early=path.equals("early"),prepare=phase.equals("prepare"),success=false;
        Activity activity=null;File dir=null;Bundle result=new Bundle();JSONArray trace=new JSONArray();
        try {
            require(oldEffect||kind.equals("shake-stop-text")||kind.equals("new-shake")||kind.equals("new-transition")||kind.equals("window")||kind.equals("window-no-yield"),"Unknown fixture kind");require(early||path.equals("natural"),"Unknown input path");
            require(prepare||phase.equals("cold_old")||phase.equals("cold_b")||phase.equals("cold_t")||phase.equals("cold_return"),"Unknown phase");
            require(settings.edit().putInt("message_speed",100).putInt("effect_speed",0).putBoolean("click_voice",false).commit(),"Cannot set functional test speeds");
            activity=launch(t);final Activity a=activity;
            dir=isolatedFixture(t,a,(kind.contains("shake-stop")?"round108":"round107")+"-cross-wait-"+kind+"-"+path+"-fixture",!prepare,args.getString("cross_wait_opening_archive"),args.getString("cross_wait_calls_archive"));
            int returnPc=withText?2323:2278;
            if(prepare) {
                for(int slot:new int[]{88,89,90,91})require(!saves.contains("slot_"+slot+"_pc"),"Fixture checkpoint slot occupied: "+slot);
                start(t,a);
                if(withText){boundary(t,a,"T",2278,"CO_01");saveAndRecord(t,a,saves,dir,91,"T","old-text",trace);enterNestedFromOldText(t,a);}
                boundary(t,a,"B",PNA_WAIT_PC,CALLBACK);saveAndRecord(t,a,saves,dir,90,"B","nested-pna",trace);
                completePna(t,a,early,trace);saveAndRecord(t,a,saves,dir,89,"T","callback-text",trace);
                returnToSource(t,a,withText,returnPc);saveAndRecord(t,a,saves,dir,88,"T","returned-source",trace);
            }else {
                int slot=phase.equals("cold_old")?91:phase.equals("cold_b")?90:phase.equals("cold_t")?89:88;
                require(slot!=91||withText,"Naked fixture has no old T checkpoint");load(t,a,slot);
                if(slot==91){boundary(t,a,"T",2278,"CO_01");checkRestored(a,saves,dir,slot);record(t,a,"cold-old-text",trace);enterNestedFromOldText(t,a);completePna(t,a,early,trace);returnToSource(t,a,withText,returnPc);}
                else if(slot==90){boundary(t,a,"B",PNA_WAIT_PC,CALLBACK);checkRestored(a,saves,dir,slot);record(t,a,"cold-nested-pna",trace);completePna(t,a,early,trace);returnToSource(t,a,withText,returnPc);}
                else if(slot==89){boundary(t,a,"T",CALLBACK_TEXT_PC,CALLBACK);checkRestored(a,saves,dir,slot);record(t,a,"cold-callback-text",trace);returnToSource(t,a,withText,returnPc);}
                else {boundary(t,a,"T",returnPc,"CO_01");checkRestored(a,saves,dir,slot);record(t,a,"cold-returned-source",trace);}
                require(saves.getAll().equals(oldSaves),"Direct cold replay changed saved records");
            }
            int expectedPictures=early?1:0;require(CheckpointJournalAssertions.trueFamilyCount(journal(a),"ap")==expectedPictures,"Wrong number of PNA picture inputs");
            require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==(withText?2:1),"Wrong text gesture count at callback return");
            long returnedId=waitId(a);Thread.sleep(300);require(waitId(a)==returnedId,"Callback return consumed the source page");
            int next=Integer.parseInt(args.getString("cross_wait_next_pc"));clickText(t,a);
            await(t,a,()->Integer.valueOf(next).equals(get(a,"currentPc"))&&"CO_01".equals(get(a,"currentScript"))&&get(a,"waitId")!=null,120000);
            long nextId=waitId(a);Thread.sleep(300);require(waitId(a)==nextId,"One source gesture advanced two pages");
            result.putString("stream","CROSS_WAIT kind="+kind+" path="+path+" phase="+phase+" "+journalVersion+" frozen/full/JPEG, input count, callback return and next source page passed.\n");success=true;
        }catch(Throwable e){result.putString("error",e.toString());result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));}
        finally {
            try{Files.write(new File(t.getTargetContext().getExternalFilesDir(null),evidencePrefix+".json").toPath(),trace.toString(2).getBytes(StandardCharsets.UTF_8));}catch(Exception e){throw new RuntimeException(e);}
            if(activity!=null)finish(t,activity);AutoSaveMarkerScenario.restore(settings,oldSettings);
            if(!prepare||!success)AutoSaveMarkerScenario.restore(saves,oldSaves);
            if(prepare&&!success)try{remove(dir);}catch(java.io.IOException e){throw new RuntimeException(e);}
        }
        t.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static File isolatedFixture(Instrumentation t,Activity a,String name,boolean cold,String opening,String calls)throws Exception {
        File dir=new File(t.getTargetContext().getFilesDir(),name);
        if(cold)require(dir.isDirectory(),"Missing cold fixture");
        else {require(!dir.exists(),"Fixture already exists");Files.createDirectory(dir.toPath());
            for(File resource:((File)get(a,"gameRoot")).listFiles())if(resource.isFile()&&!resource.getName().startsWith(".")&&!resource.getName().equals("AdvHD.cmv")&&!resource.getName().equals("Rio.arc"))Files.createSymbolicLink(new File(dir,resource.getName()).toPath(),resource.toPath());
            Files.copy(new File(opening).toPath(),new File(dir,"AdvHD.cmv").toPath(),java.nio.file.StandardCopyOption.COPY_ATTRIBUTES);
            Files.copy(new File(calls).toPath(),new File(dir,"Rio.arc").toPath(),java.nio.file.StandardCopyOption.COPY_ATTRIBUTES);
        }
        field("gameRoot").set(a,dir);return dir;
    }
    private static void boundary(Instrumentation t,Activity a,String kind,int pc,String script)throws Exception {
        await(t,a,()->Integer.valueOf(pc).equals(get(a,"currentPc"))&&script.equals(get(a,"currentScript"))&&ready(a)&&get(a,"textReveal")==null,120000);exact(a,kind,journalVersion);if(kind.equals("B")&&nestedPublishedAt==0)nestedPublishedAt=SystemClock.uptimeMillis();
        require(Boolean.valueOf(kind.equals("B")).equals(get(a,"animationWait")),"Wrong input surface at "+kind+":"+pc);
    }
    private static void enterNestedFromOldText(Instrumentation t,Activity a)throws Exception {
        long old=waitId(a);Thread.sleep(2500);require(Integer.valueOf(2278).equals(get(a,"currentPc"))&&waitId(a)==old,"Effect callback consumed old source T without input");
        clickText(t,a);boundary(t,a,"B",PNA_WAIT_PC,CALLBACK);
        require(CheckpointJournalAssertions.trueFamilyCount(journal(a),"ap")==0,"Old text click cleared the nested PNA input");
        require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==1,"Old source T did not consume exactly one text gesture");
    }
    private static void completePna(Instrumentation t,Activity a,boolean early,JSONArray trace)throws Exception {
        boundary(t,a,"B",PNA_WAIT_PC,CALLBACK);long began=SystemClock.uptimeMillis();int frozen=hash((Bitmap)get(a,"checkpointImage"));
        long beforeMeasure=began-nestedPublishedAt;long clickedAt=0;
        if(early){Thread.sleep(300);require(hash((Bitmap)get(a,"checkpointImage"))==frozen,"Live PNA changed frozen B");clickedAt=SystemClock.uptimeMillis();t.runOnMainSync(()->((ImageView)get(a,"background")).performClick());}
        boundary(t,a,"T",CALLBACK_TEXT_PC,CALLBACK);long elapsed=SystemClock.uptimeMillis()-began;
        long afterEarlyClick=early?SystemClock.uptimeMillis()-clickedAt:0;if(early&&!sourceHasText)require(afterEarlyClick>=1000,"Nested picture gesture prematurely cleared the older effect wait");
        long logicalFromSource=windowNoYield?logicalMillisecondsAfterSource(journal(a)):-1;
        if(!early&&windowNoYield) {
            // 16[0,1] and 68[0] keep the first callback batch: PNA starts at
            // source T + 125*16ms, while old T still owns the input surface.
            // B is published only after that text gesture, so B is not t=0.
            require(logicalFromSource==8000,"Non-yield window root2s + PNA6s clock differs: "+logicalFromSource);
            require(CheckpointJournalAssertions.trueFamilyCount(journal(a),"ap")==0,"Natural non-yield PNA accepted a picture gesture");
            require(elapsed+beforeMeasure<30000,"Natural non-yield PNA exceeded wall-clock budget");
        } else require(early?elapsed<6000:elapsed+beforeMeasure>=5000&&elapsed+beforeMeasure<30000,"Nested PNA completion timing differs: "+elapsed);
        if(early){Set<Integer> images=new HashSet<>();long id=waitId(a);int boundaryHash=hash((Bitmap)get(a,"checkpointImage"));for(int i=0;i<11;i++){t.runOnMainSync(()->{require(waitId(a)==id&&!Boolean.TRUE.equals(get(a,"animationWait")),"PNA rearmed input or consumed callback T");images.add(hash(live(a)));require(hash((Bitmap)get(a,"checkpointImage"))==boundaryHash,"Motion changed frozen callback T");});Thread.sleep(400);}require(images.size()>1,"Early PNA input stopped live playback");}
        trace.put(new JSONObject().put("nested_completion_ms",elapsed).put("observed_b_to_measure_ms",beforeMeasure).put("old_wait_after_early_click_ms",afterEarlyClick).put("early",early).put("logical_from_source_ms",logicalFromSource));record(t,a,"nested-completed",trace);
    }
    private static long logicalMillisecondsAfterSource(String encoded) {
        String anchor=";1,T:CO_01:2278:0=";int start=encoded.indexOf(anchor);
        require(start>=0,"Non-yield clock has no original source T boundary");long milliseconds=0;
        for(String run:encoded.substring(start+anchor.length()).split(";")) {
            if(run.isEmpty())continue;int comma=run.indexOf(',');int repeats=Integer.parseInt(run.substring(0,comma));
            for(String token:run.substring(comma+1).split("\\|"))
                if(token.equals("tick:16=")||token.equals("effect:16="))milliseconds+=16L*repeats;
        }
        return milliseconds;
    }
    private static void returnToSource(Instrumentation t,Activity a,boolean withText,int pc)throws Exception {boundary(t,a,"T",CALLBACK_TEXT_PC,CALLBACK);clickText(t,a);boundary(t,a,"T",pc,"CO_01");require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==(withText?2:1),"Callback text returned with extra/missing gesture");}
    private static void saveAndRecord(Instrumentation t,Activity a,SharedPreferences saves,File dir,int slot,String kind,String label,JSONArray trace)throws Exception {save(t,a,saves,dir,slot,kind,journalVersion);record(t,a,label,trace);}
    private static void record(Instrumentation t,Activity a,String label,JSONArray trace)throws Exception {
        trace.put(new JSONObject().put("label",label).put("script",get(a,"currentScript")).put("pc",get(a,"currentPc")).put("wait_id",waitId(a)).put("frozen_hash",hash((Bitmap)get(a,"checkpointImage"))).put("live_hash",hash(live(a))).put("journal",journal(a)).put("animation_wait",get(a,"animationWait")));
        Bitmap frozen=(Bitmap)get(a,"checkpointImage");try(FileOutputStream out=new FileOutputStream(new File(t.getTargetContext().getExternalFilesDir(null),evidencePrefix+"-"+label+"-"+SystemClock.uptimeMillis()+"-frozen.png"))){require(frozen.compress(Bitmap.CompressFormat.PNG,100,out),"Cannot save frozen frame");}
        java.util.concurrent.CountDownLatch displayed=new java.util.concurrent.CountDownLatch(1);t.runOnMainSync(()->{View decor=a.getWindow().getDecorView();decor.postOnAnimation(()->decor.postOnAnimation(displayed::countDown));});require(displayed.await(5,java.util.concurrent.TimeUnit.SECONDS),"No displayed screenshot frame");
        Bitmap screen=t.getUiAutomation().takeScreenshot();try(FileOutputStream out=new FileOutputStream(new File(t.getTargetContext().getExternalFilesDir(null),evidencePrefix+"-"+label+"-"+SystemClock.uptimeMillis()+"-screen.png"))){require(screen.compress(Bitmap.CompressFormat.PNG,100,out),"Cannot save screenshot");}screen.recycle();
    }
}
