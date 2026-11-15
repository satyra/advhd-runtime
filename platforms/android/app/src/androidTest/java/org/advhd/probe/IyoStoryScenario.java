package org.advhd.probe;

import static org.advhd.probe.AfterScenario.get;
import static org.advhd.probe.AfterScenario.invoke;
import static org.advhd.probe.AfterScenario.main;
import static org.advhd.probe.AfterScenario.require;
import static org.advhd.probe.AfterScenario.sha256;

import android.app.Activity;
import android.app.AlertDialog;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.drawable.BitmapDrawable;
import android.media.MediaPlayer;
import android.os.Bundle;
import android.os.Process;
import android.os.SystemClock;
import android.util.Base64;
import android.util.Log;
import android.view.View;
import android.widget.ImageView;
import android.widget.ListView;
import android.widget.TextView;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import org.json.JSONArray;
import org.json.JSONObject;

/** Traverses the original IYO route. The driver force-stops the app between invocations. */
final class IyoStoryScenario {
    private static final String TAG = "AdvHDIyoQA";
    private static final String SLOT = "slot_130_";
    private static final String FLAGS = "gallery_flags_v1";
    private static final String COMPLETION = "1009";
    private static final String CHOICE = "CO_11_SELECT:169:2";
    private static final String ENTRY = "S1:opening";
    private static final int TOTAL_PAGES = 4566;
    private static final int PREVIOUS_JOURNAL_BUDGET_PAGE = 4466;
    private static final long PREVIOUS_JOURNAL_EVENT_LIMIT = 1_000_000;
    private static final int LAST_IYO_12_PAGE = 4484;
    private static final int ADDITIVE_FLASH_PC = 0x1b8c5;
    private static final int SCALE_WAIT_PC = 0x1b94c;
    private static final int ED_02_PLAY_PC = 0x1bb1a;
    private static final long PAGE_TIMEOUT_MS = 180_000;
    private static final long ED_02_PLAYBACK_TIMEOUT_MS = 300_000;
    private static final long RESTORE_TIMEOUT_MS = 1_800_000;
    private static final long CHECKPOINT_PUBLICATION_GRACE_MS = 8_000;
    private static final Class<?>[] SLOT_PARAMETER = {int.class};
    private static final Pattern JOURNAL_RESOURCE = Pattern.compile("resources:([0-9a-f]{64})=");

    private final Instrumentation test;
    private final Bundle args;
    private final String evidencePrefix;
    private final SharedPreferences settings;
    private final SharedPreferences saves;
    private final File privateDir;
    private final File evidenceDir;
    private final JSONArray log = new JSONArray();
    private final Set<String> sampledAudio = new HashSet<>();
    private final Set<String> observedMovies = new HashSet<>();

    private Activity activity;
    private int start;
    private int end;
    private int page;
    private int verifiedPages;
    private int audioSamples;
    private boolean keepCheckpoint;
    private boolean keepCompletion;
    private String expected = "title";
    private long classicWait = -1L;
    private long classicWaitSeenAt;
    private long blockedCheckpointWait = -1L;
    private long blockedCheckpointSeenAt;
    private Long flashWait;
    private long ed02ObservedAt;

    private IyoStoryScenario(Instrumentation test, Bundle args) {
        this.test = test;
        this.args = args;
        String evidenceRound = args.getString("evidence_round", "round118");
        require(evidenceRound.matches("round[0-9]+"), "Invalid IYO evidence_round");
        evidencePrefix = evidenceRound + "-iyo-";
        settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        privateDir = test.getTargetContext().getFilesDir();
        evidenceDir = test.getTargetContext().getExternalFilesDir(null);
    }

    static void run(Instrumentation test, Bundle args) {
        new IyoStoryScenario(test, args).run();
    }

