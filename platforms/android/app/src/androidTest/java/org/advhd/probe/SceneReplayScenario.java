package org.advhd.probe;

import static org.advhd.probe.AfterScenario.await;
import static org.advhd.probe.AfterScenario.click;
import static org.advhd.probe.AfterScenario.get;
import static org.advhd.probe.AfterScenario.info;
import static org.advhd.probe.AfterScenario.invoke;
import static org.advhd.probe.AfterScenario.main;
import static org.advhd.probe.AfterScenario.require;
import static org.advhd.probe.AfterScenario.set;
import static org.advhd.probe.AfterScenario.sha256;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.media.MediaPlayer;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.View;
import android.view.Window;
import android.widget.Button;
import android.widget.TextView;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Collections;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import org.json.JSONArray;
import org.json.JSONObject;
import kotlin.jvm.functions.Function1;

/** Original Scene resources; unlock flags are explicitly seeded UI fixtures. */
final class SceneReplayScenario {
    private static final String FLAGS = "gallery_flags_v1";

    static void run(Instrumentation test, Bundle args) {
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> oldSettings = new HashMap<>(settings.getAll()), oldSaves = new HashMap<>(saves.getAll());
        Bundle result = new Bundle(); JSONArray observations = new JSONArray(); Activity active = null;
        String phase = args.getString("scene_phase");
        String prefix = args.getString("scene_prefix", "round120-scene");
        try {
            require(prefix.matches("round120-[A-Za-z0-9_-]+"), "Scene evidence prefix must belong to round120");
            require(args.containsKey("scene_root"), "Missing isolated scene_root");
            File root = new File(args.getString("scene_root")).getCanonicalFile();
            File privateFiles = test.getTargetContext().getFilesDir().getCanonicalFile();
            require(root.toPath().startsWith(privateFiles.toPath()) && !root.equals(privateFiles), "scene_root must be an isolated private files directory");
            require(new File(root, "Rio.arc").isFile() && new File(root, "Rio1.arc").isFile() && new File(root, "Chip8.arc").isFile(), "Isolated Scene resource root incomplete");
            require(settings.edit().putInt("message_speed", 100).putInt("effect_speed", 2).putBoolean("click_voice", false).commit(), "Cannot configure Scene fixture");
            SharedPreferences.Editor confirmations = settings.edit();
            for (String key : oldSettings.keySet()) if (key.startsWith("skip_confirm_")) confirmations.remove(key);
            require(confirmations.commit(), "Cannot enable explicit Scene confirmation fixture");
            SharedPreferences.Editor legacy = saves.edit();
            for (String key : oldSaves.keySet()) if (key.startsWith("anna_completed:")) legacy.remove(key);
            require(legacy.commit(), "Cannot isolate legacy unlock fixture");
            File saveXml = new File(test.getTargetContext().getApplicationInfo().dataDir, "shared_prefs/opening_checkpoint_v1.xml");
            byte[] originalSaveBytes = Files.readAllBytes(saveXml.toPath());
            active = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            final Activity a = active;
            await(() -> (Boolean)main(test, () -> get(get(a, "titleMenu"), "inputEnabled")), 120000);
            main(test, () -> { set(a, "gameRoot", root); return null; });
            if ("menu".equals(phase)) {
                checkMenu(test, a, settings, Collections.emptySet(), 0, observations);
                for (int selection = 1; selection <= 18; selection++) {
                    Set<String> flags = Collections.singleton(Integer.toString(1099 + selection));
                    checkMenu(test, a, settings, flags, selection, observations);
                }
            } else if ("first".equals(phase) || "full".equals(phase) || "exit".equals(phase)) {
                int selection = Integer.parseInt(args.getString("scene_selection"));
                require(selection >= 1 && selection <= 18, "Unverified Scene selection");
                JSONArray fixture = new JSONArray(new String(Files.readAllBytes(new File(args.getString("scene_fixture")).toPath()), StandardCharsets.UTF_8));
                require(fixture.length() > 0, "Missing independent original Scene text fixture");
                int music = Integer.parseInt(args.getString("scene_music", "20"));
                require(music == 0 || music == 1 || music == 20, "Unverified Scene music fixture");
                launch(test, a, settings, selection, "exit".equals(phase) ? music : -1);
                JSONObject expected = fixture.getJSONObject(0);
                AfterScenario.waitText(test, a, expected.getString("script"), expected.getInt("resume_pc"));
                verifyDataDisabled(test, a, saves);
                require(((String)main(test, () -> get(a, "storyEntry"))).startsWith("S1:scene:" + selection + ":"), "Actual Scene story entry differs");
                int pages = "full".equals(phase) ? fixture.length() : 1;
                for (int page = 0; page < pages; page++) {
                    expected = fixture.getJSONObject(page);
                    AfterScenario.waitText(test, a, expected.getString("script"), expected.getInt("resume_pc"));
                    require((Boolean)main(test, () -> get(a, "dataActionsDisabled")), "Scene data actions became enabled");
                    verifyText(test, a, expected, observations);
                    if (page + 1 < pages || "full".equals(phase)) main(test, () -> ((TextView)get(a, "subtitle")).performClick());
                }
                if ("exit".equals(phase)) {
                    require(settings.edit().putBoolean("skip_confirm_1", true).putBoolean("skip_confirm_2", false).commit(), "Cannot isolate ALBUM confirmation preference");
                    Object waiting = main(test, () -> get(a, "waitId"));
                    Object pc = main(test, () -> get(a, "currentPc"));
                    String entry = (String)main(test, () -> get(a, "storyEntry"));
                    main(test, () -> invoke(a, "confirmStoryReturn"));
                    clickConfirmation(test, a, android.R.id.button2);
                    require(waiting.equals(main(test, () -> get(a, "waitId"))) && pc.equals(main(test, () -> get(a, "currentPc"))), "Cancel changed the Scene wait/PC");
                    require(entry.equals(main(test, () -> get(a, "storyEntry"))), "Cancel changed the Scene entry snapshot");
                    verifyText(test, a, fixture.getJSONObject(0), observations);
                    main(test, () -> invoke(a, "confirmStoryReturn"));
                    clickConfirmation(test, a, android.R.id.button1);
                }
                if ("full".equals(phase) || "exit".equals(phase)) {
                    View gallery = returnedGallery(test, a);
                    String returned = info(test, a);
                    require(returned.contains("\nmenu\n") && returned.contains("tab=2")
                        && returned.contains("page=" + ((selection - 1) / 12 + 1)), "Scene did not naturally return to its original page");
                    require((Boolean)main(test, () -> get(get(gallery, "controls"), "inputEnabled")), "Returned Scene menu input disabled");
                    main(test, () -> {
                        require(!(Boolean)get(a, "dataActionsDisabled"), "Returned Scene retained data restriction");
                        boolean hasSlot = invoke(a, "checkpointPc", new Class<?>[]{int.class}, 1) != null;
                        require(((Button)get(a, "loadButton")).isEnabled() == hasSlot, "Returned Scene retained stale load-button state");
                        return null;
                    });
                    if ("exit".equals(phase)) {
                        require(returned.contains("playing=" + music), "Early exit lost selected gallery music");
                        verifyReturnedMusic(test, a, music, observations);
                        require(main(test, () -> get(a, "waitId")) == null && main(test, () -> get(a, "currentPc")) == null,
                            "Early exit retained story wait/PC");
                        require((Boolean)main(test, () -> ((java.util.List<?>)get(a, "dialogueHistory")).isEmpty()), "Early exit retained story history");
                        require(!(Boolean)main(test, () -> get(a, "ownsNativeSession")), "Early exit retained owned native session");
                    }
                    observations.put(new JSONObject().put("natural_return", returned).put("pages", pages));
                    saveScreenshot(test, prefix + "-" + phase);
                    click(test, (View)get(gallery, "controls"), 13);
                    require(info(test, a).contains("\ntitle\n"), "Returned Scene Back did not reach GalleryTitle");
                    AfterScenario.closeGallery(test, a);
                }
            } else throw new AssertionError("Unknown Scene phase " + phase);
            require(saves.getAll().equals(withoutLegacy(oldSaves)), "Scene fixture unexpectedly changed save records");
            require(Arrays.equals(originalSaveBytes, Files.readAllBytes(saveXml.toPath())), "Scene changed persisted save XML bytes");
            if (!"full".equals(phase) && !"exit".equals(phase)) saveScreenshot(test, prefix + "-" + phase);
            result.putString("stream", "SCENE_" + phase.toUpperCase(java.util.Locale.ROOT) + " passed; explicitly seeded unlock fixture, isolated original resources.\n");
        } catch (Throwable error) {
            result.putString("error", error.toString());
            result.putString("stream", "FAILED: " + android.util.Log.getStackTraceString(error) + "\n");
        } finally {
            if (active != null) { final Activity a = active; main(test, () -> { invoke(a, "clearOpening"); a.finish(); return null; }); }
            test.waitForIdleSync();
            AutoSaveMarkerScenario.restore(settings, oldSettings);
            AutoSaveMarkerScenario.restore(saves, oldSaves);
            try {
                Files.write(new File(test.getTargetContext().getExternalFilesDir(null), prefix + "-" + phase + ".json").toPath(),
                    new JSONObject().put("phase", phase).put("explicit_seed_fixture", true).put("observations", observations)
                        .put("passed", !result.containsKey("error")).put("error", result.getString("error", "")).toString(2).getBytes(StandardCharsets.UTF_8));
            } catch (Exception error) { throw new RuntimeException(error); }
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }

    private static Map<String, ?> withoutLegacy(Map<String, ?> before) {
        Map<String, Object> expected = new HashMap<>(before);
        expected.keySet().removeIf(key -> key.startsWith("anna_completed:"));
        return expected;
    }

    private static View open(Instrumentation t, Activity a, SharedPreferences settings, Set<String> flags) throws Exception {
        AfterScenario.seed(settings, new HashSet<>(flags));
        View gallery = AfterScenario.open(t, a);
        click(t, (View)get(gallery, "controls"), 2);
        require(info(t, a).contains("tab=2"), "Scene tab did not open");
        // POSITION remembers the previous Scene page; select page1 explicitly for this fixture.
        click(t, (View)get(gallery, "controls"), 101);
        require(info(t, a).contains("page=1"), "Scene fixture could not select page1");
        return gallery;
    }

    private static void checkMenu(Instrumentation t, Activity a, SharedPreferences settings, Set<String> flags,
                                  int unlocked, JSONArray log) throws Exception {
        View gallery = open(t, a, settings, flags); View controls = (View)get(gallery, "controls");
        for (int page = 1; page <= 2; page++) {
            click(t, controls, 100 + page);
            String state = info(t, a);
            require(state.contains("tab=2") && state.contains("page=" + page), "Scene page switch failed");
            for (int slot = 1; slot <= 12; slot++) {
                int selection = (page - 1) * 12 + slot;
                require(AfterScenario.enabled(state, 200 + slot) == (selection == unlocked), "Scene unlock/empty-slot differs at selection=" + selection);
            }
            // Exercise an original locked thumbnail; enabled flags alone do not prove input rejection.
            int lockedSlot = page == 1 && unlocked == 1 ? 2 : 1;
            if ((page - 1) * 12 + lockedSlot != unlocked) {
                click(t, controls, 200 + lockedSlot);
                require(state.equals(info(t, a)), "Locked Scene thumbnail accepted input");
            }
            log.put(new JSONObject().put("seed_flags", new JSONArray(flags)).put("page", page).put("gallery_info", state));
        }
        t.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK);
        await(() -> info(t, a).contains("\ntitle\n"), 15000);
        AfterScenario.closeGallery(t, a);
    }

