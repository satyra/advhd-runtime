package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.RectF;
import android.media.MediaPlayer;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.widget.TextView;
import java.io.File;
import java.io.FileOutputStream;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.util.*;
import org.json.*;

/** Original AFTER resources; unlock flags below are explicitly seeded UI fixtures. */
final class AfterScenario {
    static final String[] SCRIPTS={"ANNA_1_12","IYO_14","CLAIRE_13","RIRI_16","GRAND_1_15"};
    static String evidenceRound="round104";
    static final int[] FIRST={813,609,1117,598,542};

    // SHA256 of exact rendered Unicode decoded independently from original Rio1 CP932.
    static final Map<String,String> ORIGINAL_TEXT_SHA=new HashMap<>();
    static {
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:813","317403152e26db128b4f901c0dd1e53effd8354ebbfb201e1ce0eacd91f1c2e0"); // original opcode PC 755
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:906","6b53b3d3e9b2982608d2774a193b83aeba3aff033acf26d9ae12637221144a02"); // original opcode PC 816
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:1009","e5a3cf28973a6a51e185f897f44a838c40c93e4aff9c7c153c4cde39af22758d"); // original opcode PC 909
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:1114","473b5bab4ac1ef2a951945e61ee14c41f2c827c6271f6d3f7316b24ef3c9a069"); // original opcode PC 1012
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:1217","4bfd7a702556eafed54558e94f0ec1262531b2abd549ed04c085bbd33743e129"); // original opcode PC 1117
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:1308","14bf630d8eacefb978110d705f1c033fa1c5db322b3c7f9bb51103e29160810c"); // original opcode PC 1220
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:1417","101545f6cf36e5de0fe2a9a288e8e46d9206219bcfc665397442a28c6e769c9c"); // original opcode PC 1311
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:1524","faa5739ab0c731ece73ffe36f1fc67048cbc088efa693d00228ef4c223871313"); // original opcode PC 1420
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:1627","36d42233cdf05d46caeac9e8bafc6df82b755bb7eb005d21b52836cf3fa381c1"); // original opcode PC 1527
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:2288","db6b167d20156c7036b14cb2f7900dae6b0acda3c6a0b99c3c686bf230166b37"); // original opcode PC 2254
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:2377","753ad2b3571d155584496a9ca2628307016443f5c40d719c19935384cad04bd3"); // original opcode PC 2291
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:2484","19be3a8ab181a2de2a22b5119d78d23b84f8d78c5cf5149406a4148a33ffb945"); // original opcode PC 2380
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:2898","01697079b52018175406773aa27428231c80486d64fea5bce1839c61b383d7ab"); // original opcode PC 2852
        ORIGINAL_TEXT_SHA.put("ANNA_1_12:3026","b5f995cfdc79a795d39982d79172db72837f0bb11d6c539289c4e9309903eca7"); // original opcode PC 2976
        ORIGINAL_TEXT_SHA.put("IYO_14:609","718556259faefbbbb9bb316989c5624aa7bf88936e6817be0baf87e1153e5f44"); // original opcode PC 539
        ORIGINAL_TEXT_SHA.put("CLAIRE_13:1117","4c9e0cf81aa364af341e9b15227f3b78ac22824e8b631c2758fe0af67cba6507"); // original opcode PC 1019
        ORIGINAL_TEXT_SHA.put("RIRI_16:598","c044ec1b757d5442b7fcd9724c3efaa7bd166b40f79e5a1596c5d73eaf8d0cac"); // original opcode PC 520
        ORIGINAL_TEXT_SHA.put("GRAND_1_15:542","a259f10466a0fc20926eadfe756401f69aa9add043dbb55602358ece2b32d3f2"); // original opcode PC 490
    }
    static final Map<String,String> ORIGINAL_SPEAKER=new HashMap<>();
    static final Map<String,Integer> ORIGINAL_LINE_ID=new HashMap<>();
    static void run(Instrumentation test, Bundle args) {
        Bundle result=new Bundle(); Activity active=null;
        SharedPreferences settings=test.getTargetContext().getSharedPreferences("player_settings",0);
        SharedPreferences saves=test.getTargetContext().getSharedPreferences("opening_checkpoint_v1",0);
        Map<String,?> oldSettings=new HashMap<>(settings.getAll()),oldSaves=new HashMap<>(saves.getAll());
        String phase=args.getString("after_phase"); boolean prepared=false;
        evidenceRound=args.getString("after_round",phase.startsWith("after_full_")?"round105":"round104");
        JSONArray observations=new JSONArray();
        try {
            if(phase.startsWith("anna_full")||phase.equals("riri_transition")) {
                File fixture=new File(test.getTargetContext().getFilesDir(),phase.equals("riri_transition")?"round104-riri-unicode-fixture.json":"round104-anna-unicode-fixture.json");
                JSONArray all=new JSONArray(new String(java.nio.file.Files.readAllBytes(fixture.toPath()),java.nio.charset.StandardCharsets.UTF_8));
                require(all.length()==(phase.equals("riri_transition")?8:467),"Incomplete independent original fixture");
                for(int i=0;i<all.length();i++){JSONObject row=all.getJSONObject(i);String key=row.getString("script")+":"+row.getInt("resume_pc");ORIGINAL_TEXT_SHA.put(key,row.getString("utf8_sha256"));ORIGINAL_SPEAKER.put(key,row.getString("speaker"));ORIGINAL_LINE_ID.put(key,row.getInt("line_id"));}
            }
            require(settings.edit().putInt("message_speed",100).putInt("effect_speed",phase.equals("riri_transition")?0:2).putBoolean("click_voice",false).commit(),"Cannot configure test");
            active=test.startActivitySync(new Intent(test.getTargetContext(),MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity a=active;
            await(()->(Boolean)main(test,()->get(get(a,"titleMenu"),"inputEnabled")),120000);
            File root=new File(test.getTargetContext().getFilesDir(),evidenceRound+"-after-root");
            require(new File(root,"Rio1.arc").isFile()&&new File(root,"Chip8.arc").isFile(),"Isolated original resource root incomplete");
            if(!phase.equals("old_opening"))main(test,()->{set(a,"gameRoot",root);return null;});
            if(phase.equals("menu")) {
                SharedPreferences.Editor clearLegacy=saves.edit();for(String key:oldSaves.keySet())if(key.startsWith("anna_completed:"))clearLegacy.remove(key);require(clearLegacy.commit(),"Cannot prepare explicit locked legacy fixture");
                seed(settings,new HashSet<>()); View gallery=open(test,a); View controls=(View)get(gallery,"controls");
                require(!enabled(info(test,a),4),"Empty explicit seed enabled AFTER entry");
                click(test,controls,4); require(info(test,a).contains("\ntitle\n"),"Locked AFTER accepted tap");
                closeGallery(test,a); seed(settings,new HashSet<>(Arrays.asList("1008"))); gallery=open(test,a);controls=(View)get(gallery,"controls");click(test,controls,4);
                require(info(test,a).contains("\nafter\n"),"AFTER entry failed");
                require(((List<?>)get(controls,"entries")).size()==8,"AFTER original eight buttons missing");
                Map<?,?> masks=(Map<?,?>)get(controls,"hitMasks");require(masks.size()==5,"Original alpha masks missing or kind1 became alpha masked");for(Object mask:masks.values()){int zero=0;for(int pixel:(int[])get(mask,"pixels"))if(pixel==0)zero++;require(zero==290,"Original AFTER alpha threshold differs: "+zero);}
                require(enabled(info(test,a),1)&&!enabled(info(test,a),2)&&!enabled(info(test,a),3)&&!enabled(info(test,a),4)&&!enabled(info(test,a),5),"Independent unlock seed mapping differs");
                String before=info(test,a);click(test,controls,2);require(before.equals(info(test,a)),"Locked character accepted tap");
                // Pixel centers inside the original transparent top-left corner.
                tap(test,controls,71.5f,111.5f);require(before.equals(info(test,a)),"Transparent original corner selected Anna");
                shot(test,a,"menu-seeded-only-1008",observations);
                click(test,controls,-1);require(info(test,a).contains("\ntitle\n"),"Ret did not return GalleryTitle");
                click(test,controls,4);click(test,controls,-2);await(()->!(Boolean)main(test,()->get(a,"settingsOpen")),10000);
                require(((View)get(a,"titleMenu")).getVisibility()==View.VISIBLE,"Title button did not return title");
            } else if(phase.equals("characters")) {
                seed(settings,new HashSet<>(Arrays.asList("1008","1009","1010","1011","1012")));
                for(int i=0;i<5;i++) {
                    View gallery=open(test,a);View controls=(View)get(gallery,"controls");click(test,controls,4);String before=info(test,a);tap(test,controls,71.5f+230*i,111.5f);require(before.equals(info(test,a)),"Transparent original corner selected character "+(i+1));click(test,controls,i+1);
                    waitText(test,a,SCRIPTS[i],FIRST[i]);shot(test,a,"first-"+SCRIPTS[i],observations);
                    main(test,()->{invoke(a,"clearOpening");invoke(a,"showTitle");return null;});
                    await(()->(Boolean)main(test,()->get(get(a,"titleMenu"),"inputEnabled")),10000);
                }
            } else if(phase.equals("riri_transition")) {
                seed(settings,new HashSet<>(Arrays.asList("1011")));View gallery=open(test,a);click(test,(View)get(gallery,"controls"),4);click(test,(View)get(gallery,"controls"),4);
                waitText(test,a,"RIRI_16",598);shot(test,a,"riri-page1",observations);main(test,()->((TextView)get(a,"subtitle")).performClick());waitText(test,a,"RIRI_16",659);shot(test,a,"riri-page2",observations);
                main(test,()->((TextView)get(a,"subtitle")).performClick());
                Set<Integer> frames=new LinkedHashSet<>();String previousStatus="";long end=SystemClock.uptimeMillis()+120000;
                while(SystemClock.uptimeMillis()<end) {
                    boolean done=(Boolean)main(test,()->Integer.valueOf(1224).equals(get(a,"currentPc"))&&get(a,"waitId")!=null&&get(a,"textReveal")==null);
                    if(done)break;
                    String sampleStatus=(String)main(test,()->((TextView)get(a,"status")).getText().toString());if(!sampleStatus.equals(previousStatus)){android.util.Log.i("AdvHDAfterQA","RIRI_SAMPLE_STATUS="+sampleStatus);previousStatus=sampleStatus;}
                    Bitmap frame=(Bitmap)main(test,()->((TextView)get(a,"status")).getText().toString().equals("\u6f14\u51fa \u00b7 PC 1021")?((android.graphics.drawable.BitmapDrawable)((android.widget.ImageView)get(a,"background")).getDrawable()).getBitmap().copy(Bitmap.Config.ARGB_8888,false):null);
                    if(frame!=null){int[] pixels=new int[frame.getWidth()*frame.getHeight()];frame.getPixels(pixels,0,frame.getWidth(),0,0,frame.getWidth(),frame.getHeight());int hash=Arrays.hashCode(pixels);if(frames.add(hash)&&frames.size()<=3){try(FileOutputStream out=new FileOutputStream(new File(test.getTargetContext().getExternalFilesDir(null),"round104-after-riri-effect8-frame"+frames.size()+".png"))){require(frame.compress(Bitmap.CompressFormat.PNG,100,out),"Cannot save effect8 frame");}}frame.recycle();}
                    Thread.sleep(20);
                }
                require(frames.size()>=3,"Riri original PC1021 effect8 did not expose distinct intermediate frames: "+frames.size());observations.put(new JSONObject().put("effect8_original_pc",1021).put("distinct_applied_cpu_frame_count",frames.size()).put("applied_cpu_frame_hashes",new JSONArray(frames)));waitText(test,a,"RIRI_16",1224);shot(test,a,"riri-page3-after-effect8",observations);
                for(int pc:new int[]{1508,1776,1912,2359,2454}){main(test,()->((TextView)get(a,"subtitle")).performClick());waitText(test,a,"RIRI_16",pc);shot(test,a,"riri-page-"+pc,observations);}
            } else if(phase.startsWith("after_full_")) {
                prepared=runFull(test,a,phase,settings,saves,observations);
            } else if(phase.startsWith("anna_full")) {
                if(phase.equals("anna_full_title_cold")) {
                    require(settings.getStringSet("gallery_flags_v1",Collections.emptySet()).contains("1103"),"Natural Anna completion flag lost after cold start");
                    require(((View)get(a,"titleMenu")).getVisibility()==View.VISIBLE,"Cold launch did not show title");
                    shot(test,a,"anna-natural-title-cold",observations);
                } else {
                    if(phase.equals("anna_full_prepare")) {
                        seed(settings,new HashSet<>(Arrays.asList("1008")));require(!settings.getStringSet("gallery_flags_v1",Collections.emptySet()).contains("1103"),"Completion flag was seeded");
                        View gallery=open(test,a);click(test,(View)get(gallery,"controls"),4);click(test,(View)get(gallery,"controls"),1);waitText(test,a,SCRIPTS[0],FIRST[0]);
                    } else {
                        int pc=saves.getInt("slot_91_pc",-1);require(pc>FIRST[0],"No prepared full Anna checkpoint");
                        main(test,()->invoke(a,"loadCheckpoint",new Class<?>[]{int.class},91));waitText(test,a,SCRIPTS[0],pc);shot(test,a,"anna-full-cold-"+pc,observations);
                    }
                    int target=phase.equals("anna_full_prepare")?200:phase.equals("anna_full_middle")?400:467;
                    int count=phase.equals("anna_full_prepare")?0:phase.equals("anna_full_middle")?199:399;
                    while(true) {
                        assertOriginalUnicode(a);int pc=(Integer)get(a,"currentPc");count++;require(SCRIPTS[0].equals(get(a,"currentScript"))&&Integer.valueOf(count-1).equals(ORIGINAL_LINE_ID.get(SCRIPTS[0]+":"+pc)),"Anna full path skipped or repeated a page at "+count+":"+pc);
                        observations.put(new JSONObject().put("page",count).put("script",get(a,"currentScript")).put("pc",pc).put("text_sha256",sha256(((TextView)get(a,"subtitle")).getText().toString())).put("speaker",((TextView)get(a,"speaker")).getText()));
                        android.util.Log.i("AdvHDAfterQA","ANNA_FULL page="+count+" pc="+pc+" sha="+sha256(((TextView)get(a,"subtitle")).getText().toString()));
                        if(count%50==0||count==1)shot(test,a,"anna-full-page"+count,observations);
                        if(count==target&&target<467){main(test,()->invoke(a,"saveCheckpoint",new Class<?>[]{int.class},91));require(saves.getInt("slot_91_pc",-1)==pc,"Full Anna checkpoint missing");require("S1:after:1:1008".equals(saves.getString("slot_91_entry","")),"Entry snapshot changed");prepared=true;break;}
                        main(test,()->((TextView)get(a,"subtitle")).performClick());
                        await(()->(Boolean)main(test,()->((View)get(a,"titleMenu")).getVisibility()==View.VISIBLE||(!Integer.valueOf(pc).equals(get(a,"currentPc"))&&get(a,"waitId")!=null&&get(a,"textReveal")==null&&!(Boolean)get(a,"animationWait")&&!((TextView)get(a,"subtitle")).getText().toString().isEmpty())),120000);
                        if(((View)get(a,"titleMenu")).getVisibility()==View.VISIBLE){require(count==467,"Natural title page count differs: "+count);require(settings.getStringSet("gallery_flags_v1",Collections.emptySet()).contains("1103"),"Natural completion did not persist flag1103");shot(test,a,"anna-natural-title",observations);prepared=true;break;}
                        require(count<467,"Anna exceeded original page count");
                    }
                }
            } else if(phase.equals("anna_prepare")) {
                seed(settings,new HashSet<>(Arrays.asList("1008")));View gallery=open(test,a);click(test,(View)get(gallery,"controls"),4);click(test,(View)get(gallery,"controls"),1);
                waitText(test,a,SCRIPTS[0],FIRST[0]);shot(test,a,"anna-page0",observations);
                for(int page=1;page<=13;page++) {int old=(Integer)get(a,"currentPc");main(test,()->((TextView)get(a,"subtitle")).performClick());await(()->(Boolean)main(test,()->!Integer.valueOf(old).equals(get(a,"currentPc"))&&get(a,"waitId")!=null&&get(a,"textReveal")==null&&!(Boolean)get(a,"animationWait")&&!((TextView)get(a,"subtitle")).getText().toString().isEmpty()),30000);shot(test,a,"anna-page"+page,observations);}
                require(get(a,"lastVoiceEvent")!=null,"Anna fourteen pages did not produce voice event");
                String voiceSlot=((String)get(a,"lastVoiceEvent")).split("\\t")[1];
                await(()->main(test,()->((Map<?,?>)get(a,"audioSlots")).containsKey(voiceSlot)).equals(true),10000);
                Object audio=main(test,()->((Map<?,?>)get(a,"audioSlots")).get(voiceSlot));
                MediaPlayer player=(MediaPlayer)get(audio,"player");await(()->(Boolean)main(test,player::isPlaying),10000);int pos=(Integer)main(test,player::getCurrentPosition);Thread.sleep(250);require((Integer)main(test,player::getCurrentPosition)>pos,"Original voice playback position did not advance");
                observations.put(new JSONObject().put("last_voice_event",get(a,"lastVoiceEvent")).put("voice_slot_active",audio!=null));
                main(test,()->invoke(a,"saveCheckpoint",new Class<?>[]{int.class},90));
                require(saves.getInt("slot_90_pc",-1)==(Integer)get(a,"currentPc")&&SCRIPTS[0].equals(saves.getString("slot_90_script","")),"AFTER save target differs");
                require("S1:after:1:1008".equals(saves.getString("slot_90_entry","")),"AFTER save lacks canonical real entry: "+saves.getString("slot_90_entry",""));
                prepared=true;
            } else if(phase.equals("old_opening")) {
                require(saves.getInt("slot_103_pc",-1)==2278,"Expected preserved original opening slot103 missing");
                main(test,()->invoke(a,"loadCheckpoint",new Class<?>[]{int.class},103));waitText(test,a,"CO_01",2278);require(sha256(((TextView)get(a,"subtitle")).getText().toString()).equals("10fa5f14893fcba9060bcd76aa7221dc3e59c98f52de88a1b7d997d902f6d385"),"Preserved translated Opening Unicode changed");shot(test,a,"old-opening-slot103",observations);
            } else if(phase.equals("anna_cold")) {
                int pc=saves.getInt("slot_90_pc",-1);require(pc>FIRST[0],"No prepared AFTER save");
                main(test,()->invoke(a,"loadCheckpoint",new Class<?>[]{int.class},90));waitText(test,a,SCRIPTS[0],pc);await(()->(Boolean)main(test,()->get(a,"restorePc")==null&&!(Boolean)get(a,"restoringJournal")),120000);require(get(a,"restorePc")==null,"Cold restore target pending");
                shot(test,a,"anna-cold-restored",observations);
                main(test,()->{invoke(a,"clearOpening");invoke(a,"showTitle");return null;});
                seed(settings,new HashSet<>(Arrays.asList("1008")));View gallery=open(test,a);click(test,(View)get(gallery,"controls"),4);click(test,(View)get(gallery,"controls"),1);waitText(test,a,SCRIPTS[0],FIRST[0]);shot(test,a,"anna-reopened-first",observations);
            } else throw new AssertionError("Unknown AFTER phase "+phase);
            result.putString("stream","AFTER_"+phase.toUpperCase(Locale.ROOT)+(phase.equals("old_opening")?" passed against unchanged user game root and preserved original save.\n":" passed; explicit unlock seed, isolated original resources.\n"));
        } catch(Throwable e) {result.putString("error",e.toString());result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(e)+"\n");}
        finally {
            try {File log=new File(test.getTargetContext().getExternalFilesDir(null),evidenceRound+"-after-"+phase+".json");java.nio.file.Files.write(log.toPath(),observations.toString(2).getBytes(java.nio.charset.StandardCharsets.UTF_8));}catch(Exception e){throw new RuntimeException(e);}
            if(active!=null){final Activity a=active;main(test,()->{invoke(a,"clearOpening");a.finish();return null;});}test.waitForIdleSync();
            if(!phase.startsWith("anna_full")&&!phase.startsWith("after_full_"))AutoSaveMarkerScenario.restore(settings,oldSettings);if(!prepared)AutoSaveMarkerScenario.restore(saves,oldSaves);
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    // Each invocation is one segment. The external driver force-stops between segments.
    static boolean runFull(Instrumentation t,Activity a,String phase,SharedPreferences settings,SharedPreferences saves,JSONArray log)throws Exception {
        String[] parts=phase.split("_");int index=Integer.parseInt(parts[2]);String stage=parts[3];
        int[] totals={467,480,379,408,186};int[] flags={1103,1107,1113,1117,0};int total=totals[index];String script=SCRIPTS[index];String unlock=Integer.toString(1008+index);String entry="S1:after:"+(index+1)+":"+unlock;
        JSONArray fixture=new JSONArray(new String(java.nio.file.Files.readAllBytes(new File(t.getTargetContext().getFilesDir(),"round105-"+script+"-unicode-fixture.json").toPath()),java.nio.charset.StandardCharsets.UTF_8));
        require(fixture.length()==total,"Incomplete original fixture for "+script);
        for(int i=0;i<total;i++){JSONObject row=fixture.getJSONObject(i);String key=script+":"+row.getInt("resume_pc");require(row.getString("script").equals(script)&&row.getInt("line_id")==i,"Fixture order differs");ORIGINAL_TEXT_SHA.put(key,row.getString("utf8_sha256"));ORIGINAL_SPEAKER.put(key,row.getString("speaker"));ORIGINAL_LINE_ID.put(key,i);}
        if(stage.equals("title")){require(flags[index]==0||settings.getStringSet("gallery_flags_v1",Collections.emptySet()).contains(Integer.toString(flags[index])),"Completion lost on cold title");shot(t,a,script+"-natural-title-cold",log);return true;}
        int cut1=total/3,cut2=total*2/3;int start=stage.equals("prepare")?1:stage.equals("middle")?cut1:cut2;int target=stage.equals("prepare")?cut1:stage.equals("middle")?cut2:total;
        if(stage.equals("prepare")){
            SharedPreferences.Editor clear=saves.edit();for(String key:saves.getAll().keySet())if(key.startsWith("anna_completed:"))clear.remove(key);require(clear.commit(),"Cannot clear legacy fixture");
            seed(settings,new HashSet<>(Arrays.asList(unlock)));require(flags[index]==0||!settings.getStringSet("gallery_flags_v1",Collections.emptySet()).contains(Integer.toString(flags[index])),"Completion seeded");
            View gallery=open(t,a);click(t,(View)get(gallery,"controls"),4);click(t,(View)get(gallery,"controls"),index+1);waitText(t,a,script,FIRST[index]);
        }else{
            int pc=saves.getInt("slot_91_pc",-1);require(entry.equals(saves.getString("slot_91_entry","")),"Saved entry snapshot differs");String fingerprint=saves.getString("slot_91_sample","");require(fingerprint.length()==64,"Missing saved resource fingerprint");
            main(t,()->invoke(a,"loadCheckpoint",new Class<?>[]{int.class},91));waitText(t,a,script,pc);awaitCheckpoint(t,a);require(fingerprint.equals(get(a,"storyResources")),"Cold resource fingerprint differs");require(entry.equals(get(a,"storyEntry")),"Restored entry snapshot differs");
            writeCheckpointFrame(t,a,script+"-cold-boundary-page"+start);String restoredFrame=frameHash(t,a);log.put(new JSONObject().put("checkpoint_background",saves.getString("round105_saved_background","")).put("restored_background",restoredFrame));shot(t,a,script+"-cold-page"+start,log);require(saves.getString("round105_saved_background","").equals(restoredFrame),"Restored CPU background differs expected="+saves.getString("round105_saved_background","")+" actual="+restoredFrame);require(!saves.getString("slot_91_thumbnail","").isEmpty(),"Missing saved thumbnail");if(index==2&&start==126)checkClaireParallel(t,a,saves,false,log);
        }
        int audioSamples=0;
        for(int page=start;;page++){
            awaitCheckpoint(t,a);assertOriginalUnicode(a);int pc=(Integer)get(a,"currentPc");require(((TextView)get(a,"speaker")).getText().toString().equals(ORIGINAL_SPEAKER.get(script+":"+pc)),"Original fixture speaker differs");require(Integer.valueOf(page-1).equals(ORIGINAL_LINE_ID.get(script+":"+pc)),"Skipped/repeated page "+script+":"+page+":"+pc);
            JSONObject row=new JSONObject().put("page",page).put("script",script).put("pc",pc).put("text_sha256",sha256(((TextView)get(a,"subtitle")).getText().toString())).put("speaker",((TextView)get(a,"speaker")).getText()).put("voice_event",get(a,"lastVoiceEvent"));
            JSONArray audio=new JSONArray();main(t,()->{for(Map.Entry<?,?> item:((Map<?,?>)get(a,"audioSlots")).entrySet()){MediaPlayer player=(MediaPlayer)get(item.getValue(),"player");audio.put(new JSONObject().put("slot",item.getKey()).put("playing",player.isPlaying()).put("position_ms",player.getCurrentPosition()).put("duration_ms",player.getDuration()));}return null;});row.put("audio",audio);log.put(row);
            if(page%40==1||page==start||page==target){Object[] chosen=(Object[])main(t,()->{for(Object item:((Map<?,?>)get(a,"audioSlots")).values()){MediaPlayer player=(MediaPlayer)get(item,"player");if(player.isPlaying()&&player.getDuration()-player.getCurrentPosition()>500)return new Object[]{item,player.getCurrentPosition()};}return null;});if(chosen!=null){Thread.sleep(200);int after=(Integer)main(t,()->((MediaPlayer)get(chosen[0],"player")).getCurrentPosition());require(after>(Integer)chosen[1],"Actual audio playback failed to advance");row.put("sample_after_ms",after);audioSamples++;}}
            android.util.Log.i("AdvHDAfterQA","AFTER_FULL "+script+" page="+page+" pc="+pc+" sha="+row.getString("text_sha256"));
            if(page==1||page==target||page==total-1)shot(t,a,script+"-page"+page,log);
            if(page==target&&target<total){writeCheckpointFrame(t,a,script+"-saved-boundary-page"+page);main(t,()->invoke(a,"saveCheckpoint",new Class<?>[]{int.class},91));require(saves.getInt("slot_91_pc",-1)==pc&&entry.equals(saves.getString("slot_91_entry","")),"Checkpoint/entry differs");require(saves.getString("slot_91_sample","").equals(get(a,"storyResources")),"Saved resource fingerprint differs");require(saves.getString("slot_91_thumbnail","").equals(thumbnail(t,a)),"Saved thumbnail differs from published checkpoint frame");if(index==2&&page==126)checkClaireParallel(t,a,saves,true,log);require(saves.edit().putString("round105_saved_background",frameHash(t,a)).commit(),"Cannot record frame");require(audioSamples>0,"No actual audio progression samples in segment");log.put(new JSONObject().put("segment",stage).put("actual_audio_progress_samples",audioSamples));return true;}
            require(!(Boolean)main(t,()->get(a,"animationWait")),"Do not advance an original animation wait");main(t,()->((TextView)get(a,"subtitle")).performClick());
            await(()->(Boolean)main(t,()->((View)get(a,"titleMenu")).getVisibility()==View.VISIBLE||(!Integer.valueOf(pc).equals(get(a,"currentPc"))&&get(a,"waitId")!=null&&get(a,"textReveal")==null&&!(Boolean)get(a,"animationWait")&&!((TextView)get(a,"subtitle")).getText().toString().isEmpty())),120000);
            if(((View)get(a,"titleMenu")).getVisibility()==View.VISIBLE){require(page==total,"Unexpected natural title at "+page);require(flags[index]==0||settings.getStringSet("gallery_flags_v1",Collections.emptySet()).contains(Integer.toString(flags[index])),"Natural completion flag absent");shot(t,a,script+"-natural-title",log);require(audioSamples>0,"No actual audio progression samples in final segment");log.put(new JSONObject().put("segment",stage).put("actual_audio_progress_samples",audioSamples));return true;}
            require(page<total,"Exceeded original page count");
        }
    }
    static void writeCheckpointFrame(Instrumentation t,Activity a,String label)throws Exception {Bitmap image=(Bitmap)main(t,()->checkpointFrame(a).copy(Bitmap.Config.ARGB_8888,false));try(FileOutputStream out=new FileOutputStream(new File(t.getTargetContext().getExternalFilesDir(null),evidenceRound+"-after-"+label+".png"))){require(image.compress(Bitmap.CompressFormat.PNG,100,out),"Cannot write checkpoint boundary frame");}image.recycle();}
    static void awaitCheckpoint(Instrumentation t,Activity a)throws Exception {await(()->(Boolean)main(t,()->!(Boolean)get(a,"restoringJournal")&&!(Boolean)get(a,"callbackCheckpointBlocked")&&(!(Boolean)get(a,"sessionRequiresJournal")||(get(a,"checkpointImage")!=null&&((String)get(a,"checkpointJournal")).contains("T:"+get(a,"currentScript")+":"+get(a,"currentPc")+":")))),120000);}
    static Bitmap checkpointFrame(Activity a)throws Exception {Bitmap boundary=(Bitmap)get(a,"checkpointImage");return boundary!=null?boundary:((android.graphics.drawable.BitmapDrawable)((android.widget.ImageView)get(a,"background")).getDrawable()).getBitmap();}
    static int liveFrameHash(Instrumentation t,Activity a){return (Integer)main(t,()->{Bitmap frame=((android.graphics.drawable.BitmapDrawable)((android.widget.ImageView)get(a,"background")).getDrawable()).getBitmap();int[] pixels=new int[frame.getWidth()*frame.getHeight()];frame.getPixels(pixels,0,frame.getWidth(),0,0,frame.getWidth(),frame.getHeight());return Arrays.hashCode(pixels);});}
    static void checkClaireParallel(Instrumentation t,Activity a,SharedPreferences saves,boolean saved,JSONArray log)throws Exception {require((Boolean)get(a,"sessionRequiresJournal"),"Parallel text did not require replay");require(get(a,"checkpointImage")!=null,"Missing frozen T boundary bitmap");String journal=saved?saves.getString("slot_91_journal",""):(String)get(a,"checkpointJournal");require(journal.startsWith("J5;")&&journal.contains("T:CLAIRE_13:24969:125"),"Parallel checkpoint lacks J5 target");int before=liveFrameHash(t,a);Thread.sleep(500);int after=liveFrameHash(t,a);require(before!=after,"Restored parallel motion did not continue");log.put(new JSONObject().put("claire_parallel_text_pc",24969).put("journal_boundary_frame",frameHash(t,a)).put("live_motion_hash_before",before).put("live_motion_hash_after",after).put("saved_journal",saved));}
    static String thumbnail(Instrumentation t,Activity a){return (String)main(t,()->{Bitmap frame=checkpointFrame(a);Bitmap small=Bitmap.createScaledBitmap(frame,160,90,true);java.io.ByteArrayOutputStream out=new java.io.ByteArrayOutputStream();require(small.compress(Bitmap.CompressFormat.JPEG,80,out),"Cannot encode comparison thumbnail");return android.util.Base64.encodeToString(out.toByteArray(),android.util.Base64.NO_WRAP);});}
    static String frameHash(Instrumentation t,Activity a){return (String)main(t,()->{Bitmap frame=checkpointFrame(a);int[] pixels=new int[frame.getWidth()*frame.getHeight()];frame.getPixels(pixels,0,frame.getWidth(),0,0,frame.getWidth(),frame.getHeight());return Integer.toString(Arrays.hashCode(pixels));});}
    static void seed(SharedPreferences s,Set<String> f){require(s.edit().putStringSet("gallery_flags_v1",f).commit(),"Cannot seed explicitly labeled flags");}
    static void waitText(Instrumentation t,Activity a,String script,int pc)throws Exception{long[] next={0};try{await(()->main(t,()->{if(SystemClock.uptimeMillis()>next[0]){next[0]=SystemClock.uptimeMillis()+5000;android.util.Log.d("AdvHDAfterQA","target="+script+":"+pc+" actual="+get(a,"currentScript")+":"+get(a,"currentPc")+" wait="+get(a,"waitId")+" reveal="+get(a,"textReveal")+" status="+((TextView)get(a,"status")).getText());}return script.equals(get(a,"currentScript"))&&Integer.valueOf(pc).equals(get(a,"currentPc"))&&get(a,"waitId")!=null&&get(a,"textReveal")==null;}).equals(true),120000);}catch(AssertionError e){throw new AssertionError("AFTER target "+script+":"+pc+" observed script="+get(a,"currentScript")+" pc="+get(a,"currentPc")+" wait="+get(a,"waitId")+" reveal="+get(a,"textReveal")+" restore="+get(a,"restorePc")+" subtitle="+((TextView)get(a,"subtitle")).getText()+" status="+((TextView)get(a,"status")).getText(),e);}require(!((TextView)get(a,"subtitle")).getText().toString().isEmpty(),"Empty original first text");}
    static View open(Instrumentation t,Activity a)throws Exception{await(()->(Boolean)main(t,()->get(get(a,"titleMenu"),"inputEnabled")),30000);click(t,(View)get(a,"titleMenu"),103);View[] v={null};await(()->{v[0]=(View)main(t,()->{for(Object w:((Map<?,?>)get(get(a,"virtualMouse"),"surfaces")).keySet()){View found=find(((Window)w).getDecorView());if(found!=null)return found;}return null;});return v[0]!=null;},30000);await(()->(Boolean)main(t,()->get(get(v[0],"controls"),"inputEnabled")),15000);return v[0];}
    static void closeGallery(Instrumentation t,Activity a)throws Exception{t.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK);await(()->!(Boolean)main(t,()->get(a,"settingsOpen")),10000);}
    static View find(View v){if(v.getClass().getSimpleName().equals("OriginalGalleryView"))return v;if(v instanceof ViewGroup)for(int i=0;i<((ViewGroup)v).getChildCount();i++){View x=find(((ViewGroup)v).getChildAt(i));if(x!=null)return x;}return null;}
    static boolean enabled(String info,int action){return Arrays.asList(info.split("\n",-1)[2].split(",")).contains(Integer.toString(action));}
    static String info(Instrumentation t,Activity a){return(String)main(t,()->invoke(a,"nativeGalleryInfo"));}
    static void click(Instrumentation t,View v,int action)throws Exception{await(()->(Boolean)main(t,()->get(v,"inputEnabled")),15000);for(Object e:(List<?>)get(v,"entries"))if((Integer)get(e,"action")==action){RectF h=(RectF)get(e,"hit");tap(t,v,h.centerX(),h.centerY());return;}throw new AssertionError("Missing action "+action);}
    static void tap(Instrumentation t,View v,float x,float y){main(t,()->{float scale=Math.min(v.getWidth()/1280f,v.getHeight()/720f);float dx=(v.getWidth()-1280*scale)/2+x*scale,dy=(v.getHeight()-720*scale)/2+y*scale;long now=SystemClock.uptimeMillis();for(int kind:new int[]{0,1}){MotionEvent e=MotionEvent.obtain(now,now,kind,dx,dy,0);v.dispatchTouchEvent(e);e.recycle();}return null;});t.waitForIdleSync();}
    static void shot(Instrumentation t,Activity a,String label,JSONArray log)throws Exception{t.waitForIdleSync();java.util.concurrent.CountDownLatch displayed=new java.util.concurrent.CountDownLatch(1);main(t,()->{View decor=a.getWindow().getDecorView();decor.postOnAnimation(()->decor.postOnAnimation(displayed::countDown));return null;});require(displayed.await(5,java.util.concurrent.TimeUnit.SECONDS),"No display frame before screenshot");JSONObject o=new JSONObject().put("label",label).put("script",get(a,"currentScript")).put("pc",get(a,"currentPc")).put("text",((TextView)get(a,"subtitle")).getText()).put("speaker",((TextView)get(a,"speaker")).getText()).put("voice",get(a,"lastVoiceEvent")).put("status",((TextView)get(a,"status")).getText());if((Boolean)get(a,"settingsOpen"))o.put("gallery_info",info(t,a));log.put(o);Bitmap b=t.getUiAutomation().takeScreenshot();try(FileOutputStream out=new FileOutputStream(new File(t.getTargetContext().getExternalFilesDir(null),evidenceRound+"-after-"+label+".png"))){require(b.compress(Bitmap.CompressFormat.PNG,100,out),"Screenshot failed");}assertOriginalUnicode(a);}
    static String sha256(String text)throws Exception {byte[] digest=java.security.MessageDigest.getInstance("SHA-256").digest(text.getBytes(java.nio.charset.StandardCharsets.UTF_8));StringBuilder hash=new StringBuilder();for(byte value:digest)hash.append(String.format(Locale.ROOT,"%02x",value&255));return hash.toString();}
    static void assertOriginalUnicode(Activity a)throws Exception {
        if(((View)get(a,"titleMenu")).getVisibility()==View.VISIBLE)return;
        String script=(String)get(a,"currentScript");Integer pc=(Integer)get(a,"currentPc");
        if(!Arrays.asList(SCRIPTS).contains(script)||pc==null)return;
        String expected=ORIGINAL_TEXT_SHA.get(script+":"+pc);require(expected!=null,"No independent original Unicode fixture for "+script+":"+pc);
        String actual=sha256(((TextView)get(a,"subtitle")).getText().toString());
        require(expected.equals(actual.toString()),"Original CP932 Unicode text mismatch "+script+":"+pc+" actual_sha="+actual+" expected_sha="+expected);
        if(ORIGINAL_SPEAKER.containsKey(script+":"+pc)||script.equals("ANNA_1_12")){String name=((TextView)get(a,"speaker")).getText().toString();require(name.equals(ORIGINAL_SPEAKER.containsKey(script+":"+pc)?ORIGINAL_SPEAKER.get(script+":"+pc):pc==2898?"\u674f\u5948":pc==3026?"\u967d\u83dc":""),"Original CP932 speaker mismatch at "+pc+": "+name);}
    }
    interface Work{Object run()throws Exception;}static Object main(Instrumentation t,Work w){Object[] v={null};Throwable[] e={null};t.runOnMainSync(()->{try{v[0]=w.run();}catch(Throwable x){e[0]=x;}});if(e[0]!=null)throw new RuntimeException(e[0]);return v[0];}
    static Object get(Object o,String n)throws Exception{Field f=o.getClass().getDeclaredField(n);f.setAccessible(true);return f.get(o);}static void set(Object o,String n,Object v)throws Exception{Field f=o.getClass().getDeclaredField(n);f.setAccessible(true);f.set(o,v);}
    static Object invoke(Activity a,String n)throws Exception{return invoke(a,n,new Class<?>[0]);}static Object invoke(Activity a,String n,Class<?>[] types,Object...args)throws Exception{Method m=MainActivity.class.getDeclaredMethod(n,types);m.setAccessible(true);return m.invoke(a,args);}
    interface Check{boolean get()throws Exception;}static void await(Check c,long timeout)throws Exception{long end=SystemClock.uptimeMillis()+timeout;while(SystemClock.uptimeMillis()<end){if(c.get())return;Thread.sleep(100);}throw new AssertionError("Timed out waiting for AFTER state");}static void require(boolean b,String m){if(!b)throw new AssertionError(m);}
}
