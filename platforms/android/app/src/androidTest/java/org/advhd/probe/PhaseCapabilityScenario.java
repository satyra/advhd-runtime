package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.Bundle;
import android.os.Handler;
import android.os.SystemClock;
import android.text.Editable;
import android.text.TextWatcher;
import android.view.Choreographer;
import android.widget.TextView;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.atomic.AtomicReference;
import org.json.JSONArray;
import org.json.JSONObject;

/** Real B0 epoch rejection over the native channel, then ordinary UI save and external cold. */
final class PhaseCapabilityScenario {
    private static final int REJECTED_SLOT=79,SAVED_SLOT=80;
    static void run(Instrumentation t,Bundle args) {
        String stage=args.getString("phase_capability_stage"),prefix="round112-capability-"+stage;
        boolean prepare="prepare".equals(stage),success=false;
        SharedPreferences settings=t.getTargetContext().getSharedPreferences("player_settings",0),saves=t.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        Activity activity=null;File dir=null;Bundle result=new Bundle();JSONArray trace=new JSONArray();
        try {
            require(prepare||"cold".equals(stage),"Unknown capability stage");
            require(settings.edit().putInt("message_speed",100).putInt("effect_speed",0).putBoolean("click_voice",false).commit(),"Cannot set capability test settings");
            activity=launch(t);final Activity a=activity;
            dir=fixture(t,a,"round112-capability-fixture",!prepare,args.getString("phase_capability_opening_archive"),args.getString("phase_capability_calls_archive"));
            if(prepare) {
                require(!saves.contains("slot_79_pc")&&!saves.contains("slot_80_pc"),"Capability test slot occupied");
                AtomicReference<Long> oldEpoch=new AtomicReference<>();AtomicReference<String> observationError=new AtomicReference<>();
                Handler handler=(Handler)get(a,"handler");Runnable[] observe={null};
                observe[0]=()->{
                    if(oldEpoch.get()!=null)return;
                    if(Boolean.TRUE.equals(get(a,"animationWait"))&&Long.valueOf(0).equals(get(a,"waitId"))&&Integer.valueOf(396).equals(get(a,"currentPc"))) {
                        Object epoch=get(a,"phaseCheckpointEpoch");
                        if(epoch!=null&&Boolean.TRUE.equals(get(a,"parallelPhaseAvailable"))){oldEpoch.set(((Number)epoch).longValue());return;}
                        handler.post(observe[0]);
                    } else observationError.set("Observed B0 ended before its real PS capability was retained");
                };
                TextWatcher watcher=new TextWatcher(){
                    public void beforeTextChanged(CharSequence s,int start,int count,int after){}
                    public void onTextChanged(CharSequence s,int start,int before,int count){}
                    public void afterTextChanged(Editable text){
                        if(oldEpoch.get()==null&&Boolean.TRUE.equals(get(a,"animationWait"))&&Long.valueOf(0).equals(get(a,"waitId"))&&Integer.valueOf(396).equals(get(a,"currentPc")))handler.post(observe[0]);
                    }
                };
                t.runOnMainSync(()->((TextView)get(a,"status")).addTextChangedListener(watcher));
                try {
                    start(t,a);root(t,a);
                    require(observationError.get()==null,observationError.get());require(oldEpoch.get()!=null,"Real initial B0 PS epoch was not observed");
                } finally {
                    t.runOnMainSync(()->{((TextView)get(a,"status")).removeTextChangedListener(watcher);handler.removeCallbacks(observe[0]);});
                }
                long currentEpoch=epoch(a),previousEpoch=oldEpoch.get();require(waitId(a)==0&&currentEpoch!=previousEpoch,"B0 and T0 did not have distinct real capabilities");
                int textInputs=MixedAnimationTimerScenario.textDecisionCount(journal(a));String frozenJournal=journal(a);
                trace.put(new JSONObject().put("label","real-capabilities").put("old_kind","B").put("old_script","CO_01").put("old_pc",396).put("old_id",0).put("old_epoch",previousEpoch)
                        .put("new_kind","T").put("new_pc",2278).put("new_id",0).put("new_epoch",currentEpoch));
                rejectOldNativeRequest(t,a,previousEpoch,trace);
                require(saves.getAll().equals(oldSaves),"Rejected old capability rewrote a slot");
                require(waitId(a)==0&&epoch(a)==currentEpoch&&Integer.valueOf(2278).equals(get(a,"currentPc")),"Old native request changed new T0 identity");
                require(journal(a).equals(frozenJournal)&&MixedAnimationTimerScenario.textDecisionCount(journal(a))==textInputs,"Old request published a new frame or consumed text");
                require(!Boolean.TRUE.equals(get(a,"phaseAdvanceQueued")),"Old request queued a gesture");
                saveCurrent(t,a,saves,dir);record(t,a,saves,prefix,"new-epoch-saved",trace);
            } else {
                load(t,a,SAVED_SLOT);root(t,a);checkRestored(a,saves,dir,SAVED_SLOT);
                Bitmap expected=BitmapFactory.decodeFile(new File(dir,"slot-80-full.png").getAbsolutePath());
                require(expected!=null&&expected.sameAs((Bitmap)get(a,"checkpointImage")),"External cold new-epoch RGBA differs");expected.recycle();
                require(saves.getAll().equals(oldSaves),"Capability cold rewrote saves");record(t,a,saves,prefix,"cold-new-epoch",trace);
            }
            long id=waitId(a);Thread.sleep(200);require(waitId(a)==id&&Integer.valueOf(2278).equals(get(a,"currentPc")),"Stale request or replay advanced T0 without input");
            clickText(t,a);text(t,a,2323);clickText(t,a);text(t,a,3301);
            require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==2,"Capability continuation consumed extra text input");
            if(!prepare)require(saves.getAll().equals(oldSaves),"Capability cold continuation rewrote saves");
            result.putString("stream","PHASE_CAPABILITY "+stage+" passed real B0/T0 epoch rejection on native channel, normal UI new-epoch save, exact J8/RGBA/JPEG and independent text inputs.\n");success=true;
        } catch(Throwable e){result.putString("error",e.toString());result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));}
        finally {
            try{Files.write(new File(t.getTargetContext().getExternalFilesDir(null),prefix+".json").toPath(),trace.toString(2).getBytes(StandardCharsets.UTF_8));}
            catch(Exception e){throw new RuntimeException(e);}
            finally {
                if(activity!=null)finish(t,activity);AutoSaveMarkerScenario.restore(settings,oldSettings);
                if(!prepare||!success)AutoSaveMarkerScenario.restore(saves,oldSaves);
                if(prepare&&!success)try{remove(dir);}catch(java.io.IOException e){throw new RuntimeException(e);}
            }
        }
        t.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static long epoch(Activity a){return ((Number)get(a,"phaseCheckpointEpoch")).longValue();}
    private static void root(Instrumentation t,Activity a)throws Exception {
        await(t,a,()->Integer.valueOf(2278).equals(get(a,"currentPc"))&&"CO_01".equals(get(a,"currentScript"))&&Long.valueOf(0).equals(get(a,"waitId"))
                &&ready(a)&&get(a,"textReveal")==null&&get(a,"phaseCheckpointEpoch")!=null&&Boolean.TRUE.equals(get(a,"parallelPhaseAvailable")),120000);
        require(!Boolean.TRUE.equals(get(a,"animationWait")),"Expected new T0, got B0");
    }
    private static void rejectOldNativeRequest(Instrumentation t,Activity a,long oldEpoch,JSONArray trace)throws Exception {
        Handler handler=(Handler)get(a,"handler");Runnable poll=(Runnable)get(a,"poll");Choreographer.FrameCallback frame=(Choreographer.FrameCallback)get(a,"pollFrame");
        t.runOnMainSync(()->{handler.removeCallbacks(poll);Choreographer.getInstance().removeFrameCallback(frame);invoke(a,"nativeSavePhase",new Class<?>[]{long.class,int.class,long.class},0L,REJECTED_SLOT,oldEpoch);});
        boolean rejected=false;long end=SystemClock.uptimeMillis()+10000;JSONArray wires=new JSONArray();
        try {
            while(SystemClock.uptimeMillis()<end&&!rejected) {
                String[] event={""};t.runOnMainSync(()->event[0]=(String)invoke(a,"nativePoll",new Class<?>[0]));
                if(event[0].isEmpty()){Thread.sleep(5);continue;}
                wires.put(event[0]);
                if(event[0].equals("PX\t"+REJECTED_SLOT+"\t"+oldEpoch))rejected=true;
                else {
                    require(event[0].startsWith("M\t"),"Unexpected native packet while awaiting stale PX: "+event[0]);
                    t.runOnMainSync(()->invoke(a,"applyNativeFrame",new Class<?>[0]));
                }
            }
            require(rejected,"Old B0 epoch did not receive its matching native PX");
            trace.put(new JSONObject().put("label","stale-native-px").put("wire",wires).put("slot",REJECTED_SLOT).put("epoch",oldEpoch)
                    .put("scope","Existing native channel observed directly; PX was not dispatched through Android pending-request UI handling"));
        } finally {t.runOnMainSync(poll);}
    }
    private static void saveCurrent(Instrumentation t,Activity a,SharedPreferences saves,File dir)throws Exception {
        t.runOnMainSync(()->invoke(a,"saveCheckpoint",new Class<?>[]{int.class},SAVED_SLOT));
        await(t,a,()->saves.contains("slot_80_journal")&&get(a,"pendingPhaseSave")==null,15000);
        String encoded=saves.getString("slot_80_journal","");require(encoded.equals(journal(a))&&encoded.startsWith("J8;")&&encoded.substring(encoded.lastIndexOf(';')+1).startsWith("1,P:CO_01:2278:0:"),"New epoch did not save a real T0 phase");
        thumbnail(a,saves,SAVED_SLOT);Bitmap frozen=(Bitmap)get(a,"checkpointImage");png(frozen,new File(dir,"slot-80-full.png"));
        Files.write(new File(dir,"slot-80.hash").toPath(),Integer.toString(hash(frozen)).getBytes(StandardCharsets.UTF_8));
    }
    private static void text(Instrumentation t,Activity a,int pc)throws Exception {
        await(t,a,()->Integer.valueOf(pc).equals(get(a,"currentPc"))&&"CO_01".equals(get(a,"currentScript"))&&ready(a)&&get(a,"textReveal")==null,120000);
        exact(a,"T","J8");long id=waitId(a);Thread.sleep(200);require(waitId(a)==id,"One text input advanced two waits");
    }
    private static void record(Instrumentation t,Activity a,SharedPreferences saves,String prefix,String label,JSONArray trace)throws Exception {
        Bitmap frozen=(Bitmap)get(a,"checkpointImage");trace.put(new JSONObject().put("label",label).put("journal",journal(a)).put("frozen_hash",hash(frozen))
                .put("id",waitId(a)).put("epoch",epoch(a)).put("jpeg",saves.getString("slot_80_thumbnail","")));
        png(frozen,new File(t.getTargetContext().getExternalFilesDir(null),prefix+"-"+label+"-frozen.png"));
    }
    private static void png(Bitmap frame,File file)throws Exception {try(FileOutputStream out=new FileOutputStream(file)){require(frame.compress(Bitmap.CompressFormat.PNG,100,out),"Cannot write capability PNG");}}
}