    private static void launch(Instrumentation t, Activity a, SharedPreferences settings, int selection, int music) throws Exception {
        Set<String> flags = new HashSet<>(Collections.singleton(Integer.toString(1099 + selection)));
        if (music == 1 || music == 20) flags.add(Integer.toString(1029 + music));
        View gallery = open(t, a, settings, flags);
        View controls = (View)get(gallery, "controls");
        if (music >= 0) {
            click(t, controls, 3);
            click(t, controls, music == 0 ? 10 : 300 + music);
            require(info(t, a).contains("playing=" + music), "Cannot prepare selected gallery music");
            click(t, controls, 2);
        }
        click(t, controls, 100 + (selection - 1) / 12 + 1);
        click(t, controls, 200 + (selection - 1) % 12 + 1);
    }

    private static void verifyText(Instrumentation t, Activity a, JSONObject expected, JSONArray log) throws Exception {
        String text = (String)main(t, () -> ((TextView)get(a, "subtitle")).getText().toString());
        String speaker = (String)main(t, () -> ((TextView)get(a, "speaker")).getText().toString());
        require(expected.getString("utf8_sha256").equals(sha256(text)), "Original Scene CP932 text digest differs");
        require(expected.getString("speaker").equals(speaker), "Original Scene speaker differs");
        log.put(new JSONObject().put("script", expected.getString("script")).put("resume_pc", expected.getInt("resume_pc"))
            .put("utf8_sha256", sha256(text)).put("speaker", speaker));
    }

