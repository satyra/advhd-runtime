package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Base64;
import android.view.View;
import android.view.KeyEvent;
import android.widget.ImageView;
import java.io.File;
import java.io.FileOutputStream;
import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.HashMap;
import java.util.Map;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicInteger;
import org.json.JSONArray;
import org.json.JSONObject;

/** J8 scene publication requests, two intermediate samples and external cold replay. */
final class ScenePhaseCheckpointScenario {
    static void run(Instrumentation t,Bundle args) {
        String kind=args.getString("scene_phase_kind"),stage=args.getString("scene_phase_stage");
        String point=args.getString("scene_phase_checkpoint","a");
        boolean prepare="prepare".equals(stage),resave=!prepare&&"a".equals(point),success=false;
        String prefix="round112-scene-"+kind+"-"+stage+(prepare?"":"-"+point);
        SharedPreferences settings=t.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=t.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        Activity activity=null;File dir=null;Bundle result=new Bundle();JSONArray trace=new JSONArray();List<Observation> observations=new ArrayList<>();
        try {
            require(prepare||"cold".equals(stage),"Unknown scene phase stage");
            require("a".equals(point)||"b".equals(point)||"resaved".equals(point),"Unknown scene phase checkpoint");
            Spec spec=new Spec(kind,args);
            require(settings.edit().putInt("message_speed",100).putInt("effect_speed",0).putBoolean("click_voice",false).commit(),"Cannot set scene test settings");
            activity=launch(t);final Activity a=activity;
            dir=fixture(t,a,"round112-scene-"+kind+"-fixture",!prepare,
                    args.getString("scene_phase_opening_archive"),args.getString("scene_phase_calls_archive"));
            if(prepare) {
                for(int slot=spec.firstSlot;slot<spec.firstSlot+3;slot++)require(!saves.contains("slot_"+slot+"_pc"),"Scene phase slot occupied "+slot);
                start(t,a);active(t,a,spec);
                observations.add(new Observation("initial",-1,false,false,snapshot(a,saves,-1)));
                long began=SystemClock.uptimeMillis(),id=waitId(a);
                Thread.sleep(spec.sampleA);Snapshot first=sample(t,a,saves,spec.firstSlot,spec,spec.sampleA,observations,trace);
                observations.add(new Observation("saved-a",spec.firstSlot,true,false,first));
                long firstOrdinal=ordinal(first.journal,spec,id),firstElapsed=elapsed(first.journal,spec,id);
                long untilB=spec.logicalSamples?spec.sampleB-firstElapsed:began+spec.sampleB-SystemClock.uptimeMillis();
                require(untilB>0,"First sample exceeded the second phase sampling point");
                Thread.sleep(untilB);active(t,a,spec);require(waitId(a)==id,"Scene phase sampling consumed the original wait");
                Snapshot second=sample(t,a,saves,spec.firstSlot+1,spec,spec.sampleB,observations,trace);
                observations.add(new Observation("saved-b",spec.firstSlot+1,true,false,second));
                require(ordinal(second.journal,spec,id)>firstOrdinal,"Second phase did not advance its ordinal");
                require(elapsed(second.journal,spec,id)>firstElapsed,"Second phase did not advance its recorded clock");
                if(spec.distinctImages)require(!first.frame.sameAs(second.frame),"Two intermediate scene publications have identical pixels");
            } else {
                int slot=spec.firstSlot+("a".equals(point)?0:"b".equals(point)?1:2);
                load(t,a,slot);active(t,a,spec);Snapshot restored=snapshot(a,saves,slot);
                ordinal(restored.journal,spec,restored.id);activeElapsed(restored.journal,spec,restored.id);observations.add(new Observation("restored-"+point,slot,false,true,restored));
                require(saves.getAll().equals(oldSaves),"Scene cold replay rewrote historical records");
                if(resave) {
                    long before=ordinal(journal(a),spec,waitId(a)),beforeElapsed=elapsed(journal(a),spec,waitId(a));Thread.sleep(128);
                    Snapshot again="pure-b".equals(kind)?saveInP4(t,a,saves,spec.firstSlot+2,spec,trace):savePhase(t,a,saves,spec.firstSlot+2,spec,false);
                    require(ordinal(again.journal,spec,again.id)>before,"Re-saving a cold phase retained its old ordinal");
                    require(elapsed(again.journal,spec,again.id)>beforeElapsed,"Re-saving a cold phase retained its old clock");
                    observations.add(new Observation("saved-resaved",spec.firstSlot+2,true,false,again));
                    require(withoutSlot(saves.getAll(),spec.firstSlot+2).equals(withoutSlot(oldSaves,spec.firstSlot+2)),"Re-save modified another slot");
                }
            }
            continueScene(t,a,saves,spec,observations,trace);
            if(!prepare&&!resave)require(saves.getAll().equals(oldSaves),"Scene cold continuation rewrote saves");
            verifySnapshots(dir,observations);
            result.putString("stream","SCENE_PHASE_CHECKPOINT kind="+kind+" stage="+stage+" checkpoint="+point+" exact J8 phase/full RGBA/JPEG, distinct samples, replay and input ownership passed.\n");success=true;
        } catch(Throwable e) {result.putString("error",e.toString());result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));}
        finally {
            try {
                writeEvidence(t,activity,dir,prefix,observations,trace,args);
                Files.write(new File(t.getTargetContext().getExternalFilesDir(null),prefix+".json").toPath(),trace.toString(2).getBytes(StandardCharsets.UTF_8));
            }
            catch(Exception e){throw new RuntimeException(e);}
            finally {
                if(activity!=null)finish(t,activity);AutoSaveMarkerScenario.restore(settings,oldSettings);
                if(!success||(!prepare&&!resave))AutoSaveMarkerScenario.restore(saves,oldSaves);
                if(prepare&&!success)try{remove(dir);}catch(java.io.IOException e){throw new RuntimeException(e);}
            }
        }
        t.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }

    /** Fixture PCs/timing are supplied by the CPU oracle, never inferred from an effect name. */
    private static final class Spec {
        final String script,boundary,finish;final int pc,firstSlot;final long sampleA,sampleB,minRemaining,endMs,slackMs;final boolean distinctImages,logicalSamples;
        final String[] texts;
        final long activeStart,activeEnd;
        Spec(String kind,Bundle args) {
            require("shake".equals(kind)||"transition".equals(kind)||"pure-b".equals(kind),"Unknown scene fixture kind");
            firstSlot="shake".equals(kind)?70:"transition".equals(kind)?73:76;
            logicalSamples="transition".equals(kind);
            activeStart="shake".equals(kind)?2000:0;activeEnd="shake".equals(kind)?8000:"transition".equals(kind)?6000:12000;
            script=args.getString("scene_phase_script");pc=Integer.parseInt(args.getString("scene_phase_pc"));
            boundary=args.getString("scene_phase_boundary");require("P".equals(boundary)||"Q".equals(boundary),"Expected CPU-confirmed P or Q surface");
            sampleA=Long.parseLong(args.getString("scene_phase_sample_a_ms"));sampleB=Long.parseLong(args.getString("scene_phase_sample_b_ms"));
            require(sampleA>0&&sampleB>sampleA,"Invalid intermediate sample times");
            distinctImages=Boolean.parseBoolean(args.getString("scene_phase_distinct_images","true"));
            require(distinctImages||"pure-b".equals(kind),"Only CPU-confirmed constant-image pure B may disable distinct-image assertion");
            finish=args.getString("scene_phase_finish");require("text".equals(finish)||"picture".equals(finish)||"natural".equals(finish),"Unknown scene continuation input");
            minRemaining=Long.parseLong(args.getString("scene_phase_min_remaining_ms"));
            endMs=Long.parseLong(args.getString("scene_phase_end_ms","0"));
            slackMs=Long.parseLong(args.getString("scene_phase_remaining_slack_ms","1500"));
            texts=args.getString("scene_phase_text_path").split(",");require(texts.length>=2,"Continuation needs an observable T and next T");
        }
    }
    private static void active(Instrumentation t,Activity a,Spec spec)throws Exception {
        await(t,a,()->spec.script.equals(get(a,"currentScript"))&&Integer.valueOf(spec.pc).equals(get(a,"currentPc"))&&ready(a)
                &&get(a,"textReveal")==null&&Boolean.TRUE.equals(get(a,"parallelPhaseAvailable")),120000);
        require(Boolean.valueOf("Q".equals(spec.boundary)).equals(get(a,"animationWait")),"Scene phase input surface differs from CPU fixture");
        require(((View)get(a,"saveButton")).isEnabled(),"Scene phase publication did not enable saving");
        if("Q".equals(spec.boundary))require(((View)get(a,"subtitle")).getVisibility()==View.INVISIBLE&&!((View)get(a,"subtitle")).isClickable(),"Pure scene phase invented a text input");
    }
    private static Snapshot sample(Instrumentation t,Activity a,SharedPreferences saves,int slot,Spec spec,long target,List<Observation> observations,JSONArray trace)throws Exception {
        long deadline=SystemClock.uptimeMillis()+120000,previous=-1;int attempt=0;
        while(true) {
            Snapshot captured=savePhase(t,a,saves,slot,spec,attempt>0);long ms=elapsed(captured.journal,spec,captured.id);attempt++;
            if(!spec.logicalSamples)return captured;
            trace.put(new JSONObject().put("label","logical-sample-attempt").put("slot",slot).put("attempt",attempt).put("target_ms",target)
                    .put("actual_elapsed_ms",ms).put("ordinal",ordinal(captured.journal,spec,captured.id)).put("selected",ms>=target));
            require(ms>previous,"Logical phase sampling clock did not advance");previous=ms;
            if(ms>=target)return captured;
            observations.add(new Observation("slot-"+slot+"-probe-"+attempt,slot,false,false,captured));
            require(SystemClock.uptimeMillis()<deadline,"Logical phase sampling never reached requested clock");
            Thread.sleep(Math.max(16,target-ms));
        }
    }
    private static Snapshot savePhase(Instrumentation t,Activity a,SharedPreferences saves,int slot,Spec spec,boolean overwrite)throws Exception {
        long id=waitId(a);String key="slot_"+slot+"_journal";
        require(saves.contains(key)==overwrite,"Phase sample slot ownership differs");String previous=saves.getString(key,"");
        Snapshot[] published={null};
        SharedPreferences.OnSharedPreferenceChangeListener listener=(prefs,changedKey)->{
            if(key.equals(changedKey))published[0]=snapshot(a,saves,slot);
        };
        saves.registerOnSharedPreferenceChangeListener(listener);
        try {
            t.runOnMainSync(()->{
                invoke(a,"saveCheckpoint",new Class<?>[]{int.class},slot);
                require(get(a,"pendingPhaseSave")!=null,"Scene save bypassed its PF publication request");
                require(previous.equals(saves.getString(key,"")),"Scene save wrote a slot before PF");
            });
            await(t,a,()->published[0]!=null&&get(a,"pendingPhaseSave")==null,15000);
        } finally {saves.unregisterOnSharedPreferenceChangeListener(listener);}
        require(waitId(a)==id,"Scene save consumed its input wait");
        require(journal(a).equals(saves.getString("slot_"+slot+"_journal","")),"PF frame and persisted phase journal differ");
        ordinal(published[0].journal,spec,id);activeElapsed(published[0].journal,spec,id);return published[0];
    }
    private static Snapshot saveInP4(Instrumentation t,Activity a,SharedPreferences saves,int slot,Spec spec,JSONArray trace)throws Exception {
        t.runOnMainSync(()->invoke(a,"showSettings",new Class<?>[]{int.class},4));
        await(t,a,()->Boolean.TRUE.equals(get(a,"settingsOpen")),10000);
        Object original=get(a,"refreshSettingsData");require(original instanceof kotlin.jvm.functions.Function0,"Original P4 refresh callback absent");
        AtomicInteger refreshes=new AtomicInteger();
        kotlin.jvm.functions.Function0<kotlin.Unit> counted=()->{refreshes.incrementAndGet();((kotlin.jvm.functions.Function0<?>)original).invoke();return kotlin.Unit.INSTANCE;};
        t.runOnMainSync(()->set(a,"refreshSettingsData",counted));
        try {
            Snapshot saved=savePhase(t,a,saves,slot,spec,false);
            require(Boolean.TRUE.equals(get(a,"settingsOpen")),"PF unexpectedly dismissed original P4");
            require(refreshes.get()>0,"PF did not refresh original P4 slot view");
            trace.put(new JSONObject().put("label","p4-paused-save").put("slot",slot).put("settings_open",true).put("refresh_calls",refreshes.get()).put("pending_request_cleared",get(a,"pendingPhaseSave")==null));
            return saved;
        } finally {
            t.runOnMainSync(()->set(a,"refreshSettingsData",original));
            t.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK);await(t,a,()->!Boolean.TRUE.equals(get(a,"settingsOpen")),10000);
        }
    }
    private static void set(Activity a,String name,Object value) {
        try{field(name).set(a,value);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}
    }
    private static long ordinal(String encoded,Spec spec,long id) {
        require(encoded.startsWith("J8;"),"Scene phase save did not use J8");String run=encoded.substring(encoded.lastIndexOf(';')+1);
        String prefix="1,"+spec.boundary+":"+spec.script+":"+spec.pc+":"+id+":";
        require(run.startsWith(prefix)&&run.endsWith("=")&&!run.contains("|"),"Scene save did not end at its exact P/Q identity: "+run);
        long value=Long.parseLong(run.substring(prefix.length(),run.length()-1));require(value>0,"Scene phase ordinal is not positive");return value;
    }
    private static long elapsed(String encoded,Spec spec,long id) {
        String anchor=("Q".equals(spec.boundary)?"B":"T")+":"+spec.script+":"+spec.pc+":"+id+"=";
        long ms=0;boolean found=false;String[] runs=encoded.split(";");
        for(int i=1;i<runs.length;i++) {
            int comma=runs[i].indexOf(',');int count=Integer.parseInt(runs[i].substring(0,comma));String[] tokens=runs[i].substring(comma+1).split("\\|");
            for(int n=0;n<count;n++)for(String token:tokens) {
                if(token.equals(anchor)){found=true;ms=0;}
                else if(found&&(token.equals("tick:16=")||token.equals("effect:16=")||token.equals("animation-tick:16=")))ms+=16;
            }
        }
        require(found,"Scene phase journal lost its original T/B identity");return ms;
    }
    private static void activeElapsed(String encoded,Spec spec,long id) {
        long ms=elapsed(encoded,spec,id);require(ms>spec.activeStart&&ms<spec.activeEnd,"Phase save outside CPU-confirmed active interval: "+ms+" not in ("+spec.activeStart+","+spec.activeEnd+")");
    }
    private static void continueScene(Instrumentation t,Activity a,SharedPreferences saves,Spec spec,List<Observation> observations,JSONArray trace)throws Exception {
        long began=SystemClock.uptimeMillis();int beforeText=MixedAnimationTimerScenario.textDecisionCount(journal(a));
        int beforePicture=CheckpointJournalAssertions.trueFamilyCount(journal(a),"ap");
        long requiredRemaining=spec.minRemaining;
        if(spec.endMs>0) {
            requiredRemaining=spec.endMs-elapsed(journal(a),spec,waitId(a))-spec.slackMs;
            require(requiredRemaining>0,"Fixture phase has no positive remaining-wait proof budget");
        }
        if("picture".equals(spec.finish))t.runOnMainSync(()->((ImageView)get(a,"background")).performClick());
        else if("text".equals(spec.finish))clickText(t,a);
        for(int i=0;i<spec.texts.length;i++) {
            String[] target=spec.texts[i].split(":");int pc=Integer.parseInt(target[1]);
            await(t,a,()->target[0].equals(get(a,"currentScript"))&&Integer.valueOf(pc).equals(get(a,"currentPc"))&&ready(a)&&get(a,"textReveal")==null&&!Boolean.TRUE.equals(get(a,"animationWait")),120000);
            exact(a,"T","J8");
            if(i==0) {
                long elapsed=SystemClock.uptimeMillis()-began;require(elapsed>=requiredRemaining,"Scene continuation bypassed its remaining wait: "+elapsed+" < "+requiredRemaining);
                trace.put(new JSONObject().put("label","remaining-wait").put("wall_ms",elapsed).put("required_min_ms",requiredRemaining));
            }
            long id=waitId(a);Thread.sleep(200);require(waitId(a)==id,"Scene completion or one gesture consumed the next text wait");
            require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==beforeText+("text".equals(spec.finish)?1:0)+i,"Scene continuation consumed an extra text input");
            require(CheckpointJournalAssertions.trueFamilyCount(journal(a),"ap")==beforePicture+("picture".equals(spec.finish)?1:0),"Scene continuation consumed an extra picture input");
            observations.add(new Observation("text-"+i,-1,false,false,snapshot(a,saves,-1)));if(i+1<spec.texts.length)clickText(t,a);
        }
    }
    private static void png(Bitmap frame,File path)throws Exception {try(FileOutputStream out=new FileOutputStream(path)){require(frame.compress(Bitmap.CompressFormat.PNG,100,out),"Cannot write scene PNG");}}
    private static final class Snapshot {
        final Bitmap frame;final String journal,jpeg,script;final int pc;final long id;final boolean phaseAvailable,animationWait;
        Snapshot(Activity a,SharedPreferences saves,int slot) {
            frame=((Bitmap)get(a,"checkpointImage")).copy(Bitmap.Config.ARGB_8888,false);journal=journal(a);id=waitId(a);
            script=(String)get(a,"currentScript");pc=(Integer)get(a,"currentPc");phaseAvailable=Boolean.TRUE.equals(get(a,"parallelPhaseAvailable"));animationWait=Boolean.TRUE.equals(get(a,"animationWait"));
            jpeg=slot>=0?saves.getString("slot_"+slot+"_thumbnail",""):"";
            if(slot>=0)require(journal.equals(saves.getString("slot_"+slot+"_journal",""))&&pc==saves.getInt("slot_"+slot+"_pc",-1),"Captured PF and saved identity differ");
        }
    }
    private static Snapshot snapshot(Activity a,SharedPreferences saves,int slot){return new Snapshot(a,saves,slot);}
    private static final class Observation {
        final String label;final int slot;final boolean writeSidecar,restored;final Snapshot data;
        Observation(String label,int slot,boolean writeSidecar,boolean restored,Snapshot data){this.label=label;this.slot=slot;this.writeSidecar=writeSidecar;this.restored=restored;this.data=data;}
    }
    /** Expensive PNG/JPEG/hash work starts only after both timed samples and continuation. */
    private static void verifySnapshots(File dir,List<Observation> observations)throws Exception {
        for(Observation o:observations)if(o.slot>=0) {
            Snapshot p=o.data;Bitmap scaled=Bitmap.createScaledBitmap(p.frame,160,90,true);ByteArrayOutputStream jpeg=new ByteArrayOutputStream();
            require(scaled.compress(Bitmap.CompressFormat.JPEG,80,jpeg),"Cannot verify phase JPEG");scaled.recycle();
            require(Base64.encodeToString(jpeg.toByteArray(),Base64.NO_WRAP).equals(p.jpeg),"Captured phase JPEG differs slot "+o.slot);
            if(o.restored) {
                Bitmap before=BitmapFactory.decodeFile(new File(dir,"slot-"+o.slot+"-full.png").getAbsolutePath());
                require(before!=null&&before.sameAs(p.frame),"Cold scene phase RGBA differs slot "+o.slot);before.recycle();
                int expected=Integer.parseInt(new String(Files.readAllBytes(new File(dir,"slot-"+o.slot+".hash").toPath()),StandardCharsets.UTF_8));
                require(hash(p.frame)==expected,"Cold scene frozen hash differs slot "+o.slot);
            }
        }
    }
    private static void writeEvidence(Instrumentation t,Activity activity,File dir,String prefix,List<Observation> observations,JSONArray trace,Bundle args)throws Exception {
        File root=t.getTargetContext().getExternalFilesDir(null);
        for(Observation o:observations) {
            Snapshot p=o.data;int frozenHash=hash(p.frame);
            JSONObject row=new JSONObject().put("label",o.label).put("script",p.script).put("pc",p.pc).put("wait_id",p.id).put("journal",p.journal)
                    .put("frozen_hash",frozenHash).put("phase_available",p.phaseAvailable).put("animation_wait",p.animationWait);
            if(o.slot>=0)row.put("slot",o.slot).put("persisted_journal",p.journal).put("jpeg",p.jpeg).put("elapsed_ms",elapsed(p.journal,new Spec(args.getString("scene_phase_kind"),args),p.id));
            trace.put(row);png(p.frame,new File(root,prefix+"-"+o.label+"-frozen.png"));
            if(o.writeSidecar) {
                png(p.frame,new File(dir,"slot-"+o.slot+"-full.png"));
                Files.write(new File(dir,"slot-"+o.slot+".hash").toPath(),Integer.toString(frozenHash).getBytes(StandardCharsets.UTF_8));
            }
            p.frame.recycle();
        }
        if(activity!=null) {
            // This screenshot is deliberately after sampling; it is not a claim about a PF's live screen.
            Bitmap screen=t.getUiAutomation().takeScreenshot();png(screen,new File(root,prefix+"-final-screen.png"));screen.recycle();
        }
    }
    private static Map<String,Object> withoutSlot(Map<String,?> source,int slot) {
        Map<String,Object> result=new HashMap<>();for(Map.Entry<String,?> e:source.entrySet())if(!e.getKey().startsWith("slot_"+slot+"_"))result.put(e.getKey(),e.getValue());return result;
    }
}