    private void run() {
        String phase = args.getString("iyo_phase");
        Map<String, Object> oldSettings = new HashMap<>(settings.getAll());
        Map<String, Object> oldSaves = new HashMap<>(saves.getAll());
        Bundle result = new Bundle();
        Throwable failure = null;
        try {
            switch (phase) {
                case "title":
                    launch();
                    require(flags().contains(COMPLETION), "Cold title lost natural IYO flag 1009");
                    require("AdvHD · 标题".equals(main(test, () -> text("status"))),
                            "Cold title displays a stale route-specific completion message");
                    screenshot("natural-title-cold");
                    break;
                case "prepare":
                case "cold":
                case "finish":
                    play(phase);
                    break;
                default:
                    throw new AssertionError("Unknown IYO phase " + phase);
            }
        } catch (Throwable error) {
            failure = error;
        } finally {
            String actual = "activity unavailable";
            try {
                if (activity != null) {
                    actual = (String) main(test, this::state);
                    main(test, () -> {
                        invoke(activity, "clearOpening");
                        activity.finish();
                        return null;
                    });
                    test.waitForIdleSync();
                }
            } catch (Throwable cleanup) {
                if (failure == null) failure = cleanup;
                else failure.addSuppressed(cleanup);
            } finally {
                try {
                    if (failure == null && keepCheckpoint) oldSaves.putAll(slotRecord());
                    if (failure == null && keepCompletion) {
                        Set<String> completed = new HashSet<>(stringSet(oldSettings.get(FLAGS)));
                        completed.add(COMPLETION);
                        oldSettings.put(FLAGS, completed);
                    }
                    try {
                        AutoSaveMarkerScenario.restore(saves, oldSaves);
                        require(saves.getAll().equals(oldSaves), "Save preferences differ after IYO cleanup");
                    } finally {
                        AutoSaveMarkerScenario.restore(settings, oldSettings);
                        require(settings.getAll().equals(oldSettings), "Player preferences differ after IYO cleanup");
                    }
                } catch (Throwable cleanup) {
                    if (failure == null) failure = cleanup;
                    else failure.addSuppressed(cleanup);
                }
            }
            try {
                log.put(new JSONObject().put("phase", phase).put("pid", Process.myPid())
                        .put("start", start).put("end", end).put("verified_pages", verifiedPages)
                        .put("actual_audio_progress_samples", audioSamples)
                        .put("failure", failure == null ? JSONObject.NULL
                                : context(actual) + " " + Log.getStackTraceString(failure)));
                writeJson(new File(evidenceDir, evidenceName() + ".json"), log.toString(2));
            } catch (Throwable output) {
                if (failure == null) failure = output;
                else failure.addSuppressed(output);
            }
            if (failure != null) {
                String message = context(actual) + " " + Log.getStackTraceString(failure);
                result.putString("error", message);
                result.putString("stream", "FAILED: " + message + "\n");
            } else {
                result.putString("stream", "IYO_STORY phase=" + phase + " start=" + start + " end=" + end
                        + " verified_pages=" + verifiedPages + " audio_progress_samples=" + audioSamples + "\n");
            }
        }
        test.finish(result.containsKey("error") ? Activity.RESULT_CANCELED : Activity.RESULT_OK, result);
    }

    private String evidenceName() {
        String phase = args.getString("iyo_phase");
        return evidencePrefix + ("title".equals(phase) ? phase : phase + "-" + start + "-" + end);
    }

    @SuppressWarnings("unchecked")
    private static Set<String> stringSet(Object value) {
        return value == null ? Collections.emptySet() : (Set<String>) value;
    }

    private Set<String> flags() {
        return settings.getStringSet(FLAGS, Collections.emptySet());
    }