    @SuppressWarnings("unchecked")
    private static void verifyDataDisabled(Instrumentation t, Activity a, SharedPreferences saves) throws Exception {
        Map<String, ?> before = new HashMap<>(saves.getAll());
        Object wait = main(t, () -> get(a, "waitId"));
        Object pc = main(t, () -> get(a, "currentPc"));
        main(t, () -> {
            require((Boolean)get(a, "dataActionsDisabled"), "Original replay DISABLEDATA was not applied");
            require(!((Boolean)get(a, "gesturesDisabled")), "Scene incorrectly disabled dialogue gestures");
            require(!((Button)get(a, "saveButton")).isEnabled() && !((Button)get(a, "loadButton")).isEnabled(), "Scene save/load buttons enabled");
            Function1<Integer, Boolean> enabled = (Function1<Integer, Boolean>)get(get(a, "messageMenu"), "enabled");
            for (int action : new int[]{7, 8, 9, 10}) require(!enabled.invoke(action), "Scene data menu action enabled: " + action);
            for (int slot : new int[]{0, 1, 90, 201}) {
                invoke(a, "saveCheckpoint", new Class<?>[]{int.class}, slot);
                invoke(a, "loadCheckpoint", new Class<?>[]{int.class}, slot);
            }
            invoke(a, "chooseCheckpoint", new Class<?>[]{boolean.class}, true);
            invoke(a, "chooseCheckpoint", new Class<?>[]{boolean.class}, false);
            invoke(a, "returnToPreviousChoice");
            require(wait.equals(get(a, "waitId")) && pc.equals(get(a, "currentPc")), "Blocked Scene data action advanced/restarted playback");
            return null;
        });
        require(before.equals(saves.getAll()), "Blocked Scene data actions changed original save records");
    }

