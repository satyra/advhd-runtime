package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.os.SystemClock;
import android.widget.TextView;
import java.io.File;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.Comparator;
import java.util.HashMap;
import java.util.Map;

/** Natural B completion must retain the ordinary opcode marker save path. */
final class NaturalAnimationMarkerScenario {
    static void run(Instrumentation test,Bundle args) {
        SharedPreferences saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0);
        Map<String,?> beforeSaves=new HashMap<>(saves.getAll()),beforeSettings=new HashMap<>(settings.getAll());
        boolean cold=args.getString("natural_marker_phase").equals("cold"),success=false;
        String version=args.getString("natural_marker_journal_version","J2");
        File fixture=new File(test.getTargetContext().getFilesDir(),"round97-natural-marker-fixture");
        Activity activity=null;Bundle result=new Bundle();
        try {
            activity=test.startActivitySync(new Intent(test.getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));final Activity a=activity;
            if(cold)require(fixture.isDirectory(),"Natural marker fixture absent");
            else {
                require(!fixture.exists()&&!saves.contains("slot_88_pc"),"Natural marker fixture or slot88 occupied");Files.createDirectory(fixture.toPath());
                for(File f:((File)get(a,"gameRoot")).listFiles())if(f.isFile()&&!f.getName().startsWith(".")&&!f.getName().equals("AdvHD.cmv")&&!f.getName().equals("Rio.arc"))Files.createSymbolicLink(new File(fixture,f.getName()).toPath(),f.toPath());
                Files.copy(new File(args.getString("natural_marker_opening_archive")).toPath(),new File(fixture,"AdvHD.cmv").toPath(),StandardCopyOption.COPY_ATTRIBUTES);
                Files.copy(new File(args.getString("natural_marker_calls_archive")).toPath(),new File(fixture,"Rio.arc").toPath(),StandardCopyOption.COPY_ATTRIBUTES);
            }
            field("gameRoot").set(a,fixture);
            int target=Integer.parseInt(args.getString("natural_marker_text_pc"));
            if(cold)test.runOnMainSync(()->invoke(a,"loadCheckpoint",new Class<?>[]{int.class},201));
            else {
                test.runOnMainSync(()->invoke(a,"startOpening",new Class<?>[]{Integer.class,String.class,String.class,int.class},null,"CO_01","",0));
                await(test,a,()->Boolean.TRUE.equals(get(a,"animationWait"))&&Integer.valueOf(1301).equals(get(a,"currentPc"))&&get(a,"waitId")!=null,120000);
                await(test,a,()->!Boolean.TRUE.equals(get(a,"animationWait"))&&Integer.valueOf(2278).equals(get(a,"currentPc"))&&get(a,"waitId")!=null&&((String)get(a,"checkpointJournal")).startsWith(version+";"),30000);
                test.runOnMainSync(()->invoke(a,"saveCheckpoint",new Class<?>[]{int.class},88));
                require(saves.getInt("slot_88_pc",-1)==2278&&saves.getString("slot_88_journal","missing").isEmpty(),"Natural B forced the following ordinary manual save into journal replay");
                await(test,a,()->get(a,"textReveal")==null,30000);test.runOnMainSync(()->((TextView)get(a,"subtitle")).performClick());
            }
            await(test,a,()->Integer.valueOf(target).equals(get(a,"currentPc"))&&get(a,"waitId")!=null&&get(a,"restorePc")==null,120000);
            require(saves.getInt("slot_201_pc",-1)==2279&&saves.getInt("slot_201_marker",0)==1,"Natural B suppressed the later opcode marker");
            require(saves.getString("slot_201_journal","missing").isEmpty(),"Natural marker used a replay journal");
            if(cold)require(saves.getAll().equals(beforeSaves),"Cold natural marker restore duplicated or changed saves");
            await(test,a,()->get(a,"textReveal")==null,30000);test.runOnMainSync(()->((TextView)get(a,"subtitle")).performClick());
            await(test,a,()->Integer.valueOf(3301).equals(get(a,"currentPc"))&&get(a,"waitId")!=null,120000);
            Object wait=get(a,"waitId");Thread.sleep(250);require(wait.equals(get(a,"waitId")),"Natural marker text click advanced more than one page");
            result.putString("stream","NATURAL_MARKER "+(cold?"cold":"prepare")+" natural B1301 ended at T2278, ordinary manual slot88 and actual opcode marker201 PC2279/ordinal1 retained empty journals; restored text="+target+" then next published text3301 without duplicate saves.\n");success=true;
        }catch(Throwable e){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));result.putString("error",e.toString());}
        finally {
            if(activity!=null){final Activity a=activity;test.runOnMainSync(()->{invoke(a,"clearOpening",new Class<?>[0]);a.finish();});test.waitForIdleSync();}
            AutoSaveMarkerScenario.restore(settings,beforeSettings);
            if(cold||!success)AutoSaveMarkerScenario.restore(saves,beforeSaves);
            if(cold||!success)remove(fixture);
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private interface Check{boolean get();}
    private static void await(Instrumentation t,Activity a,Check c,long timeout)throws Exception{long end=SystemClock.uptimeMillis()+timeout;boolean[] ok={false};do{t.runOnMainSync(()->ok[0]=c.get());if(ok[0])return;String status=((TextView)get(a,"status")).getText().toString();require(!status.contains("Probe failed"),status);Thread.sleep(25);}while(SystemClock.uptimeMillis()<end);throw new AssertionError("Natural marker timed out pc="+get(a,"currentPc")+" status="+((TextView)get(a,"status")).getText());}
    private static Field field(String n)throws ReflectiveOperationException{Field f=MainActivity.class.getDeclaredField(n);f.setAccessible(true);return f;}
    private static Object get(Activity a,String n){try{return field(n).get(a);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}}
    private static Object invoke(Activity a,String n,Class<?>[] ts,Object...args){try{Method m=MainActivity.class.getDeclaredMethod(n,ts);m.setAccessible(true);return m.invoke(a,args);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}}
    private static void remove(File f){try{if(f.exists())try(java.util.stream.Stream<java.nio.file.Path> paths=Files.walk(f.toPath())){for(java.nio.file.Path p:(Iterable<java.nio.file.Path>)paths.sorted(Comparator.reverseOrder())::iterator)Files.delete(p);}}catch(java.io.IOException e){throw new RuntimeException(e);}}
    private static void require(boolean v,String m){if(!v)throw new AssertionError(m);}
}
