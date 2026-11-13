package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;
import static org.advhd.probe.MixedAnimationTimerScenario.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.os.SystemClock;
import java.io.File;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Properties;
import java.util.Set;

/** PNA input consumes one gesture while its playback and callback text survive. */
final class PnaInputScenario {
    private static final int TEXT_PC=51, AFTER_PC=2278, NEXT_PC=2323;
    private static final String CALLBACK="CALLBACK_MIX";
    private static String journalVersion;
    private static final int[] LEFT={0,0,640,720};
    private static final int[] RIGHT={640,0,640,720};
    static void run(Instrumentation test,Bundle args) {
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        String phase=args.getString("pna_input_phase");
        journalVersion=args.getString("pna_input_journal_version","J5");
        int repeats=Integer.parseInt(args.getString("pna_input_repeats"));
        boolean cold=phase.equals("cold"),success=false;
        Activity activity=null;File dir=null;Bundle result=new Bundle();
        try {
            require(phase.equals("prepare")||cold,"pna_input_phase must be prepare or cold");
            require(repeats==0||repeats==1,"PNA input fixture repeats must be 0 or 1");
            activity=launch(test);final Activity current=activity;
            dir=fixture(test,current,"round99-pna-input-"+repeats+"-fixture",cold,
                args.getString("pna_input_opening_archive"),args.getString("pna_input_calls_archive"));
            long started=SystemClock.uptimeMillis();
            if(cold)load(test,current,90);
            else {
                require(!saves.contains("slot_90_pc")&&!saves.contains("slot_89_pc")&&!saves.contains("slot_88_pc"),"PNA input checkpoint slots occupied");
                start(test,current);
            }
            boundary(test,current,"T",TEXT_PC,CALLBACK);
            Properties published;
            if(cold) {checkRestored(current,saves,dir,90);published=readContent(dir);assertContent(current,published);}
            else {published=content(current);writeContent(dir,published);save(test,current,saves,dir,90,"T",journalVersion);}
            Thread.sleep(400);
            long originalWait=waitId(current);
            VoiceProbe first=playAndClick(test,current);
            await(test,current,()->at(current,TEXT_PC,CALLBACK)&&waitId(current)!=originalWait,120000);
            exact(current,"W:false",journalVersion);
            assertContent(current,published);checkRetainedVoice(test,current,first);
            require(textDecisionCount(journal(current))==1,"First PNA gesture must persist one text decision");
            require(!Boolean.TRUE.equals(get(current,"animationWait")),"Retained PNA text rearmed picture input");
            if(!cold)save(test,current,saves,dir,88,"W:false",journalVersion);
            // Spend eight seconds at the retained boundary without another gesture.
            // PNA may finish naturally while the callback text must remain retained.
            observeRetained(test,current,published,SystemClock.uptimeMillis()+8000);
            VoiceProbe second=playAndClick(test,current);
            require(second.clickedAt-started>8000,"Second PNA input was not beyond eight seconds");
            after(test,current,repeats,second.clickedAt);
            int expected=repeats==0?1115733386:-1543400927;
            require(hash((Bitmap)get(current,"checkpointImage"))==expected,"PNA final frozen hash differs repeats="+repeats);
            decisions(current);
            if(cold) {
                checkSaved(current,saves,dir,89);
                load(test,current,88);boundary(test,current,"W:false",TEXT_PC,CALLBACK);
                checkRestored(current,saves,dir,88);assertContent(current,published);
                require(textDecisionCount(journal(current))==1,"Cold W lost the first accepted text decision");
                observeRetained(test,current,published,SystemClock.uptimeMillis()+8000);
                VoiceProbe resumed=playAndClick(test,current);
                after(test,current,repeats,resumed.clickedAt);decisions(current);checkSaved(current,saves,dir,89);
                load(test,current,89);boundary(test,current,"T",AFTER_PC,"CO_01");
                checkRestored(current,saves,dir,89);
                decisions(current);
                require(saves.getAll().equals(oldSaves),"PNA T/W/after cold replay changed persistent save records");
            } else save(test,current,saves,dir,89,"T",journalVersion);
            long following=waitId(current);Thread.sleep(250);
            require(waitId(current)==following,"PNA completion consumed the following original text");
            clickText(test,current);
            await(test,current,()->Integer.valueOf(NEXT_PC).equals(get(current,"currentPc"))&&"CO_01".equals(get(current,"currentScript"))&&get(current,"waitId")!=null,120000);
            long next=waitId(current);Thread.sleep(250);
            require(waitId(current)==next&&Integer.valueOf(NEXT_PC).equals(get(current,"currentPc")),"One next-text gesture advanced more than one page");
            result.putString("stream","PNA_INPUT repeats="+repeats+" phase="+phase+" finalHash="+expected+"; retained original text/voice held eight seconds with left PNA image changes during the hold, exact "+journalVersion+" T90/W88/after89 frozen full/JPEG cold replay, two decisions and next PC2323 passed.\n");
            success=true;
        }catch(Throwable error){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(error));result.putString("error",error.toString());}
        finally {
            if(activity!=null)finish(test,activity);
            AutoSaveMarkerScenario.restore(settings,oldSettings);
            if(!phase.equals("prepare")||!success) {
                AutoSaveMarkerScenario.restore(saves,oldSaves);
                try{remove(dir);}catch(java.io.IOException error){throw new RuntimeException(error);}
            }
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static boolean at(Activity a,int pc,String script) {
        return Integer.valueOf(pc).equals(get(a,"currentPc"))&&script.equals(get(a,"currentScript"))&&ready(a);
    }
    private static void boundary(Instrumentation t,Activity a,String kind,int pc,String script)throws Exception {
        await(t,a,()->at(a,pc,script),120000);exact(a,kind,journalVersion);
    }
    private static void observeRetained(Instrumentation t,Activity a,Properties published,long notBefore)throws Exception {
        long id=waitId(a),deadline=SystemClock.uptimeMillis()+10000;
        int frozen=hash((Bitmap)get(a,"checkpointImage"));
        Set<Integer> frames=new HashSet<>(),lateRightFrames=new HashSet<>();
        do {
            t.runOnMainSync(()->{
                require(at(a,TEXT_PC,CALLBACK)&&waitId(a)==id,"Retained PNA wait changed before the second gesture");
                require(!Boolean.TRUE.equals(get(a,"animationWait")),"PNA wait rearmed B picture input");
                require(hash((Bitmap)get(a,"checkpointImage"))==frozen,"Live PNA overwrote the frozen W image");
                frames.add(roiHash(live(a),LEFT));assertContent(a,published);
                if(SystemClock.uptimeMillis()>=notBefore-750)lateRightFrames.add(roiHash(live(a),RIGHT));
            });
            if(SystemClock.uptimeMillis()>=notBefore&&frames.size()>=2) {
                require(lateRightFrames.size()>=2,"Right positional animation stopped before the second input");
                break;
            }
            require(SystemClock.uptimeMillis()<deadline,"Retained left PNA did not show two original frames before input");
            Thread.sleep(125);
        }while(true);
        android.util.Log.i("AdvHDQA","pna retained leftDistinct="+frames.size()+" lateRightDistinct="+lateRightFrames.size()+" wallMs="+SystemClock.uptimeMillis()+" frozenHash="+frozen);
    }
    private static void after(Instrumentation t,Activity a,int repeats,long began)throws Exception {
        boundary(t,a,"T",AFTER_PC,"CO_01");
        long elapsed=SystemClock.uptimeMillis()-began,min=repeats==1?11500:0,max=repeats==1?30000:5000;
        require(elapsed>=min&&elapsed<=max,"PNA natural remainder differs repeats="+repeats+" elapsedMs="+elapsed+" expected "+min+".."+max);
        android.util.Log.i("AdvHDQA","pna completion repeats="+repeats+" elapsedMs="+elapsed);
    }
    private static void decisions(Activity a) {
        require(textDecisionCount(journal(a))==2,"PNA completion must persist exactly two real text gestures");
        require(CheckpointJournalAssertions.trueFamilyCount(journal(a),"ap")==0,"PNA callback used picture input instead of text gestures");
    }
}
