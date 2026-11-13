package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.os.SystemClock;
import android.widget.ImageView;
import java.io.File;
import java.nio.file.Files;
import java.util.HashMap;
import java.util.Map;
import static org.advhd.probe.AnimationCheckpointTestSupport.*;

/** Actual 0x19 after accepted non-text input: J5 marker cut and process-cold continuation. */
final class MarkerJournalScenario {
    static void run(Instrumentation test, Bundle args) {
        SharedPreferences saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0);
        Map<String,?> beforeSaves=new HashMap<>(saves.getAll()),beforeSettings=new HashMap<>(settings.getAll());
        boolean legacyCold="legacy_cold".equals(args.getString("marker_journal_phase"));
        boolean cold=legacyCold||"cold".equals(args.getString("marker_journal_phase")),success=false;
        Activity activity=null;File dir=null;Bundle result=new Bundle();
        try {
            activity=launch(test);final Activity a=activity;
            dir=fixture(test,a,"round107-marker-journal-fixture",cold,args.getString("marker_journal_opening_archive"),args.getString("marker_journal_calls_archive"));
            final File fixture=dir;
            require(!saves.contains("slot_88_pc"),"Marker QA slot88 occupied");
            int target=Integer.parseInt(args.getString("marker_journal_text_pc","2307"));
            if(cold) {
                test.runOnMainSync(()->{invoke(a,"loadCheckpoint",new Class<?>[]{int.class},201);invoke(a,"cancelPoll",new Class<?>[0]);});
            } else {
                start(test,a);
                await(test,a,()->Boolean.TRUE.equals(get(a,"animationWait"))&&Integer.valueOf(1301).equals(get(a,"currentPc"))&&ready(a),120000);
                test.runOnMainSync(()->((ImageView)get(a,"background")).performClick());
                await(test,a,()->Integer.valueOf(2278).equals(get(a,"currentPc"))&&get(a,"waitId")!=null&&ready(a),30000);
                require(CheckpointJournalAssertions.trueFamilyCount(journal(a),"ap")==1,"Expected exactly one accepted non-text input");
                await(test,a,()->get(a,"textReveal")==null,30000);
                test.runOnMainSync(()->{invoke(a,"cancelPoll",new Class<?>[0]);((android.widget.TextView)get(a,"subtitle")).performClick();});
            }
            // Drive one real UI poll at a time, so the marker frame is inspected
            // before O and the next T replace its publication. No synthetic events.
            long deadline=SystemClock.uptimeMillis()+120000;boolean[] marker={false};
            while(!marker[0]&&SystemClock.uptimeMillis()<deadline) {
                test.runOnMainSync(()->{((Runnable)get(a,"poll")).run();invoke(a,"cancelPoll",new Class<?>[0]);marker[0]="CO_01:2279:1".equals(get(a,"checkpointMarkerIdentity"));});
                require(Boolean.TRUE.equals(get(a,"running")),"Marker replay failed: "+text(a,"status"));
                if(!marker[0])Thread.sleep(5);
            }
            require(marker[0],"Marker publication not reached");
            CheckpointJournalAssertions.boundary(journal(a),"J5","A:CO_01:2279:1:true");
            require(CheckpointJournalAssertions.trueFamilyCount(journal(a),"ap")==1,"Marker replay repeated non-text input");
            require(saves.getInt("slot_201_pc",-1)==2279&&saves.getInt("slot_201_marker",0)==1,"Marker automatic slot missing");
            require(saves.getString("slot_201_journal","").equals(journal(a)),"Marker saved an earlier text journal");
            require(get(a,"checkpointImage")!=null,"Marker frozen image absent");
            if(legacyCold)thumbnail(a,saves,201); // Old XML retains JPEG and exact J5, but no independent full-frame hash.
            else if(cold)checkRestored(a,saves,fixture,201);
            else {
                Files.write(new File(fixture,"slot-201.hash").toPath(),Integer.toString(hash((Bitmap)get(a,"checkpointImage"))).getBytes(java.nio.charset.StandardCharsets.UTF_8));
                thumbnail(a,saves,201);
            }
            Map<String,?> markerSaves=new HashMap<>(saves.getAll());
            test.runOnMainSync(()->invoke(a,"saveCheckpoint",new Class<?>[]{int.class},88));
            require(saves.getAll().equals(markerSaves),"Manual marker0 save accepted the A publication");
            test.runOnMainSync(()->invoke(a,"schedulePoll",new Class<?>[0]));
            await(test,a,()->Integer.valueOf(target).equals(get(a,"currentPc"))&&get(a,"waitId")!=null&&get(a,"restorePc")==null&&!Boolean.TRUE.equals(get(a,"restoringJournal")),30000);
            Object wait=get(a,"waitId");Thread.sleep(500);
            require(wait.equals(get(a,"waitId")),"Marker recovery consumed the following text");
            require(saves.getAll().equals(markerSaves),"Marker continuation wrote another automatic save");
            if(cold)require(saves.getAll().equals(beforeSaves),"Cold marker restore changed saves");
            test.runOnMainSync(()->invoke(a,"saveCheckpoint",new Class<?>[]{int.class},88));
            require(saves.getInt("slot_88_pc",-1)==target&&saves.getInt("slot_88_marker",-1)==0,"Following T manual save unavailable");
            CheckpointJournalAssertions.boundary(saves.getString("slot_88_journal",""),"J5",identity(a,"T"));
            // The temporary manual slot must not alter the preserved auto-save set.
            SharedPreferences.Editor removeManual=saves.edit();
            for(String key:saves.getAll().keySet())if(key.startsWith("slot_88_"))removeManual.remove(key);
            require(removeManual.commit(),"Failed to remove temporary manual QA save");
            require(saves.getAll().equals(markerSaves),"Manual T save changed another slot");
            clickText(test,a);
            await(test,a,()->Integer.valueOf(3301).equals(get(a,"currentPc"))&&get(a,"waitId")!=null,30000);
            Object next=get(a,"waitId");Thread.sleep(250);require(next.equals(get(a,"waitId")),"One click consumed more than one text page");
            require(saves.getAll().equals(markerSaves),"One text click rewrote automatic saves");
            result.putString("stream","MARKER_JOURNAL "+(legacyCold?"legacy_cold":cold?"cold":"prepare")+" accepted non-text input, J5 A:CO_01:2279:1:true "+(legacyCold?"legacy JPEG (full-frame comparison unavailable)":"full frozen frame/JPEG")+" and exact journal passed; continued T"+target+" then single click T3301; no duplicated save.\n");success=true;
        } catch(Throwable error) {result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(error));result.putString("error",error.toString());}
        finally {
            if(activity!=null)finish(test,activity);
            AutoSaveMarkerScenario.restore(settings,beforeSettings);
            if(cold||!success)AutoSaveMarkerScenario.restore(saves,beforeSaves);
            if(cold||!success)try{remove(dir);}catch(java.io.IOException error){result.putString("error",error.toString());}
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
}
