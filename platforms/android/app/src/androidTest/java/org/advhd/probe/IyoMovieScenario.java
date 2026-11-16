package org.advhd.probe;

import static org.advhd.probe.AfterScenario.get;
import static org.advhd.probe.AfterScenario.invoke;
import static org.advhd.probe.AfterScenario.main;
import static org.advhd.probe.AfterScenario.require;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import android.os.SystemClock;
import android.widget.ImageView;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileInputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.security.MessageDigest;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicLong;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import kotlin.Unit;
import org.json.JSONArray;
import org.json.JSONObject;

/** Live ED_02 playback without script replay or checkpoint writes. */
final class IyoMovieScenario {
    private static final String RESOURCE_SHA = "c83845035f2ae0bfc8ea6e971a6011e297d5e107a00093307caae2211d75cc57";
    // Android FFmpeg builds with --disable-asm. The independent host reference
    // decodes all 3957 frames with -cpuflags 0 and -sws_flags bilinear to RGBA,
    // then reorders the final frame to BGRA.
    private static final String FINAL_BGRA_SHA = "ecb760ff3dcfea65bc95eb5bfa113a585cccfdc56609e8d9bac4ed49f987957a";
    private static final String HOST_DEFAULT_BGRA_SHA = "29ee511b1d2c2749656387662aae28db86abe11ffa9ba7a393a36efe969cc194";
    private static final int EXPECTED_VIDEO_FRAMES = 3957;
    private static final long HOST_PCM_SAMPLE_FRAMES = 6_337_531;
    private static final long TIMEOUT_MS = 300_000;
    private static final long STALL_MS = 30_000;

    static void run(Instrumentation test, Bundle args) {
        SharedPreferences settings = test.getTargetContext().getSharedPreferences("player_settings", 0);
        SharedPreferences saves = test.getTargetContext().getSharedPreferences("opening_checkpoint_v1", 0);
        Map<String, ?> originalSettings = new HashMap<>(settings.getAll());
        Map<String, ?> originalSaves = new HashMap<>(saves.getAll());
        Bundle result = new Bundle();
        JSONObject evidence = new JSONObject();
        JSONArray samples = new JSONArray();
        AtomicInteger displayed = new AtomicInteger();
        AtomicLong lastFrameAt = new AtomicLong();
        Set<Integer> hashes = new HashSet<>();
        CountDownLatch finished = new CountDownLatch(1);
        int[][] finalPixels = {null};
        String[] finishError = {null};
        Activity activity = null;
        MoviePlayback movie = null;
        Throwable failure = null;
        long began = 0;
        try {
            File root = new File(args.getString("iyo_root",
                    new File(test.getTargetContext().getFilesDir(), "round118-iyo-root").getAbsolutePath()));
            File resource = new File(root, "ED_02.cmv");
            require(root.isAbsolute() && resource.isFile() && resource.length() == 132_498_636,
                    "Original ED_02 is missing from the isolated resource root");
            String inputSha = sha256(resource);
            evidence.put("input_sha256", inputSha).put("expected_final_bgra_sha256", FINAL_BGRA_SHA)
                    .put("expected_conversion", "scalar bilinear RGBA, reordered to BGRA")
                    .put("host_default_final_bgra_sha256", HOST_DEFAULT_BGRA_SHA)
                    .put("host_pcm_sample_frames", HOST_PCM_SAMPLE_FRAMES)
                    .put("present", true).put("pid", Process.myPid()).put("samples", samples);
            require(RESOURCE_SHA.equals(inputSha), "ED_02 resource hash differs");

            activity = AnimationCheckpointTestSupport.launch(test);
            Activity current = activity;
            movie = new MoviePlayback(new Handler(Looper.getMainLooper()));
            MoviePlayback player = movie;
            began = (Long) main(test, () -> {
                invoke(current, "clearOpening");
                ImageView view = (ImageView) get(current, "background");
                player.prepare(resource);
                long started = SystemClock.elapsedRealtime();
                lastFrameAt.set(started);
                player.start(true, bitmap -> {
                    view.setImageBitmap(bitmap);
                    long now = SystemClock.elapsedRealtime();
                    int number = displayed.incrementAndGet();
                    lastFrameAt.set(now);
                    if (number == 1 || number % 120 == 0) {
                        int hash = sampledHash(bitmap);
                        hashes.add(hash);
                        samples.put(new JSONArray().put(number).put(now - started).put(hash));
                        android.util.Log.i("AdvHDIyoMovieQA", "frame=" + number + " wall_ms=" + (now - started)
                                + " sample_hash=" + hash);
                    }
                    return Unit.INSTANCE;
                }, (pixels, error) -> {
                    finalPixels[0] = pixels;
                    finishError[0] = error;
                    finished.countDown();
                    return Unit.INSTANCE;
                });
                return started;
            });

            while (true) {
                long now = SystemClock.elapsedRealtime();
                long remaining = TIMEOUT_MS - (now - began);
                require(remaining > 0, "ED_02 did not reach natural EOF in 300 seconds");
                require(now - lastFrameAt.get() < STALL_MS,
                        "ED_02 image callbacks stopped at frame " + displayed.get() + " for 30 seconds");
                if (finished.await(Math.min(remaining, 5000), TimeUnit.MILLISECONDS)) break;
            }
            evidence.put("playback_ms", SystemClock.elapsedRealtime() - began)
                    .put("sample_columns", new JSONArray(new String[]{"frame", "wall_ms", "sample_hash"}));
            require(finishError[0] == null && finalPixels[0] != null, "ED_02 ended with error: " + finishError[0]);
            long[] eof = naturalEof(test);
            evidence.put("natural_eof", true).put("decoded_video_frames", eof[0]).put("pcm_sample_frames", eof[1]);
            require(eof[0] == EXPECTED_VIDEO_FRAMES && displayed.get() == EXPECTED_VIDEO_FRAMES,
                    "ED_02 frame count differs from the independent source decode");
            require(hashes.size() > 1, "ED_02 presented identical sampled frames");
            require(eof[1] > 6_115_328, "ED_02 audio did not reach its natural tail");
            String finalSha = bgraSha256(finalPixels[0]);
            evidence.put("final_bgra_sha256", finalSha);
            require(FINAL_BGRA_SHA.equals(finalSha), "ED_02 final BGRA hash differs from the host reference: " + finalSha);
        } catch (Throwable error) {
            failure = error;
        } finally {
            try {
                if (movie != null) {
                    MoviePlayback player = movie;
                    main(test, () -> { player.stop(); return null; });
                }
                if (activity != null) AnimationCheckpointTestSupport.finish(test, activity);
            } catch (Throwable error) {
                if (failure == null) failure = error;
                else failure.addSuppressed(error);
            }
            try {
                boolean unchanged = settings.getAll().equals(originalSettings) && saves.getAll().equals(originalSaves);
                if (!settings.getAll().equals(originalSettings)) AutoSaveMarkerScenario.restore(settings, originalSettings);
                if (!saves.getAll().equals(originalSaves)) AutoSaveMarkerScenario.restore(saves, originalSaves);
                evidence.put("preferences_unchanged", unchanged).put("displayed_frames", displayed.get())
                        .put("distinct_frame_samples", hashes.size());
                if (began != 0) evidence.put("observed_wall_ms", SystemClock.elapsedRealtime() - began);
                require(unchanged, "Running the independent ED_02 test changed player preferences");
            } catch (Throwable error) {
                if (failure == null) failure = error;
                else failure.addSuppressed(error);
            }
            try {
                if (failure != null) evidence.put("failure", android.util.Log.getStackTraceString(failure));
                String evidenceRound = args.getString("evidence_round", "round118");
                require(evidenceRound.matches("round[0-9]+"), "Invalid movie evidence_round");
                File output = new File(test.getTargetContext().getExternalFilesDir(null), evidenceRound + "-iyo-ed02-playback.json");
                Files.write(output.toPath(), evidence.toString(2).getBytes(StandardCharsets.UTF_8));
            } catch (Throwable error) {
                if (failure == null) failure = error;
                else failure.addSuppressed(error);
            }
        }
        if (failure == null) {
            result.putString("stream", "IYO_ED02 natural EOF frames=" + displayed.get()
                    + " playback_ms=" + evidence.optLong("playback_ms") + " final BGRA verified.\n");
        } else {
            result.putString("error", failure.toString());
            result.putString("stream", "FAILED: " + android.util.Log.getStackTraceString(failure) + "\n");
        }
        test.finish(failure == null ? Activity.RESULT_OK : Activity.RESULT_CANCELED, result);
    }

