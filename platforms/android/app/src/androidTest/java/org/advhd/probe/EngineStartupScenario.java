package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.drawable.BitmapDrawable;
import android.os.Bundle;
import android.os.SystemClock;
import android.text.Editable;
import android.text.TextWatcher;
import android.widget.ImageView;
import android.widget.TextView;
import java.io.File;
import java.io.FileOutputStream;
import java.util.HashMap;
import java.util.Map;
import org.json.JSONArray;
import org.json.JSONObject;

/** Natural opening and the user's existing legacy save, with bounded frame sampling. */
final class EngineStartupScenario {
    static void run(Instrumentation test, Bundle args) {
        Bundle result = new Bundle(); Activity activity = null;
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll()), oldSaves = new HashMap<>(saves.getAll());
        String phase = args.getString("engine_startup"), prefix = args.getString("engine_prefix");
        boolean journalPrepare = phase.equals("journal-prepare"), journalLoad = phase.equals("journal-load");
        boolean cancel = phase.equals("cancel");
        boolean loading = phase.equals("load") || journalLoad || cancel;
        int loadSlot = journalLoad ? 90 : Integer.parseInt(args.getString("engine_slot", "1"));
        JSONArray samples = new JSONArray(); long started = 0;
        Bitmap[] targetBoundary = {null};
        Throwable[] boundaryFailure = {null};
        long[] boundaryNs = {0};
        Integer[] targetPc = {null};
        ImageView[] drawView = {null};
        TextView[] statusView = {null};
        TextWatcher[] statusWatcher = {null};
        String targetScript = saves.getString(loadSlot == 1 ? "script" : "slot_" + loadSlot + "_script", "CO_01");
        try {
            activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            Activity a = activity;
            AfterScenario.await(() -> (Boolean) AfterScenario.main(test, () -> AfterScenario.get(AfterScenario.get(a,"titleMenu"),"inputEnabled")),120000);
            started = SystemClock.elapsedRealtime();
            AfterScenario.main(test, () -> {
                if (loading) {
                    targetPc[0] = (Integer) AfterScenario.invoke(a, "checkpointPc", new Class<?>[]{int.class}, loadSlot);
                    AfterScenario.require(targetPc[0] != null, "Missing checkpoint slot " + loadSlot);
                    drawView[0] = (ImageView) AfterScenario.get(a, "background");
                    statusView[0] = (TextView) AfterScenario.get(a, "status");
                    statusWatcher[0] = new TextWatcher() {
                        @Override public void beforeTextChanged(CharSequence text, int start, int count, int after) {}
                        @Override public void onTextChanged(CharSequence text, int start, int before, int count) {}
                        @Override public void afterTextChanged(Editable text) {
                            if (targetBoundary[0] != null || boundaryFailure[0] != null) return;
                            try {
                                String status = text.toString();
                                // T applies its native frame before setting this status. Copy in
                                // that synchronous boundary, before a later M can replace it.
                                if (!status.startsWith("真实脚本")
                                    || !targetPc[0].equals(AfterScenario.get(a, "currentPc"))
                                    || !targetScript.equals(AfterScenario.get(a, "currentScript"))) return;
                                if (!(drawView[0].getDrawable() instanceof BitmapDrawable)) return;
                                Bitmap source = ((BitmapDrawable) drawView[0].getDrawable()).getBitmap();
                                targetBoundary[0] = source.copy(Bitmap.Config.ARGB_8888, false);
                                AfterScenario.require(targetBoundary[0] != null, "Cannot copy target status boundary");
                                boundaryNs[0] = System.nanoTime();
                            } catch (Throwable error) { boundaryFailure[0] = error; }
                            }
                    };
                    statusView[0].addTextChangedListener(statusWatcher[0]);
                    AfterScenario.invoke(a,"loadCheckpoint",new Class<?>[]{int.class},loadSlot);
                }
                else AfterScenario.invoke(a,"startGame",new Class<?>[]{});
                return null;
            });
            int lastHash = 0, pages = 0; Integer lastPc = null;
            byte[][] observedFrame = {null};
            java.util.Set<Integer> animationClicks = new java.util.HashSet<>();
            long deadline = started + Long.parseLong(args.getString("engine_timeout_ms", "240000"));
            while (true) {
                JSONObject row = (JSONObject) AfterScenario.main(test, () -> {
                    JSONObject r = new JSONObject();
                    r.put("status",((TextView)AfterScenario.get(a,"status")).getText().toString());
                    r.put("pc",AfterScenario.get(a,"currentPc"));
                    r.put("restoring",AfterScenario.get(a,"restorePc") != null);
                    ImageView v=(ImageView)AfterScenario.get(a,"background");
                    if(v.getDrawable() instanceof BitmapDrawable) {
                        Bitmap b=((BitmapDrawable)v.getDrawable()).getBitmap();
                        int[] p=new int[1280*720];b.getPixels(p,0,1280,0,0,1280,720);
                        int white=0;for(int x:p)if((x&0xffffff)==0xffffff)white++;
                        r.put("hash",java.util.Arrays.hashCode(p));r.put("white",white);
                        if(!loading&&!r.getBoolean("restoring")&&r.getString("status").startsWith("真实脚本")) {
                            java.nio.ByteBuffer bytes=java.nio.ByteBuffer.allocate(p.length*4).order(java.nio.ByteOrder.LITTLE_ENDIAN);
                            bytes.asIntBuffer().put(p);observedFrame[0]=bytes.array();
                        }
                    }
                    return r;
                });
                long elapsed=SystemClock.elapsedRealtime()-started;row.put("ms",elapsed);
                if(cancel&&elapsed>=1500) {
                    AfterScenario.main(test,()->{AfterScenario.invoke(a,"clearOpening");AfterScenario.invoke(a,"showTitle");return null;});
                    Thread.sleep(500);
                    AfterScenario.require(!(Boolean)AfterScenario.main(test,()->AfterScenario.get(a,"ownsNativeSession")),"Canceled restore retained native ownership");
                    AfterScenario.require(!(Boolean)AfterScenario.main(test,()->AfterScenario.get(a,"running")),"Canceled restore kept polling");
                    AfterScenario.main(test,()->{AfterScenario.invoke(a,"loadCheckpoint",new Class<?>[]{int.class},1);return null;});
                    AfterScenario.waitText(test,a,"CO_01",saves.getInt("pc",0));
                    break;
                }
                Integer pc=row.has("pc")?row.getInt("pc"):null;
                int hash=row.optInt("hash",0);
                if(phase.equals("input")&&pc!=null&&(pc==106||pc==396)&&row.getString("status").startsWith("动画等待")&&animationClicks.add(pc)) {
                    AfterScenario.main(test,()->{((TextView)AfterScenario.get(a,"subtitle")).performClick();return null;});
                }
                if(hash!=lastHash||!java.util.Objects.equals(pc,lastPc)||samples.length()==0) {samples.put(row);lastHash=hash;}
                if(pc!=null&&!row.getBoolean("restoring")&&row.getString("status").startsWith("真实脚本")&&!pc.equals(lastPc)) {
                    pages++;
                    if(pages==1) {
                        if (loading) {
                            AfterScenario.await(() -> (Boolean) AfterScenario.main(test, () -> {
                                if (boundaryFailure[0] != null) throw new AssertionError("Target status boundary capture failed", boundaryFailure[0]);
                                String status = ((TextView) AfterScenario.get(a, "status")).getText().toString();
                                AfterScenario.require(!status.contains("失败") && !status.contains("Probe failed"), status);
                                return targetBoundary[0] != null;
                            }), Math.max(1, deadline - SystemClock.elapsedRealtime()));
                            observedFrame[0] = (byte[]) AfterScenario.main(test, () -> {
                                Bitmap boundary = targetBoundary[0];
                                int[] pixels = new int[boundary.getWidth() * boundary.getHeight()];
                                boundary.getPixels(pixels, 0, boundary.getWidth(), 0, 0, boundary.getWidth(), boundary.getHeight());
                                java.nio.ByteBuffer bytes = java.nio.ByteBuffer.allocate(pixels.length * 4).order(java.nio.ByteOrder.LITTLE_ENDIAN);
                                bytes.asIntBuffer().put(pixels);
                                row.put("raw_source", "target-status-boundary-copy");
                                row.put("raw_pc", targetPc[0]);
                                row.put("raw_script", targetScript);
                                row.put("raw_boundary_ns", boundaryNs[0]);
                                row.put("raw_hash", java.util.Arrays.hashCode(pixels));
                                row.put("raw_width", boundary.getWidth()).put("raw_height", boundary.getHeight());
                                return bytes.array();
                            });
                        }
                        AfterScenario.main(test,()->{AfterScenario.invoke(a,"finishTextReveal",new Class<?>[]{});return null;});
                        try(FileOutputStream out=new FileOutputStream(new File(test.getTargetContext().getExternalFilesDir(null),prefix+"-first.png"))) {test.getUiAutomation().takeScreenshot().compress(Bitmap.CompressFormat.PNG,100,out);}
                        byte[] raw=observedFrame[0];
                        AfterScenario.require(raw!=null,"Missing atomic target frame sample");
                        try(FileOutputStream out=new FileOutputStream(new File(test.getTargetContext().getExternalFilesDir(null),prefix+"-first.argb"))) {out.write(raw);}
                    }
                    lastPc=pc;
                    if(loading||pages==4)break;
                    AfterScenario.main(test,()->{AfterScenario.invoke(a,"finishTextReveal",new Class<?>[]{});((TextView)AfterScenario.get(a,"subtitle")).performClick();return null;});
                }
                AfterScenario.require(!row.getString("status").contains("失败")&&!row.getString("status").contains("Probe failed"),row.toString());
                AfterScenario.require(SystemClock.elapsedRealtime()<deadline,"Startup/restore timeout: "+row);
                Thread.sleep(80);
            }
            if(loading&&!cancel) {
                AfterScenario.require(saves.getAll().equals(oldSaves),"Loading changed original saves");
                Object expected=AfterScenario.main(test,()->AfterScenario.invoke(a,"checkpointPc",new Class<?>[]{int.class},loadSlot));
                AfterScenario.require(expected.equals(lastPc),"Loaded a different save PC");
                String expectedScript=saves.getString(loadSlot==1?"script":"slot_"+loadSlot+"_script","CO_01");
                AfterScenario.require(expectedScript.equals(AfterScenario.main(test,()->AfterScenario.get(a,"currentScript"))),"Loaded a different save script");
            }
            if(cancel)AfterScenario.require(saves.getAll().equals(oldSaves),"Canceled recovery altered saved records");
            if(phase.equals("input"))AfterScenario.require(animationClicks.equals(new java.util.HashSet<>(java.util.Arrays.asList(106,396))),"Both original animation inputs were not exercised");
            if(journalPrepare) {
                AfterScenario.require(!saves.contains("slot_90_pc"),"Journal test slot90 occupied");
                AfterScenario.await(()->!(String.valueOf(AfterScenario.main(test,()->AfterScenario.get(a,"checkpointJournal")))).isEmpty(),10000);
                String frame=checkpointSha(test,a);
                AfterScenario.main(test,()->{AfterScenario.invoke(a,"saveCheckpoint",new Class<?>[]{int.class},90);return null;});
                AfterScenario.require(!saves.getString("slot_90_journal","").isEmpty(),"Journal checkpoint missing");
                AfterScenario.require(saves.edit().putString("round121_frame",frame).commit(),"Cannot save expected frame");
            }
            if(journalLoad) {
                AfterScenario.await(()->AfterScenario.main(test,()->AfterScenario.get(a,"restorePc"))==null,10000);
                String frame=checkpointSha(test,a);
                AfterScenario.require(frame.equals(saves.getString("round121_frame","")),"Cold journal frame differs from live checkpoint");
            }
            result.putString("stream","ENGINE_STARTUP passed phase="+phase+" elapsed_ms="+(SystemClock.elapsedRealtime()-started)+" samples="+samples.length()+"\n");
        } catch(Throwable error) {
            result.putString("stream","FAILED: "+android.util.Log.getStackTraceString(error));result.putString("error",error.toString());
        } finally {
            try(FileOutputStream out=new FileOutputStream(new File(test.getTargetContext().getExternalFilesDir(null),prefix+".json"))) {out.write(samples.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));}catch(Exception e){result.putString("error",e.toString());}
            if(activity!=null){Activity a=activity;AfterScenario.main(test,()->{
                try {
                    if(statusView[0]!=null&&statusWatcher[0]!=null)
                        statusView[0].removeTextChangedListener(statusWatcher[0]);
                    if(targetBoundary[0]!=null)targetBoundary[0].recycle();
                }finally{a.finish();}
                return null;
            });test.waitForIdleSync();}
            AutoSaveMarkerScenario.restore(settings,oldSettings);
            if(!journalPrepare||result.containsKey("error"))AutoSaveMarkerScenario.restore(saves,oldSaves);
        }
        test.finish(result.containsKey("error")?Activity.RESULT_CANCELED:Activity.RESULT_OK,result);
    }
    private static String checkpointSha(Instrumentation test,Activity a) {
        return (String)AfterScenario.main(test,()->{
            Bitmap image=AfterScenario.checkpointFrame(a);
            int[] pixels=new int[image.getWidth()*image.getHeight()];
            image.getPixels(pixels,0,image.getWidth(),0,0,image.getWidth(),image.getHeight());
            java.nio.ByteBuffer bytes=java.nio.ByteBuffer.allocate(pixels.length*4).order(java.nio.ByteOrder.LITTLE_ENDIAN);
            bytes.asIntBuffer().put(pixels);
            byte[] hash=java.security.MessageDigest.getInstance("SHA-256").digest(bytes.array());
            StringBuilder hex=new StringBuilder();for(byte b:hash)hex.append(String.format(java.util.Locale.ROOT,"%02x",b&255));return hex.toString();
        });
    }
}
