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
import java.nio.file.LinkOption;
import java.nio.file.StandardCopyOption;
import java.util.Arrays;
import java.util.Comparator;
import java.util.HashMap;
import java.util.Map;

/** Constructed callback scripts; resource links remain read-only. */
final class CallbackInputScenario {
    private static final String OWNERSHIP_MARKER=".advhd-callback-fixture";
    private static final String EXISTING_FIXTURE="Callback fixture directory already exists";

    static void run(Instrumentation test, Bundle args) {
        Bundle result=new Bundle();Activity[] active={null};
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        boolean textPna=args.containsKey("text_pna_callback"),pnaWaits=args.containsKey("pna_waits_callback");
        boolean textAnimation=args.containsKey("text_animation_callback"),animationWaits=args.containsKey("animation_waits_callback");
        boolean animationInput=args.containsKey("animation_input_callback"),earlyAnimation=args.containsKey("animation_early_input");
        int callbackPc=textPna||pnaWaits?53:41;
        boolean movie=args.containsKey("movie_callback"),auto=args.containsKey("autoremove_callback"),timer=args.containsKey("timer_callback")||pnaWaits,textTimer=args.containsKey("text_timer_callback")||textPna;
        String phase=args.getString("callback_journal_phase","");
        boolean prepare=phase.equals("prepare"),cold=phase.equals("cold");
        File fixture=new File(test.getTargetContext().getFilesDir(),animationInput?"animation-early-callback-input-fixture":textAnimation?"text-animation-callback-input-fixture":animationWaits?"animation-waits-callback-input-fixture":movie?"movie-callback-input-fixture":textPna?"pna-text-callback-input-fixture":pnaWaits?"pna-waits-callback-input-fixture":textTimer?"pna-text-timer-input-fixture":timer?"pna-timer-input-fixture":auto?"pna-autoremove-input-fixture":"pna-callback-input-fixture");
        File ownership=new File(fixture,OWNERSHIP_MARKER);
        boolean ownsFixture=false;
        boolean expectExisting=prepare&&args.containsKey("callback_existing_fixture");
        byte[] existingMarker=null;
        boolean refusedExisting=false;
        try {
            active[0]=launch(test);Activity target=active[0];
            if(cold) {
                require(Files.isDirectory(fixture.toPath(),LinkOption.NOFOLLOW_LINKS),"Cold callback fixture is absent");
                ownsFixture=Files.isRegularFile(ownership.toPath(),LinkOption.NOFOLLOW_LINKS);
            }
            else {
                if(expectExisting)existingMarker=Files.readAllBytes(ownership.toPath());
                require(!Files.exists(fixture.toPath(),LinkOption.NOFOLLOW_LINKS),EXISTING_FIXTURE);
                require(!saves.contains("slot_90_pc")&&!saves.contains("slot_89_pc"),"Callback test slots are occupied");
                File original=(File)get(target,"gameRoot");Files.createDirectory(fixture.toPath());
                ownsFixture=true;
                Files.createFile(ownership.toPath());
                for(File resource:original.listFiles())if(resource.isFile()&&!resource.getName().startsWith(".")&&!resource.getName().equals("AdvHD.cmv")&&!resource.getName().equals("Rio.arc"))
                    Files.createSymbolicLink(new File(fixture,resource.getName()).toPath(),resource.toPath());
                Files.copy(new File(args.getString("callback_opening_archive")).toPath(),new File(fixture,"AdvHD.cmv").toPath(),StandardCopyOption.COPY_ATTRIBUTES);
                Files.copy(new File(args.getString("callback_calls_archive")).toPath(),new File(fixture,"Rio.arc").toPath(),StandardCopyOption.COPY_ATTRIBUTES);
            }
            field("gameRoot").set(target,fixture);
            if(!cold) {
                test.runOnMainSync(()->invoke(target,"startOpening",new Class<?>[]{Integer.class,String.class,String.class,int.class},null,"CO_01","",0));
                if(animationInput)prepareAnimationInput(test,target,saves,fixture);
                else if(textAnimation||animationWaits)prepareAnimation(test,target,saves,fixture,textAnimation,earlyAnimation);
                else if(textTimer) {
                    boundary(test,target,2278,"CO_01",null);Object originalWait=get(target,"waitId");
                    // Let the original four-second timer become ready while its
                    // pre-existing T is pending; only input may consume that T.
                    Thread.sleep(4500);
                    require(originalWait.equals(get(target,"waitId"))&&Integer.valueOf(2278).equals(get(target,"currentPc"))&&"CO_01".equals(get(target,"currentScript")),"Ready timer consumed its pending source T without input");
                    await(test,target,()->get(target,"textReveal")==null,30000);click(test,target);
                    boundary(test,target,callbackPc,"CALLBACK_TEST",null);
                    await(test,target,()->get(target,"textReveal")==null,30000);click(test,target);returned(test,target);
                } else if(timer) {
                    boundary(test,target,callbackPc,"CALLBACK_TEST",null);
                    await(test,target,()->get(target,"textReveal")==null,30000);click(test,target);
                    await(test,target,()->Integer.valueOf(2278).equals(get(target,"currentPc"))&&"CO_01".equals(get(target,"currentScript"))&&get(target,"waitId")!=null,10000);
                } else if(auto)prepareAuto(test,target,saves);
                else prepareCallback(test,target,saves,movie?300000:120000,movie?fixture:null);
                if(movie)recordMovieOracles(target,saves,fixture);
            }
            if(!prepare&&!timer&&!textTimer) {
                // Restart Activity before loading: no live callback stack may help replay.
                close(test,active[0]);active[0]=launch(test);field("gameRoot").set(active[0],fixture);
                if(animationInput) {
                    restoreAnimationInput(test,active,saves,fixture);
                    if(cold)require(saves.getAll().equals(oldSaves),"Animation input cold replay changed persistent save records");
                    result.putString("stream","ANIMATION_INPUT cold active T90 and completed source T89 full hashes/JPEG thumbnails matched; one early click returned directly to CO_01 PC2278 without W.\n");
                } else if(textAnimation||animationWaits) {
                    restoreAnimation(test,active,saves,fixture,textAnimation,earlyAnimation);
                    if(cold)require(saves.getAll().equals(oldSaves),"Animation cold replay changed persistent save records");
                    result.putString("stream","ANIMATION_CALLBACK cold journal, full frozen boundary hashes/JPEG thumbnails and exact click counts passed; "+(textAnimation?"running source T restored before callback T":"competing animation waits restored callback T")+".\n");
                } else if(args.containsKey("legacy_sample_negative")) {
                    rejectLegacySample(test,active[0],saves);
                    result.putString("stream","LEGACY_SAMPLE_REJECTED before native playback\n");
                } else if(auto)restoreAuto(test,active[0],saves);
                else {
                    if(movie&&args.containsKey("movie_frame_error")) {
                        rejectMovieFrame(test,active[0],args.getString("movie_frame_error"));
                        result.putString("stream","MOVIE_FRAME_REJECTED "+args.getString("movie_frame_error")+"\n");
                    } else {
                        if(args.containsKey("callback_negative"))rejectCorruption(test,active[0],saves,fixture);
                        restoreCallback(test,active[0],saves,90,false,movie?fixture:null);
                        if(!args.containsKey("callback_restore_t_only")) {
                            close(test,active[0]);active[0]=launch(test);field("gameRoot").set(active[0],fixture);
                            restoreCallback(test,active[0],saves,89,true,movie?fixture:null);
                        }
                    }
                }
            }
            if(prepare&&(textAnimation||animationWaits||animationInput))result.putString("stream",(animationInput?"ANIMATION_INPUT":"ANIMATION_CALLBACK")+" prepared persisted full boundary hashes/JPEG thumbnails for external force-stop.\n");
            if(!result.containsKey("stream"))result.putString("stream",textPna?"Pending CO_01 PC2278 T survived its ready PNA callback for 4.5s; click1 entered CALLBACK_TEST PC53 and click2 returned directly to CO_01 PC2323 without W.\n":pnaWaits?"Competing old/new PNA waits dispatched CALLBACK_TEST PC53 first; one click returned to CO_01 PC2278.\n":textTimer?"Pending CO_01 PC2278 T survived its ready four-second timer; click1 entered CALLBACK_TEST PC"+callbackPc+" and click2 returned directly to CO_01 PC2323 without W.\n":timer?"Original timer callback entered CALLBACK_TEST PC"+callbackPc+" after the timed source wait; one click returned to CO_01 PC2278.\n":(auto?"AUTOREMOVE":"CALLBACK_TEST")+" journal "+(prepare?"prepared persisted snapshots for external force-stop":cold?"restored after external force-stop and Activity restarts":"saved and restored across Activity restarts")+"; "+(auto||args.containsKey("callback_restore_t_only")?"T replay":"T/W replay")+", frozen snapshot thumbnails, click count, original story return and marker rejection passed.\n");
        }catch(Throwable error){
            refusedExisting=error instanceof AssertionError&&EXISTING_FIXTURE.equals(error.getMessage());
            result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(error));
            result.putString("error",error.toString());
        }
        finally {
            if(active[0]!=null)close(test,active[0]);
            AutoSaveMarkerScenario.restore(settings,oldSettings);
            if(!prepare||result.containsKey("error"))AutoSaveMarkerScenario.restore(saves,oldSaves);
            require(settings.getAll().equals(oldSettings)&&(prepare||saves.getAll().equals(oldSaves)),"Callback QA did not restore original player data");
            if(ownsFixture&&((!prepare&&!movie)||result.containsKey("error")))removeFixture(fixture);
        }
        if(expectExisting&&existingMarker!=null&&refusedExisting) {
            try {
                require(Arrays.equals(existingMarker,Files.readAllBytes(ownership.toPath()))
                        &&Files.isRegularFile(new File(fixture,"AdvHD.cmv").toPath())
                        &&Files.isRegularFile(new File(fixture,"Rio.arc").toPath()),
                        "Repeated prepare damaged the original callback fixture");
                result.remove("error");
                result.putString("stream","CALLBACK_FIXTURE_RETAINED repeated prepare left the existing fixture available for cold replay.\n");
            }catch(java.io.IOException error){throw new RuntimeException(error);}
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static void prepareAnimationInput(Instrumentation test,Activity target,SharedPreferences saves,File fixture)throws Exception {
        boundary(test,target,24,"CALLBACK_TEST","Callback");
        save(test,target,saves,90);recordAnimationHash(target,fixture,90);rejectMarker(test,target,saves);
        interruptAnimationInput(test,target);
        save(test,target,saves,89);recordAnimationHash(target,fixture,89);
    }
    private static void interruptAnimationInput(Instrumentation test,Activity target)throws Exception {
        requireText(target,"Callback");
        require(get(target,"textReveal")==null,"Early animation input was intercepted by glyph reveal");
        int before=hash(image(target,null));long began=SystemClock.uptimeMillis();
        click(test,target);
        await(test,target,()->Integer.valueOf(2278).equals(get(target,"currentPc"))&&"CO_01".equals(get(target,"currentScript"))&&get(target,"waitId")!=null&&journalReady(target),3000);
        require(SystemClock.uptimeMillis()-began<3000,"Early animation input waited for its natural eight-second ending");
        require(before!=hash(image(target,null)),"Early input did not publish the animation completion frame");
        Object wait=get(target,"waitId");Thread.sleep(350);
        require(wait.equals(get(target,"waitId"))&&Integer.valueOf(2278).equals(get(target,"currentPc")),"Early animation input created an extra wait or consumed the source T");
        android.util.Log.i("AdvHDQA","One early animation click returned directly to CO_01 PC2278 in "+(SystemClock.uptimeMillis()-began)+"ms without callback W");
    }
    private static void restoreAnimationInput(Instrumentation test,Activity[] active,SharedPreferences saves,File fixture)throws Exception {
        Activity target=active[0];load(test,target,90);boundary(test,target,24,"CALLBACK_TEST","Callback");
        requireAnimationHash(target,saves,fixture,90);interruptAnimationInput(test,target);
        requireAnimationHash(target,saves,fixture,89);
        close(test,target);active[0]=launch(test);field("gameRoot").set(active[0],fixture);
        load(test,active[0],89);boundary(test,active[0],2278,"CO_01",null);
        requireAnimationHash(active[0],saves,fixture,89);Object wait=get(active[0],"waitId");Thread.sleep(350);
        require(wait.equals(get(active[0],"waitId")),"Completed animation cold replay consumed the source T");
    }
    private static void prepareAnimation(Instrumentation test,Activity target,SharedPreferences saves,File fixture,boolean text,boolean early)throws Exception {
        if(text) {
            boundary(test,target,2278,"CO_01",null);Object wait=get(target,"waitId");
            save(test,target,saves,89);recordAnimationHash(target,fixture,89);
            int frozen=hash(image(target,"checkpointImage"));Thread.sleep(early?3000:4500);
            require(wait.equals(get(target,"waitId"))&&Integer.valueOf(2278).equals(get(target,"currentPc")),"Ready animation callback consumed its pending source T");
            require(frozen==hash(image(target,"checkpointImage")),"Running animation changed the source T boundary image");
            await(test,target,()->get(target,"textReveal")==null,30000);
            if(early)clickDuringNewAnimation(test,target);else click(test,target);
        }
        boundary(test,target,79,"CALLBACK_TEST",null);
        save(test,target,saves,90);recordAnimationHash(target,fixture,90);rejectMarker(test,target,saves);
        requireBlackMargin(image(target,"checkpointImage"),text?80:40);
        Object wait=get(target,"waitId");int frozen=hash(image(target,"checkpointImage"));Thread.sleep(350);
        require(wait.equals(get(target,"waitId"))&&frozen==hash(image(target,"checkpointImage")),"Callback T boundary changed without input");
        await(test,target,()->get(target,"textReveal")==null,30000);click(test,target);
        if(text)returned(test,target);
        else boundary(test,target,2278,"CO_01",null);
    }
    private static void restoreAnimation(Instrumentation test,Activity[] active,SharedPreferences saves,File fixture,boolean text,boolean early)throws Exception {
        Activity target=active[0];
        if(text) {
            load(test,target,89);boundary(test,target,2278,"CO_01",null);
            requireAnimationHash(target,saves,fixture,89);Object wait=get(target,"waitId");
            Thread.sleep(early?3000:4500);
            require(wait.equals(get(target,"waitId"))&&Integer.valueOf(2278).equals(get(target,"currentPc")),"Cold running source T was consumed by the ready callback");
            requireAnimationHash(target,saves,fixture,89);
            await(test,target,()->get(target,"textReveal")==null,30000);
            if(early)clickDuringNewAnimation(test,target);else click(test,target);
            boundary(test,target,79,"CALLBACK_TEST",null);requireAnimationHash(target,saves,fixture,90);
            await(test,target,()->get(target,"textReveal")==null,30000);click(test,target);returned(test,target);
            close(test,target);active[0]=launch(test);field("gameRoot").set(active[0],fixture);
        }
        Activity callback=active[0];
        load(test,callback,90);boundary(test,callback,79,"CALLBACK_TEST",null);
        requireAnimationHash(callback,saves,fixture,90);requireBlackMargin(image(callback,"checkpointImage"),text?80:40);
        await(test,callback,()->get(callback,"textReveal")==null,30000);click(test,callback);
        if(text)returned(test,callback);else boundary(test,callback,2278,"CO_01",null);
    }
    private static void clickDuringNewAnimation(Instrumentation test,Activity target)throws Exception {
        int before=hash(image(target,null));Thread.sleep(100);
        require(before!=hash(image(target,null)),"Early old-text input did not observe a running new animation after its two-second callback");
        require(Integer.valueOf(2278).equals(get(target,"currentPc"))&&"CO_01".equals(get(target,"currentScript")),"New animation had already published callback T before early input");
        click(test,target);Thread.sleep(100);
        require(!("CALLBACK_TEST".equals(get(target,"currentScript"))&&Integer.valueOf(79).equals(get(target,"currentPc"))),"Old-text click prematurely completed the new animation");
        android.util.Log.i("AdvHDQA","Early old-text click observed live new-animation motion and did not immediately publish CALLBACK_TEST PC79");
    }
    private static void recordAnimationHash(Activity target,File fixture,int slot)throws Exception {
        Files.write(new File(fixture,"animation-slot-"+slot+".hash").toPath(),Integer.toString(hash(image(target,"checkpointImage"))).getBytes(java.nio.charset.StandardCharsets.UTF_8));
    }
    private static void requireAnimationHash(Activity target,SharedPreferences saves,File fixture,int slot)throws Exception {
        int expected=Integer.parseInt(new String(Files.readAllBytes(new File(fixture,"animation-slot-"+slot+".hash").toPath()),java.nio.charset.StandardCharsets.UTF_8));
        require(hash(image(target,"checkpointImage"))==expected,"Restored animation boundary full-image hash differs for slot "+slot);
        requireThumbnail(target,saves,slot);
    }
    private static void requireBlackMargin(Bitmap image,int width) {
        int[] pixels=new int[width*image.getHeight()];image.getPixels(pixels,0,width,0,0,width,image.getHeight());
        for(int pixel:pixels)require(pixel==0xff000000,"Animation final black margin differs");
        if(width==40) {
            image.getPixels(pixels,0,width,width,0,width,image.getHeight());boolean visible=false;
            for(int pixel:pixels)if(pixel!=0xff000000){visible=true;break;}
            require(visible,"Old animation layer disappeared behind the new layer");
        }
    }
    private static void prepareCallback(Instrumentation test,Activity target,SharedPreferences saves,long timeout,File movieFixture)throws Exception {
        boundary(test,target,24,"CALLBACK_TEST","Callback",timeout);
        save(test,target,saves,90);if(movieFixture!=null)recordMovieHash(target,movieFixture,90);String t=saves.getString("slot_90_journal","");
        rejectMarker(test,target,saves);
        Object first=get(target,"waitId");click(test,target);
        await(test,target,()->get(target,"waitId")!=null&&!first.equals(get(target,"waitId"))&&journalReady(target),10000);
        requireText(target,"");
        require(Integer.valueOf(24).equals(get(target,"currentPc"))&&"CALLBACK_TEST".equals(get(target,"currentScript")),"First callback click returned prematurely");
        require(((TextView)get(target,"subtitle")).getVisibility()==View.VISIBLE&&((TextView)get(target,"subtitle")).isClickable(),"Empty W page lost click area");
        save(test,target,saves,89);if(movieFixture!=null)recordMovieHash(target,movieFixture,89);require(!t.equals(saves.getString("slot_89_journal","")),"T and W snapshots share a journal");
        Object second=get(target,"waitId");Thread.sleep(350);require(second.equals(get(target,"waitId")),"W advanced without input");
        click(test,target);returned(test,target);
    }
    private static void restoreCallback(Instrumentation test,Activity target,SharedPreferences saves,int slot,boolean blank,File movieFixture)throws Exception {
        load(test,target,slot);boundary(test,target,24,"CALLBACK_TEST",blank?"":"Callback");
        require(saves.getString("slot_"+slot+"_journal","").equals(get(target,"checkpointJournal")),"Restored boundary journal differs");
        requireThumbnail(target,saves,slot);
        if(movieFixture!=null)requireMovieOracle(target,movieFixture,slot);
        if(!blank) {
            Object first=get(target,"waitId");click(test,target);
            await(test,target,()->get(target,"waitId")!=null&&!first.equals(get(target,"waitId"))&&journalReady(target),10000);requireText(target,"");
            require("CALLBACK_TEST".equals(get(target,"currentScript")),"Restored T skipped its W input");
        }
        click(test,target);returned(test,target);
    }
    private static void recordMovieHash(Activity target,File fixture,int slot)throws Exception {
        Files.write(new File(fixture,"movie-slot-"+slot+".hash").toPath(),Integer.toString(hash(image(target,"checkpointImage"))).getBytes(java.nio.charset.StandardCharsets.UTF_8));
    }
    private static void recordMovieOracles(Activity target,SharedPreferences saves,File fixture)throws Exception {
        for(int slot:new int[]{90,89}) {
            String journal=saves.getString("slot_"+slot+"_journal","");
            require(journal.contains("movie-result:")&&journal.contains("F1:"),"Movie callback journal omitted retained EOF frame");
            Files.write(new File(fixture,"movie-slot-"+slot+".thumbnail").toPath(),saves.getString("slot_"+slot+"_thumbnail","").getBytes(java.nio.charset.StandardCharsets.UTF_8));
        }
        android.util.Log.i("AdvHDQA","Movie callback live T90/W89 frozen image oracles persisted");
    }
    private static void requireMovieOracle(Activity target,File fixture,int slot)throws Exception {
        Bitmap scaled=Bitmap.createScaledBitmap(image(target,"checkpointImage"),160,90,true);ByteArrayOutputStream bytes=new ByteArrayOutputStream();
        require(scaled.compress(Bitmap.CompressFormat.JPEG,80,bytes),"Movie snapshot JPEG failed");scaled.recycle();
        String expected=new String(Files.readAllBytes(new File(fixture,"movie-slot-"+slot+".thumbnail").toPath()),java.nio.charset.StandardCharsets.UTF_8);
        require(expected.equals(android.util.Base64.encodeToString(bytes.toByteArray(),android.util.Base64.NO_WRAP)),"Cold movie callback image differs from live slot "+slot);
        int expectedHash=Integer.parseInt(new String(Files.readAllBytes(new File(fixture,"movie-slot-"+slot+".hash").toPath()),java.nio.charset.StandardCharsets.UTF_8));
        require(hash(image(target,"checkpointImage"))==expectedHash,"Cold movie callback full frame hash differs from live slot "+slot);
        require(get(target,"movie")==null,"Cold movie callback opened a decoder");
        android.util.Log.i("AdvHDQA","Movie callback cold image matched live slot="+slot+" hash="+hash(image(target,"checkpointImage")));
    }
    private static void rejectLegacySample(Instrumentation test,Activity target,SharedPreferences saves) {
        String journal=saves.getString("slot_90_journal",null),sample=saves.getString("slot_90_sample",null);
        require(journal!=null&&sample!=null,"Legacy negative requires an owned prepared test slot");
        require(saves.edit().putString("slot_90_journal","").putString("slot_90_sample","legacy-QA-mismatched-sample").commit(),"Cannot prepare legacy mismatch");
        try {
            String[] status={null};
            test.runOnMainSync(()->{
                invoke(target,"loadCheckpoint",new Class<?>[]{int.class},90);
                status[0]=((TextView)get(target,"status")).getText().toString();
            });
            require(status[0].contains("\u6e38\u620f\u8d44\u6e90\u4e0e\u5b58\u6863\u8bb0\u5f55\u4e0d\u5339\u914d"),"Legacy mismatched sample was not rejected: status="+status[0]+" disabled="+get(target,"dataActionsDisabled")+" pc="+saves.getInt("slot_90_pc",-1)+" journal="+saves.getString("slot_90_journal",null)+" sample="+saves.getString("slot_90_sample",null));
            require(get(target,"currentPc")==null&&get(target,"waitId")==null&&get(target,"movie")==null,"Legacy mismatch started runtime playback");
        } finally {require(saves.edit().putString("slot_90_journal",journal).putString("slot_90_sample",sample).commit(),"Cannot restore legacy negative slot");}
    }
    private static void rejectMovieFrame(Instrumentation test,Activity target,String expected)throws Exception {
        load(test,target,90);
        await(test,target,()->((TextView)get(target,"status")).getText().toString().contains(expected),180000);
        require(get(target,"currentPc")==null&&get(target,"waitId")==null,"Invalid movie frame advanced the script");
        require(get(target,"movie")==null,"Invalid movie frame opened a decoder");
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
    private static void boundary(Instrumentation test,Activity target,int pc,String script,String text)throws Exception {boundary(test,target,pc,script,text,120000);}
    private static void boundary(Instrumentation test,Activity target,int pc,String script,String text,long timeout)throws Exception {
        await(test,target,()->Integer.valueOf(pc).equals(get(target,"currentPc"))&&script.equals(get(target,"currentScript"))&&get(target,"waitId")!=null&&(text==null||get(target,"textReveal")==null)&&journalReady(target)&&!(boolean)get(target,"restoringJournal"),timeout);
        require((boolean)get(target,"callbackRequiresJournal"),"Callback journal requirement was absent");
        require(((Button)get(target,"saveButton")).isEnabled(),"Published journal left save disabled");
        if(text!=null)requireText(target,text);
    }
    private static boolean journalReady(Activity target){return !(boolean)get(target,"callbackCheckpointBlocked")&&!((String)get(target,"checkpointJournal")).isEmpty();}
    private static void save(Instrumentation test,Activity target,SharedPreferences saves,int slot)throws Exception {
        test.runOnMainSync(()->invoke(target,"saveCheckpoint",new Class<?>[]{int.class},slot));
        await(test,target,()->saves.contains("slot_"+slot+"_pc")&&get(target,"pendingPhaseSave")==null,30000);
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
        require(saves.edit().putString("slot_90_journal","J12"+journal.substring(journal.indexOf(';'))).commit(),"Cannot prepare invalid journal version");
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