    private static View returnedGallery(Instrumentation t, Activity a) throws Exception {
        View[] found = {null};
        await(() -> {
            found[0] = (View)main(t, () -> {
                for (Object surface : ((Map<?, ?>)get(get(a, "virtualMouse"), "surfaces")).keySet()) {
                    View gallery = AfterScenario.find(((Window)surface).getDecorView());
                    if (gallery != null) return gallery;
                }
                return null;
            });
            return found[0] != null && (Boolean)main(t, () -> get(get(found[0], "controls"), "inputEnabled"));
        }, 120000);
        return found[0];
    }

    private static void clickConfirmation(Instrumentation t, Activity a, int buttonId) throws Exception {
        View[] button = {null};
        await(() -> (Boolean)main(t, () -> {
            for (Object surface : ((Map<?, ?>)get(get(a, "virtualMouse"), "surfaces")).keySet()) {
                View candidate = ((Window)surface).getDecorView().findViewById(buttonId);
                if (candidate != null && candidate.isShown()) { button[0] = candidate; return true; }
            }
            return false;
        }), 10000);
        float[] point = (float[])main(t, () -> {
            int[] origin = new int[2]; button[0].getLocationOnScreen(origin);
            return new float[]{origin[0] + button[0].getWidth() / 2f, origin[1] + button[0].getHeight() / 2f};
        });
        long time = SystemClock.uptimeMillis();
        for (int action : new int[]{MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP}) {
            MotionEvent event = MotionEvent.obtain(time, time, action, point[0], point[1], 0);
            t.sendPointerSync(event); event.recycle();
        }
        t.waitForIdleSync();
        await(() -> (Boolean)main(t, () -> !button[0].isShown()), 10000);
    }

    private static void verifyReturnedMusic(Instrumentation t, Activity a, int music, JSONArray log) throws Exception {
        if (music == 0) {
            require(!(Boolean)main(t, () -> ((Map<?, ?>)get(a, "audioSlots")).containsKey("systembgm")), "Silent gallery exit started system music");
            log.put(new JSONObject().put("restored_music", 0));
            return;
        }
        await(() -> (Boolean)main(t, () -> ((Map<?, ?>)get(a, "audioSlots")).containsKey("systembgm")), 15000);
        Object voice = main(t, () -> ((Map<?, ?>)get(a, "audioSlots")).get("systembgm"));
        MediaPlayer player = (MediaPlayer)get(voice, "player");
        await(() -> (Boolean)main(t, player::isPlaying), 15000);
        int position = (Integer)main(t, player::getCurrentPosition);
        Thread.sleep(300);
        int after = (Integer)main(t, player::getCurrentPosition);
        require(after > position, "Restored gallery music did not progress");
        log.put(new JSONObject().put("restored_music", music).put("position_before_ms", position).put("position_after_ms", after));
    }

    private static void saveScreenshot(Instrumentation t, String name) throws Exception {
        t.waitForIdleSync();
        Bitmap screenshot = t.getUiAutomation().takeScreenshot();
        try (FileOutputStream out = new FileOutputStream(new File(t.getTargetContext().getExternalFilesDir(null), name + ".png"))) {
            require(screenshot.compress(Bitmap.CompressFormat.PNG, 100, out), "Cannot save Scene screenshot");
        } finally { screenshot.recycle(); }
    }
}
