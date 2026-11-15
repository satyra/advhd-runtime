package org.advhd.probe;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.RectF;
import android.graphics.Bitmap;
import android.media.MediaPlayer;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.ViewTreeObserver;
import java.io.File;
import java.io.FileOutputStream;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/** Real story discovery is tested separately from explicitly seeded BGM UI coverage. */
final class GalleryScenario {
    private static String evidencePrefix = "round101-gallery";
    private static String animationPrefix = "round102-gallery";
    static void runAnimation(Instrumentation test) {
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> before = new HashMap<>(settings.getAll()), oldSaves = new HashMap<>(saves.getAll());
        Bundle result = new Bundle(); Activity active = null;
        try {
            require(settings.edit().putInt("effect_speed", 1).commit(), "Cannot prepare cold effect-speed setting");
            active = launch(test); final Activity target = active;
            await(() -> (Boolean)main(test, () -> get(get(target, "titleMenu"), "inputEnabled")), 120000);
            main(test, () -> invoke(target, "showGallery"));
            require(((Long)main(test, () -> invoke(target, "nativeEffectDuration", new Class<?>[]{long.class}, 300L))) == 99L, "Cold gallery did not apply saved effect speed");
            View gallery = awaitGallery(test, target);
            click(test, (View)get(gallery, "controls"), 1);
            verifyTabFades(test, target, gallery);
            require(saves.getAll().equals(oldSaves), "Tab fade changed saves");
            result.putString("stream", "GALLERY_TAB_FADE bidirectional start/mid/end, constant base, locked Back/secondary/touch, page8 immediate, effect modes0/1/2, endpoint pixels passed.\n");
        } catch (Throwable error) {
            result.putString("error", error.toString()); result.putString("stream", "FAILED: " + android.util.Log.getStackTraceString(error) + "\n");
        } finally {
            if (active != null) { final Activity target = active; test.runOnMainSync(target::finish); }
            test.waitForIdleSync(); AutoSaveMarkerScenario.restore(settings, before);
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }

    private static void verifyTabFades(Instrumentation test, Activity target, View gallery) throws Exception {
        View controls = (View)get(gallery, "controls");
        await(() -> (Boolean)main(test, () -> get(controls, "inputEnabled")), 15000);
        int oldSpeed = test.getTargetContext().getSharedPreferences("player_settings", 0).getInt("effect_speed", 0);
        try {
            for (int speed : new int[]{0, 1, 2}) {
                final int mode = speed;
                main(test, () -> invoke(target, "nativeEffectSpeed", new Class<?>[]{int.class}, mode));
                int duration = ((Long)main(test, () -> invoke(target, "nativeEffectDuration", new Class<?>[]{long.class}, 300L))).intValue();
                require(duration == (mode == 0 ? 300 : mode == 1 ? 99 : 0), "Effect speed duration differs: " + duration);
                for (int action : new int[]{3, 1}) verifyTabFade(test, target, gallery, controls, action, duration, mode);
            }
            main(test, () -> { rawClick(controls, 108); require(((String)invoke(target, "nativeGalleryInfo")).contains("page=8"), "Page8 did not switch immediately"); require((Boolean)get(controls, "inputEnabled") && get(gallery, "tabTick") == null, "Page8 incorrectly started fade"); return null; });
            screenshot(test, target, "round102-animation", "page8-instant");
            click(test, controls, 101);
            // Normal Back and secondary input must resume after completion.
            test.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK); test.waitForIdleSync();
            require(info(test, target).contains("\ntitle\n"), "Completed fade still blocks Back");
            click(test, controls, 1);
            main(test, () -> { secondary(gallery); return null; });
            require(info(test, target).contains("\ntitle\n"), "Completed fade still blocks secondary input");
            click(test, controls, 1);
        } finally {
            main(test, () -> invoke(target, "nativeEffectSpeed", new Class<?>[]{int.class}, oldSpeed));
        }
    }

