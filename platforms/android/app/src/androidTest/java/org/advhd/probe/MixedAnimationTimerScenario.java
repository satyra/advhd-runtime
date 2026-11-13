package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.media.MediaPlayer;
import android.os.Bundle;
import android.os.SystemClock;
import android.widget.TextView;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.lang.reflect.Field;
import java.util.Arrays;
import java.util.HashMap;
import java.util.Map;
import java.util.Objects;
import java.util.Properties;

/** Timer1 consumes the gesture while retaining callback text; timer0 does not. */
final class MixedAnimationTimerScenario {
    private static final String CALLBACK="CALLBACK_MIX";
    private static final int TEXT_PC=51,AFTER_PC=2278;
    private static final class VoiceProbe {Object binding;String identity;long clickedAt;int remainingMs;}
    static void run(Instrumentation test,Bundle args) {
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0),saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        String phase=args.getString("mixed_phase"),kind=args.getString("mixed_kind");boolean cold=phase.equals("cold"),success=false;
        int timerMode=Integer.parseInt(args.getString("mixed_timer_mode"));Activity activity=null;File dir=null;Bundle result=new Bundle();
        try {
            activity=launch(test);final Activity current=activity;
            dir=fixture(test,current,"round98-"+kind+"-fixture",cold,args.getString("mixed_opening_archive"),args.getString("mixed_calls_archive"));
            if(cold)load(test,current,90);
            else {require(!saves.contains("slot_90_pc")&&!saves.contains("slot_89_pc")&&!saves.contains("slot_88_pc"),"Mixed checkpoint slots occupied");start(test,current);}
            textBoundary(test,current);Properties content;
            if(cold){checkRestored(current,saves,dir,90);content=readContent(dir);assertContent(current,content);}
            else {content=content(current);writeContent(dir,content);save(test,current,saves,dir,90,"T","J3");}
            Thread.sleep(Long.parseLong(args.getString("mixed_before_click_ms")));
            long originalId=waitId(current);VoiceProbe first=playAndClick(test,current);
            if(timerMode==1) {
                retainedBoundary(test,current,originalId);assertContent(current,content);checkRetainedVoice(test,current,first);
                require(textDecisionCount(journal(current))==1,"Timer1 retained boundary must persist exactly one text gesture");
                if(!cold)save(test,current,saves,dir,88,"W:false","J3");
                int frozen=hash((android.graphics.Bitmap)get(current,"checkpointImage"));Thread.sleep(Long.parseLong(args.getString("mixed_between_click_ms")));
                require(hash((android.graphics.Bitmap)get(current,"checkpointImage"))==frozen,"Live B animation mutated the frozen retained W image");
                VoiceProbe second=playAndClick(test,current);afterBoundary(test,current,args,second.clickedAt);
            } else afterBoundary(test,current,args,first.clickedAt);
            int finalHash=hash((android.graphics.Bitmap)get(current,"checkpointImage"));
            require(textDecisionCount(journal(current))==(timerMode==1?2:1),"Mixed after boundary persisted the wrong number of text gestures");
            require(CheckpointJournalAssertions.trueFamilyCount(journal(current),"ap")==0,"Text mixed fixture used the pure-picture input family");
            if(cold) {
                checkSaved(current,saves,dir,89);
                if(timerMode==1) {
                    load(test,current,88);await(test,current,()->Integer.valueOf(TEXT_PC).equals(get(current,"currentPc"))&&CALLBACK.equals(get(current,"currentScript"))&&ready(current),120000);
                    exact(current,"W:false","J3");checkRestored(current,saves,dir,88);assertContent(current,content);
                    VoiceProbe fromW=playAndClick(test,current);afterBoundary(test,current,args,fromW.clickedAt);checkSaved(current,saves,dir,89);
                    require(textDecisionCount(journal(current))==2,"Cold W swallowed an extra gesture or replayed its timer input again");
                }
                load(test,current,89);await(test,current,()->Integer.valueOf(AFTER_PC).equals(get(current,"currentPc"))&&"CO_01".equals(get(current,"currentScript"))&&ready(current),120000);
                exact(current,"T","J3");checkRestored(current,saves,dir,89);require(saves.getAll().equals(oldSaves),"Mixed T/W/after cold replay changed persistent saves");
            } else save(test,current,saves,dir,89,"T","J3");
            long afterId=waitId(current);Thread.sleep(250);require(waitId(current)==afterId,"Mixed completion consumed the following source text");
            clickText(test,current);int nextPc=Integer.parseInt(args.getString("mixed_next_pc"));await(test,current,()->Integer.valueOf(nextPc).equals(get(current,"currentPc"))&&get(current,"waitId")!=null,120000);
            result.putString("stream","MIXED_ANIMATION_TIMER "+kind+" "+phase+" timerMode="+timerMode+" voiceAsset="+content.getProperty("voice")+" finalHash="+finalHash+"; exact J3 "+(timerMode==1?"T/W:false/after":"T/after")+" boundaries, real voice replay and click counts passed.\n");success=true;
        }catch(Throwable e){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));result.putString("error",e.toString());}
        finally {
            if(activity!=null)finish(test,activity);AutoSaveMarkerScenario.restore(settings,oldSettings);
            if(!phase.equals("prepare")||!success){AutoSaveMarkerScenario.restore(saves,oldSaves);try{remove(dir);}catch(java.io.IOException e){throw new RuntimeException(e);}}
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static void textBoundary(Instrumentation t,Activity a)throws Exception {await(t,a,()->Integer.valueOf(TEXT_PC).equals(get(a,"currentPc"))&&CALLBACK.equals(get(a,"currentScript"))&&ready(a),120000);exact(a,"T","J3");}
    private static void retainedBoundary(Instrumentation t,Activity a,long oldId)throws Exception {
        await(t,a,()->Integer.valueOf(TEXT_PC).equals(get(a,"currentPc"))&&CALLBACK.equals(get(a,"currentScript"))&&ready(a)&&waitId(a)!=oldId,120000);
        exact(a,"W:false","J3");require(!Boolean.TRUE.equals(get(a,"animationWait")),"Retained text was exposed as a pure animation input");
    }
    private static void afterBoundary(Instrumentation t,Activity a,Bundle args,long began)throws Exception {
        await(t,a,()->Integer.valueOf(AFTER_PC).equals(get(a,"currentPc"))&&"CO_01".equals(get(a,"currentScript"))&&ready(a),120000);exact(a,"T","J3");
        long elapsed=SystemClock.uptimeMillis()-began,min=Long.parseLong(args.getString("mixed_after_min_ms")),max=Long.parseLong(args.getString("mixed_after_max_ms"));
        android.util.Log.i("AdvHDQA","mixed completion elapsedMs="+elapsed+" expected="+min+".."+max);
        require(elapsed>=min&&elapsed<=max,"Mixed natural remainder timing differs: "+elapsed+" expected "+min+".."+max);
    }
    private static int textDecisionCount(String j){return CheckpointJournalAssertions.trueFamilyCount(j,"a")+CheckpointJournalAssertions.trueFamilyCount(j,"p");}
    private static String voiceIdentity(Object value){if(value==null)return null;String[] fields=((String)value).split("\t");require(fields.length>=5,"Original voice event is incomplete");return String.join("\t",Arrays.copyOf(fields,5));}
    private static Properties content(Activity a){Properties p=new Properties();p.setProperty("text",text(a,"subtitle"));p.setProperty("speaker",text(a,"speaker"));String v=voiceIdentity(get(a,"lastVoiceEvent"));require(v!=null&&v.startsWith("A\tcharHIN\tVoice.arc\t202373217\t"),"Fixture has no nonempty original charHIN voice identity");p.setProperty("voice",v);return p;}
    private static void assertContent(Activity a,Properties p){require(text(a,"subtitle").equals(p.getProperty("text"))&&text(a,"speaker").equals(p.getProperty("speaker")),"Retained/restored callback text or speaker changed");require(Objects.equals(voiceIdentity(get(a,"lastVoiceEvent")),p.getProperty("voice")),"Retained/restored original voice identity changed");}
    private static void writeContent(File dir,Properties p)throws Exception {try(FileOutputStream out=new FileOutputStream(new File(dir,"retained-content.properties"))){p.store(out,"Original published callback content");}}
    private static Properties readContent(File dir)throws Exception {Properties p=new Properties();try(FileInputStream in=new FileInputStream(new File(dir,"retained-content.properties"))){p.load(in);}return p;}
    private static Object audioField(Object voice,String name){try{Field f=voice.getClass().getDeclaredField(name);f.setAccessible(true);return f.get(voice);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}}
    private static Object liveVoice(Activity a){return ((Map<?,?>)get(a,"audioSlots")).get("charHIN");}
    private static VoiceProbe playAndClick(Instrumentation t,Activity a)throws Exception {
        await(t,a,()->get(a,"textReveal")==null,30000);require(voiceIdentity(get(a,"lastVoiceEvent"))!=null,"No original voice is available for replay");
        t.runOnMainSync(()->invoke(a,"messageAction",new Class<?>[]{int.class},4));
        await(t,a,()->{Object v=liveVoice(a);return v!=null&&Boolean.TRUE.equals(audioField(v,"ready"))&&((MediaPlayer)audioField(v,"player")).isPlaying();},10000);
        VoiceProbe sample=new VoiceProbe();
        t.runOnMainSync(()->{sample.binding=liveVoice(a);MediaPlayer player=(MediaPlayer)audioField(sample.binding,"player");require(player.isPlaying(),"Original voice ended before the gesture");sample.remainingMs=player.getDuration()-player.getCurrentPosition();require(sample.remainingMs>0,"Original voice has no measurable remaining playback");sample.identity=voiceIdentity(get(a,"lastVoiceEvent"));sample.clickedAt=SystemClock.uptimeMillis();((TextView)get(a,"subtitle")).performClick();});
        return sample;
    }
    private static void checkRetainedVoice(Instrumentation t,Activity a,VoiceProbe sample) {
        t.runOnMainSync(()->{long elapsed=SystemClock.uptimeMillis()-sample.clickedAt;Object now=liveVoice(a);boolean playing=now==sample.binding&&((MediaPlayer)audioField(now,"player")).isPlaying();
            require(Objects.equals(voiceIdentity(get(a,"lastVoiceEvent")),sample.identity),"Retained gesture cleared the nonempty original replay voice");
            require(playing||elapsed>=sample.remainingMs,"Retained gesture stopped original live voice before its natural duration: remaining="+sample.remainingMs+" elapsed="+elapsed);
            android.util.Log.i("AdvHDQA","retained original voice playing="+playing+" remainingBeforeMs="+sample.remainingMs+" transitionMs="+elapsed);
        });
    }
}
