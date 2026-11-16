package org.advhd.probe

import android.graphics.Bitmap
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.os.Handler
import java.io.File
import java.nio.ByteBuffer
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

internal class MoviePlayback(private val handler: Handler) {
    companion object { init { System.loadLibrary("advhd_movie") } }

    private external fun open(path: String): Long
    private external fun next(handle: Long, video: ByteBuffer, audio: ByteBuffer, info: LongArray): Int
    private external fun close(handle: Long)

    private var prepared = 0L
    @Volatile private var stopped = false
    @Volatile var foreground = true
    @Volatile var volume = 1f

    // AudioTrack belongs exclusively to this writer. Eight buffers bound PCM
    // read-ahead; next() never reuses data still queued for playback.
    private inner class AudioOutput {
        private val free = ArrayBlockingQueue<ByteBuffer>(8)
        private val pending = ArrayBlockingQueue<ByteBuffer>(8)
        private val failure = AtomicReference<Exception?>()
        @Volatile private var complete = false
        @Volatile private var cancelled = false
        var writeNs = 0L
            private set
        var underruns = 0
            private set
        var sampleFrames = 0
            private set
        private val thread: Thread

        init {
            repeat(8) { free.add(ByteBuffer.allocateDirect(32768)) }
            thread = Thread({
                var track: AudioTrack? = null
                try {
                    val output = AudioTrack.Builder()
                        .setAudioAttributes(AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_GAME)
                            .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE).build())
                        .setAudioFormat(AudioFormat.Builder()
                            .setSampleRate(48000)
                            .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
                            .setEncoding(AudioFormat.ENCODING_PCM_16BIT).build())
                        .setTransferMode(AudioTrack.MODE_STREAM)
                        .setBufferSizeInBytes(AudioTrack.getMinBufferSize(
                            48000, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT
                        ).coerceAtLeast(16384))
                        .build()
                    track = output
                    check(output.state == AudioTrack.STATE_INITIALIZED) { "影片声轨初始化失败" }
                    var playing = false

                    fun ready(): Boolean {
                        if (!foreground && !stopped && !cancelled) {
                            if (playing) output.pause()
                            while (!foreground && !stopped && !cancelled) Thread.sleep(8)
                            if (!stopped && !cancelled && playing) output.play()
                        }
                        return !stopped && !cancelled
                    }

                    while (ready()) {
                        val buffer = pending.poll(8, TimeUnit.MILLISECONDS)
                        if (buffer == null) {
                            if (complete && pending.isEmpty()) break
                            continue
                        }
                        output.setVolume(volume)
                        while (buffer.hasRemaining() && ready()) {
                            val started = System.nanoTime()
                            val count = output.write(buffer, buffer.remaining(), AudioTrack.WRITE_NON_BLOCKING)
                            writeNs += System.nanoTime() - started
                            check(count >= 0) { "影片声轨写入失败 ($count)" }
                            sampleFrames += count / 4
                            if (!playing && count > 0) {
                                output.play()
                                playing = true
                            }
                            if (count == 0) Thread.sleep(2)
                        }
                        free.add(buffer)
                    }
                    while (ready() && output.playbackHeadPosition < sampleFrames) Thread.sleep(8)
                    underruns = output.underrunCount
                } catch (error: Exception) {
                    failure.set(error)
                } finally {
                    track?.release()
                }
            }, "AdvHD Movie Audio")
            thread.start()
        }

        fun checkFailure() {
            failure.get()?.let { throw it }
        }

        fun enqueue(source: ByteBuffer, size: Int, ready: () -> Boolean) {
            var buffer: ByteBuffer? = null
            while (buffer == null && ready()) {
                checkFailure()
                buffer = free.poll(8, TimeUnit.MILLISECONDS)
            }
            if (buffer == null) return
            source.position(0)
            source.limit(size)
            buffer.clear()
            buffer.put(source).flip()
            source.clear()
            // Owning one of the eight buffers guarantees a pending queue slot.
            pending.add(buffer)
        }

        fun drain() {
            complete = true
            while (thread.isAlive) thread.join(8)
            checkFailure()
        }

        fun close() {
            cancelled = true
            thread.join()
        }
    }

    fun prepare(file: File) {
        check(prepared == 0L && file.isFile) { "影片文件不可用" }
        val handle = open(file.absolutePath)
        check(handle > 0) { "影片打开失败 ($handle)" }
        prepared = handle
    }

    fun stop() {
        stopped = true
        if (prepared != 0L) {
            close(prepared)
            prepared = 0
        }
    }

    fun start(present: Boolean, show: (Bitmap) -> Unit, finish: (IntArray?, String?) -> Unit) {
        val handle = prepared
        check(handle > 0) { "影片图层尚未准备" }
        prepared = 0
        val pool = ArrayBlockingQueue<Bitmap>(3)
        repeat(if (present) 3 else 0) { pool.add(Bitmap.createBitmap(1280, 720, Bitmap.Config.ARGB_8888)) }
        Thread({
            var sound: AudioOutput? = null
            var shown: Bitmap? = null
            var last: Bitmap? = null
            try {
                val output = if (present) AudioOutput() else null
                sound = output

                val video = ByteBuffer.allocateDirect(1280 * 720 * 4)
                val audio = ByteBuffer.allocateDirect(32768)
                val info = LongArray(2)
                var audioFrames = 0
                var videoFrames = 0
                var clock = System.nanoTime()
                val started = clock
                var videoDecodeNs = 0L
                var audioDecodeNs = 0L
                var audioWriteNs = 0L
                var pacingNs = 0L
                var poolNs = 0L
                var copyNs = 0L

                fun ready(): Boolean {
                    if (!foreground && !stopped) {
                        val pausedAt = System.nanoTime()
                        while (!foreground && !stopped) Thread.sleep(16)
                        clock += System.nanoTime() - pausedAt
                    }
                    output?.checkFailure()
                    return !stopped
                }

                while (ready()) {
                    val decodeStarted = System.nanoTime()
                    val kind = next(handle, video, audio, info)
                    val decodeNs = System.nanoTime() - decodeStarted
                    check(kind >= 0) { "影片解码失败 ($kind)" }
                    if (kind == 0) break
                    if (kind == 2) {
                        audioDecodeNs += decodeNs
                        val size = info[1].toInt()
                        val writeStarted = System.nanoTime()
                        output?.enqueue(audio, size, ::ready)
                        audioWriteNs += System.nanoTime() - writeStarted
                        audioFrames += size / 4
                    } else {
                        videoDecodeNs += decodeNs
                        videoFrames++
                        if (!present) continue
                        val paceStarted = System.nanoTime()
                        while (ready() && clock + info[0] * 1000 > System.nanoTime()) Thread.sleep(2)
                        pacingNs += System.nanoTime() - paceStarted
                        if (stopped) break
                        val poolStarted = System.nanoTime()
                        var frame = pool.poll()
                        var activeWaitNs = 0L
                        while (frame == null && ready()) {
                            val waitStarted = System.nanoTime()
                            frame = pool.poll(8, TimeUnit.MILLISECONDS)
                            activeWaitNs += System.nanoTime() - waitStarted
                            check(activeWaitNs < TimeUnit.SECONDS.toNanos(2)) { "影片呈现线程未及时消费画面" }
                        }
                        if (frame == null) break
                        val shownFrame = frame
                        poolNs += System.nanoTime() - poolStarted
                        val copyStarted = System.nanoTime()
                        video.position(0)
                        shownFrame.copyPixelsFromBuffer(video)
                        copyNs += System.nanoTime() - copyStarted
                        last = shownFrame
                        handler.post {
                            if (!stopped) show(shownFrame)
                            shown?.let { pool.add(it) }
                            shown = shownFrame
                        }
                    }
                }

                val drainStarted = System.nanoTime()
                output?.drain()
                val drainNs = System.nanoTime() - drainStarted
                if (!stopped) {
                    check(output == null || output.sampleFrames == audioFrames) { "影片声轨未完整写入" }
                    val pixels = IntArray(1280 * 720)
                    check(videoFrames > 0) { "影片无可用画面" }
                    val final = last ?: Bitmap.createBitmap(1280, 720, Bitmap.Config.ARGB_8888).apply {
                        video.position(0)
                        copyPixelsFromBuffer(video)
                    }
                    final.getPixels(pixels, 0, 1280, 0, 0, 1280, 720)
                    android.util.Log.i("AdvHDMovie", "eof video=$videoFrames pcm=$audioFrames present=$present")
                    android.util.Log.i("AdvHDMovie", "profile underruns=${output?.underruns ?: 0} wall_ms=${(System.nanoTime() - started) / 1_000_000} video_decode_ms=${videoDecodeNs / 1_000_000} audio_decode_ms=${audioDecodeNs / 1_000_000} audio_write_ms=${(output?.writeNs ?: 0) / 1_000_000} audio_queue_ms=${audioWriteNs / 1_000_000} pacing_ms=${pacingNs / 1_000_000} pool_ms=${poolNs / 1_000_000} copy_ms=${copyNs / 1_000_000} drain_ms=${drainNs / 1_000_000}")
                    handler.post { if (!stopped) finish(pixels, null) }
                }
            } catch (error: Exception) {
                handler.post { if (!stopped) finish(null, error.message ?: "影片播放失败") }
            } finally {
                sound?.close()
                close(handle)
            }
        }, "AdvHD Movie").start()
    }
}
