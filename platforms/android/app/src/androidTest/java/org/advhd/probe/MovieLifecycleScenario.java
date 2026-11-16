package org.advhd.probe;

import static org.advhd.probe.AfterScenario.await;
import static org.advhd.probe.AfterScenario.get;
import static org.advhd.probe.AfterScenario.invoke;
import static org.advhd.probe.AfterScenario.main;
import static org.advhd.probe.AfterScenario.require;
import static org.advhd.probe.AfterScenario.set;

import android.app.Activity;
import android.app.Instrumentation;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Message;
import android.os.SystemClock;
import android.widget.ImageView;
import java.io.File;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import kotlin.jvm.functions.Function0;
import kotlin.Unit;
import org.json.JSONObject;

/** Exercises real ED_02 decoder and audio-track teardown independently of script replay. */
final class MovieLifecycleScenario {
    private static final long FRAME_TIMEOUT_MS = 20_000;
    private static final long EXIT_TIMEOUT_MS = 5_000;
    private static final long QUIET_WINDOW_MS = 350;

    static void run(Instrumentation test, Bundle args) {
        Bundle result = new Bundle();
        JSONObject evidence = new JSONObject();
        Set<Thread> originalWorkers = workers();
        Set<Thread> originalAudioWorkers = audioWorkers();
        List<MoviePlayback> players = new ArrayList<>();
        Activity activity = null;
        Throwable failure = null;
        try {
            File movie = new File(args.getString("movie_path", ""));
            require(movie.isAbsolute() && movie.isFile() && movie.length() == 132_498_636,
                    "Expected an isolated original ED_02 file in movie_path");
            evidence.put("android_sdk", Build.VERSION.SDK_INT).put("movie_bytes", movie.length());
            activity = AnimationCheckpointTestSupport.launch(test);
            Activity target = activity;
            ImageView display = (ImageView) main(test, () -> {
                invoke(target, "clearOpening");
                return get(target, "background");
            });
            checkPreparedStop(test, movie, players, evidence);
            checkFullAudioQueueStop(players, evidence);
            checkBackgroundStop(test, movie, display, players, evidence);
            checkActiveStopAndReplacement(test, movie, target, display, players, evidence);
        } catch (Throwable error) {
            failure = error;
        } finally {
            try {
                main(test, () -> {
                    for (MoviePlayback player : players) player.stop();
                    return null;
                });
                if (activity != null && !activity.isDestroyed()) AnimationCheckpointTestSupport.finish(test, activity);
                await(() -> originalWorkers.containsAll(workers())
                        && originalAudioWorkers.containsAll(audioWorkers()), EXIT_TIMEOUT_MS);
                evidence.put("no_movie_worker_remaining", true).put("no_audio_worker_remaining", true);
            } catch (Throwable cleanupError) {
                if (failure == null) failure = cleanupError;
                else failure.addSuppressed(cleanupError);
            }
            try {
                evidence.put("passed", failure == null);
                if (failure != null) evidence.put("error", android.util.Log.getStackTraceString(failure));
                File output = new File(test.getTargetContext().getExternalFilesDir(null), args.getString("movie_lifecycle_prefix", "round119-movie-lifecycle") + ".json");
                Files.write(output.toPath(), evidence.toString(2).getBytes(StandardCharsets.UTF_8));
            } catch (Exception reportError) {
                if (failure == null) failure = reportError;
                else failure.addSuppressed(reportError);
            }
        }
        if (failure != null) result.putString("error", android.util.Log.getStackTraceString(failure));
        result.putString("stream", "MOVIE_LIFECYCLE" + (failure == null ? " passed\n" : " failed: " + failure + "\n"));
        test.finish(failure == null ? Activity.RESULT_OK : Activity.RESULT_CANCELED, result);
    }

    private static void checkPreparedStop(Instrumentation test, File file, List<MoviePlayback> players,
                                          JSONObject evidence) throws Exception {
        Set<Thread> before = workers();
        MoviePlayback player = player(players, new Handler(Looper.getMainLooper()));
        main(test, () -> {
            player.prepare(file);
            require((Long) get(player, "prepared") > 0L, "Native decoder was not prepared");
            player.stop();
            player.stop();
            require(Long.valueOf(0L).equals(get(player, "prepared")) && Boolean.TRUE.equals(get(player, "stopped")),
                    "Repeated stop did not clear the prepared decoder");
            return null;
        });
        require(before.equals(workers()), "Stopping a prepared movie started a worker");
        evidence.put("prepare_stop", new JSONObject().put("prepared_handle_cleared", true).put("repeat_stop_safe", true));
    }

