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

internal class MoviePlayback(private val handler: Handler) {
    companion object { init { System.loadLibrary("advhd_movie") } }

    private external fun open(path: String): Long
    private external fun next(handle: Long, video: ByteBuffer, audio: ByteBuffer, info: LongArray): Int
    private external fun close(handle: Long)

    private var prepared = 0L
    @Volatile private var stopped = false
    @Volatile var foreground = true
    @Volatile var volume = 1f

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
            var sound: AudioTrack? = null
            var shown: Bitmap? = null
            var last: Bitmap? = null
            try {
                val track = if (present) AudioTrack.Builder()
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
                    .build() else null
                sound = track
                check(track == null || track.state == AudioTrack.STATE_INITIALIZED) { "影片声轨初始化失败" }

                val video = ByteBuffer.allocateDirect(1280 * 720 * 4)
                val audio = ByteBuffer.allocateDirect(32768)
                val info = LongArray(2)
                var audioFrames = 0
                var videoFrames = 0
                var clock = System.nanoTime()

                fun ready(): Boolean {
                    if (!foreground && !stopped) {
                        val pausedAt = System.nanoTime()
                        track?.pause()
                        while (!foreground && !stopped) Thread.sleep(16)
                        clock += System.nanoTime() - pausedAt
                        if (!stopped && audioFrames > 0) track?.play()
                    }
                    return !stopped
                }

                while (ready()) {
                    val kind = next(handle, video, audio, info)
                    check(kind >= 0) { "影片解码失败 ($kind)" }
                    if (kind == 0) break
                    if (kind == 2) {
                        track?.setVolume(volume)
                        if (audioFrames == 0) track?.play()
                        audio.position(0)
                        val size = info[1].toInt()
                        check(track == null || track.write(audio, size, AudioTrack.WRITE_BLOCKING) == size) { "影片声轨写入失败" }
                        audioFrames += size / 4
                    } else {
                        videoFrames++
                        if (!present) continue
                        while (ready() && clock + info[0] * 1000 > System.nanoTime()) Thread.sleep(2)
                        if (stopped) break
                        val frame = pool.poll(2, TimeUnit.SECONDS) ?: error("影片呈现线程未及时消费画面")
                        video.position(0)
                        frame.copyPixelsFromBuffer(video)
                        last = frame
                        handler.post {
                            if (!stopped) show(frame)
                            shown?.let { pool.add(it) }
                            shown = frame
                        }
                    }
                }

                while (track != null && ready() && track.playbackHeadPosition < audioFrames) Thread.sleep(8)
                if (!stopped) {
                    val pixels = IntArray(1280 * 720)
                    check(videoFrames > 0) { "影片无可用画面" }
                    val final = last ?: Bitmap.createBitmap(1280, 720, Bitmap.Config.ARGB_8888).apply {
                        video.position(0)
                        copyPixelsFromBuffer(video)
                    }
                    final.getPixels(pixels, 0, 1280, 0, 0, 1280, 720)
                    android.util.Log.i("AdvHDMovie", "eof video=$videoFrames pcm=$audioFrames present=$present")
                    handler.post { if (!stopped) finish(pixels, null) }
                }
            } catch (error: Exception) {
                handler.post { if (!stopped) finish(null, error.message ?: "影片播放失败") }
            } finally {
                sound?.release()
                close(handle)
            }
        }, "AdvHD Movie").start()
    }
}
