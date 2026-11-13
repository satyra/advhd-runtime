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

/** Real resource animation waits, driven only through the Android picture input. */
final class PureAnimationScenario {
    static void run(Instrumentation test,Bundle args) {
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> beforeSettings=new HashMap<>(settings.getAll()),beforeSaves=new HashMap<>(saves.getAll());
        String phase=args.getString("pure_phase","prepare"),kind=args.getString("pure_kind"),version=args.getString("pure_journal_version","J2");
        boolean cold=phase.equals("cold"),natural=phase.equals("natural"),success=false;
        File fixture=new File(test.getTargetContext().getFilesDir(),"round97-pure-"+kind+"-fixture");
        Activity activity=null;Bundle result=new Bundle();
        try {
            activity=launch(test);final Activity current=activity;
            if(cold)require(fixture.isDirectory(),"Pure cold fixture absent");
            else {
                require(!fixture.exists(),"Pure fixture already exists");
                require(!saves.contains("slot_90_pc")&&!saves.contains("slot_89_pc"),"Pure QA slots occupied");
                Files.createDirectory(fixture.toPath());
                for(File source:((File)get(current,"gameRoot")).listFiles())
                    if(source.isFile()&&!source.getName().equals("AdvHD.cmv")&&!source.getName().equals("Rio.arc"))
                        Files.createSymbolicLink(new File(fixture,source.getName()).toPath(),source.toPath());
                Files.copy(new File(args.getString("pure_opening_archive")).toPath(),new File(fixture,"AdvHD.cmv").toPath(),StandardCopyOption.COPY_ATTRIBUTES);
                Files.copy(new File(args.getString("pure_calls_archive")).toPath(),new File(fixture,"Rio.arc").toPath(),StandardCopyOption.COPY_ATTRIBUTES);
            }
            field("gameRoot").set(current,fixture);
            if(cold)test.runOnMainSync(()->invoke(current,"loadCheckpoint",new Class<?>[]{int.class},90));
            else test.runOnMainSync(()->invoke(current,"startOpening",new Class<?>[]{Integer.class,String.class,String.class,int.class},null,"CO_01","",0));
            int activePc=Integer.parseInt(args.getString("pure_active_pc"));
            await(test,current,()->Boolean.TRUE.equals(get(current,"animationWait"))&&Integer.valueOf(activePc).equals(get(current,"currentPc"))&&get(current,"waitId")!=null&&ready(current),120000);
            checkActive(current,activePc,version);
            if(cold)checkHash(current,saves,fixture,90);
            else if(!natural)save(test,current,saves,fixture,90,"B:",version);
            Object activeWait=get(current,"waitId");int frozen=hash((Bitmap)get(current,"checkpointImage"));
            int first=liveHash(test,current);Thread.sleep(160);int second=liveHash(test,current);
            require(first!=second,"Pure wait did not animate");
            require(activeWait.equals(get(current,"waitId")),"Pure wait changed without input");
            require(frozen==hash((Bitmap)get(current,"checkpointImage")),"Pure animation overwrote frozen publication frame");
            Thread.sleep(640);
            long began=SystemClock.uptimeMillis();
            if(!natural) {
                test.runOnMainSync(()->((ImageView)get(current,"background")).performClick());
                require(!Boolean.TRUE.equals(get(current,"animationWait")),"Picture click did not consume animation input");
                // The replacement registration is non-input. Another picture click must
                // not request completion of the next segment or replay.
                test.runOnMainSync(()->((ImageView)get(current,"background")).performClick());
            }
            if(kind.equals("infinite")) {
                Thread.sleep(17500);
                test.runOnMainSync(()->{
                    require(Boolean.TRUE.equals(get(current,"running")),"Infinite animation stopped or failed after the old frame budget");
                    require(!Boolean.TRUE.equals(get(current,"animationWait"))&&get(current,"waitId")==null,"Infinite replacement unexpectedly accepted another input or published text");
                    require(Integer.valueOf(activePc).equals(get(current,"currentPc"))&&((TextView)get(current,"subtitle")).getVisibility()==View.INVISIBLE,"Infinite loop reached text");
                    require(nonblack(((BitmapDrawable)((ImageView)get(current,"background")).getDrawable()).getBitmap()),"Infinite loop lost resource pixels");
                });
                java.util.Set<Integer> samples=new java.util.HashSet<>();StringBuilder sequence=new StringBuilder();
                android.util.Log.i("AdvHDQA","infinite motion window begin");
                for(int index=0;index<21;index++) {int value=liveHash(test,current);samples.add(value);sequence.append(value).append(',');Thread.sleep(100);}
                android.util.Log.i("AdvHDQA","infinite motion window end distinct="+samples.size()+" hashes="+sequence);
                require(samples.size()>1,"Infinite subsequent replay stopped moving throughout a two-second window");
                require(!Boolean.TRUE.equals(get(current,"animationWait"))&&get(current,"waitId")==null&&Boolean.TRUE.equals(get(current,"running")),"Infinite motion sample changed input eligibility or stopped");
                if(cold)require(saves.getAll().equals(beforeSaves),"Infinite cold load changed persisted saves");
                result.putString("stream","PURE_INFINITE "+phase+" active="+activePc+" no text/input rearm after first click; real frames still move beyond 17.5 seconds, then explicitly stopped.\n");success=true;
            } else {
            int afterPc=Integer.parseInt(args.getString("pure_after_pc"));String afterScript=args.getString("pure_after_script","CO_01");
            await(test,current,()->!Boolean.TRUE.equals(get(current,"animationWait"))&&Integer.valueOf(afterPc).equals(get(current,"currentPc"))&&afterScript.equals(get(current,"currentScript"))&&get(current,"waitId")!=null&&(natural||ready(current)),120000);
            long elapsed=SystemClock.uptimeMillis()-began;
            long min=Long.parseLong(args.getString(natural?"pure_natural_min_ms":"pure_input_min_ms","0"));
            long max=Long.parseLong(args.getString(natural?"pure_natural_max_ms":"pure_input_max_ms","120000"));
            require(elapsed>=min&&elapsed<=max,"Pure completion timing differs: "+elapsed+" expected "+min+".."+max);
            Bitmap finalFrame=natural?((BitmapDrawable)((ImageView)get(current,"background")).getDrawable()).getBitmap():(Bitmap)get(current,"checkpointImage");
            require(nonblack(finalFrame),"Pure final frame contains no real resource pixels");
            int finalHash=hash(finalFrame);
            Object afterWait=get(current,"waitId");Thread.sleep(250);
            require(afterWait.equals(get(current,"waitId")),"Animation completion consumed the following text wait");
            if(!natural) {
                require(((String)get(current,"checkpointJournal")).matches("(?s).*ap:[0-9]+=true.*"),"Completed journal lost accepted animation input");
                if(cold)checkHash(current,saves,fixture,89);else save(test,current,saves,fixture,89,"T:",version);
                if(cold) {
                    test.runOnMainSync(()->{invoke(current,"clearOpening",new Class<?>[0]);invoke(current,"loadCheckpoint",new Class<?>[]{int.class},89);});
                    await(test,current,()->Integer.valueOf(afterPc).equals(get(current,"currentPc"))&&afterScript.equals(get(current,"currentScript"))&&get(current,"waitId")!=null&&ready(current),120000);
                    checkHash(current,saves,fixture,89);
                    require(saves.getAll().equals(beforeSaves),"Pure cold load changed persisted saves");
                }
            }
            await(test,current,()->get(current,"textReveal")==null,30000);
            test.runOnMainSync(()->((TextView)get(current,"subtitle")).performClick());
            await(test,current,()->Integer.valueOf(2323).equals(get(current,"currentPc"))&&"CO_01".equals(get(current,"currentScript"))&&get(current,"waitId")!=null,10000);
            Object nextWait=get(current,"waitId");Thread.sleep(250);
            require(nextWait.equals(get(current,"waitId"))&&Integer.valueOf(2323).equals(get(current,"currentPc")),"One after-text click advanced more than one page");
            result.putString("stream","PURE_ANIMATION "+kind+" "+phase+" active="+activePc+" after="+afterScript+":"+afterPc+" elapsedMs="+elapsed+" finalHash="+finalHash+"; independent picture input, frozen full hashes/JPEG, and following text wait passed.\n");success=true;
            }
        }catch(Throwable error){result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(error));result.putString("error",error.toString());}
        finally {
            if(activity!=null){final Activity current=activity;test.runOnMainSync(()->{invoke(current,"clearOpening",new Class<?>[0]);current.finish();});test.waitForIdleSync();}
            AutoSaveMarkerScenario.restore(settings,beforeSettings);
            if(!phase.equals("prepare")||!success)AutoSaveMarkerScenario.restore(saves,beforeSaves);
            if(!phase.equals("prepare")||!success)remove(fixture);
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static boolean ready(Activity a){return !Boolean.TRUE.equals(get(a,"restoringJournal"))&&get(a,"checkpointImage")!=null&&!((String)get(a,"checkpointJournal")).isEmpty();}
    private static void checkActive(Activity a,int pc,String version){require(!Boolean.TRUE.equals(get(a,"animationWaitLegacy")),"New pure wait classified legacy");require(((TextView)get(a,"subtitle")).getVisibility()==View.INVISIBLE,"Pure wait showed text");CheckpointJournalAssertions.boundary((String)get(a,"checkpointJournal"),version,"B:CO_01:"+pc+":"+get(a,"waitId"));}
    private static void save(Instrumentation t,Activity a,SharedPreferences s,File f,int slot,String boundary,String version)throws Exception{t.runOnMainSync(()->invoke(a,"saveCheckpoint",new Class<?>[]{int.class},slot));require(s.getInt("slot_"+slot+"_pc",-1)==(Integer)get(a,"currentPc"),"Pure save missing");String j=s.getString("slot_"+slot+"_journal","");CheckpointJournalAssertions.boundary(j,version,boundary+get(a,"currentScript")+":"+get(a,"currentPc")+":"+get(a,"waitId"));Files.write(new File(f,"slot-"+slot+".hash").toPath(),Integer.toString(hash((Bitmap)get(a,"checkpointImage"))).getBytes(java.nio.charset.StandardCharsets.UTF_8));thumbnail(a,s,slot);}
    private static void checkHash(Activity a,SharedPreferences s,File f,int slot)throws Exception{int expected=Integer.parseInt(new String(Files.readAllBytes(new File(f,"slot-"+slot+".hash").toPath()),java.nio.charset.StandardCharsets.UTF_8));require(hash((Bitmap)get(a,"checkpointImage"))==expected,"Pure restored full frame differs slot"+slot);String savedVersion=s.getString("slot_"+slot+"_journal","").split(";",2)[0];require(((String)get(a,"checkpointJournal")).startsWith(savedVersion+";"),"Existing journal session changed version during replay or live continuation");thumbnail(a,s,slot);}
    private static void thumbnail(Activity a,SharedPreferences s,int slot){Bitmap scaled=Bitmap.createScaledBitmap((Bitmap)get(a,"checkpointImage"),160,90,true);ByteArrayOutputStream bytes=new ByteArrayOutputStream();require(scaled.compress(Bitmap.CompressFormat.JPEG,80,bytes),"JPEG compression failed");scaled.recycle();require(android.util.Base64.encodeToString(bytes.toByteArray(),android.util.Base64.NO_WRAP).equals(s.getString("slot_"+slot+"_thumbnail",null)),"Pure JPEG thumbnail differs");}
    private static int liveHash(Instrumentation t,Activity a){int[] h={0};t.runOnMainSync(()->h[0]=hash(((BitmapDrawable)((ImageView)get(a,"background")).getDrawable()).getBitmap()));return h[0];}
    private static boolean nonblack(Bitmap b){int[] p=new int[b.getWidth()*b.getHeight()];b.getPixels(p,0,b.getWidth(),0,0,b.getWidth(),b.getHeight());for(int c:p)if((c&0x00ffffff)!=0)return true;return false;}
    private static int hash(Bitmap b){int[] p=new int[b.getWidth()*b.getHeight()];b.getPixels(p,0,b.getWidth(),0,0,b.getWidth(),b.getHeight());return Arrays.hashCode(p);}
    private static Activity launch(Instrumentation t){return t.startActivitySync(new Intent(t.getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));}
    private static Field field(String n)throws ReflectiveOperationException{Field f=MainActivity.class.getDeclaredField(n);f.setAccessible(true);return f;}
    private static Object get(Activity a,String n){try{return field(n).get(a);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}}
    private static Object invoke(Activity a,String n,Class<?>[] types,Object...args){try{Method m=MainActivity.class.getDeclaredMethod(n,types);m.setAccessible(true);return m.invoke(a,args);}catch(ReflectiveOperationException e){throw new RuntimeException(e);}}
    private interface Check{boolean ready();}
    private static void await(Instrumentation t,Activity a,Check check,long timeout)throws Exception{long end=SystemClock.uptimeMillis()+timeout;boolean[] ok={false};do{t.runOnMainSync(()->ok[0]=check.ready());if(ok[0])return;String status=((TextView)get(a,"status")).getText().toString();require(!status.contains("Probe failed")&&!status.contains("\u8f93\u5165\u5931\u8d25")&&!status.contains("\u8bfb\u6863\u5931\u8d25"),status);Thread.sleep(25);}while(SystemClock.uptimeMillis()<end);throw new AssertionError("Pure wait timed out pc="+get(a,"currentPc")+" status="+((TextView)get(a,"status")).getText());}
    private static void remove(File f){try{if(f.exists())try(java.util.stream.Stream<java.nio.file.Path> paths=Files.walk(f.toPath())){for(java.nio.file.Path p:(Iterable<java.nio.file.Path>)paths.sorted(Comparator.reverseOrder())::iterator)Files.delete(p);}}catch(java.io.IOException e){throw new RuntimeException(e);}}
    private static void require(boolean value,String message){if(!value)throw new AssertionError(message);}
}
