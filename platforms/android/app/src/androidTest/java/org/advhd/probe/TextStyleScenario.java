package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.os.SystemClock;
import android.text.Spanned;
import android.text.TextPaint;
import android.text.style.MetricAffectingSpan;
import android.widget.TextView;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.HashMap;
import java.util.Map;

final class TextStyleScenario {
    static void run(Instrumentation test,Bundle arguments) {
        String prefix=arguments.getString("text_style_prefix","text-style");
        boolean prepare=arguments.containsKey("text_style_prepare_only"),restore=arguments.containsKey("text_style_restore");
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        Activity activity=null;Bundle result=new Bundle();
        try {
            if(prepare)require(!saves.contains("slot_90_pc"),"Text style test slot90 is occupied");
            activity=test.startActivitySync(new Intent(test.getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity current=activity;
            test.runOnMainSync(()->{
                if(restore)invoke(current,"loadCheckpoint",new Class<?>[]{int.class},90);
                else invoke(current,"startOpening",new Class<?>[]{Integer.class,String.class,String.class,int.class},137088,"CO_01","",0);
            });
            await(()->Integer.valueOf(137088).equals(field(MainActivity.class,"currentPc").get(current)),180000);
            TextView subtitle=(TextView)field(MainActivity.class,"subtitle").get(current);
            test.runOnMainSync(()->checkSpan(current,subtitle.getText(),0,15,28,false));
            try(java.io.FileOutputStream out=new java.io.FileOutputStream(test.getTargetContext().getExternalFilesDir(null)+"/"+prefix+(restore?"-cold.png":"-native.png"))) {
                test.getUiAutomation().takeScreenshot().compress(android.graphics.Bitmap.CompressFormat.PNG,100,out);
            }
            if(prepare) {
                test.runOnMainSync(()->invoke(current,"saveCheckpoint",new Class<?>[]{int.class},90));
                require(saves.getInt("slot_90_pc",-1)==137088,"Styled page was not saved");
                result.putString("stream","Original styled CO_01 PC137088 saved in independent slot90 for external force-stop.\n");
            } else {
                test.runOnMainSync(()->{
                    Object styled=invoke(current,"styleDialogueText",new Class<?>[]{String.class,String.class},"A\ud83d\ude00B","1:3:16:700");
                    settings.edit().putInt("message_speed",1).commit();
                    invoke(current,"showDialogueText",new Class<?>[]{CharSequence.class,boolean.class},styled,false);
                    require(subtitle.getText().length()==1,"Reveal did not start at one Unicode code point");
                    require(((Spanned)subtitle.getText()).getSpans(0,1,MetricAffectingSpan.class).length==0,"Style leaked before its range");
                    invoke(current,"finishTextReveal",new Class<?>[0]);
                    checkSpan(current,subtitle.getText(),1,3,16,true);
                    settings.edit().putInt("message_speed",95).commit();
                    invoke(current,"showDialogueText",new Class<?>[]{CharSequence.class,boolean.class},styled,false);
                });
                await(()->field(MainActivity.class,"textReveal").get(current)==null,10000);
                test.runOnMainSync(()->{
                    checkSpan(current,subtitle.getText(),1,3,16,true);
                    Object plain=invoke(current,"styleDialogueText",new Class<?>[]{String.class,String.class},"Plain page","");
                    invoke(current,"showDialogueText",new Class<?>[]{CharSequence.class,boolean.class},plain,true);
                    require(((Spanned)subtitle.getText()).getSpans(0,subtitle.length(),MetricAffectingSpan.class).length==0,"Previous page style survived an empty span list");
                    subtitle.performClick();
                });
                await(()->field(MainActivity.class,"currentPc").get(current)!=null&&!Integer.valueOf(137088).equals(field(MainActivity.class,"currentPc").get(current)),10000);
                result.putString("stream",(restore?"After external force-stop, slot90 restored. ":"")+"Original CO_01 PC137088 line582 rendered UTF16 0..15 at logical28px/normal. Constructed mixed A+surrogate-pair+B retained logical16px/bold through code-point reveal, click-to-complete and natural reveal completion; an empty next-page span list cleared styling, and one click continued the native text wait.\n");
            }
        } catch(Throwable e){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e));result.putString("error",e.toString());}
        finally {
            if(activity!=null){final Activity current=activity;test.runOnMainSync(current::finish);test.waitForIdleSync();}
            if(!prepare){
                AutoSaveMarkerScenario.restore(settings,oldSettings);AutoSaveMarkerScenario.restore(saves,oldSaves);
                require(settings.getAll().equals(oldSettings)&&saves.getAll().equals(oldSaves),"Text style QA did not restore player data");
            }
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static void checkSpan(Activity activity,CharSequence text,int start,int end,int height,boolean bold) {
        try {
            require(text instanceof Spanned,"Text lost its native spans");Spanned spanned=(Spanned)text;
            MetricAffectingSpan[] spans=spanned.getSpans(0,text.length(),MetricAffectingSpan.class);
            require(spans.length==1&&spanned.getSpanStart(spans[0])==start&&spanned.getSpanEnd(spans[0])==end,"UTF16 font range changed");
            TextPaint paint=new TextPaint();spans[0].updateMeasureState(paint);
            float scale=field(MainActivity.class,"messageScale").getFloat(activity);
            require(Math.abs(paint.getTextSize()-height*scale)<.001,"Logical font height mismatch");
            require(paint.getTypeface().isBold()==bold,"Native font weight mismatch");
        }catch(ReflectiveOperationException e){throw new RuntimeException(e);}
    }
    private static Object invoke(Activity activity,String name,Class<?>[] types,Object...args){try{Method m=MainActivity.class.getDeclaredMethod(name,types);m.setAccessible(true);return m.invoke(activity,args);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}}
    private static Field field(Class<?> type,String name)throws ReflectiveOperationException{Field f=type.getDeclaredField(name);f.setAccessible(true);return f;}
    private interface Check{boolean get()throws Exception;}
    private static void await(Check check,long timeout)throws Exception{long end=SystemClock.uptimeMillis()+timeout;while(!check.get()){if(SystemClock.uptimeMillis()>end)throw new AssertionError("Timed out waiting for text style QA");Thread.sleep(30);}}
    private static void require(boolean value,String message){if(!value)throw new AssertionError(message);}
}
