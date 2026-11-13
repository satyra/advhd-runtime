package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.widget.TextView;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.HashMap;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONObject;

/** Mid-phase save requests, paused menu servicing, replay and one queued input. */
final class PhaseCheckpointScenario {
    static void run(Instrumentation t,Bundle args) {
        String phase=args.getString("phase_save_stage");boolean prepare="prepare".equals(phase),success=false;
        String prefix="round111-phase-"+phase;
        SharedPreferences settings=t.getTargetContext().getSharedPreferences("player_settings",0),saves=t.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        Activity activity=null;File dir=null;Bundle result=new Bundle();JSONArray trace=new JSONArray();
        try {
            require(prepare||phase.matches("cold_[abcd]"),"Unknown phase save stage");
            require(settings.edit().putInt("message_speed",100).putInt("effect_speed",0).putBoolean("click_voice",false).commit(),"Cannot set phase test settings");
            activity=launch(t);final Activity a=activity;
            dir=fixture(t,a,"round111-phase-fixture",!prepare,args.getString("phase_save_opening_archive"),args.getString("phase_save_calls_archive"));
            if(prepare) {
                for(int slot=83;slot<=86;slot++)require(!saves.contains("slot_"+slot+"_pc"),"Phase test slot occupied "+slot);
                start(t,a);root(t,a,false);
                String initial=journal(a);long root=waitId(a);
                Thread.sleep(512);
                phaseSave(t,a,saves,dir,83,false);record(t,a,prefix,"saved-a",trace);
                require(elapsed(journal(a))>0&&elapsed(journal(a))<2000,"First save not before child callback");
                require(!journal(a).equals(initial),"Phase save retained initial T journal");
                Thread.sleep(2100);
                t.runOnMainSync(()->invoke(a,"showSettings",new Class<?>[]{int.class},4));
                await(t,a,()->Boolean.TRUE.equals(get(a,"settingsOpen")),10000);
                phaseSave(t,a,saves,dir,84,false);record(t,a,prefix,"saved-b-paused",trace);
                require(!new String(Files.readAllBytes(new File(dir,"slot-83.hash").toPath()),StandardCharsets.UTF_8).equals(new String(Files.readAllBytes(new File(dir,"slot-84.hash").toPath()),StandardCharsets.UTF_8)),"Android PNA phase frames did not change");
                long b=elapsed(journal(a));require(b>=2000&&b<5000,"Paused save not within nested callback timer: "+b);
                t.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK);await(t,a,()->!Boolean.TRUE.equals(get(a,"settingsOpen")),10000);
                Thread.sleep(2500);
                phaseSave(t,a,saves,dir,85,false);record(t,a,prefix,"saved-c",trace);
                long c=elapsed(journal(a));require(c>=5000&&c<8000,"Late save not during remaining old child timer: "+c);
                require(waitId(a)==root,"Saving consumed root text");
                Thread.sleep(8000-c+800);
                phaseSave(t,a,saves,dir,86,true);
                recordSaved(t,saves,dir,prefix,"saved-d-queued",86,trace);
                source(t,a,2323);
                require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==1,"Queued save/advance did not consume exactly one gesture");
            } else {
                int slot=83+phase.charAt(5)-'a';load(t,a,slot);root(t,a,true);
                checkRestored(a,saves,dir,slot);full(a,dir,slot);record(t,a,prefix,"restored",trace);
                require(saves.getAll().equals(oldSaves),"Replay rewrote historical saves");
                long e=elapsed(journal(a));Thread.sleep(Math.max(0,8000-e)+800);
                clickText(t,a);source(t,a,2323);
                require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==1,"Cold P replay consumed an extra gesture");
            }
            require(!Boolean.TRUE.equals(get(activity,"parallelPhaseAvailable")),"Old phase capability leaked into next page");
            record(t,activity,prefix,"next-2323",trace);
            clickText(t,activity);source(t,activity,3301);record(t,activity,prefix,"next-3301",trace);
            require(MixedAnimationTimerScenario.textDecisionCount(journal(activity))==2,"Second gesture count differs");
            if(!prepare)require(saves.getAll().equals(oldSaves),"Cold continuation changed save records");
            result.putString("stream","PHASE_CHECKPOINT "+phase+" passed exact P/J7, RGBA/JPEG, remaining wait, paused request and queued input contracts.\n");success=true;
        } catch(Throwable e) {result.putString("error",e.toString());result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));}
        finally {
            try {Files.write(new File(t.getTargetContext().getExternalFilesDir(null),prefix+".json").toPath(),trace.toString(2).getBytes(StandardCharsets.UTF_8));}
            catch(Exception e){throw new RuntimeException(e);}
            finally {
                if(activity!=null)finish(t,activity);
                AutoSaveMarkerScenario.restore(settings,oldSettings);
                if(!prepare||!success)AutoSaveMarkerScenario.restore(saves,oldSaves);
                if(prepare&&!success)try{remove(dir);}catch(Exception e){throw new RuntimeException(e);}
            }
        }
        t.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    static void root(Instrumentation t,Activity a,boolean restored)throws Exception {
        await(t,a,()->Integer.valueOf(2278).equals(get(a,"currentPc"))&&"CO_01".equals(get(a,"currentScript"))&&ready(a)&&get(a,"textReveal")==null&&Boolean.TRUE.equals(get(a,"parallelPhaseAvailable")),120000);
        if(restored)require(journal(a).substring(journal(a).lastIndexOf(';')+1).startsWith("1,P:CO_01:2278:"),"Cold phase returned initial T instead of P");
    }
    static void source(Instrumentation t,Activity a,int pc)throws Exception {
        await(t,a,()->Integer.valueOf(pc).equals(get(a,"currentPc"))&&"CO_01".equals(get(a,"currentScript"))&&ready(a)&&get(a,"textReveal")==null,120000);
        exact(a,"T","J7");
    }
    static void phaseSave(Instrumentation t,Activity a,SharedPreferences saves,File dir,int slot,boolean queued)throws Exception {
        long id=waitId(a);
        SharedPreferences.OnSharedPreferenceChangeListener listener=(prefs,key)->{
            if(("slot_"+slot+"_journal").equals(key)) {
                try {
                    Bitmap frame=(Bitmap)get(a,"checkpointImage");thumbnail(a,saves,slot);
                    png(frame,new File(dir,"slot-"+slot+"-full.png"));
                    Files.write(new File(dir,"slot-"+slot+".hash").toPath(),Integer.toString(hash(frame)).getBytes(StandardCharsets.UTF_8));
                }catch(Exception e){throw new RuntimeException(e);}
            }
        };
        saves.registerOnSharedPreferenceChangeListener(listener);
        try {
            t.runOnMainSync(()->{invoke(a,"saveCheckpoint",new Class<?>[]{int.class},slot);if(queued)((TextView)get(a,"subtitle")).performClick();});
            await(t,a,()->saves.contains("slot_"+slot+"_journal")&&get(a,"pendingPhaseSave")==null&&new File(dir,"slot-"+slot+".hash").isFile(),15000);
        } finally {saves.unregisterOnSharedPreferenceChangeListener(listener);}
        String encoded=saves.getString("slot_"+slot+"_journal","");
        require(encoded.startsWith("J7;")&&encoded.substring(encoded.lastIndexOf(';')+1).startsWith("1,P:CO_01:2278:"+id+":"),"Save did not end at requested P");
        // Listener freezes PF during the synchronous save commit, before queued input.
        if(!queued) {
            require(journal(a).equals(encoded),"Phase journal/frame publication differed");
            Bitmap frame=(Bitmap)get(a,"checkpointImage");thumbnail(a,saves,slot);
            png(frame,new File(dir,"slot-"+slot+"-full.png"));
            Files.write(new File(dir,"slot-"+slot+".hash").toPath(),Integer.toString(hash(frame)).getBytes(StandardCharsets.UTF_8));
        }
    }
    static long elapsed(String encoded) {
        long elapsed=0;boolean root=false;String[] runs=encoded.split(";");
        for(int i=1;i<runs.length;i++){int comma=runs[i].indexOf(',');int n=Integer.parseInt(runs[i].substring(0,comma));String[] tokens=runs[i].substring(comma+1).split("\\|");
            for(int j=0;j<n;j++)for(String token:tokens){if(token.startsWith("T:CO_01:2278:")){root=true;elapsed=0;}else if(root&&token.equals("tick:16="))elapsed+=16;}}
        return elapsed;
    }
    static void full(Activity a,File dir,int slot) {
        Bitmap before=BitmapFactory.decodeFile(new File(dir,"slot-"+slot+"-full.png").getAbsolutePath()),after=(Bitmap)get(a,"checkpointImage");
        require(before!=null&&before.sameAs(after),"Cold phase RGBA differs");before.recycle();
    }
    static void png(Bitmap b,File f)throws Exception {try(FileOutputStream out=new FileOutputStream(f)){require(b.compress(Bitmap.CompressFormat.PNG,100,out),"PNG failed");}}
    static void record(Instrumentation t,Activity a,String prefix,String label,JSONArray trace)throws Exception {
        Bitmap b=(Bitmap)get(a,"checkpointImage");trace.put(new JSONObject().put("label",label).put("journal",journal(a)).put("frozen_hash",hash(b)).put("elapsed_ms",elapsed(journal(a))).put("pc",get(a,"currentPc")).put("phase_available",get(a,"parallelPhaseAvailable")));
        File root=t.getTargetContext().getExternalFilesDir(null);png(b,new File(root,prefix+"-"+label+"-frozen.png"));Bitmap screen=t.getUiAutomation().takeScreenshot();png(screen,new File(root,prefix+"-"+label+"-screen.png"));screen.recycle();
    }
    static void recordSaved(Instrumentation t,SharedPreferences saves,File dir,String prefix,String label,int slot,JSONArray trace)throws Exception {
        String encoded=saves.getString("slot_"+slot+"_journal","");
        trace.put(new JSONObject().put("label",label).put("journal",encoded).put("jpeg",saves.getString("slot_"+slot+"_thumbnail","")).put("elapsed_ms",elapsed(encoded)).put("frozen_hash",Integer.parseInt(new String(Files.readAllBytes(new File(dir,"slot-"+slot+".hash").toPath()),StandardCharsets.UTF_8))));
        Files.copy(new File(dir,"slot-"+slot+"-full.png").toPath(),new File(t.getTargetContext().getExternalFilesDir(null),prefix+"-"+label+"-frozen.png").toPath(),java.nio.file.StandardCopyOption.REPLACE_EXISTING);
    }
}
