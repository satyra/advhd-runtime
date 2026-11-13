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
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

/** Two independently visible animation layers, one physical picture gesture. */
final class MultiAnimationScenario {
    static void run(Instrumentation test,Bundle args) {
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0),saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        String phase=args.getString("multi_phase"),kind=args.getString("multi_kind");boolean cold=phase.equals("cold"),natural=phase.equals("natural"),sameLayer=Boolean.parseBoolean(args.getString("multi_same_layer","false")),success=false;
        Activity activity=null;File dir=null;Bundle result=new Bundle();
        try {
            require(args.containsKey("multi_expected_final_hash"),"Multi-layer final pixel oracle has not been finalized");
            activity=launch(test);final Activity current=activity;
            dir=fixture(test,current,"round98-"+kind+"-fixture",cold,args.getString("multi_opening_archive"),args.getString("multi_calls_archive"));
            if(cold)load(test,current,90);else {require(!saves.contains("slot_90_pc")&&!saves.contains("slot_89_pc"),"Multi checkpoint slots occupied");start(test,current);}
            await(test,current,()->Boolean.TRUE.equals(get(current,"animationWait"))&&Integer.valueOf(1319).equals(get(current,"currentPc"))&&ready(current),120000);
            exact(current,"B","J3");require(text(current,"subtitle").isEmpty(),"Pure multi-animation wait displayed text");
            long activeId=waitId(current);int frozen=hash((Bitmap)get(current,"checkpointImage"));
            if(cold)checkRestored(current,saves,dir,90);else if(!natural)save(test,current,saves,dir,90,"B","J3");
            int[][] regions={roi(args.getString("multi_roi_a")),roi(args.getString("multi_roi_b"))};
            await(test,current,()->roiVisible(live(current),regions[0])&&roiVisible(live(current),regions[1]),120000);
            Set<Integer> a=new HashSet<>(),b=new HashSet<>();long probeEnd=SystemClock.uptimeMillis()+Long.parseLong(args.getString("multi_probe_ms"));
            do {test.runOnMainSync(()->{Bitmap frame=live(current);a.add(roiHash(frame,regions[0]));b.add(roiHash(frame,regions[1]));});Thread.sleep(100);}while(SystemClock.uptimeMillis()<probeEnd);
            require(a.size()>1&&(sameLayer?b.size()==1:b.size()>1),"Layer region motion differs (sameLayer="+sameLayer+"): "+a.size()+"/"+b.size());
            require(waitId(current)==activeId&&hash((Bitmap)get(current,"checkpointImage"))==frozen,"Live multi-animation changed the published B checkpoint");
            long began=SystemClock.uptimeMillis();
            if(!natural)test.runOnMainSync(()->((ImageView)get(current,"background")).performClick());
            int afterPc=Integer.parseInt(args.getString("multi_after_pc"));String afterScript=args.getString("multi_after_script");
            boolean[] retired={false};
            await(test,current,()->{
                if(!natural&&Boolean.TRUE.equals(get(current,"animationWait"))) {
                    require(!retired[0]&&get(current,"waitId")!=null&&waitId(current)==activeId,"One gesture unexpectedly rearmed another animation input");return false;
                }
                if(!natural)retired[0]=true;
                return Integer.valueOf(afterPc).equals(get(current,"currentPc"))&&afterScript.equals(get(current,"currentScript"))&&get(current,"waitId")!=null&&(natural||ready(current));
            },120000);
            long elapsed=SystemClock.uptimeMillis()-began;
            long min=Long.parseLong(args.getString(natural?"multi_natural_min_ms":"multi_input_min_ms")),max=Long.parseLong(args.getString(natural?"multi_natural_max_ms":"multi_input_max_ms"));
            require(elapsed>=min&&elapsed<=max,"Multi completion timing differs: "+elapsed+" expected "+min+".."+max);
            int finalHash=hash(natural?live(current):(Bitmap)get(current,"checkpointImage"));
            require(finalHash==Integer.parseInt(args.getString("multi_expected_final_hash")),"Multi final full image differs from its finalized oracle: "+finalHash);
            long afterId=waitId(current);Thread.sleep(250);require(waitId(current)==afterId&&!Boolean.TRUE.equals(get(current,"animationWait"))&&Integer.valueOf(afterPc).equals(get(current,"currentPc")),"Multi completion consumed or replaced the following text wait");
            if(!natural) {
                exact(current,"T","J3");
                require(CheckpointJournalAssertions.decisionCount(journal(current),"ap:"+activeId,"true")==1&&CheckpointJournalAssertions.trueFamilyCount(journal(current),"ap")==1,"One picture gesture did not persist exactly one accepted animation input");
                if(cold) {
                    load(test,current,89);await(test,current,()->Integer.valueOf(afterPc).equals(get(current,"currentPc"))&&ready(current),120000);exact(current,"T","J3");checkRestored(current,saves,dir,89);
                    require(saves.getAll().equals(oldSaves),"Multi cold replay changed persistent saves");
                } else save(test,current,saves,dir,89,"T","J3");
            }
            clickText(test,current);int nextPc=Integer.parseInt(args.getString("multi_next_pc"));
            await(test,current,()->Integer.valueOf(nextPc).equals(get(current,"currentPc"))&&get(current,"waitId")!=null,120000);
            result.putString("stream","MULTI_ANIMATION "+kind+" "+phase+" oneGesture="+!natural+" layerSamples="+a.size()+"/"+b.size()+" elapsedMs="+elapsed+" finalHash="+finalHash+(natural?"; final pixels/timing and next text passed.\n":"; exact J3 boundary, frozen image/JPEG and next text passed.\n"));success=true;
        }catch(Throwable e){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));result.putString("error",e.toString());}
        finally {
            if(activity!=null)finish(test,activity);AutoSaveMarkerScenario.restore(settings,oldSettings);
            if(!phase.equals("prepare")||!success){AutoSaveMarkerScenario.restore(saves,oldSaves);try{remove(dir);}catch(java.io.IOException e){throw new RuntimeException(e);}}
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
}