    private static void verifyTabFade(Instrumentation test, Activity target, View gallery, View controls, int action, int duration, int speed) throws Exception {
        CountDownLatch middle = new CountDownLatch(1);
        Bitmap[] shots = new Bitmap[3]; float[][] samples = new float[3][]; Throwable[] failure = {null};
        long[] times = new long[2]; String label = "speed" + speed + "-tab" + action;
        main(test, () -> {
            rawClick(controls, action);
            times[0] = SystemClock.uptimeMillis();
            require(((String)invoke(target, "nativeGalleryInfo")).contains("tab=" + action), "Tab action did not change page");
            String during = (String)invoke(target, "nativeGalleryInfo");
            samples[0] = fadeSample(gallery, controls);
            if (duration > 0) {
                require(samples[0][0] == 1f && samples[0][1] == 0f && samples[0][2] == 0f && samples[0][3] == 1f, "Fade start opacity differs");
                require(!(Boolean)get(controls, "inputEnabled"), "Fade start accepted input");
                Window window = galleryWindow(target, gallery);
                window.getCallback().dispatchKeyEvent(new KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_BACK));
                window.getCallback().dispatchKeyEvent(new KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_BACK));
                secondary(gallery); rawClick(controls, action == 3 ? 1 : 3);
                require(invoke(target, "nativeGalleryInfo").equals(during) && (Boolean)get(target, "settingsOpen"), "Fade accepted Back/secondary/touch");
                require(((ViewGroup)get(gallery, "outgoing")).getChildCount() == 2, "Old content layer missing or old logo retained");
                shots[0] = draw(gallery); times[0] = SystemClock.uptimeMillis();
                gallery.postOnAnimation(new Runnable() {
                    @Override public void run() {
                        try {
                            float[] sample = fadeSample(gallery, controls);
                            if (sample[1] > 0f && sample[1] < 1f) {
                                require(Math.abs(sample[0] + sample[1] - 1f) < 0.0001f && sample[1] == sample[2] && sample[3] == 1f, "Midpoint opacity tracks differ");
                                require(!(Boolean)get(controls, "inputEnabled"), "Midpoint accepted input");
                                samples[1] = sample; shots[1] = draw(gallery); middle.countDown();
                            } else if (sample[1] == 0f) gallery.postOnAnimation(this);
                            else throw new AssertionError("No intermediate fade frame observed");
                        } catch (Throwable error) { failure[0] = error; middle.countDown(); }
                    }
                });
            } else middle.countDown();
            return null;
        });
        require(middle.await(5, TimeUnit.SECONDS), "No intermediate frame callback");
        if (failure[0] != null) throw new AssertionError("Intermediate frame failed", failure[0]);
        await(() -> (Boolean)main(test, () -> get(controls, "inputEnabled")), 5000);
        main(test, () -> {
            times[1] = SystemClock.uptimeMillis(); samples[2] = fadeSample(gallery, controls); shots[2] = draw(gallery);
            require(samples[2][1] == 1f && samples[2][2] == 1f && samples[2][3] == 1f, "Fade endpoint differs");
            require(((ViewGroup)get(gallery, "outgoing")).getChildCount() == 0 && get(gallery, "tabTick") == null, "Fade retained old layer/timer");
            return null;
        });
        int[] frame = (int[])main(test, () -> invoke(target, "nativeGalleryFrame"));
        int matched = (Integer)main(test, () -> compareFrame(shots[2], frame, controls));
        org.json.JSONObject metadata = new org.json.JSONObject().put("speed", speed).put("duration_ms", duration).put("tab", action)
                .put("samples_outgoing_content_logo_base", new org.json.JSONArray(samples)).put("observed_ms", times[1] - times[0]).put("endpoint_matched_samples", matched);
        for (int index = 0; index < shots.length; index++) if (shots[index] != null) {
            File file = new File(test.getTargetContext().getExternalFilesDir(null), animationPrefix + "-" + label + "-" + index + ".png");
            try (FileOutputStream output = new FileOutputStream(file)) { require(shots[index].compress(Bitmap.CompressFormat.PNG, 100, output), "Cannot save animation frame"); }
            java.nio.file.Files.write(new File(file.getPath() + ".json").toPath(), metadata.toString(2).getBytes(java.nio.charset.StandardCharsets.UTF_8));
        }
        android.util.Log.d("AdvHDGallery", "Tab fade verified " + metadata);
    }

    private static float[] fadeSample(View gallery, View controls) throws Exception {
        float contentAlpha = ((View)get(gallery, "content")).getAlpha();
        require(Math.abs((Float)get(controls, "contentAlpha") - contentAlpha) < 0.0001f, "Button content alpha differs from artwork");
        return new float[]{((View)get(gallery, "outgoing")).getAlpha(), contentAlpha, ((View)get(gallery, "logo")).getAlpha(), ((View)get(gallery, "base")).getAlpha()};
    }
    private static Bitmap draw(View view) { Bitmap bitmap = Bitmap.createBitmap(view.getWidth(), view.getHeight(), Bitmap.Config.ARGB_8888); view.draw(new android.graphics.Canvas(bitmap)); return bitmap; }
    private static int compareFrame(Bitmap bitmap, int[] frame, View controls) {
        float scale = Math.min(bitmap.getWidth() / 1280f, bitmap.getHeight() / 720f);
        float left = (bitmap.getWidth() - 1280 * scale) / 2f, top = (bitmap.getHeight() - 720 * scale) / 2f;
        Bitmap oracle = Bitmap.createBitmap(bitmap.getWidth(), bitmap.getHeight(), Bitmap.Config.ARGB_8888);
        android.graphics.Canvas canvas = new android.graphics.Canvas(oracle); canvas.drawColor(android.graphics.Color.BLACK);
        Bitmap source = Bitmap.createBitmap(frame, 2, 1280, 1280, 720, Bitmap.Config.ARGB_8888);
        canvas.drawBitmap(source, null, new RectF(left, top, left + 1280 * scale, top + 720 * scale), new android.graphics.Paint(android.graphics.Paint.FILTER_BITMAP_FLAG));
        // nativeGalleryFrame is the static artwork; interactive button sprites are a separate contract.
        controls.draw(canvas);
        int matched = 0, total = 0;
        for (int y = 5; y < 715; y += 11) for (int x = 5; x < 1275; x += 11) {
            int px = Math.round(left + (x + 0.5f) * scale), py = Math.round(top + (y + 0.5f) * scale);
            int expected = oracle.getPixel(px, py), actual = bitmap.getPixel(px, py);
            boolean equal = true; for (int shift : new int[]{0, 8, 16}) if (Math.abs(((expected >> shift) & 255) - ((actual >> shift) & 255)) > 8) equal = false;
            if (equal) matched++; total++;
        }
        require(matched > total * 0.97, "Gallery endpoint pixels differ from Rust frame: " + matched + "/" + total); return matched;
    }
    private static Window galleryWindow(Activity target, View gallery) throws Exception {
        for (Object item : ((Map<?, ?>)get(get(target, "virtualMouse"), "surfaces")).keySet()) if (find(((Window)item).getDecorView()) == gallery) return (Window)item;
        throw new AssertionError("Gallery window missing");
    }
    private static void secondary(View gallery) throws Exception {
        long now = SystemClock.uptimeMillis(); MotionEvent event = MotionEvent.obtain(now, now, MotionEvent.ACTION_BUTTON_RELEASE, 0f, 0f, 0);
        MotionEvent.class.getMethod("setActionButton", int.class).invoke(event, MotionEvent.BUTTON_SECONDARY);
        event.setSource(android.view.InputDevice.SOURCE_MOUSE); gallery.dispatchGenericMotionEvent(event); event.recycle();
    }
    static void run(Instrumentation test, Bundle args) {
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> before = new HashMap<>(settings.getAll()), oldSaves = new HashMap<>(saves.getAll());
        String phase = args.getString("gallery_phase", "ui");
        Bundle result = new Bundle();
        Activity active = null;
        boolean prepared = false;
        try {
            String round = args.getString("gallery_round");
            if (round != null) require(round.matches("[A-Za-z0-9_-]+"), "Invalid gallery evidence round");
            evidencePrefix = round == null ? "round101-gallery" : round + "-gallery";
            animationPrefix = round == null ? "round102-gallery" : round + "-gallery";
            require(evidencePrefix.matches("[A-Za-z0-9_-]+"), "Invalid gallery evidence prefix");
            if (!phase.equals("cold")) require(settings.edit().remove("gallery_flags_v1").commit(), "Cannot isolate gallery progress");
            active = launch(test);
            final Activity target = active;
            await(() -> (Boolean) main(test, () -> get(get(target, "titleMenu"), "inputEnabled")), 120000);
            if (args.containsKey("gallery_root")) {
                File root = new File(args.getString("gallery_root")).getCanonicalFile();
                File files = test.getTargetContext().getFilesDir().getCanonicalFile();
                require(root.toPath().startsWith(files.toPath()) && !root.equals(files), "gallery_root must be an isolated private files directory");
                require(new File(root, "Rio.arc").isFile() && new File(root, "Chip8.arc").isFile(), "Isolated gallery resource root incomplete");
                main(test, () -> { AfterScenario.set(target, "gameRoot", root); return null; });
            }
            if (!phase.equals("cold")) {
                main(test, () -> invoke(target, "startOpening", new Class<?>[]{Integer.class, String.class, String.class, int.class}, null, "CO_01", "", 0));
                await(() -> flags(settings).contains("1500") && flags(settings).contains("1632") && flags(settings).contains("1038") && main(test, () -> get(target, "waitId")) != null, 180000);
                require(!flags(settings).contains("1030"), "Early CG discovery spuriously unlocked BGM01");
                screenshot(test, target, phase, "original-story");
                main(test, () -> { invoke(target, "clearOpening"); invoke(target, "showTitle"); return null; });
                if (phase.equals("prepare")) {
                    prepared = true;
                    result.putString("stream", "GALLERY_PREPARED original CO_01 executed CG flags1500/1632 and BGM09 flag1038 and committed them; BGM01 remains locked.\n");
                }
            } else require(flags(settings).contains("1500") && flags(settings).contains("1632") && flags(settings).contains("1038"), "Actual story discoveries did not survive process restart");
            if (!prepared) {
                // Empty flags are an explicit negative fixture, independent of actual progress.
                String root = ((File)get(target, "gameRoot")).getAbsolutePath();
                main(test, () -> invoke(target, "nativeGalleryOpen", new Class<?>[]{String.class, String.class}, root, ""));
                require(info(test, target).contains("\ntitle\n"), "EXTRA did not first present original GalleryTitle");
                main(test, () -> invoke(target, "nativeGalleryAction", new Class<?>[]{int.class}, 1));
                require(!enabled(info(test, target), 201), "Unseen CG1 was enabled");
                expectLocked(test, target, 201);
                main(test, () -> invoke(target, "nativeGalleryAction", new Class<?>[]{int.class}, 3));
                require(!enabled(info(test, target), 301), "Unheard BGM01 was enabled");
                expectLocked(test, target, 301);
                main(test, () -> invoke(target, "nativeGalleryClose"));

                Set<String> discovered = flags(settings);
                require(settings.edit().remove("gallery_flags_v1").commit(), "Cannot show explicit locked gallery fixture");
                main(test, () -> invoke(target, "showGallery"));
                View lockedGallery = awaitGallery(test, target);
                require(info(test, target).contains("\ntitle\n"), "Locked fixture bypassed GalleryTitle");
                click(test, (View)get(lockedGallery, "controls"), 1);
                screenshot(test, target, phase, "locked-cg-flags-empty");
                if (phase.equals("ui")) verifyTabFades(test, target, lockedGallery);
                click(test, (View)get(lockedGallery, "controls"), 201);
                require(info(test, target).contains("\nmenu\n"), "Empty gallery accepted locked CG input");
                backToEntry(test, target);
                test.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK);
                await(() -> !(Boolean)get(target, "settingsOpen"), 15000);
                require(settings.edit().putStringSet("gallery_flags_v1", discovered).commit(), "Cannot restore actual discoveries");

                // Reopen through the actual title EXTRA hit rectangle.
                await(() -> (Boolean)main(test, () -> get(get(target, "titleMenu"), "inputEnabled")), 30000);
                click(test, (View)get(target, "titleMenu"), 103);
                View gallery = awaitGallery(test, target);
                require(info(test, target).contains("\ntitle\n"), "Title EXTRA click bypassed original GalleryTitle");
                screenshot(test, target, phase, "extra-title-entry");
                click(test, (View)get(gallery, "controls"), 1);
                require(info(test, target).contains("tab=1 · page=1"), "Gallery did not open at original CG page1");
                require(enabled(info(test, target), 201), "Actual CO_01 discovery did not unlock CG1");
                screenshot(test, target, phase, "unlocked-cg-flags-1500-1632");
                require(!enabled(info(test, target), 202) && enabled(info(test, target), 2), "Locked CG or available Scene tab differs");
                click(test, (View)get(gallery, "controls"), 202);
                require(info(test, target).contains("\nmenu\n"), "Disabled CG thumbnail accepted input");
                click(test, (View)get(gallery, "controls"), 2);
                click(test, (View)get(gallery, "controls"), 101);
                require(info(test, target).contains("tab=2 · page=1") && !enabled(info(test, target), 201), "Scene tab did not retain the locked first replay");
                String lockedScene = info(test, target);
                click(test, (View)get(gallery, "controls"), 201);
                require(lockedScene.equals(info(test, target)), "Locked Scene replay accepted input");
                click(test, (View)get(gallery, "controls"), 1);
                require(info(test, target).contains("tab=1 · page=1") && enabled(info(test, target), 201)
                    && !enabled(info(test, target), 202), "Scene tab round-trip changed the discovered CG menu");
                click(test, (View)get(gallery, "controls"), 201);
                require(info(test, target).contains("\nbrowser\n"), "Unlocked CG did not open");
                require(info(test, target).contains("差分 1/1"), "Unseen CG differences were exposed");
                require(info(test, target).contains("EV_CO01E2M.png"), "Actual first-story CG flag1632 selected a different image");
                screenshot(test, target, phase, "cg-browser-actual-1632");
                require(((int[])main(test, () -> invoke(target, "nativeGalleryFrame"))).length == 1280 * 720 + 2, "CG frame dimensions differ");
                test.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK);
                require(info(test, target).contains("\nmenu\n") && info(test, target).contains("tab=1"), "Browser Back did not return to the CG menu");
                click(test, (View)get(gallery, "controls"), 201);
                click(test, (View)get(gallery, "controls"), 99);
                require(info(test, target).contains("\nmenu\n"), "Final unlocked CG difference did not return to menu");
                click(test, (View)get(gallery, "controls"), 108);
                require(info(test, target).contains("page=8"), "CG page8 callback differs");
                require(!enabled(info(test, target), 201) && !enabled(info(test, target), 203), "Locked/empty final-page entries enabled");
                screenshot(test, target, phase, "last-page8-locked");
                backToEntry(test, target);
                click(test, (View)get(gallery, "controls"), 1);
                require(info(test, target).contains("page=8"), "CG page8 was not retained through GalleryTitle");
                click(test, (View)get(gallery, "controls"), 101);
                require(info(test, target).contains("page=1"), "CG page1 callback differs");
                backToEntry(test, target);
                require(info(test, target).contains("\ntitle\n"), "Music entry did not begin at GalleryTitle");
                click(test, (View)get(gallery, "controls"), 3);
                require(enabled(info(test, target), 309) && !enabled(info(test, target), 301), "Actual BGM09 discovery did not survive cold startup, or BGM01 spuriously unlocked");
                verifyMusic(test, target, gallery, 309, 9, phase, "bgm09-playing-actual-1038");
                backToEntry(test, target);
                test.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK);
                await(() -> !(Boolean)get(target, "settingsOpen"), 15000);

                // BGM01 is explicitly seeded for player/control coverage, not story evidence.
                Set<String> seeded = flags(settings); seeded.add("1030"); seeded.add("1620");
                require(settings.edit().putStringSet("gallery_flags_v1", seeded).commit(), "Cannot seed BGM control fixture");
                main(test, () -> invoke(target, "showGallery"));
                gallery = awaitGallery(test, target);
                click(test, (View)get(gallery, "controls"), 1);
                click(test, (View)get(gallery, "controls"), 201);
                require(info(test, target).contains("差分 1/2"), "Two-difference fixture did not open at original first image");
                require(info(test, target).contains("EV_CO01A2M.png"), "CG flag1620 did not precede1632 in original order");
                String firstDifference = info(test, target).split("\n")[0];
                click(test, (View)get(gallery, "controls"), 99);
                require(info(test, target).contains("差分 2/2") && !info(test, target).split("\n")[0].equals(firstDifference), "CG Next did not visit second original difference");
                require(info(test, target).contains("EV_CO01E2M.png"), "CG second fixture difference differs from flag1632");
                screenshot(test, target, phase, "cg-browser-seeded-difference2");
                click(test, (View)get(gallery, "controls"), 99);
                require(info(test, target).contains("\nmenu\n"), "Last fixture difference did not return to gallery");
                click(test, (View)get(gallery, "controls"), 3);
                require(info(test, target).contains("tab=3") && enabled(info(test, target), 301) && !enabled(info(test, target), 302), "BGM unlock mapping differs");
                verifyMusic(test, target, gallery, 301, 1, phase, "bgm01-playing-seeded-1030");
                click(test, (View)get(gallery, "controls"), 11);
                await(() -> !(Boolean)get(target, "settingsOpen"), 15000);
                require(((View)get(target, "titleMenu")).getVisibility() == View.VISIBLE, "Gallery close did not restore title");
                result.putString("stream", "GALLERY_UI original CO_01 CG and BGM09 progress persisted; actual EXTRA click, locked inputs, one unlocked CG difference, pages1/8, BGM09 MediaPlayer play/position/stop, return to title passed. Extra CG difference and BGM01 used explicit seeded fixtures. " + (phase.equals("cold") ? "Cold process persistence verified.\n" : "\n"));
            }
            require(saves.getAll().equals(oldSaves), "Gallery changed ordinary save records");
        } catch (Throwable error) {
            result.putString("error", error.toString());
            result.putString("stream", "FAILED: " + android.util.Log.getStackTraceString(error) + "\n");
        } finally {
            if (active != null) { final Activity closing = active; test.runOnMainSync(closing::finish); }
            test.waitForIdleSync();
            if (!prepared) AutoSaveMarkerScenario.restore(settings, before);
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }

    private static Set<String> flags(SharedPreferences settings) { return new HashSet<>(settings.getStringSet("gallery_flags_v1", new HashSet<>())); }
    private static void backToEntry(Instrumentation test, Activity target) throws Exception {
        test.sendKeyDownUpSync(KeyEvent.KEYCODE_BACK); test.waitForIdleSync();
        require((Boolean)get(target, "settingsOpen") && info(test, target).contains("\ntitle\n"), "Submenu Back did not return to GalleryTitle");
        awaitGallery(test, target);
    }
    private static void verifyMusic(Instrumentation test, Activity target, View gallery, int action, int index, String phase, String label) throws Exception {
        click(test, (View)get(gallery, "controls"), action);
        require(info(test, target).contains("playing=" + index), "BGM selection did not update");
        await(() -> main(test, () -> ((Map<?, ?>)get(target, "audioSlots")).containsKey("systembgm")).equals(Boolean.TRUE), 15000);
        Object voice = main(test, () -> ((Map<?, ?>)get(target, "audioSlots")).get("systembgm"));
        MediaPlayer player = (MediaPlayer)get(voice, "player");
        await(() -> (Boolean)main(test, player::isPlaying), 15000);
        int position = (Integer)main(test, player::getCurrentPosition);
        Thread.sleep(500);
        require((Integer)main(test, player::getCurrentPosition) > position, "BGM MediaPlayer position did not advance");
        screenshot(test, target, phase, label);
        click(test, (View)get(gallery, "controls"), 10);
        require(info(test, target).contains("playing=0"), "BGM STOP callback differs");
        require(!(Boolean)main(test, () -> ((Map<?, ?>)get(target, "audioSlots")).containsKey("systembgm")), "BGM STOP retained audio slot");
        await(() -> !(Boolean)main(test, () -> ((Set<?>)get(target, "audioVoices")).contains(voice)), 5000);
    }
    private static boolean enabled(String info, int action) { for (String entry : info.split("\n", -1)[2].split(",")) if (entry.equals(Integer.toString(action))) return true; return false; }
    private static String info(Instrumentation test, Activity target) { return (String)main(test, () -> invoke(target, "nativeGalleryInfo")); }
    private static void expectLocked(Instrumentation test, Activity target, int action) {
        boolean failed = false;
        try { main(test, () -> invoke(target, "nativeGalleryAction", new Class<?>[]{int.class}, action)); }
        catch (IllegalStateException expected) { failed = true; }
        require(failed, "Locked native action " + action + " was accepted");
    }
    private static Activity launch(Instrumentation test) { return test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); }
    private static View awaitGallery(Instrumentation test, Activity target) throws Exception {
        View[] found = {null};
        await(() -> { found[0] = (View)main(test, () -> {
            Object cursor = get(target, "virtualMouse");
            for (Object candidate : ((Map<?, ?>)get(cursor, "surfaces")).keySet()) {
                View gallery = find(((Window)candidate).getDecorView()); if (gallery != null) return gallery;
            }
            return null;
        }); return found[0] != null; }, 30000);
        await(() -> (Boolean)main(test, () -> get(get(found[0], "controls"), "inputEnabled")) && found[0].getWidth() > 0, 15000);
        return found[0];
    }
    private static void screenshot(Instrumentation test, Activity target, String phase, String label) throws Exception {
        test.waitForIdleSync();
        View gallery = null;
        if ((Boolean)get(target, "settingsOpen")) {
            gallery = awaitGallery(test, target);
            final View shown = gallery;
            await(() -> shown.getAlpha() >= 0.99f, 15000);
            CountDownLatch submitted = new CountDownLatch(1);
            main(test, () -> {
                ViewTreeObserver.OnDrawListener[] listener = {null};
                listener[0] = () -> shown.post(() -> {
                    shown.getViewTreeObserver().removeOnDrawListener(listener[0]);
                    shown.postOnAnimation(() -> shown.postOnAnimation(submitted::countDown));
                });
                shown.getViewTreeObserver().addOnDrawListener(listener[0]);
                shown.invalidate();
                return null;
            });
            require(submitted.await(5, TimeUnit.SECONDS), "Gallery screenshot did not observe draw plus two vsyncs");
        }
        Bitmap captured = test.getUiAutomation().takeScreenshot();
        org.json.JSONObject metadata = new org.json.JSONObject();
        metadata.put("label", label).put("phase", phase).put("flags", new org.json.JSONArray(flags(test.getTargetContext().getSharedPreferences("player_settings", 0))));
        if (gallery != null) {
            metadata.put("native_info", info(test, target));
            if (label.equals("last-page8-locked")) {
                require(info(test, target).contains("page=8"), "Screenshot page8 metadata is stale");
                metadata.put("empty_slot203_matched_samples", compareEmptySlot(test, target, gallery, captured));
            }
        }
        File destination = new File(test.getTargetContext().getExternalFilesDir(null), evidencePrefix + "-" + phase + "-" + label + ".png");
        try (FileOutputStream output = new FileOutputStream(destination)) {
            require(captured.compress(Bitmap.CompressFormat.PNG, 100, output), "Could not write gallery screenshot");
        }
        java.nio.file.Files.write(new File(destination.getPath() + ".json").toPath(), metadata.toString(2).getBytes(java.nio.charset.StandardCharsets.UTF_8));
        android.util.Log.d("AdvHDGallery", "Screenshot " + metadata);
    }
    private static int compareEmptySlot(Instrumentation test, Activity target, View gallery, Bitmap captured) throws Exception {
        RectF bounds = (RectF)main(test, () -> {
            for (Object entry : (List<?>)get(get(gallery, "controls"), "entries")) if ((Integer)get(entry, "action") == 203) return get(entry, "hit");
            throw new AssertionError("Page8 empty slot203 hit region missing");
        });
        int[] frame = (int[])main(test, () -> invoke(target, "nativeGalleryFrame"));
        int[] origin = new int[2]; main(test, () -> { gallery.getLocationOnScreen(origin); return null; });
        float scale = Math.min(gallery.getWidth() / 1280f, gallery.getHeight() / 720f);
        float left = origin[0] + (gallery.getWidth() - 1280 * scale) / 2, top = origin[1] + (gallery.getHeight() - 720 * scale) / 2;
        int matched = 0, samples = 0;
        for (int y = (int)bounds.top + 3; y < bounds.bottom - 3; y += 4) for (int x = (int)bounds.left + 3; x < bounds.right - 3; x += 4) {
            int expected = frame[2 + y * 1280 + x], observed = captured.getPixel(Math.round(left + (x + 0.5f) * scale), Math.round(top + (y + 0.5f) * scale));
            boolean equal = true;
            for (int shift : new int[]{0, 8, 16}) if (Math.abs(((expected >> shift) & 255) - ((observed >> shift) & 255)) > 4) equal = false;
            if (equal) matched++; samples++;
        }
        require(samples > 0 && matched >= samples * 0.98, "Page8 screenshot empty slot203 did not match current native frame: " + matched + "/" + samples);
        return matched;
    }
    private static View find(View view) {
        if (view.getClass().getSimpleName().equals("OriginalGalleryView")) return view;
        if (view instanceof ViewGroup) for (int i = 0; i < ((ViewGroup)view).getChildCount(); i++) { View found = find(((ViewGroup)view).getChildAt(i)); if (found != null) return found; }
        return null;
    }
    private static void click(Instrumentation test, View menu, int action) throws Exception {
        await(() -> (Boolean)main(test, () -> get(menu, "inputEnabled")) && menu.getWidth() > 0, 15000);
        main(test, () -> { rawClick(menu, action); return null; });
        test.waitForIdleSync();
    }
    private static void rawClick(View menu, int action) throws Exception {
            Object selected = null;
            for (Object entry : (List<?>)get(menu, "entries")) if ((Integer)get(entry, "action") == action) { selected = entry; break; }
            require(selected != null, "No original hit rectangle for action " + action);
            RectF hit = (RectF)get(selected, "hit"); float scale = Math.min(menu.getWidth() / 1280f, menu.getHeight() / 720f);
            float x = (menu.getWidth() - 1280 * scale) / 2 + hit.centerX() * scale, y = (menu.getHeight() - 720 * scale) / 2 + hit.centerY() * scale;
            long now = SystemClock.uptimeMillis();
            for (int kind : new int[]{MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP}) { MotionEvent event = MotionEvent.obtain(now, now, kind, x, y, 0); menu.dispatchTouchEvent(event); event.recycle(); }
    }
    private interface Work { Object run() throws Exception; }
    private static Object main(Instrumentation test, Work work) {
        Object[] value = {null}; Throwable[] failure = {null};
        test.runOnMainSync(() -> { try { value[0] = work.run(); } catch (Throwable error) { failure[0] = error; } });
        if (failure[0] != null) { if (failure[0] instanceof RuntimeException) throw (RuntimeException)failure[0]; if (failure[0] instanceof Error) throw (Error)failure[0]; throw new RuntimeException(failure[0]); }
        return value[0];
    }
    private static Object get(Object object, String name) throws Exception { Field field = object.getClass().getDeclaredField(name); field.setAccessible(true); return field.get(object); }
    private static Object invoke(Activity target, String name) throws Exception { return invoke(target, name, new Class<?>[0]); }
    private static Object invoke(Activity target, String name, Class<?>[] types, Object... args) throws Exception {
        Method method = MainActivity.class.getDeclaredMethod(name, types); method.setAccessible(true);
        try { return method.invoke(target, args); } catch (InvocationTargetException error) { if (error.getCause() instanceof RuntimeException) throw (RuntimeException)error.getCause(); throw error; }
    }
    private interface Check { boolean get() throws Exception; }
    private static void await(Check check, long timeout) throws Exception { long end = SystemClock.uptimeMillis() + timeout; while (SystemClock.uptimeMillis() < end) { if (check.get()) return; Thread.sleep(100); } throw new AssertionError("Timed out waiting for gallery state"); }
    private static void require(boolean condition, String message) { if (!condition) throw new AssertionError(message); }
}