    private void launch() throws Exception {
        activity = test.startActivitySync(new Intent(test.getTargetContext(), MainActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        String root = args.getString("iyo_root");
        if (root != null) {
            File isolated = new File(root);
            require(isolated.isAbsolute() && isolated.isDirectory(), "Invalid original resource root " + root);
            main(test, () -> {
                AfterScenario.set(activity, "gameRoot", isolated);
                return null;
            });
        }
        await(() -> (Boolean) main(test, () -> atTitle() && (Boolean) get(get(activity, "titleMenu"), "inputEnabled")));
    }

    private void play(String phase) throws Exception {
        boolean prepare = phase.equals("prepare");
        boolean finish = phase.equals("finish");
        boolean flashClick = Boolean.parseBoolean(args.getString("iyo_flash_click", "false"));
        start = Integer.parseInt(args.getString("iyo_start", prepare ? "1" : ""));
        end = finish ? TOTAL_PAGES : Integer.parseInt(args.getString("iyo_end"));
        page = start;
        String fixturePath = args.getString("iyo_fixture");
        require(fixturePath != null, "Missing independent original fixture path");
        File fixtureFile = new File(fixturePath);
        if (!fixtureFile.isAbsolute()) fixtureFile = new File(privateDir, fixturePath);
        JSONArray fixture = new JSONArray(read(fixtureFile));
        require(fixture.length() <= TOTAL_PAGES && start > 0 && start <= end && end <= fixture.length()
                && (!prepare || start == 1), "Invalid IYO fixture length or segment bounds");
        require("IYO_01:266".equals(identity(fixture.getJSONObject(0))), "Original fixture does not begin at IYO_01:266");
        require(!finish || fixture.length() == TOTAL_PAGES, "Full original route fixture is required for title");
        require(!flashClick || (finish && start <= LAST_IYO_12_PAGE),
                "Original IYO flash input must run in a finish segment containing page 4484");

        Set<String> flags = new HashSet<>(flags());
        flags.remove(COMPLETION);
        require(settings.edit().putInt("message_speed", 100).putInt("effect_speed", 2)
                .putBoolean("click_voice", false).putStringSet(FLAGS, flags).commit(), "Cannot set IYO test preferences");
        launch();
        if (prepare) enterChoice();
        else {
            expected = identity(fixture.getJSONObject(start - 1));
            requireSavedIdentity(expected);
            load(130);
        }

        long previousWait = -1L;
        for (page = start; page <= end; page++) {
            JSONObject original = fixture.getJSONObject(page - 1);
            expected = identity(original);
            JSONObject rendered = awaitPage(original, previousWait);
            previousWait = rendered.getLong("wait_id");
            log.put(rendered);
            verifiedPages++;
            if (finish && (page == PREVIOUS_JOURNAL_BUDGET_PAGE || page == end)) {
                auditJournalCapacity(rendered);
            }
            if (flashClick && page == LAST_IYO_12_PAGE + 1) {
                verifyFlashContinuation(rendered);
                setEffectSpeed(2);
            }
            if (page == start && !prepare) checkColdCheckpoint();
            boolean saving = page == end && !finish;
            if (saving) saveBoundary();
            if (page == start || page % 40 == 1 || page == end || audioSamples == 0) sampleAudio(rendered);
            if (page == start || page == end || page % 500 == 0) {
                screenshot("page" + page);
                Log.i(TAG, "page=" + page + " identity=" + expected + " verified_pages=" + verifiedPages);
            }
            if (saving) {
                require(audioSamples > 0, "No actual original audio progression observed in segment");
                keepCheckpoint = true;
                return;
            }
            if (flashClick && page == LAST_IYO_12_PAGE) {
                exerciseOriginalFlashClick(previousWait);
            } else {
                advance(previousWait);
            }
        }
        page = end;
        expected = "title after " + identity(fixture.getJSONObject(end - 1));
        awaitTitleReturn(previousWait);
        require(flags().contains(COMPLETION), "Natural IYO completion did not persist flag 1009");
        require(audioSamples > 0, "No actual original audio progression observed in final segment");
        log.put(new JSONObject().put("natural_title", true).put("completion_flag", 1009));
        screenshot("natural-title");
        keepCompletion = true;
    }

    private void enterChoice() throws Exception {
        expected = "CO_11_SELECT:169";
        require(slotRecord().isEmpty(), "Temporary IYO slot 130 is occupied");
        require(saves.getInt("slot_201_pc", -1) == 169
                && "CO_11_SELECT".equals(saves.getString("slot_201_script", ""))
                && saves.getString("slot_201_choices", "").isEmpty(), "Original unchosen slot 201 differs");
        load(201);
        await(() -> (Boolean) main(test, () -> {
            AlertDialog choice = (AlertDialog) get(activity, "choiceDialog");
            return choice != null && choice.isShowing() && get(activity, "restorePc") == null;
        }), RESTORE_TIMEOUT_MS);
        main(test, () -> {
            AlertDialog choice = (AlertDialog) get(activity, "choiceDialog");
            ListView choices = choice.getListView();
            View item = choices.getChildAt(1 - choices.getFirstVisiblePosition());
            require(item != null && choices.performItemClick(item, 1, choices.getItemIdAtPosition(1)),
                    "Original route dialog did not accept index 1");
            return null;
        });
        await(() -> (Boolean) main(test, () -> {
            if (get(activity, "choiceDialog") != null) return false;
            require(CHOICE.equals(get(activity, "choiceHistory")), "Original choice index 1 did not produce " + CHOICE);
            return true;
        }));
        log.put(new JSONObject().put("source_slot", 201).put("choice_index", 1).put("choice", CHOICE));
    }

    private void load(int slot) {
        main(test, () -> invoke(activity, "loadCheckpoint", SLOT_PARAMETER, slot));
    }

    private static String identity(JSONObject row) throws Exception {
        return row.getString("script") + ":" + row.getInt("resume_pc");
    }

    private String currentIdentity() throws Exception {
        return get(activity, "currentScript") + ":" + get(activity, "currentPc");
    }

    private boolean atTitle() throws Exception {
        return ((View) get(activity, "titleMenu")).getVisibility() == View.VISIBLE;
    }

    private String state() throws Exception {
        return currentIdentity() + " wait=" + get(activity, "waitId")
                + " animation_wait=" + get(activity, "animationWait") + " restore_pc=" + get(activity, "restorePc")
                + " restoring=" + get(activity, "restoringJournal")
                + " checkpoint_blocked=" + get(activity, "callbackCheckpointBlocked")
                + " journal_length=" + ((String) get(activity, "checkpointJournal")).length()
                + " journal_required=" + get(activity, "sessionRequiresJournal")
                + " parallel_text=" + get(activity, "parallelTextDisplayed")
                + " parallel_checkpoint_published=" + get(activity, "parallelCheckpointPublished")
                + " parallel_phase_available=" + get(activity, "parallelPhaseAvailable")
                + " reveal_pending=" + (get(activity, "textReveal") != null)
                + " text_length=" + text("subtitle").length() + " status=" + text("status");
    }

    private String context(String actual) {
        return "page=" + page + " verified_pages=" + verifiedPages + " expected=" + expected + " actual=" + actual;
    }

    private String text(String name) throws Exception {
        return ((TextView) get(activity, name)).getText().toString();
    }

    private void checkRunning() throws Exception {
        require((Boolean) get(activity, "running"), "Original script stopped at " + state());
        require(get(activity, "choiceDialog") == null, "Unexpected additional route choice");
    }

    private Long textBoundaryAfter(long previousWait, boolean checkExpectedCheckpoint) throws Exception {
        if ((Boolean) get(activity, "restoringJournal") || get(activity, "restorePc") != null
                || (Boolean) get(activity, "animationWait") || get(activity, "textReveal") != null) return null;
        Long wait = (Long) get(activity, "waitId");
        if (wait == null || wait == previousWait || text("subtitle").isEmpty()) return null;
        if ((Boolean) get(activity, "callbackCheckpointBlocked")) {
            if (checkExpectedCheckpoint && expected.equals(currentIdentity())) {
                long now = SystemClock.uptimeMillis();
                if (blockedCheckpointWait != wait) {
                    blockedCheckpointWait = wait;
                    blockedCheckpointSeenAt = now;
                }
                // T clears the previous publication before the queued S event arrives.
                if (now - blockedCheckpointSeenAt >= CHECKPOINT_PUBLICATION_GRACE_MS) {
                    throw new AssertionError("Original text is displayed but its checkpoint remained unavailable: " + state());
                }
            }
            return null;
        }
        blockedCheckpointWait = -1L;
        String journal = (String) get(activity, "checkpointJournal");
        if (journal.isEmpty()) {
            // Before fingerprint registration the native bridge publishes classic text without S.
            if (classicWait != wait) {
                classicWait = wait;
                classicWaitSeenAt = SystemClock.uptimeMillis();
            }
            if (SystemClock.uptimeMillis() - classicWaitSeenAt < 100) return null;
        } else if (!journal.contains("T:" + currentIdentity() + ":" + wait + "=")) return null;
        boolean phasePending = (Boolean) get(activity, "parallelTextDisplayed")
                && !(Boolean) get(activity, "parallelCheckpointPublished");
        return phasePending ? null : wait;
    }

    private JSONObject awaitPage(JSONObject original, long previousWait) throws Exception {
        JSONObject[] rendered = {null};
        await(() -> {
            rendered[0] = (JSONObject) main(test, () -> {
                require(!atTitle(), "Returned to title before the next original page");
                checkRunning();
                observeMovie();
                Long wait = textBoundaryAfter(previousWait, true);
                if (wait == null) return null;
                String actual = currentIdentity();
                String digest = sha256(text("subtitle"));
                String speaker = text("speaker");
                require(expected.equals(actual), "Original page order differs at " + actual);
                require(original.getString("utf8_sha256").equals(digest), "Original UTF-8 text SHA differs at " + actual
                        + " observed=" + digest + " expected=" + original.getString("utf8_sha256"));
                require(original.getString("speaker").equals(speaker), "Original speaker differs at " + actual
                        + " observed=" + speaker + " expected=" + original.getString("speaker"));
                require(CHOICE.equals(get(activity, "choiceHistory")), "IYO choice history changed");
                return new JSONObject().put("page", page).put("script", get(activity, "currentScript"))
                        .put("pc", get(activity, "currentPc")).put("line_id", original.getInt("line_id"))
                        .put("wait_id", wait).put("text_sha256", digest).put("speaker", speaker);
            });
            return rendered[0] != null;
        }, previousWait == -1L && !"prepare".equals(args.getString("iyo_phase"))
                ? RESTORE_TIMEOUT_MS : PAGE_TIMEOUT_MS, page == LAST_IYO_12_PAGE + 1);
        return rendered[0];
    }

    private void advance(long wait) {
        main(test, () -> {
            require(Long.valueOf(wait).equals(get(activity, "waitId")) && !(Boolean) get(activity, "animationWait")
                    && get(activity, "textReveal") == null, "Original text boundary changed before subtitle click");
            require(((TextView) get(activity, "subtitle")).performClick(), "Original subtitle click was rejected");
            return null;
        });
    }

    private void auditJournalCapacity(JSONObject rendered) throws Exception {
        String journal = (String) main(test, () -> {
            require(Long.valueOf(rendered.getLong("wait_id")).equals(get(activity, "waitId"))
                    && !(Boolean) get(activity, "callbackCheckpointBlocked"),
                    "Checkpoint became unavailable while measuring journal capacity");
            return get(activity, "checkpointJournal");
        });
        long[] decoded = decodedJournalSize(journal);
        rendered.put("decoded_journal_events", decoded[0]).put("decoded_journal_bytes", decoded[1])
                .put("encoded_journal_length", journal.length())
                .put("old_journal_event_limit_crossed", decoded[0] > PREVIOUS_JOURNAL_EVENT_LIMIT);
    }

    private static long[] decodedJournalSize(String journal) {
        int start = journal.indexOf(';');
        require(start > 0 && journal.substring(0, start).matches("J(?:[1-9]|1[01])"),
                "Missing or unsupported checkpoint journal header");
        int index = start + 1;
        int length = journal.length();
        long events = 0L;
        long bytes = 0L;
        while (index < length) {
            long count = 0L;
            while (index < length) {
                char digit = journal.charAt(index);
                if (digit < '0' || digit > '9') break;
                count = Math.addExact(Math.multiplyExact(count, 10L), digit - '0');
                index++;
            }
            require(count > 0 && index < length && journal.charAt(index) == ',', "Invalid checkpoint journal run");
            int tokenStart = ++index;
            long tokens = 1L;
            long tokenBytes = 0L;
            boolean hasValue = false;
            while (index < length && journal.charAt(index) != ';') {
                char c = journal.charAt(index);
                if (c == '|') {
                    require(hasValue, "Invalid checkpoint journal decision");
                    tokens++;
                    tokenStart = index + 1;
                    hasValue = false;
                } else {
                    require(c <= 127 && c != '\t' && c != '\n' && c != '\r', "Invalid checkpoint journal token");
                    if (c == '=' && !hasValue) {
                        require(index > tokenStart, "Missing checkpoint journal decision identity");
                        hasValue = true;
                    }
                    tokenBytes++;
                }
                index++;
            }
            require(hasValue, "Invalid checkpoint journal decision");
            events = Math.addExact(events, Math.multiplyExact(count, tokens));
            bytes = Math.addExact(bytes, Math.multiplyExact(count, tokenBytes));
            if (index < length) {
                index++;
                require(index < length, "Empty trailing checkpoint journal run");
            }
        }
        require(events > 0, "Checkpoint journal is empty");
        return new long[]{events, bytes};
    }

    private void setEffectSpeed(int speed) {
        require(settings.edit().putInt("effect_speed", speed).commit(), "Cannot set IYO effect speed");
        main(test, () -> invoke(activity, "nativeEffectSpeed", new Class<?>[]{int.class}, speed));
    }

    private void exerciseOriginalFlashClick(long previousWait) throws Exception {
        require("IYO_12:112700".equals(expected), "Unexpected original page before the IYO flash");
        setEffectSpeed(0);
        advance(previousWait);
        expected = "IYO_12:" + SCALE_WAIT_PC;
        await(() -> {
            flashWait = (Long) main(test, () -> {
                checkRunning();
                if (!(Boolean) get(activity, "animationWait")) return null;
                require(expected.equals(currentIdentity()), "Unexpected animation wait before IYO ED_02");
                return get(activity, "waitId");
            });
            return flashWait != null;
        });
        long waitPublishedAt = SystemClock.uptimeMillis();
        Thread.sleep(1100);
        long clickedAt = (Long) main(test, () -> {
            require(expected.equals(currentIdentity()) && (Boolean) get(activity, "animationWait")
                    && flashWait.equals(get(activity, "waitId")), "Original scale wait ended before early picture input");
            long now = SystemClock.uptimeMillis();
            require(now - waitPublishedAt < 2500, "Picture input missed the early time window");
            ImageView picture = (ImageView) get(activity, "background");
            require(picture.performClick(), "Original picture click was not consumed");
            require(get(activity, "waitId") == null, "Original picture click did not release its UI wait");
            return now;
        });

        String flashMotion = "\u6f14\u51fa \u00b7 PC " + ADDITIVE_FLASH_PC;
        JSONArray samples = new JSONArray();
        Set<Integer> frames = new HashSet<>();
        await(() -> (Boolean) main(test, () -> {
            checkRunning();
            long sinceClick = SystemClock.uptimeMillis() - clickedAt;
            // Exclude the native/UI queue's immediate paints and require later effect frames.
            if (sinceClick < 240 || !flashMotion.equals(text("status"))) return false;
            Bitmap frame = ((BitmapDrawable) ((ImageView) get(activity, "background")).getDrawable()).getBitmap();
            int hash = 1;
            for (int y = 20; y < frame.getHeight(); y += 40) {
                for (int x = 20; x < frame.getWidth(); x += 40) {
                    hash = 31 * hash + frame.getPixel(x, y);
                }
            }
            if (frames.add(hash)) {
                samples.put(new JSONObject().put("after_click_ms", sinceClick).put("pixel_sample_hash", hash));
            }
            return frames.size() >= 2;
        }), 12_000);
        log.put(new JSONObject().put("original_animation_click", "IYO_12").put("after_verified_pages", page)
                .put("effect_pc", ADDITIVE_FLASH_PC).put("wait_pc", SCALE_WAIT_PC).put("wait_id", flashWait)
                .put("click_after_wait_ms", clickedAt - waitPublishedAt).put("continuing_effect_frames", samples));
    }

    private void verifyFlashContinuation(JSONObject nextPage) throws Exception {
        require(flashWait != null && "IYO_13:442".equals(expected), "Missing original IYO_12 to IYO_13 continuation");
        String journal = (String) main(test, () -> get(activity, "checkpointJournal"));
        require(journal.contains("ap:" + flashWait + "=true"), "No accepted original scale wait click in the replay journal");
        require(observedMovies.contains(movieStatus(ED_02_PLAY_PC)),
                "Original ED_02 presentation was not observed before the next text");
        nextPage.put("original_scale_click_accepted", true).put("original_ed_02_play_pc", ED_02_PLAY_PC);
    }

    private void awaitTitleReturn(long previousWait) throws Exception {
        await(() -> (Boolean) main(test, () -> {
            if (atTitle()) return (Boolean) get(get(activity, "titleMenu"), "inputEnabled");
            checkRunning();
            observeMovie();
            require(textBoundaryAfter(previousWait, false) == null, "Original route displayed text beyond the final fixture row");
            return false;
        }));
    }

    private void observeMovie() throws Exception {
        String status = text("status");
        if (get(activity, "movie") != null && status.startsWith("\u5f71\u7247\u64ad\u653e")
                && observedMovies.add(status)) {
            JSONObject row = new JSONObject().put("presented_movie", status).put("after_verified_pages", verifiedPages);
            if (page == LAST_IYO_12_PAGE + 1 && status.equals(movieStatus(ED_02_PLAY_PC))) {
                ed02ObservedAt = SystemClock.uptimeMillis();
                row.put("observed_playback_timeout_ms", ED_02_PLAYBACK_TIMEOUT_MS);
            }
            log.put(row);
        }
    }

    private static String movieStatus(int pc) {
        return "\u5f71\u7247\u64ad\u653e \u00b7 PC " + pc;
    }

    private void sampleAudio(JSONObject row) throws Exception {
        Object[] sample = (Object[]) main(test, () -> {
            Map<?, ?> slots = (Map<?, ?>) get(activity, "audioSlots");
            for (Map.Entry<?, ?> entry : slots.entrySet()) {
                String slot = (String) entry.getKey();
                if ("systemse".equals(slot)) continue;
                Object audio = entry.getValue();
                MediaPlayer player = (MediaPlayer) get(audio, "player");
                if (!(Boolean) get(audio, "ready") || !player.isPlaying()) continue;
                int position = player.getCurrentPosition();
                if (player.getDuration() - position <= 500) continue;
                String kind = (Boolean) get(audio, "spoken") ? "voice" : "non_voice";
                if (sampledAudio.contains(kind) && sampledAudio.size() < 2) continue;
                return new Object[]{slot, audio, position, kind, get(activity, "lastVoiceEvent")};
            }
            return null;
        });
        if (sample == null) return;
        Thread.sleep(200);
        Integer after = (Integer) main(test, () -> {
            Object live = ((Map<?, ?>) get(activity, "audioSlots")).get(sample[0]);
            return live == sample[1] ? ((MediaPlayer) get(live, "player")).getCurrentPosition() : null;
        });
        require(after != null && after > (Integer) sample[2], "Original audio playback did not advance on slot " + sample[0]);
        sampledAudio.add((String) sample[3]);
        audioSamples++;
        row.put("audio", new JSONObject().put("slot", sample[0]).put("kind", sample[3])
                .put("before_ms", sample[2]).put("after_ms", after).put("voice_event", sample[4]));
    }

    private Map<String, Object> slotRecord() {
        Map<String, Object> record = new HashMap<>();
        saves.getAll().forEach((key, value) -> {
            if (key.startsWith(SLOT)) record.put(key, value);
        });
        return record;
    }

    private void requireSavedIdentity(String identity) {
        String saved = saves.getString(SLOT + "script", "") + ":" + saves.getInt(SLOT + "pc", -1);
        require(identity.equals(saved) && ENTRY.equals(saves.getString(SLOT + "entry", ""))
                && CHOICE.equals(saves.getString(SLOT + "choices", "")) && saves.getInt(SLOT + "marker", -1) == 0,
                "IYO slot 130 identity differs: " + saved);
    }

    private void saveBoundary() throws Exception {
        long previousDate = saves.getLong(SLOT + "date", -1);
        main(test, () -> invoke(activity, "saveCheckpoint", SLOT_PARAMETER, 130));
        await(() -> saves.getLong(SLOT + "date", -1) > previousDate);
        requireSavedIdentity(expected);
        observeCheckpointGain(false);
        JSONObject metadata = verifyCheckpoint(false);
        writeJson(checkpointMetadata(page), metadata.toString());
    }

    private void checkColdCheckpoint() throws Exception {
        observeCheckpointGain(true);
        verifyCheckpoint(true);
    }

    private void observeCheckpointGain(boolean cold) throws Exception {
        String encoded = saves.getString(SLOT + "gain_state", null);
        AudioSceneCheckpoint audio = AudioSceneCheckpoint.Companion.decode(encoded);
        Map<String, AudioGainCheckpoint> states = audio == null ? Collections.emptyMap() : audio.getGains();
        String phase = args.getString("iyo_phase");
        String requiredSlot = cold ? args.getString("iyo_gain_slot")
                : args.getString("iyo_saved_gain_slot", phase.equals("prepare") ? args.getString("iyo_gain_slot") : null);
        if (requiredSlot != null) {
            long minRemaining = Long.parseLong(args.getString("iyo_gain_min_remaining_ms", "1"));
            require(minRemaining > 0, "Original gain remaining time must be positive");
            AudioGainCheckpoint required = states.get(requiredSlot);
            require(required != null && required.getDurationMs() - required.getElapsedMs() >= minRemaining,
                    "Expected at least " + minRemaining + " ms remaining in original gain slot " + requiredSlot);
            if (page == 582 && "se01".equals(requiredSlot)) {
                require(required.getDurationMs() == 1000 && required.getScriptBase() == 200 && required.getTarget() == 200,
                        "Page 582 did not retain the third original se01 gain target");
            }
        }
        for (Map.Entry<String, AudioGainCheckpoint> entry : states.entrySet()) {
            String slot = entry.getKey();
            AudioGainCheckpoint checkpoint = entry.getValue();
            JSONObject row = new JSONObject().put("gain_checkpoint", cold ? "cold" : "saved")
                    .put("page", page).put("slot", slot).put("audio", checkpoint.getAudio().toString())
                    .put("saved_base", checkpoint.getBase()).put("saved_target", checkpoint.getTarget())
                    .put("saved_elapsed_ms", checkpoint.getElapsedMs()).put("saved_duration_ms", checkpoint.getDurationMs())
                    .put("saved_remaining_ms", checkpoint.getDurationMs() - checkpoint.getElapsedMs());
            if (cold) {
                JSONObject[] sample = {null};
                await(() -> {
                    sample[0] = (JSONObject) main(test, () -> {
                        Object voice = ((Map<?, ?>) get(activity, "audioSlots")).get(slot);
                        if (voice == null || !(Boolean) get(voice, "ready")) return null;
                        require(checkpoint.getAudio().equals(get(voice, "loopIdentity")), "Cold audio source instance changed");
                        AudioGainRamp ramp = (AudioGainRamp) get(voice, "gainRamp");
                        long now = SystemClock.elapsedRealtime();
                        if (ramp == null) {
                            require((Integer) get(voice, "sourceBase") == checkpoint.getTarget(), "Cold settled source gain differs");
                            require(!slot.equals(requiredSlot), "Original cold active ramp ended before it could be sampled");
                            return row.put("settled_before_capture", true);
                        }
                        require(ramp.getBase() == checkpoint.getRestoredBase() && ramp.getTarget() == checkpoint.getTarget()
                                        && ramp.getDurationMs() == checkpoint.getDurationMs()
                                        && ramp.elapsed(now) >= checkpoint.getElapsedMs(),
                                "Cold playback restarted or altered the saved gain ramp");
                        require(!slot.equals(requiredSlot) || ramp.elapsed(now) < ramp.getDurationMs(),
                                "Original cold active ramp reached its target before capture");
                        return row.put("live_elapsed_ms", ramp.elapsed(now)).put("live_gain", ramp.gainAt(now));
                    });
                    return sample[0] != null;
                });
            }
            log.put(row);
        }
    }

    private File checkpointMetadata(int boundaryPage) {
        return new File(privateDir, evidencePrefix + "checkpoint-page" + boundaryPage + ".json");
    }

    private JSONObject verifyCheckpoint(boolean cold) throws Exception {
        String journal = saves.getString(SLOT + "journal", "");
        String jpeg = saves.getString(SLOT + "thumbnail", "");
        String sample = saves.getString(SLOT + "sample", "");
        String preview = saves.getString(SLOT + "preview", "");
        String gainState = saves.getString(SLOT + "gain_state", null);
        require(!jpeg.isEmpty(), "Saved IYO thumbnail missing");
        Bitmap frame = (Bitmap) main(test, () -> {
            require(expected.equals(currentIdentity()) && ENTRY.equals(get(activity, "storyEntry"))
                    && CHOICE.equals(get(activity, "choiceHistory")), "Runtime checkpoint identity differs");
            require(sample.equals(invoke(activity, "sampleIdentity",
                    new Class<?>[]{int.class, String.class, boolean.class}, get(activity, "currentPc"),
                    get(activity, "currentScript"), false)), "IYO saved opening sample identity differs");
            String liveJournal = (String) get(activity, "checkpointJournal");
            Bitmap published = (Bitmap) get(activity, "checkpointImage");
            require(journal.equals(published == null ? "" : liveJournal), "IYO persisted journal differs from runtime publication");
            String expectedPreview = text("speaker").isEmpty() ? text("subtitle") : text("speaker") + "\u3000" + text("subtitle");
            require(preview.equals(expectedPreview), "IYO saved preview differs from rendered text");
            Bitmap bitmap = published == null
                    ? ((BitmapDrawable) ((android.widget.ImageView) get(activity, "background")).getDrawable()).getBitmap()
                    : published;
            return bitmap.copy(Bitmap.Config.ARGB_8888, false);
        });
        try {
            require(jpeg.equals(thumbnail(frame)), "Saved IYO thumbnail differs from the runtime frame");
            String liveJournal = (String) main(test, () -> get(activity, "checkpointJournal"));
            Matcher fingerprint = JOURNAL_RESOURCE.matcher(liveJournal);
            Object resources = fingerprint.find() ? fingerprint.group(1) : JSONObject.NULL;
            require(journal.isEmpty() || resources != JSONObject.NULL, "Journal checkpoint lacks original resource fingerprint");
            JSONObject metadata = new JSONObject().put("page", page).put("identity", expected).put("entry", ENTRY)
                    .put("choices", CHOICE).put("sample", sample).put("resource_fingerprint", resources)
                    .put("journal_sha256", sha256(journal)).put("journal_length", journal.length())
                    .put("thumbnail_base64_sha256", sha256(jpeg)).put("preview_sha256", sha256(preview))
                    .put("gain_state", gainState == null ? JSONObject.NULL : gainState);
            if (cold) {
                JSONObject saved = new JSONObject(read(checkpointMetadata(page)));
                for (String key : Arrays.asList("page", "identity", "entry", "choices", "sample", "resource_fingerprint",
                        "journal_sha256", "journal_length", "thumbnail_base64_sha256", "preview_sha256", "gain_state")) {
                    require(metadata.get(key).equals(saved.get(key)), "Cold IYO checkpoint " + key + " differs");
                }
                File savedImage = new File(evidenceDir, saved.getString("saved_image"));
                Bitmap original = BitmapFactory.decodeFile(savedImage.getAbsolutePath());
                require(original != null, "Saved IYO boundary PNG missing");
                try {
                    require(frame.sameAs(original), "Cold IYO checkpoint full pixels differ");
                } finally {
                    original.recycle();
                }
                writePng(frame, new File(evidenceDir, evidenceName() + "-cold-boundary-page" + page + ".png"));
                metadata.put("saved_image", savedImage.getName());
            } else {
                String savedImage = evidenceName() + "-saved-boundary-page" + page + ".png";
                writePng(frame, new File(evidenceDir, savedImage));
                metadata.put("saved_image", savedImage);
            }
            log.put(new JSONObject().put("checkpoint", cold ? "cold" : "saved").put("metadata", metadata));
            return metadata;
        } finally {
            frame.recycle();
        }
    }

    private static String thumbnail(Bitmap full) {
        Bitmap scaled = Bitmap.createScaledBitmap(full, 160, 90, true);
        try {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            require(scaled.compress(Bitmap.CompressFormat.JPEG, 80, out), "Cannot encode IYO thumbnail");
            return Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP);
        } finally {
            if (scaled != full) scaled.recycle();
        }
    }

    private void screenshot(String label) throws Exception {
        CountDownLatch displayed = new CountDownLatch(1);
        main(test, () -> {
            View decor = activity.getWindow().getDecorView();
            decor.postOnAnimation(() -> decor.postOnAnimation(displayed::countDown));
            return null;
        });
        require(displayed.await(5, TimeUnit.SECONDS), "No displayed frame for IYO screenshot");
        Bitmap image = test.getUiAutomation().takeScreenshot();
        require(image != null, "Cannot capture IYO screenshot");
        try {
            String filename = evidenceName() + "-" + label + ".png";
            writePng(image, new File(evidenceDir, filename));
            log.put(new JSONObject().put("screenshot", filename).put("page", page).put("expected", expected));
        } finally {
            image.recycle();
        }
    }

    private static void writePng(Bitmap image, File file) throws Exception {
        try (FileOutputStream output = new FileOutputStream(file)) {
            require(image.compress(Bitmap.CompressFormat.PNG, 100, output), "Cannot write " + file.getName());
        }
    }

    private static String read(File file) throws Exception {
        return new String(Files.readAllBytes(file.toPath()), StandardCharsets.UTF_8);
    }

    private static void writeJson(File file, String json) throws Exception {
        Files.write(file.toPath(), json.getBytes(StandardCharsets.UTF_8));
    }

    private void await(AfterScenario.Check condition) throws Exception {
        await(condition, PAGE_TIMEOUT_MS);
    }

    private void await(AfterScenario.Check condition, long timeoutMs) throws Exception {
        await(condition, timeoutMs, false);
    }

    private void await(AfterScenario.Check condition, long timeoutMs, boolean awaitingEd02) throws Exception {
        long deadline = SystemClock.uptimeMillis() + timeoutMs;
        while (SystemClock.uptimeMillis() < (awaitingEd02 && ed02ObservedAt > 0
                ? ed02ObservedAt + ED_02_PLAYBACK_TIMEOUT_MS : deadline)) {
            if (condition.get()) return;
            Thread.sleep(50);
        }
        throw new AssertionError("Timed out waiting for the original IYO state");
    }
}
