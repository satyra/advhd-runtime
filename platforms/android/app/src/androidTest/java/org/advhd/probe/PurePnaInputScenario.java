package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.os.SystemClock;
import android.widget.ImageView;
import java.io.File;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

/** Pure PNA wait: natural completion or one early picture gesture, without callbacks. */
final class PurePnaInputScenario {
    static void run(Instrumentation test,Bundle args) {
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0),saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        Activity activity=null;File dir=null;Bundle result=new Bundle();
        try {
            String phase=args.getString("pure_pna_phase");boolean early=phase.equals("early");
            require(early||phase.equals("natural"),"pure_pna_phase must be natural or early");
            activity=launch(test);final Activity current=activity;
            dir=fixture(test,current,"round99-pure-pna-"+phase+"-fixture",false,args.getString("pure_pna_opening_archive"),args.getString("pure_pna_calls_archive"));
            start(test,current);
            await(test,current,()->Integer.valueOf(1296).equals(get(current,"currentPc"))&&Boolean.TRUE.equals(get(current,"animationWait"))&&ready(current),120000);
            require(!Boolean.TRUE.equals(get(current,"animationWaitLegacy")),"Pure PNA wait classified legacy");exact(current,"B","J5");
            long began=SystemClock.uptimeMillis();int initial=hash((Bitmap)get(current,"checkpointImage"));
            if(early) {
                Thread.sleep(1000);
                require(hash((Bitmap)get(current,"checkpointImage"))==initial,"Pure PNA live playback mutated frozen B image");
                test.runOnMainSync(()->((ImageView)get(current,"background")).performClick());
            }
            await(test,current,()->Integer.valueOf(2278).equals(get(current,"currentPc"))&&"CO_01".equals(get(current,"currentScript"))
                &&get(current,"waitId")!=null&&!Boolean.TRUE.equals(get(current,"restoringJournal"))
                &&!Boolean.TRUE.equals(get(current,"callbackCheckpointBlocked"))&&!journal(current).isEmpty(),120000);
            exact(current,"T","J5");long elapsed=SystemClock.uptimeMillis()-began;
            require(early?elapsed<5000:elapsed>=9000&&elapsed<20000,"Pure PNA completion timing differs: "+phase+" elapsedMs="+elapsed);
            require(Boolean.valueOf(early).equals(get(current,"sessionRequiresJournal")),"Pure PNA following text has the wrong save policy");
            long textWait=waitId(current);
            int frozen=hash(early?(Bitmap)get(current,"checkpointImage"):live(current));
            Set<Integer> moving=new HashSet<>();
            for(int i=0;i<(early?9:2);i++) {
                test.runOnMainSync(()->{
                    require(!Boolean.TRUE.equals(get(current,"animationWait"))&&waitId(current)==textWait&&Integer.valueOf(2278).equals(get(current,"currentPc")),"Pure PNA rearmed B or consumed the following text");
                    require(Boolean.valueOf(early).equals(get(current,"sessionRequiresJournal")),"Pure PNA save policy changed during the following text");
                    if(early)require(hash((Bitmap)get(current,"checkpointImage"))==frozen,"Pure PNA changed frozen following text image");
                    else {
                        require(get(current,"checkpointImage")==null,"Natural PNA unexpectedly requires a frozen journal image");
                        require(hash(live(current))==frozen,"Natural PNA final live image changed after completion");
                    }
                    moving.add(roiHash(live(current),new int[]{0,0,640,720}));
                });
                Thread.sleep(500);
            }
            if(early)require(moving.size()>=2,"Early PNA input stopped background playback");
            clickText(test,current);
            await(test,current,()->Integer.valueOf(2323).equals(get(current,"currentPc"))&&"CO_01".equals(get(current,"currentScript"))&&get(current,"waitId")!=null,120000);
            long next=waitId(current);Thread.sleep(250);require(waitId(current)==next,"Pure PNA next-text click advanced twice");
            result.putString("stream","PURE_PNA_INPUT "+phase+" elapsedMs="+elapsed+" leftDistinct="+moving.size()+"; J5 B1296/T2278, no B rearm, "+(early?"frozen journal image":"ordinary-save policy and stable live image")+" and next text PC2323 passed.\n");
        }catch(Throwable error){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(error));result.putString("error",error.toString());}
        finally {
            if(activity!=null)finish(test,activity);AutoSaveMarkerScenario.restore(settings,oldSettings);AutoSaveMarkerScenario.restore(saves,oldSaves);
            try{remove(dir);}catch(java.io.IOException error){throw new RuntimeException(error);}
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
}
