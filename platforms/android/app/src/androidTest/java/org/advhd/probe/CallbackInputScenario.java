package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.drawable.BitmapDrawable;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.View;
import android.widget.Button;
import android.widget.ImageView;
import android.widget.TextView;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.Arrays;
import java.util.Comparator;
import java.util.HashMap;
import java.util.Map;

/** Constructed callback scripts; resource links remain read-only. */
final class CallbackInputScenario {
    static void run(Instrumentation test, Bundle args) {
        Bundle result=new Bundle();Activity[] active={null};
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        boolean auto=args.containsKey("autoremove_callback"),timer=args.containsKey("timer_callback"),textTimer=args.containsKey("text_timer_callback");
        String phase=args.getString("callback_journal_phase","");
        boolean prepare=phase.equals("prepare"),cold=phase.equals("cold");
        File fixture=new File(test.getTargetContext().getFilesDir(),textTimer?"pna-text-timer-input-fixture":timer?"pna-timer-input-fixture":auto?"pna-autoremove-input-fixture":"pna-callback-input-fixture");
        try {
            active[0]=launch(test);Activity target=active[0];
            if(cold)require(fixture.isDirectory(),"Cold callback fixture is absent");
            else {
                require(!fixture.exists(),"Callback fixture directory already exists");
                require(!saves.contains("slot_90_pc")&&!saves.contains("slot_89_pc"),"Callback test slots are occupied");
                File original=(File)get(target,"gameRoot");Files.createDirectories(fixture.toPath());
                for(File resource:original.listFiles())if(resource.isFile()&&!resource.getName().equals("AdvHD.cmv")&&!resource.getName().equals("Rio.arc"))
                    Files.createSymbolicLink(new File(fixture,resource.getName()).toPath(),resource.toPath());
                Files.copy(new File(args.getString("callback_opening_archive")).toPath(),new File(fixture,"AdvHD.cmv").toPath(),StandardCopyOption.COPY_ATTRIBUTES);
                Files.copy(new File(args.getString("callback_calls_archive")).toPath(),new File(fixture,"Rio.arc").toPath(),StandardCopyOption.COPY_ATTRIBUTES);
            }
            field("gameRoot").set(target,fixture);
            if(!cold) {
                test.runOnMainSync(()->invoke(target,"startOpening",new Class<?>[]{Integer.class,String.class,String.class,int.class},null,"CO_01","",0));
                if(textTimer) {
                    boundary(test,target,2278,"CO_01",null);Object originalWait=get(target,"waitId");
                    // Let the original four-second timer become ready while its
                    // pre-existing T is pending; only input may consume that T.
                    Thread.sleep(4500);
                    require(originalWait.equals(get(target,"waitId"))&&Integer.valueOf(2278).equals(get(target,"currentPc"))&&"CO_01".equals(get(target,"currentScript")),"Ready timer consumed its pending source T without input");
                    await(test,target,()->get(target,"textReveal")==null,30000);click(test,target);
                    boundary(test,target,41,"CALLBACK_TEST",null);
                    await(test,target,()->get(target,"textReveal")==null,30000);click(test,target);returned(test,target);
                } else if(timer) {
                    boundary(test,target,41,"CALLBACK_TEST",null);
                    await(test,target,()->get(target,"textReveal")==null,30000);click(test,target);
                    await(test,target,()->Integer.valueOf(2278).equals(get(target,"currentPc"))&&"CO_01".equals(get(target,"currentScript"))&&get(target,"waitId")!=null,10000);
                } else if(auto)prepareAuto(test,target,saves);
                else prepareCallback(test,target,saves);
            }
            if(!prepare&&!timer&&!textTimer) {
                // Restart Activity before loading: no live callback stack may help replay.
                close(test,active[0]);active[0]=launch(test);field("gameRoot").set(active[0],fixture);
                if(auto)restoreAuto(test,active[0],saves);
                else {
                    if(args.containsKey("callback_negative"))rejectCorruption(test,active[0],saves,fixture);
                    restoreCallback(test,active[0],saves,90,false);
                    if(!args.containsKey("callback_restore_t_only")) {
                        close(test,active[0]);active[0]=launch(test);field("gameRoot").set(active[0],fixture);
                        restoreCallback(test,active[0],saves,89,true);
                    }
                }
            }
            result.putString("stream",textTimer?"Pending CO_01 PC2278 T survived its ready four-second timer; click1 entered CALLBACK_TEST PC41 and click2 returned directly to CO_01 PC2323 without W.\n":timer?"Original timer callback entered CALLBACK_TEST PC41 after the timed source wait; one click returned to CO_01 PC2278.\n":(auto?"AUTOREMOVE":"CALLBACK_TEST")+" journal "+(prepare?"prepared persisted snapshots for external force-stop":cold?"restored after external force-stop and Activity restarts":"saved and restored across Activity restarts")+"; "+(auto||args.containsKey("callback_restore_t_only")?"T replay":"T/W replay")+", frozen snapshot thumbnails, click count, original story return and marker rejection passed.\n");
        }catch(Throwable error){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(error));result.putString("error",error.toString());}
        finally {
            if(active[0]!=null)close(test,active[0]);
            AutoSaveMarkerScenario.restore(settings,oldSettings);
            if(!prepare||result.containsKey("error"))AutoSaveMarkerScenario.restore(saves,oldSaves);
            require(settings.getAll().equals(oldSettings)&&(prepare||saves.getAll().equals(oldSaves)),"Callback QA did not restore original player data");
            if(!prepare||result.containsKey("error"))removeFixture(fixture);
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static void prepareCallback(Instrumentation test,Activity target,SharedPreferences saves)throws Exception {
        boundary(test,target,24,"CALLBACK_TEST","Callback");
        save(test,target,saves,90);String t=saves.getString("slot_90_journal","");
        rejectMarker(test,target,saves);
        Object first=get(target,"waitId");click(test,target);
        await(test,target,()->get(target,"waitId")!=null&&!first.equals(get(target,"waitId"))&&journalReady(target),10000);
        requireText(target,"");
        require(Integer.valueOf(24).equals(get(target,"currentPc"))&&"CALLBACK_TEST".equals(get(target,"currentScript")),"First callback click returned prematurely");
        require(((TextView)get(target,"subtitle")).getVisibility()==View.VISIBLE&&((TextView)get(target,"subtitle")).isClickable(),"Empty W page lost click area");
        save(test,target,saves,89);require(!t.equals(saves.getString("slot_89_journal","")),"T and W snapshots share a journal");
        Object second=get(target,"waitId");Thread.sleep(350);require(second.equals(get(target,"waitId")),"W advanced without input");
        click(test,target);returned(test,target);
    }
    private static void restoreCallback(Instrumentation test,Activity target,SharedPreferences saves,int slot,boolean blank)throws Exception {
        load(test,target,slot);boundary(test,target,24,"CALLBACK_TEST",blank?"":"Callback");
        require(saves.getString("slot_"+slot+"_journal","").equals(get(target,"checkpointJournal")),"Restored boundary journal differs");
        requireThumbnail(target,saves,slot);
        if(!blank) {
            Object first=get(target,"waitId");click(test,target);
            await(test,target,()->get(target,"waitId")!=null&&!first.equals(get(target,"waitId"))&&journalReady(target),10000);requireText(target,"");
            require("CALLBACK_TEST".equals(get(target,"currentScript")),"Restored T skipped its W input");
        }
        click(test,target);returned(test,target);
    }
    private static void prepareAuto(Instrumentation test,Activity target,SharedPreferences saves)throws Exception {
        boundary(test,target,2278,"CO_01",null);
        int frozen=hash(image(target,"checkpointImage"));Object wait=get(target,"waitId");
        // The original T is black; the PNA first becomes visible on the next
        // scene tick. Observe the full lifetime instead of matching black alone.
        await(test,target,()->!black(image(target,null)),15000);
        await(test,target,()->black(image(target,null)),15000);
        require(wait.equals(get(target,"waitId"))&&Integer.valueOf(2278).equals(get(target,"currentPc")),"AUTOREMOVE consumed the story wait");
        require(frozen==hash(image(target,"checkpointImage")),"AUTOREMOVE changed the published T snapshot");
        save(test,target,saves,90);rejectMarker(test,target,saves);
        await(test,target,()->get(target,"textReveal")==null,30000);click(test,target);returned(test,target);
    }
    private static void restoreAuto(Instrumentation test,Activity target,SharedPreferences saves)throws Exception {
        load(test,target,90);boundary(test,target,2278,"CO_01",null);
        requireThumbnail(target,saves,90);Object wait=get(target,"waitId");long began=SystemClock.uptimeMillis();
        await(test,target,()->!black(image(target,null)),15000);
        await(test,target,()->black(image(target,null)),15000);
        android.util.Log.i("AdvHDQA","Restored AUTOREMOVE original T cleared after "+(SystemClock.uptimeMillis()-began)+"ms");
        require(wait.equals(get(target,"waitId")),"Restored AUTOREMOVE consumed the original T wait");await(test,target,()->get(target,"textReveal")==null,30000);click(test,target);returned(test,target);
    }
    private static void boundary(Instrumentation test,Activity target,int pc,String script,String text)throws Exception {
        await(test,target,()->Integer.valueOf(pc).equals(get(target,"currentPc"))&&script.equals(get(target,"currentScript"))&&get(target,"waitId")!=null&&(text==null||get(target,"textReveal")==null)&&journalReady(target)&&!(boolean)get(target,"restoringJournal"),120000);
        require((boolean)get(target,"callbackRequiresJournal"),"Callback journal requirement was absent");
        require(((Button)get(target,"saveButton")).isEnabled(),"Published journal left save disabled");
        if(text!=null)requireText(target,text);
    }
    private static boolean journalReady(Activity target){return !(boolean)get(target,"callbackCheckpointBlocked")&&!((String)get(target,"checkpointJournal")).isEmpty();}
    private static void save(Instrumentation test,Activity target,SharedPreferences saves,int slot) {
        test.runOnMainSync(()->invoke(target,"saveCheckpoint",new Class<?>[]{int.class},slot));
        require(saves.getInt("slot_"+slot+"_pc",-1)==(int)(Integer)get(target,"currentPc"),"Callback save PC differs");
        require(saves.getString("slot_"+slot+"_journal","").equals(get(target,"checkpointJournal")),"Callback journal was not persisted");
        requireThumbnail(target,saves,slot);
    }
    private static void rejectMarker(Instrumentation test,Activity target,SharedPreferences saves) {
        Map<String,?> before=new HashMap<>(saves.getAll());
        test.runOnMainSync(()->invoke(target,"writeCheckpoint",new Class<?>[]{int.class,int.class,String.class,String.class,boolean.class,int.class},201,(Integer)get(target,"currentPc"),(String)get(target,"currentScript"),"Unsupported callback marker",true,1));
        require(before.equals(saves.getAll()),"Unsupported callback marker wrote persistent data");
    }
    private static void rejectCorruption(Instrumentation test,Activity target,SharedPreferences saves,File fixture)throws Exception {
        String journal=saves.getString("slot_90_journal",null);
        require(saves.edit().putString("slot_90_journal","J9"+journal.substring(2)).commit(),"Cannot prepare invalid journal version");
        try {
            load(test,target,90);
            await(test,target,()->((TextView)get(target,"status")).getText().toString().contains("Unsupported checkpoint journal version"),10000);
            require(get(target,"currentPc")==null&&get(target,"waitId")==null,"Invalid journal advanced the script");
        } finally {require(saves.edit().putString("slot_90_journal",journal).commit(),"Cannot restore journal");}
        File calls=new File(fixture,"Rio.arc");
        require(!Files.isSymbolicLink(calls.toPath()),"Resource mutation must target a private fixture copy");
        long modified=calls.lastModified();int original;
        try(java.io.RandomAccessFile file=new java.io.RandomAccessFile(calls,"rw")) {
            file.seek(file.length()-1);original=file.readUnsignedByte();file.seek(file.length()-1);file.write(original^1);
        }
        require(calls.setLastModified(modified),"Cannot preserve fixture metadata");
        try {
            load(test,target,90);
            await(test,target,()->{String status=((TextView)get(target,"status")).getText().toString();return status.contains("divergence")&&status.contains("resources:");},180000);
            require(get(target,"currentPc")==null&&get(target,"waitId")==null,"Changed resources advanced the script");
        } finally {
            try(java.io.RandomAccessFile file=new java.io.RandomAccessFile(calls,"rw")){file.seek(file.length()-1);file.write(original);}
            require(calls.setLastModified(modified),"Cannot restore fixture metadata");
        }
    }
    private static void requireThumbnail(Activity target,SharedPreferences saves,int slot) {
        Bitmap scaled=Bitmap.createScaledBitmap(image(target,"checkpointImage"),160,90,true);ByteArrayOutputStream bytes=new ByteArrayOutputStream();
        require(scaled.compress(Bitmap.CompressFormat.JPEG,80,bytes),"Snapshot JPEG failed");scaled.recycle();
        require(android.util.Base64.encodeToString(bytes.toByteArray(),android.util.Base64.NO_WRAP).equals(saves.getString("slot_"+slot+"_thumbnail",null)),"Saved thumbnail differs from frozen boundary image");
    }
    private static void load(Instrumentation test,Activity target,int slot){test.runOnMainSync(()->invoke(target,"loadCheckpoint",new Class<?>[]{int.class},slot));}
    private static void click(Instrumentation test,Activity target){test.runOnMainSync(()->((TextView)get(target,"subtitle")).performClick());}
    private static void returned(Instrumentation test,Activity target)throws Exception{await(test,target,()->Integer.valueOf(2323).equals(get(target,"currentPc"))&&"CO_01".equals(get(target,"currentScript"))&&get(target,"waitId")!=null,10000);}
    private static void requireText(Activity target,String value){require(((TextView)get(target,"subtitle")).getText().toString().equals(value),"Callback text differs");}
    private static Activity launch(Instrumentation test){return test.startActivitySync(new Intent(test.getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));}
    private static void close(Instrumentation test,Activity target){test.runOnMainSync(()->{invoke(target,"clearOpening",new Class<?>[0]);target.finish();});test.waitForIdleSync();}
    private static Bitmap image(Activity target,String field){return field==null?((BitmapDrawable)((ImageView)get(target,"background")).getDrawable()).getBitmap():(Bitmap)get(target,field);}
    private static int hash(Bitmap bitmap){int[] pixels=new int[bitmap.getWidth()*bitmap.getHeight()];bitmap.getPixels(pixels,0,bitmap.getWidth(),0,0,bitmap.getWidth(),bitmap.getHeight());return Arrays.hashCode(pixels);}
    private static boolean black(Bitmap bitmap){int[] pixels=new int[bitmap.getWidth()*bitmap.getHeight()];bitmap.getPixels(pixels,0,bitmap.getWidth(),0,0,bitmap.getWidth(),bitmap.getHeight());for(int pixel:pixels)if(pixel!=0xff000000)return false;return true;}
    private static void removeFixture(File fixture){try{if(fixture.exists())try(java.util.stream.Stream<java.nio.file.Path> paths=Files.walk(fixture.toPath())){for(java.nio.file.Path path:(Iterable<java.nio.file.Path>)paths.sorted(Comparator.reverseOrder())::iterator)Files.delete(path);}}catch(java.io.IOException error){throw new RuntimeException(error);}}
    private static Object get(Activity activity,String name){try{return field(name).get(activity);}catch(ReflectiveOperationException error){throw new RuntimeException(error);}}
    private static Field field(String name)throws NoSuchFieldException{Field field=MainActivity.class.getDeclaredField(name);field.setAccessible(true);return field;}
    private static Object invoke(Activity target,String name,Class<?>[] types,Object...args){try{Method method=MainActivity.class.getDeclaredMethod(name,types);method.setAccessible(true);return method.invoke(target,args);}catch(ReflectiveOperationException error){throw new RuntimeException(error);}}
    private interface Check{boolean ready();}
    private static void await(Instrumentation test,Activity target,Check check,long timeout)throws Exception{long deadline=SystemClock.uptimeMillis()+timeout;boolean[] ready={false};do{test.runOnMainSync(()->ready[0]=check.ready());if(ready[0])return;String status=((TextView)get(target,"status")).getText().toString();if(status.contains("Probe failed"))throw new AssertionError(status);Thread.sleep(25);}while(SystemClock.uptimeMillis()<deadline);throw new AssertionError("Callback state timed out: status="+((TextView)get(target,"status")).getText()+" pc="+get(target,"currentPc")+" script="+get(target,"currentScript")+" wait="+get(target,"waitId"));}
    private static void require(boolean condition,String message){if(!condition)throw new AssertionError(message);}
}
