package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.View;
import android.widget.Button;
import android.widget.TextView;
import java.io.File;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.Comparator;
import java.util.HashMap;
import java.util.Map;

/** Constructed callback instructions, with commercial resources linked read-only. */
final class CallbackInputScenario {
    static void run(Instrumentation test, Bundle args) {
        Bundle result=new Bundle();Activity activity=null;
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        File fixture=new File(test.getTargetContext().getFilesDir(),"pna-callback-input-fixture");
        try {
            require(!fixture.exists(),"Callback fixture directory already exists");
            activity=test.startActivitySync(new Intent(test.getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            Activity target=activity;File original=(File)get(target,"gameRoot");
            Files.createDirectories(fixture.toPath());
            for(File resource:original.listFiles())if(resource.isFile()&&!resource.getName().equals("AdvHD.cmv")&&!resource.getName().equals("Rio.arc"))
                Files.createSymbolicLink(new File(fixture,resource.getName()).toPath(),resource.toPath());
            Files.copy(new File(args.getString("callback_opening_archive")).toPath(),new File(fixture,"AdvHD.cmv").toPath(),StandardCopyOption.COPY_ATTRIBUTES);
            Files.copy(new File(args.getString("callback_calls_archive")).toPath(),new File(fixture,"Rio.arc").toPath(),StandardCopyOption.COPY_ATTRIBUTES);
            field("gameRoot").set(target,fixture);
            test.runOnMainSync(()->invoke(target,"startOpening",new Class<?>[]{Integer.class,String.class,String.class,int.class},null,"CO_01","",0));
            await(test,target,()->Integer.valueOf(2278).equals(get(target,"currentPc"))&&"CO_01".equals(get(target,"currentScript"))&&get(target,"waitId")!=null,120000);
            if(args.containsKey("autoremove_callback")) {
                Object wait=get(target,"waitId");
                await(test,target,()->blackFrame(target),15000);
                require(wait.equals(get(target,"waitId"))&&Integer.valueOf(2278).equals(get(target,"currentPc")),"AUTOREMOVE consumed the story input wait");
                require((boolean)get(target,"callbackCheckpointBlocked"),"AUTOREMOVE session allowed unsupported saves");
                Thread.sleep(350);
                require(blackFrame(target)&&wait.equals(get(target,"waitId")),"AUTOREMOVE scene/input did not remain stable");
                await(test,target,()->get(target,"textReveal")==null,30000);
                test.runOnMainSync(()->((TextView)get(target,"subtitle")).performClick());
                await(test,target,()->Integer.valueOf(2323).equals(get(target,"currentPc"))&&"CO_01".equals(get(target,"currentScript"))&&get(target,"waitId")!=null,10000);
                require(saves.getAll().equals(oldSaves),"AUTOREMOVE registration or callback changed persistent saves");
                result.putString("stream","Original PNA AUTOREMOVE completed to an all-black scene while CO_01 PC2278/input remained pending; one click continued to PC2323, and callback-session checkpoints stayed disabled.\n");
            } else {
            await(test,target,()->Integer.valueOf(24).equals(get(target,"currentPc"))&&"CALLBACK_TEST".equals(get(target,"currentScript"))&&get(target,"waitId")!=null&&get(target,"textReveal")==null,30000);
            TextView subtitle=(TextView)get(target,"subtitle");
            require(subtitle.getText().toString().equals("Callback"),"Callback body differs: "+subtitle.getText());
            require((boolean)get(target,"callbackCheckpointBlocked"),"Callback checkpoint policy was not delivered");
            require(!((Button)get(target,"saveButton")).isEnabled(),"Callback save button remained enabled");
            boolean loadEnabled=((Button)get(target,"loadButton")).isEnabled();
            Object first=get(target,"waitId");
            test.runOnMainSync(()->{
                invoke(target,"saveCheckpoint",new Class<?>[]{int.class},90);
                invoke(target,"writeCheckpoint",new Class<?>[]{int.class,int.class,String.class,String.class,boolean.class,int.class},201,24,"CALLBACK_TEST","Unsupported callback save",true,0);
                subtitle.performClick();
            });
            await(test,target,()->get(target,"waitId")!=null&&!first.equals(get(target,"waitId")),10000);
            Object second=get(target,"waitId");
            require(subtitle.getText().length()==0,"First callback click did not clear the P page");
            require(subtitle.getVisibility()==View.VISIBLE&&subtitle.isClickable(),"Empty callback page lost its click area");
            require(Integer.valueOf(24).equals(get(target,"currentPc"))&&"CALLBACK_TEST".equals(get(target,"currentScript")),"First callback click returned prematurely");
            require(loadEnabled==((Button)get(target,"loadButton")).isEnabled(),"Callback checkpoint restriction changed load availability");
            Thread.sleep(350);
            require(second.equals(get(target,"waitId"))&&Integer.valueOf(24).equals(get(target,"currentPc")),"Empty callback wait advanced without input");
            require(saves.getAll().equals(oldSaves),"Callback save entry changed persistent saves");
            test.runOnMainSync(subtitle::performClick);
            await(test,target,()->Integer.valueOf(2323).equals(get(target,"currentPc"))&&"CO_01".equals(get(target,"currentScript"))&&get(target,"waitId")!=null,10000);
            require((boolean)get(target,"callbackCheckpointBlocked")&&!((Button)get(target,"saveButton")).isEnabled(),"Callback session resumed unsupported persistent saves");
            test.runOnMainSync(()->invoke(target,"clearOpening",new Class<?>[0]));
            require(!(boolean)get(target,"callbackCheckpointBlocked"),"Starting a new session retained callback save restriction");
            result.putString("stream","Original CO_01 PC2278 dispatched CALLBACK_TEST PC24; first click cleared P page and rearmed a distinct empty wait without changing PC/script, second click returned to CO_01 PC2323. Callback manual/automatic saves stayed blocked, load availability was unchanged, and session reset cleared the restriction.\n");
            }
        }catch(Throwable error){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(error));result.putString("error",error.toString());}
        finally {
            if(activity!=null){Activity target=activity;test.runOnMainSync(()->{invoke(target,"clearOpening",new Class<?>[0]);target.finish();});test.waitForIdleSync();}
            AutoSaveMarkerScenario.restore(settings,oldSettings);AutoSaveMarkerScenario.restore(saves,oldSaves);
            require(settings.getAll().equals(oldSettings)&&saves.getAll().equals(oldSaves),"Callback QA did not restore original player data");
            try {if(fixture.exists())try(java.util.stream.Stream<java.nio.file.Path> paths=Files.walk(fixture.toPath())){for(java.nio.file.Path path:(Iterable<java.nio.file.Path>)paths.sorted(Comparator.reverseOrder())::iterator)Files.delete(path);}}
            catch(java.io.IOException error){throw new RuntimeException(error);}
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static boolean blackFrame(Activity target) {
        android.graphics.Bitmap bitmap=((android.graphics.drawable.BitmapDrawable)((android.widget.ImageView)get(target,"background")).getDrawable()).getBitmap();
        int[] pixels=new int[bitmap.getWidth()*bitmap.getHeight()];bitmap.getPixels(pixels,0,bitmap.getWidth(),0,0,bitmap.getWidth(),bitmap.getHeight());
        for(int pixel:pixels)if(pixel!=0xff000000)return false;return true;
    }
    private static Object get(Activity activity,String name){try{return field(name).get(activity);}catch(ReflectiveOperationException error){throw new RuntimeException(error);}}
    private static Field field(String name)throws NoSuchFieldException{Field field=MainActivity.class.getDeclaredField(name);field.setAccessible(true);return field;}
    private static Object invoke(Activity target,String name,Class<?>[] types,Object...args){try{Method method=MainActivity.class.getDeclaredMethod(name,types);method.setAccessible(true);return method.invoke(target,args);}catch(ReflectiveOperationException error){throw new RuntimeException(error);}}
    private interface Check {boolean ready();}
    private static void await(Instrumentation test,Activity target,Check check,long timeout)throws Exception{
        long deadline=SystemClock.uptimeMillis()+timeout;boolean[] ready={false};
        do{test.runOnMainSync(()->ready[0]=check.ready());if(ready[0])return;Thread.sleep(25);}while(SystemClock.uptimeMillis()<deadline);
        throw new AssertionError("Callback state timed out: status="+((TextView)get(target,"status")).getText()+" pc="+get(target,"currentPc")+" script="+get(target,"currentScript")+" wait="+get(target,"waitId"));
    }
    private static void require(boolean condition,String message){if(!condition)throw new AssertionError(message);}
}
