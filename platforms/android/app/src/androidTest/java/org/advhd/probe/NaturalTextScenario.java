package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.os.SystemClock;
import java.io.File;
import java.util.HashMap;
import java.util.Map;

/** Ordinary PC replay must wait before auto-consuming text with active mode3 layers. */
final class NaturalTextScenario {
    static void run(Instrumentation test,Bundle args) {
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0),saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());boolean cold=args.getString("natural_text_phase").equals("cold"),success=false;
        Activity activity=null;File dir=null;Bundle result=new Bundle();
        try {
            activity=launch(test);final Activity current=activity;
            dir=fixture(test,current,"round98-natural-text-fixture",cold,args.getString("natural_text_opening_archive"),args.getString("natural_text_calls_archive"));
            if(cold)load(test,current,89);
            else {
                require(!saves.contains("slot_89_pc"),"Natural text slot89 occupied");start(test,current);
                await(test,current,()->Integer.valueOf(1339).equals(get(current,"currentPc"))&&get(current,"waitId")!=null,120000);
                long id=waitId(current),began=SystemClock.uptimeMillis(),minimum=Long.parseLong(args.getString("natural_text_hold_ms"));
                while(SystemClock.uptimeMillis()-began<minimum){require(Integer.valueOf(1339).equals(get(current,"currentPc"))&&waitId(current)==id,"Natural layers consumed the inline text without input");Thread.sleep(100);}
                await(test,current,()->hash(live(current))==1115733386,120000);Thread.sleep(300);
                require(hash(live(current))==1115733386&&waitId(current)==id,"Natural final pixels or inline text were unstable");
                android.util.Log.i("AdvHDQA","natural inline text heldMs="+(SystemClock.uptimeMillis()-began)+" finalHash=1115733386");clickText(test,current);
            }
            await(test,current,()->Integer.valueOf(2278).equals(get(current,"currentPc"))&&get(current,"waitId")!=null&&get(current,"restorePc")==null,120000);
            require(hash(live(current))==1115733386,"Ordinary PC replay interrupted layers instead of reaching their natural final pixels");
            if(!cold)test.runOnMainSync(()->invoke(current,"saveCheckpoint",new Class<?>[]{int.class},89));
            require(saves.getInt("slot_89_pc",-1)==2278&&saves.getString("slot_89_journal","missing").isEmpty(),"Natural text checkpoint incorrectly required input replay");
            Thread.sleep(300);
            require(!Boolean.TRUE.equals(get(current,"sessionRequiresJournal"))&&!Boolean.TRUE.equals(get(current,"callbackCheckpointBlocked"))&&!Boolean.TRUE.equals(get(current,"callbackRequiresJournal"))&&!Boolean.TRUE.equals(get(current,"animationWait")),"Natural ordinary PC session acquired an input replay requirement");
            if(!journal(current).isEmpty())require(CheckpointJournalAssertions.trueFamilyCount(journal(current),"ap")==0,"Natural ordinary PC session recorded an animation gesture");
            android.util.Log.i("AdvHDQA","natural ordinary PC policy sessionRequiresJournal=false checkpointBlocked=false");
            if(cold)require(saves.getAll().equals(oldSaves),"Natural ordinary PC cold replay changed saves");
            result.putString("stream","NATURAL_TEXT "+(cold?"cold":"prepare")+" inline1339 waited for both natural layers before originalT2278; finalHash=1115733386 and ordinary slot89 journal stayed empty.\n");success=true;
        }catch(Throwable e){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));result.putString("error",e.toString());}
        finally {if(activity!=null)finish(test,activity);AutoSaveMarkerScenario.restore(settings,oldSettings);if(cold||!success){AutoSaveMarkerScenario.restore(saves,oldSaves);try{remove(dir);}catch(java.io.IOException e){throw new RuntimeException(e);}}}
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
}