    private static void checkFullAudioQueueStop(List<MoviePlayback> players, JSONObject evidence) throws Exception {
        AtomicInteger callbacks = new AtomicInteger();
        Handler handler = new Handler(Looper.getMainLooper()) {
            @Override public boolean sendMessageAtTime(Message message, long uptimeMs) {
                callbacks.incrementAndGet();
                return super.sendMessageAtTime(message, uptimeMs);
            }
        };
        MoviePlayback player = player(players, handler);
        player.setForeground(false);
        Class<?> outputClass = Class.forName(MoviePlayback.class.getName() + "$AudioOutput");
        Constructor<?> constructor = outputClass.getDeclaredConstructor(MoviePlayback.class);
        constructor.setAccessible(true);
        Object output = constructor.newInstance(player);
        Method enqueue = outputClass.getDeclaredMethod("enqueue", ByteBuffer.class, int.class, Function0.class);
        Method close = outputClass.getDeclaredMethod("close");
        enqueue.setAccessible(true);
        close.setAccessible(true);
        Field stopped = MoviePlayback.class.getDeclaredField("stopped");
        stopped.setAccessible(true);
        Function0<Boolean> ready = () -> {
            try { return !stopped.getBoolean(player); }
            catch (IllegalAccessException error) { throw new AssertionError(error); }
        };
        Thread writer = (Thread) get(output, "thread");
        BlockingQueue<?> pending = (BlockingQueue<?>) get(output, "pending");
        BlockingQueue<?> free = (BlockingQueue<?>) get(output, "free");
        AtomicInteger submitted = new AtomicInteger();
        CountDownLatch ninthAttempt = new CountDownLatch(1);
        AtomicReference<Throwable> producerError = new AtomicReference<>();
        AtomicReference<Throwable> closeError = new AtomicReference<>();
        Thread producer = new Thread(() -> {
            try {
                ByteBuffer source = ByteBuffer.allocateDirect(32768);
                for (int packet = 0; packet < 9; packet++) {
                    for (int i = 0; i < source.capacity(); i++) source.put(i, (byte) (packet * 31 + i));
                    if (packet == 8) ninthAttempt.countDown();
                    enqueue.invoke(output, source, 32768, ready);
                    submitted.incrementAndGet();
                }
            } catch (Throwable error) { producerError.set(error); }
        }, "AdvHD QA PCM Producer");
        Thread closer = new Thread(() -> {
            try { close.invoke(output); }
            catch (Throwable error) { closeError.set(error); }
        }, "AdvHD QA PCM Close");
        long stoppedAt = 0L;
        try {
            producer.start();
            require(ninthAttempt.await(EXIT_TIMEOUT_MS, TimeUnit.MILLISECONDS), "PCM producer did not fill eight buffers");
            await(() -> submitted.get() == 8 && pending.size() == 8 && free.isEmpty()
                    && producer.getState() == Thread.State.TIMED_WAITING, EXIT_TIMEOUT_MS);
            SystemClock.sleep(QUIET_WINDOW_MS);
            require(producer.isAlive() && writer.isAlive() && submitted.get() == 8 && pending.size() == 8,
                    "Ninth PCM enqueue was not held by the bounded queue while paused");
            require(((AtomicReference<?>) get(output, "failure")).get() == null, "Paused audio writer failed before stop");
            int packetIndex = 0;
            for (Object queued : pending.toArray()) {
                ByteBuffer buffer = (ByteBuffer) queued;
                require(buffer.position() == 0 && buffer.remaining() == 32768, "PCM queue changed packet bounds");
                for (int i = 0; i < buffer.remaining(); i++)
                    require(buffer.get(i) == (byte) (packetIndex * 31 + i), "PCM packet reordered or overwritten");
                packetIndex++;
            }
            stoppedAt = SystemClock.elapsedRealtime();
            player.stop();
            closer.start();
            producer.join(EXIT_TIMEOUT_MS);
            closer.join(EXIT_TIMEOUT_MS);
            require(!producer.isAlive() && !closer.isAlive() && !writer.isAlive(),
                    "Stopping a full PCM queue did not release producer, close, and audio writer");
            require(producerError.get() == null && closeError.get() == null,
                    "Full PCM queue teardown failed: producer=" + producerError.get() + " close=" + closeError.get());
            require(submitted.get() == 9 && pending.size() == 8 && callbacks.get() == 0,
                    "Stop enqueued the ninth PCM packet or posted a playback callback");
            evidence.put("full_pcm_queue_stop", new JSONObject().put("queued_packets_before_stop", 8)
                    .put("pcm_order_and_copy_exact", true)
                    .put("ninth_enqueue_blocked", true).put("ninth_packet_not_enqueued", true)
                    .put("producer_exited", true).put("audio_worker_exited", true).put("close_exited", true)
                    .put("exit_ms", SystemClock.elapsedRealtime() - stoppedAt).put("playback_callbacks", callbacks.get()));
        } finally {
            player.stop();
            if (closer.getState() == Thread.State.NEW) closer.start();
            if (producer.getState() != Thread.State.NEW) producer.join(EXIT_TIMEOUT_MS);
            closer.join(EXIT_TIMEOUT_MS);
            writer.join(EXIT_TIMEOUT_MS);
            require(!producer.isAlive() && !closer.isAlive() && !writer.isAlive(),
                    "Full PCM queue test left a thread running after cleanup");
        }
    }