    private static long[] naturalEof(Instrumentation test) throws Exception {
        String command = "logcat -d --pid=" + Process.myPid() + " -v brief -s AdvHDMovie:I";
        Pattern eof = Pattern.compile("eof video=(\\d+) pcm=(\\d+) present=true");
        long[] observed = null;
        try (BufferedReader logs = new BufferedReader(new InputStreamReader(
                new ParcelFileDescriptor.AutoCloseInputStream(test.getUiAutomation().executeShellCommand(command)),
                StandardCharsets.UTF_8))) {
            for (String line; (line = logs.readLine()) != null;) {
                Matcher found = eof.matcher(line);
                if (found.find()) observed = new long[]{Long.parseLong(found.group(1)), Long.parseLong(found.group(2))};
            }
        }
        // Drain the shell stream before closing it: an early return can kill
        // Android's UiAutomation repeater with EPIPE while later log lines arrive.
        if (observed != null) return observed;
        throw new AssertionError("MoviePlayback natural EOF was not published");
    }

    private static int sampledHash(Bitmap frame) {
        int hash = 1;
        for (int y = 20; y < frame.getHeight(); y += 40) {
            for (int x = 20; x < frame.getWidth(); x += 40) {
                hash = 31 * hash + frame.getPixel(x, y);
            }
        }
        return hash;
    }

    private static String sha256(File file) throws Exception {
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        byte[] buffer = new byte[64 * 1024];
        try (FileInputStream input = new FileInputStream(file)) {
            for (int count; (count = input.read(buffer)) != -1;) digest.update(buffer, 0, count);
        }
        return hex(digest.digest());
    }

    private static String bgraSha256(int[] pixels) throws Exception {
        require(pixels.length == 1280 * 720, "ED_02 final frame size differs");
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        byte[] row = new byte[1280 * 4];
        for (int offset = 0; offset < pixels.length; offset += 1280) {
            for (int x = 0; x < 1280; x++) {
                int argb = pixels[offset + x];
                row[4 * x] = (byte) argb;
                row[4 * x + 1] = (byte) (argb >>> 8);
                row[4 * x + 2] = (byte) (argb >>> 16);
                row[4 * x + 3] = (byte) (argb >>> 24);
            }
            digest.update(row);
        }
        return hex(digest.digest());
    }

    private static String hex(byte[] digest) {
        StringBuilder output = new StringBuilder();
        for (byte value : digest) output.append(String.format(Locale.ROOT, "%02x", value & 255));
        return output.toString();
    }
}
