package org.advhd.probe;

import static org.advhd.probe.AnimationCheckpointTestSupport.*;
import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.View;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONObject;

/** J6 original Lua WndDisp lifecycle, without consuming the older text wait. */
final class WindowClockScenario {
    private static String prefix;
    private static final String CALLBACK="CALLBACK_TEST";
    private static final int B_SLOT=90,T_SLOT=89,RETURN_SLOT=88;

    static void run(Instrumentation t,Bundle args) {
        String kind=args.getString("window_clock_kind"),phase=args.getString("window_clock_phase");
        boolean prepare="prepare".equals(phase),immediate="window-no-yield".equals(kind),success=false;
        prefix="round109-window-clock-"+kind+"-"+phase;
        SharedPreferences settings=t.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=t.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        Activity activity=null;File dir=null;JSONArray trace=new JSONArray();Bundle result=new Bundle();
        try {
            require("window".equals(kind)||immediate,"Unknown window fixture kind");
            require(prepare||"cold_b".equals(phase)||"cold_t".equals(phase)||"cold_return".equals(phase),"Unknown window phase");
            require(settings.edit().putInt("message_speed",100).putInt("effect_speed",0).putBoolean("click_voice",false).commit(),"Cannot set test speeds");
            activity=launch(t);final Activity a=activity;
            dir=fixture(t,a,"round109-window-clock-"+kind+"-fixture",!prepare,
                args.getString("window_clock_opening_archive"),args.getString("window_clock_calls_archive"));
            if(prepare) {
                for(int slot:new int[]{B_SLOT,T_SLOT,RETURN_SLOT})require(!saves.contains("slot_"+slot+"_pc"),"Window fixture slot occupied: "+slot);
                start(t,a);boundary(t,a,"T",2278,"CO_01");
                long oldId=waitId(a);record(t,a,"old-text-open",trace);
                observeClose(t,a,oldId,immediate,trace);
                clickText(t,a);boundary(t,a,"B",32,CALLBACK);checkClosed(a);
                checkCloseTrajectory(journal(a),immediate);
                saveBoundary(t,a,saves,dir,B_SLOT,"B","nested-closed",trace);
                completeNested(t,a,trace);
                saveBoundary(t,a,saves,dir,T_SLOT,"T","callback-open",trace);
                returnToSource(t,a);saveBoundary(t,a,saves,dir,RETURN_SLOT,"T","returned-source",trace);
            } else {
                int slot="cold_b".equals(phase)?B_SLOT:"cold_t".equals(phase)?T_SLOT:RETURN_SLOT;
                load(t,a,slot);boundary(t,a,slot==B_SLOT?"B":"T",slot==B_SLOT?32:slot==T_SLOT?56:2323,slot==RETURN_SLOT?"CO_01":CALLBACK);
                checkRestored(a,saves,dir,slot);checkFullAndWindow(a,dir,slot);
                record(t,a,"restored-"+phase,trace);
                if(slot==B_SLOT){checkClosed(a);checkCloseTrajectory(journal(a),immediate);completeNested(t,a,trace);returnToSource(t,a);}
                else if(slot==T_SLOT){checkOpen(a);returnToSource(t,a);}
                require(saves.getAll().equals(oldSaves),"Window cold replay changed saved records");
            }
            boundary(t,a,"T",2323,"CO_01");checkOpen(a);
            require(CheckpointJournalAssertions.trueFamilyCount(journal(a),"ap")==0,"Natural window path consumed a picture input");
            require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==2,"Window return needs exactly old and callback text inputs");
            long id=waitId(a);Thread.sleep(300);require(waitId(a)==id,"Window completion consumed source return T");
            clickText(t,a);boundary(t,a,"T",3301,"CO_01");long next=waitId(a);Thread.sleep(300);require(waitId(a)==next,"Single source click consumed two pages");
            record(t,a,"next-source",trace);
            result.putString("stream","WINDOW_CLOCK kind="+kind+" phase="+phase+" J6 WF native tick counts, widget alpha, full frozen/JPEG, exact cold journal and input ownership passed.\n");success=true;
        }catch(Throwable e){result.putString("error",e.toString());result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));}
        finally {
            try{Files.write(new File(t.getTargetContext().getExternalFilesDir(null),prefix+".json").toPath(),trace.toString(2).getBytes(StandardCharsets.UTF_8));}catch(Exception e){throw new RuntimeException(e);}
            if(activity!=null)finish(t,activity);AutoSaveMarkerScenario.restore(settings,oldSettings);
            if(!prepare||!success)AutoSaveMarkerScenario.restore(saves,oldSaves);
            if(prepare&&!success)try{remove(dir);}catch(java.io.IOException e){throw new RuntimeException(e);}
        }
        t.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }

    private static void boundary(Instrumentation t,Activity a,String kind,int pc,String script)throws Exception {
        await(t,a,()->Integer.valueOf(pc).equals(get(a,"currentPc"))&&script.equals(get(a,"currentScript"))&&ready(a)&&get(a,"textReveal")==null,120000);
        exact(a,kind,"J6");require(Boolean.valueOf("B".equals(kind)).equals(get(a,"animationWait")),"Wrong window input surface at "+pc);
        checkWidgets(a);
    }

    private static void observeClose(Instrumentation t,Activity a,long oldId,boolean immediate,JSONArray trace)throws Exception {
        long end=SystemClock.uptimeMillis()+15000;boolean closed=false,middle=false;int lastBits=0;boolean first=true;
        while(SystemClock.uptimeMillis()<end) {
            final boolean[] done={false},mid={false};final int[] bits={0};
            t.runOnMainSync(()->{
                require(Integer.valueOf(2278).equals(get(a,"currentPc"))&&"CO_01".equals(get(a,"currentScript"))&&waitId(a)==oldId,"Window callback consumed old T/id without text input");
                checkWidgets(a);float alpha=alphas(a)[0];bits[0]=Float.floatToRawIntBits(alpha);
                boolean open=Boolean.TRUE.equals(get(a,"windowEffectOpen")),active=Boolean.TRUE.equals(get(a,"windowEffectActive"));
                mid[0]=!open&&active&&alpha>0.01f&&alpha<0.99f;
                done[0]=!open&&!active&&alpha<0.000001f;
            });
            if(first||bits[0]!=lastBits){trace.put(windowState(a).put("label","old-text-close-sample").put("uptime_ms",SystemClock.uptimeMillis()));lastBits=bits[0];first=false;}
            if(mid[0]&&!middle){middle=true;record(t,a,"visible-close-middle",trace);}
            if(done[0]){closed=true;break;}Thread.sleep(5);
        }
        require(closed,"Original window close did not complete while old text waited");
        require(immediate||middle,"Normal 200ms close had no observed visible intermediate frame");
        checkClosed(a);record(t,a,"old-text-closed",trace);Thread.sleep(200);
        require(waitId(a)==oldId&&Integer.valueOf(2278).equals(get(a,"currentPc")),"Closed window consumed old text after completion");
    }

    private static void completeNested(Instrumentation t,Activity a,JSONArray trace)throws Exception {
        boundary(t,a,"B",32,CALLBACK);long began=SystemClock.uptimeMillis();
        boundary(t,a,"T",56,CALLBACK);checkOpen(a);checkOpenTrajectory(journal(a));
        require(CheckpointJournalAssertions.trueFamilyCount(journal(a),"ap")==0,"Natural PNA accepted a picture gesture");
        require(MixedAnimationTimerScenario.textDecisionCount(journal(a))==1,"Natural PNA/open consumed old or callback text input");
        trace.put(new JSONObject().put("label","natural-pna-and-open").put("observed_ms",SystemClock.uptimeMillis()-began));
        record(t,a,"nested-open-completed",trace);
    }

    private static void returnToSource(Instrumentation t,Activity a)throws Exception {
        boundary(t,a,"T",56,CALLBACK);clickText(t,a);boundary(t,a,"T",2323,"CO_01");checkOpen(a);
    }

    private static float[] alphas(Activity a){return (float[])get(a,"windowEffectAlphas");}
    private static void checkClosed(Activity a){require(!Boolean.TRUE.equals(get(a,"windowEffectOpen"))&&!Boolean.TRUE.equals(get(a,"windowEffectActive")),"Expected completed closed window");for(int i=0;i<3;i++)require(Math.abs(alphas(a)[i])<0.000001f,"Closed layer alpha differs index "+i);require(alphas(a)[3]==1f&&alphas(a)[4]==1f,"Close unexpectedly changed Name01/MsgFace alpha");require(((View)get(a,"speaker")).getVisibility()!=View.VISIBLE,"Closed window left name visible");checkWidgets(a);}
    private static void checkOpen(Activity a){require(Boolean.TRUE.equals(get(a,"windowEffectOpen"))&&!Boolean.TRUE.equals(get(a,"windowEffectActive")),"Expected completed open window");for(int i:new int[]{0,1,2,4})require(Float.floatToRawIntBits(alphas(a)[i])==Float.floatToRawIntBits(1f),"Opened layer alpha differs index "+i);checkWidgets(a);}
    private static void checkWidgets(Activity a) {
        float[] expected=alphas(a);require(expected.length==5,"Wrong window layer count");
        SharedPreferences settings=a.getSharedPreferences("player_settings",0);
        View[] views={(View)get(a,"messageBackground"),(View)get(a,"messageMenu"),(View)get(a,"subtitle"),(View)get(a,"speaker")};
        for(int i=0;i<views.length;i++){float alpha=expected[i]*(i==0?settings.getInt("dialogue_alpha",204)/255f:1f);require(Math.abs(views[i].getAlpha()-alpha)<0.000001f,"WF/widget alpha mismatch index "+i+": "+views[i].getAlpha()+" != "+alpha);}
    }

    private static List<String> windowEvents(String encoded) {
        require(encoded.startsWith("J6;"),"Expected J6 window journal");List<String> events=new ArrayList<>();
        for(String run:encoded.substring(3).split(";")) {
            int comma=run.indexOf(',');require(comma>0,"Invalid journal run");int repeats=Integer.parseInt(run.substring(0,comma));
            for(int r=0;r<repeats;r++)for(String token:run.substring(comma+1).split("\\|"))if(token.startsWith("window:"))events.add(token.substring(0,token.indexOf('=')));
        }
        return events;
    }
    private static float[] eventAlphas(String event){String[] bits=event.split(":")[4].split("/");require(bits.length==5,"WF journal needs all five layers");float[] result=new float[5];for(int i=0;i<5;i++)result[i]=Float.intBitsToFloat((int)Long.parseLong(bits[i]));return result;}
    private static List<String> lastSequence(String encoded,boolean open) {
        List<String> events=windowEvents(encoded),sequence=new ArrayList<>();boolean collecting=false;
        for(String event:events){String[] fields=event.split(":");boolean eopen=Boolean.parseBoolean(fields[1]),active=Boolean.parseBoolean(fields[2]);
            if(eopen==open&&active&&!collecting){sequence.clear();collecting=true;}
            if(collecting){require(eopen==open,"Window direction changed before previous completion");sequence.add(event);if(!active)collecting=false;}
        }
        require(!collecting&&!sequence.isEmpty(),"No completed "+(open?"open":"close")+" WF sequence");return sequence;
    }
    private static void checkCloseTrajectory(String encoded,boolean immediate) {
        List<String> frames=lastSequence(encoded,false);require(frames.size()==(immediate?2:14),"Close WF count expected initial+"+(immediate?1:13)+" native ticks, got "+frames.size());
        require(eventAlphas(frames.get(0))[0]==1f,"Close did not start at original alpha1");
        for(String frame:frames){float[] alpha=eventAlphas(frame);for(int i=1;i<3;i++)require(Float.floatToRawIntBits(alpha[i])==Float.floatToRawIntBits(alpha[0]),"Close layer tracks diverged");require(alpha[3]==1f&&alpha[4]==1f,"Close incorrectly faded Name01/MsgFace");}
        float terminal=eventAlphas(frames.get(frames.size()-1))[0];require(Float.floatToRawIntBits(terminal)==(immediate?0:0x33000000),"Close terminal differs from native f32 residue");
        if(!immediate)require(Float.floatToRawIntBits(eventAlphas(frames.get(12))[0])==0x3d23d718,"Close tick12 differs from native scalar");
    }
    private static void checkOpenTrajectory(String encoded) {
        List<String> frames=lastSequence(encoded,true);require(frames.size()==14,"Implicit open needs initial+13 native ticks, got "+frames.size());
        require(eventAlphas(frames.get(0))[0]==0f,"Implicit open did not start at alpha0");
        require(eventAlphas(frames.get(12))[0]==0.96f&&eventAlphas(frames.get(13))[0]==1f,"Implicit open tick12/13 differs");
        for(String frame:frames){float[] alpha=eventAlphas(frame);require(alpha[0]==alpha[1]&&alpha[1]==alpha[2],"Open frame/menu/text tracks diverged");}
    }

    private static JSONObject windowState(Activity a)throws Exception {
        JSONArray alpha=new JSONArray(),bits=new JSONArray();for(float value:alphas(a)){alpha.put(value);bits.put(Integer.toUnsignedLong(Float.floatToRawIntBits(value)));}
        JSONArray actual=new JSONArray();for(String name:new String[]{"messageBackground","messageMenu","subtitle","speaker"})actual.put(((View)get(a,name)).getAlpha());
        return new JSONObject().put("open",get(a,"windowEffectOpen")).put("active",get(a,"windowEffectActive")).put("alphas",alpha).put("alpha_bits",bits).put("widget_alphas",actual);
    }
    private static void saveBoundary(Instrumentation t,Activity a,SharedPreferences saves,File dir,int slot,String kind,String label,JSONArray trace)throws Exception {
        save(t,a,saves,dir,slot,kind,"J6");
        try(FileOutputStream out=new FileOutputStream(new File(dir,"slot-"+slot+"-full.png"))){require(((Bitmap)get(a,"checkpointImage")).compress(Bitmap.CompressFormat.PNG,100,out),"Cannot save full window checkpoint");}
        Files.write(new File(dir,"slot-"+slot+"-window.json").toPath(),windowState(a).toString().getBytes(StandardCharsets.UTF_8));record(t,a,label,trace);
    }
    private static void checkFullAndWindow(Activity a,File dir,int slot)throws Exception {
        Bitmap expected=BitmapFactory.decodeFile(new File(dir,"slot-"+slot+"-full.png").getAbsolutePath());require(expected!=null,"Missing full checkpoint PNG");require(expected.sameAs((Bitmap)get(a,"checkpointImage")),"Full frozen checkpoint pixels differ slot "+slot);expected.recycle();
        JSONObject state=new JSONObject(new String(Files.readAllBytes(new File(dir,"slot-"+slot+"-window.json").toPath()),StandardCharsets.UTF_8)),actual=windowState(a);
        require(state.toString().equals(actual.toString()),"Cold restored window/widget state differs slot "+slot+": "+actual);checkWidgets(a);
    }
    private static void record(Instrumentation t,Activity a,String label,JSONArray trace)throws Exception {
        trace.put(windowState(a).put("label",label).put("script",get(a,"currentScript")).put("pc",get(a,"currentPc")).put("wait_id",waitId(a)).put("journal",journal(a)).put("frozen_hash",hash((Bitmap)get(a,"checkpointImage"))));
        try(FileOutputStream out=new FileOutputStream(new File(t.getTargetContext().getExternalFilesDir(null),prefix+"-"+label+"-frozen.png"))){require(((Bitmap)get(a,"checkpointImage")).compress(Bitmap.CompressFormat.PNG,100,out),"Cannot save window frozen frame");}
        Bitmap screen=t.getUiAutomation().takeScreenshot();try(FileOutputStream out=new FileOutputStream(new File(t.getTargetContext().getExternalFilesDir(null),prefix+"-"+label+"-screen.png"))){require(screen.compress(Bitmap.CompressFormat.PNG,100,out),"Cannot save window screen");}screen.recycle();
    }
}