    private static void checkBackgroundStop(Instrumentation test, File file, ImageView display,
                                            List<MoviePlayback> players, JSONObject evidence) throws Exception {
        MoviePlayback player = player(players, new Handler(Looper.getMainLooper()));
        Playback observed = new Playback(display);
        Thread worker = start(test, player, observed, file, false);
        trackQuiet(test, observed, "starting in background");
        require(observed.frames.get() == 0 && observed.finishes.get() == 0, "Background start presented a callback");
        main(test, () -> {
            player.setForeground(true);
            return null;
        });
        awaitFrames(observed, 3);
        main(test, () -> {
            player.setForeground(false);
            return null;
        });
        SystemClock.sleep(QUIET_WINDOW_MS); // Allow frames already queued before the pause to drain.
        int beforeStop = trackQuiet(test, observed, "paused playback");
        long stoppedAt = (Long) main(test, () -> {
            long now = SystemClock.elapsedRealtime();
            player.stop();
            return now;
        });
        long exitedIn = waitExit(worker, stoppedAt);
        require(trackQuiet(test, observed, "background stop") == beforeStop && observed.finishes.get() == 0,
                "Stopped background movie published a frame or completion");
        evidence.put("background", new JSONObject().put("frames_before_resume", 0)
                .put("frames_after_resume", beforeStop).put("worker_exit_ms", exitedIn).put("finish_callbacks", 0));
    }

    private static void checkActiveStopAndReplacement(Instrumentation test, File file, Activity activity, ImageView display,
                                                       List<MoviePlayback> players, JSONObject evidence) throws Exception {
        DeferredHandler handler = new DeferredHandler();
        MoviePlayback old = player(players, handler);
        Playback oldCallbacks = new Playback(display);
        Thread oldWorker = start(test, old, oldCallbacks, file, true);
        awaitFrames(oldCallbacks, 3);
        handler.hold();
        await(handler::hasDeferred, FRAME_TIMEOUT_MS);

        MoviePlayback replacement = player(players, new Handler(Looper.getMainLooper()));
        Playback newCallbacks = new Playback(display);
        Set<Thread> previous = workers();
        long[] stoppedAt = {0L};
        int[] oldFramesAtStop = {0};
        int deferredCount = (Integer) main(test, () -> {
            oldFramesAtStop[0] = oldCallbacks.frames.get();
            stoppedAt[0] = SystemClock.elapsedRealtime();
            old.stop();
            startPlayer(replacement, newCallbacks, file, true);
            set(activity, "movie", replacement);
            return handler.dispatchDeferred();
        });
        require(deferredCount > 0 && oldCallbacks.frames.get() == oldFramesAtStop[0] && oldCallbacks.finishes.get() == 0,
                "A queued old movie callback escaped the stop guard");
        Thread newWorker = addedWorker(previous);
        long exitedIn = waitExit(oldWorker, stoppedAt[0]);
        awaitFrames(newCallbacks, 3);
        require(oldCallbacks.frames.get() == oldFramesAtStop[0] && oldCallbacks.finishes.get() == 0,
                "Old movie callback reached the replacement display");
        evidence.put("active_stop", new JSONObject().put("frames_at_stop", oldFramesAtStop[0])
                .put("late_callbacks_dispatched", deferredCount).put("worker_exit_ms", exitedIn)
                .put("replacement_frames", newCallbacks.frames.get()).put("old_finish_callbacks", 0));

        long destroyAt = (Long) main(test, () -> {
            long now = SystemClock.elapsedRealtime();
            activity.finish();
            return now;
        });
        await(activity::isDestroyed, FRAME_TIMEOUT_MS);
        long destroyedIn = waitExit(newWorker, destroyAt);
        int finalFrames = trackQuiet(test, newCallbacks, "Activity destruction");
        require(newCallbacks.finishes.get() == 0 && Boolean.TRUE.equals(main(test, () -> get(replacement, "stopped"))),
                "Activity destruction did not stop its active movie");
        evidence.put("activity_destroy", new JSONObject().put("worker_exit_ms", destroyedIn)
                .put("displayed_frames", finalFrames).put("finish_callbacks", 0));
    }

