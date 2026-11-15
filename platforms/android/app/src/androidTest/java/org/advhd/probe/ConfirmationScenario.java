package org.advhd.probe;

import android.app.Activity;
import android.app.Dialog;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.view.View;
import android.view.ViewGroup;
import android.view.KeyEvent;
import java.io.File;
import java.io.FileOutputStream;
import java.util.HashMap;
import java.util.Map;
import kotlin.Unit;
import kotlin.jvm.functions.Function0;
import static org.advhd.probe.AfterScenario.*;

final class ConfirmationScenario {
    static OriginalMenu controls(View view) {
        if(view instanceof OriginalMenu)return (OriginalMenu)view;
        if(view instanceof ViewGroup)for(int i=0;i<((ViewGroup)view).getChildCount();i++) {
            OriginalMenu found=controls(((ViewGroup)view).getChildAt(i));if(found!=null)return found;
        }
        return null;
    }
    static OriginalMenu ready(Instrumentation t,Activity a)throws Exception {
        final OriginalMenu[] result={null};
        await(()->(Boolean)main(t,()->{
            Dialog d=(Dialog)get(a,"confirmationDialog");if(d==null)return false;
            result[0]=controls(d.getWindow().getDecorView());
            return result[0]!=null&&result[0].getInputEnabled();
        }),10000);return result[0];
    }
    static void action(Instrumentation t,Activity a,int action)throws Exception {
        OriginalMenu menu=ready(t,a);
        click(t,menu,action);
        if(action==1||action==2)await(()->main(t,()->get(a,"confirmationDialog"))==null,10000);
    }
    private static void open(Instrumentation t,Activity a,int kind,Function0<Unit> callback) {
        main(t,()->invoke(a,"confirmAction",new Class<?>[]{int.class,String.class,String.class,Function0.class},kind,"读取存档？","读档",callback));
    }
    private static void key(Instrumentation t,Activity a,int code) {
        main(t,()->{
            Dialog dialog=(Dialog)get(a,"confirmationDialog");
            dialog.dispatchKeyEvent(new KeyEvent(KeyEvent.ACTION_DOWN,code));
            dialog.dispatchKeyEvent(new KeyEvent(KeyEvent.ACTION_UP,code));
            return null;
        });
    }
    static void run(Instrumentation t,Bundle args) {
        Bundle result=new Bundle();Activity activity=null;
        SharedPreferences settings=t.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=t.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        try {
            int[] glyph=new int[25],edge=new int[25];glyph[12]=64<<24;glyph[13]=128<<24;
            OriginalTextView.dilateCoverage(glyph,edge,5,5,1,0xffffffff);
            require((edge[12]>>>24)==128&&(edge[11]>>>24)==64&&(edge[0]>>>24)==0,"Glyph outline blurred or accumulated alpha instead of max dilation");
            require(settings.edit().putBoolean("skip_confirmation",false).putBoolean("skip_confirm_6",false).putBoolean("skip_confirm_7",false).commit(),"Cannot configure confirmations");
            activity=t.startActivitySync(new Intent(t.getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));Activity a=activity;
            await(()->(Boolean)main(t,()->get(get(a,"titleMenu"),"inputEnabled")),120000);
            int[] confirmed={0};Function0<Unit> callback=()->{confirmed[0]++;return Unit.INSTANCE;};
            open(t,a,6,callback);OriginalMenu ordinary=ready(t,a);
            Dialog d=(Dialog)main(t,()->get(a,"confirmationDialog"));
            require((d.getWindow().getAttributes().flags&android.view.WindowManager.LayoutParams.FLAG_DIM_BEHIND)==0,"System dim changed original artwork");
            require(ordinary.getUseNormalAlphaHitTest(),"Confirmation alpha hit test disabled");
            require(ordinary.getKeyboardSelectedAction()==1,"LOAD keyboard focus did not start at YES");
            main(t,()->{ordinary.setInputEnabled(false);return null;});
            key(t,a,KeyEvent.KEYCODE_DPAD_RIGHT);key(t,a,KeyEvent.KEYCODE_ENTER);
            require(ordinary.getKeyboardSelectedAction()==1&&confirmed[0]==0,"Gated confirmation accepted a key");
            main(t,()->{ordinary.setInputEnabled(true);return null;});
            key(t,a,KeyEvent.KEYCODE_DPAD_RIGHT);require(ordinary.getKeyboardSelectedAction()==2,"RIGHT did not select NO");
            key(t,a,KeyEvent.KEYCODE_DPAD_RIGHT);require(ordinary.getKeyboardSelectedAction()==2,"RIGHT incorrectly toggled YES/NO");
            key(t,a,KeyEvent.KEYCODE_DPAD_LEFT);require(ordinary.getKeyboardSelectedAction()==1,"LEFT did not select YES");
            screenshot(t,args.getString("confirm_prefix")+"-load.png");
            action(t,a,4);require(settings.getBoolean("skip_confirm_6",false),"LOAD checkbox did not set its own preference");
            require(!settings.getBoolean("skip_confirm_7",false),"LOAD checkbox changed QUICKLOAD");
            action(t,a,5);require(!settings.getBoolean("skip_confirm_6",true),"LOAD checkbox did not clear");
            require(ordinary.getKeyboardSelectedAction()==1,"Checkbox refresh lost keyboard focus");
            key(t,a,KeyEvent.KEYCODE_DPAD_RIGHT);key(t,a,KeyEvent.KEYCODE_ENTER);
            await(()->main(t,()->get(a,"confirmationDialog"))==null,10000);
            require(confirmed[0]==0,"Keyboard cancel executed load");
            open(t,a,7,callback);ready(t,a);screenshot(t,args.getString("confirm_prefix")+"-quick.png");
            key(t,a,KeyEvent.KEYCODE_DPAD_RIGHT);key(t,a,KeyEvent.KEYCODE_DPAD_LEFT);key(t,a,KeyEvent.KEYCODE_ENTER);
            await(()->main(t,()->get(a,"confirmationDialog"))==null,10000);
            require(confirmed[0]==1,"Keyboard YES did not execute exactly once");
            require(settings.edit().putBoolean("skip_confirm_6",true).commit(),"Cannot set skip fixture");
            open(t,a,6,callback);require(confirmed[0]==2&&main(t,()->get(a,"confirmationDialog"))==null,"LOAD skip setting was ignored");
            open(t,a,7,callback);ready(t,a);key(t,a,KeyEvent.KEYCODE_SPACE);
            await(()->main(t,()->get(a,"confirmationDialog"))==null,10000);
            require(confirmed[0]==2,"QUICKLOAD incorrectly reused LOAD skip setting or SPACE failed to cancel");
            require(settings.edit().putBoolean("skip_confirm_6",false).commit(),"Cannot reset skip fixture");
            open(t,a,6,()->{try {invoke(a,"loadCheckpoint",new Class<?>[]{int.class},1);return Unit.INSTANCE;}catch(Exception e){throw new RuntimeException(e);}});
            action(t,a,1);await(()->main(t,()->get(a,"restorePc"))==null&&main(t,()->get(a,"currentPc"))!=null,120000);
            require(saves.getAll().equals(oldSaves),"Confirmation/read altered original saves");
            result.putString("stream","ORIGINAL_CONFIRMATION passed: original artwork, alpha hit, independent toggles, cancel/YES, suppression and real legacy load\n");
        }catch(Throwable e){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));result.putString("error",e.toString());}
        finally{if(activity!=null){Activity a=activity;t.runOnMainSync(a::finish);t.waitForIdleSync();}AutoSaveMarkerScenario.restore(settings,oldSettings);AutoSaveMarkerScenario.restore(saves,oldSaves);}
        t.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static void screenshot(Instrumentation t,String name)throws Exception {try(FileOutputStream out=new FileOutputStream(new File(t.getTargetContext().getExternalFilesDir(null),name))){t.getUiAutomation().takeScreenshot().compress(Bitmap.CompressFormat.PNG,100,out);}}
}
