package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.os.SystemClock;
import android.widget.ImageView;
import java.io.File;
import java.util.HashMap;
import java.util.Map;

/** Opaque positive Long timer token, without extending the mixed-save matrix. */
final class TimerOnlyInputScenario {
    static void run(Instrumentation test,Bundle args) {
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0),saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());Activity activity=null;File dir=null;Bundle result=new Bundle();
        try {
            activity=launch(test);final Activity current=activity;
            dir=fixture(test,current,"round98-timer-only-fixture",false,args.getString("timer_only_opening_archive"),args.getString("timer_only_calls_archive"));start(test,current);
            int activePc=Integer.parseInt(args.getString("timer_only_active_pc"));
            await(test,current,()->Boolean.TRUE.equals(get(current,"animationWait"))&&Integer.valueOf(activePc).equals(get(current,"currentPc"))&&ready(current),120000);
            exact(current,"B","J3");long id=waitId(current);require(id>0&&(id&(1L<<62))!=0,"Timer input token lost its positive Long high tag: "+id);
            long began=SystemClock.uptimeMillis();test.runOnMainSync(()->((ImageView)get(current,"background")).performClick());
            await(test,current,()->Integer.valueOf(2278).equals(get(current,"currentPc"))&&"CO_01".equals(get(current,"currentScript"))&&ready(current),120000);
            long elapsed=SystemClock.uptimeMillis()-began;require(elapsed<=Long.parseLong(args.getString("timer_only_max_ms")),"Timer-only gesture did not dispatch promptly: "+elapsed);
            exact(current,"T","J3");require(CheckpointJournalAssertions.decisionCount(journal(current),"ap:"+id,"true")==1&&CheckpointJournalAssertions.trueFamilyCount(journal(current),"ap")==1,"Timer-only picture input did not persist one exact tagged decision");
            long textId=waitId(current);Thread.sleep(250);require(waitId(current)==textId,"Timer-only input consumed the following text");
            result.putString("stream","TIMER_ONLY_INPUT token="+id+" elapsedMs="+elapsed+"; one picture gesture dispatched original T2278 and retained its J3 wait.\n");
        }catch(Throwable e){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));result.putString("error",e.toString());}
        finally {if(activity!=null)finish(test,activity);AutoSaveMarkerScenario.restore(settings,oldSettings);AutoSaveMarkerScenario.restore(saves,oldSaves);try{remove(dir);}catch(java.io.IOException e){throw new RuntimeException(e);}}
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
}