    private static MoviePlayback player(List<MoviePlayback> players, Handler handler) {
        MoviePlayback playback = new MoviePlayback(handler);
        players.add(playback);
        return playback;
    }

    private static Thread start(Instrumentation test, MoviePlayback player, Playback observed, File file,
                                boolean foreground) throws Exception {
        Set<Thread> before = workers();
        main(test, () -> {
            startPlayer(player, observed, file, foreground);
            return null;
        });
        return addedWorker(before);
    }

    private static void startPlayer(MoviePlayback player, Playback observed, File file, boolean foreground) {
        player.setForeground(foreground);
        player.prepare(file);
        player.start(true, bitmap -> {
            require(Looper.myLooper() == Looper.getMainLooper(), "Movie frame was delivered off the UI thread");
            observed.display.setImageBitmap(bitmap);
            observed.frames.incrementAndGet();
            return Unit.INSTANCE;
        }, (pixels, error) -> {
            observed.error = error;
            observed.finishes.incrementAndGet();
            return Unit.INSTANCE;
        });
    }

    private static Set<Thread> workers() {
        Set<Thread> movieThreads = new HashSet<>();
        for (Thread thread : Thread.getAllStackTraces().keySet()) {
            if ("AdvHD Movie".equals(thread.getName())) movieThreads.add(thread);
        }
        return movieThreads;
    }

    private static Set<Thread> audioWorkers() {
        Set<Thread> audioThreads = new HashSet<>();
        for (Thread thread : Thread.getAllStackTraces().keySet()) {
            if ("AdvHD Movie Audio".equals(thread.getName())) audioThreads.add(thread);
        }
        return audioThreads;
    }

    private static Thread addedWorker(Set<Thread> before) throws Exception {
        Thread[] observed = {null};
        await(() -> {
            Set<Thread> current = workers();
            current.removeAll(before);
            require(current.size() <= 1, "A single start created multiple movie workers");
            if (current.isEmpty()) return false;
            observed[0] = current.iterator().next();
            return true;
        }, FRAME_TIMEOUT_MS);
        return observed[0];
    }

    private static long waitExit(Thread worker, long stoppedAt) throws InterruptedException {
        long remaining = EXIT_TIMEOUT_MS - (SystemClock.elapsedRealtime() - stoppedAt);
        if (remaining > 0) worker.join(remaining);
        require(!worker.isAlive(), "Movie worker did not exit within " + EXIT_TIMEOUT_MS + " ms of stop");
        return SystemClock.elapsedRealtime() - stoppedAt;
    }

    private static void awaitFrames(Playback playback, int count) throws Exception {
        await(() -> {
            require(playback.finishes.get() == 0, "Movie ended before frame " + count + ": " + playback.error);
            return playback.frames.get() >= count;
        }, FRAME_TIMEOUT_MS);
    }

    private static int trackQuiet(Instrumentation test, Playback playback, String phase) {
        test.waitForIdleSync();
        int frames = playback.frames.get();
        int finishes = playback.finishes.get();
        SystemClock.sleep(QUIET_WINDOW_MS);
        test.waitForIdleSync();
        require(playback.frames.get() == frames && playback.finishes.get() == finishes,
                phase + " continued to deliver callbacks");
        return frames;
    }

    private static final class Playback {
        final ImageView display;
        final AtomicInteger frames = new AtomicInteger();
        final AtomicInteger finishes = new AtomicInteger();
        volatile String error;

        Playback(ImageView display) { this.display = display; }
    }

    /** Holds movie posts at the Handler boundary, then dispatches the captured tasks on the UI thread. */
    private static final class DeferredHandler extends Handler {
        private final List<Runnable> deferred = new ArrayList<>();
        private boolean holding;

        DeferredHandler() { super(Looper.getMainLooper()); }

        synchronized void hold() { holding = true; }

        synchronized boolean hasDeferred() { return !deferred.isEmpty(); }

        @Override public synchronized boolean sendMessageAtTime(Message message, long uptimeMs) {
            if (!holding) return super.sendMessageAtTime(message, uptimeMs);
            deferred.add(message.getCallback());
            message.recycle();
            return true;
        }

        int dispatchDeferred() {
            List<Runnable> callbacks;
            synchronized (this) {
                holding = false;
                callbacks = new ArrayList<>(deferred);
                deferred.clear();
            }
            for (Runnable callback : callbacks) callback.run();
            return callbacks.size();
        }
    }
}
