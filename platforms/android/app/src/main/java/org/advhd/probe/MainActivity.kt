package org.advhd.probe

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.app.Activity
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.graphics.Color
import android.graphics.Bitmap
import android.widget.ImageView
import android.widget.FrameLayout
import android.view.Gravity
import android.view.animation.LinearInterpolator
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import java.io.File
import java.io.FileInputStream

/** Development still-frame/text adapter, not the production scene renderer.
 * Rust owns decoding, VM state, history and the input wait. Android lays out
 * Unicode text and sends a single request-scoped user click back through JNI.
 */
class MainActivity : Activity() {
    companion object { init { System.loadLibrary("advhd_android_probe") } }
    private external fun nativeStart(root: String)
    private external fun nativePoll(): String
    private external fun nativeTakeFrame(): IntArray
    private external fun nativeAdvance(id: Long)
    private external fun nativeStop()
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var status: TextView
    private lateinit var subtitle: TextView
    private lateinit var speaker: TextView
    private lateinit var background: ImageView
    private lateinit var saveButton: Button
    private lateinit var loadButton: Button
    private var waitId: Long? = null
    private var currentPc: Int? = null
    private var restorePc: Int? = null
    private val restoredSounds = mutableMapOf<String, String>()
    private val saves by lazy { getSharedPreferences("opening_checkpoint_v1", MODE_PRIVATE) }

    private fun sampleIdentity(pc: Int): String =
        (listOf("AdvHD.cmv", "Chip1.arc", "Chip2.arc", "Chip3.arc", "Chip4.arc",
            "Chip7.arc", "Rio.arc", "Bgm.arc", "Se.arc") +
            if (pc >= 9435) listOf("Voice.arc") else emptyList()).joinToString(":") {
            val file = File(gameRoot, it)
            "${file.length()}@${file.lastModified()}"
        }

    private fun startOpening(target: Int? = null) {
        handler.removeCallbacks(poll)
        nativeStop()
        releaseAudio()
        running = false
        waitId = null
        currentPc = null
        restorePc = target
        restoredSounds.clear()
        subtitle.isClickable = false
        saveButton.isEnabled = false
        background.setImageDrawable(null)
        subtitle.text = ""
        speaker.text = ""
        speaker.visibility = android.view.View.GONE
        nativeStart(gameRoot.absolutePath)
        running = true
        status.text = if (target == null) "正在开始游戏…" else "正在恢复存档…"
        handler.post(poll)
    }
    private var running = false
    private lateinit var gameRoot: File
    private class AudioVoice(val player: MediaPlayer) {
        var ready = false
        var started = false
        var gain = 1f
        var fade: ValueAnimator? = null
    }

    private val audioSlots = mutableMapOf<String, AudioVoice>()
    private val audioVoices = mutableSetOf<AudioVoice>()
    private var foreground = false

    private fun releaseVoice(voice: AudioVoice) {
        val fade = voice.fade
        voice.fade = null
        fade?.cancel()
        audioSlots.values.remove(voice)
        audioVoices.remove(voice)
        voice.player.release()
    }

    private fun releaseAudio() {
        audioVoices.toList().forEach(::releaseVoice)
    }

    private fun playAudio(event: String) {
        val fields = event.split('\t')
        val slot = fields[1]
        val archive = fields[2]
        val music = archive == "Bgm.arc"
        if (!music && restorePc != null) {
            if (archive == "Voice.arc" || fields[5].toBooleanStrict()) restoredSounds[slot] = event
            return
        }
        audioSlots[slot]?.let(::releaseVoice)
        val player = MediaPlayer()
        val voice = AudioVoice(player)
        audioSlots[slot] = voice
        audioVoices.add(voice)
        player.setAudioAttributes(AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_GAME)
            .setContentType(if (music) AudioAttributes.CONTENT_TYPE_MUSIC else if (archive == "Voice.arc") AudioAttributes.CONTENT_TYPE_SPEECH else AudioAttributes.CONTENT_TYPE_SONIFICATION)
            .build())
        FileInputStream(File(gameRoot, archive)).use {
            player.setDataSource(it.fd, fields[3].toLong(), fields[4].toLong())
        }
        player.isLooping = fields[5].toBooleanStrict()
        player.setOnPreparedListener {
            voice.ready = true
            val base = fields[6].toInt()
            val fadeTicks = fields[7].toLong()
            val delayTicks = fields[8].toLong()
            voice.gain = if (fadeTicks == 0L) base / 1000f else 0f
            it.setVolume(voice.gain, voice.gain)
            if (fadeTicks == 0L && delayTicks == 0L) {
                voice.started = true
                if (foreground) it.start()
            } else {
                val fade = ValueAnimator.ofInt(0, base).apply {
                    startDelay = delayTicks
                    duration = fadeTicks
                    interpolator = LinearInterpolator()
                    addListener(object : AnimatorListenerAdapter() {
                        override fun onAnimationStart(animation: Animator) {
                            voice.started = true
                            if (foreground) player.start()
                        }
                    })
                    addUpdateListener { animation ->
                        voice.gain = (animation.animatedValue as Int) / 1000f
                        player.setVolume(voice.gain, voice.gain)
                    }
                }
                voice.fade = fade
                fade.start()
                if (!foreground) fade.pause()
            }
        }
        player.setOnCompletionListener { releaseVoice(voice) }
        player.setOnErrorListener { _, what, extra ->
            releaseVoice(voice)
            status.text = "音频播放失败（$what/$extra）"
            true
        }
        player.prepareAsync()
    }

    private fun stopAudio(event: String) {
        val fields = event.split('\t')
        restoredSounds.remove(fields[1])
        val voice = audioSlots.remove(fields[1]) ?: return
        val fadeMillis = fields[2].toLong()
        if (fadeMillis == 0L) {
            releaseVoice(voice)
            return
        }
        voice.fade?.cancel()
        val fade = ValueAnimator.ofFloat(voice.gain, 0f).apply {
            duration = fadeMillis
            interpolator = LinearInterpolator()
            addUpdateListener {
                val gain = it.animatedValue as Float
                voice.gain = gain
                voice.player.setVolume(gain, gain)
            }
            addListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(animation: Animator) {
                    if (voice.fade === animation) {
                        voice.fade = null
                        releaseVoice(voice)
                    }
                }
            })
        }
        voice.fade = fade
        fade.start()
        if (!foreground) fade.pause()
    }

    private val poll = object : Runnable {
        override fun run() {
            if (!running) return
            try {
                val event = nativePoll()
                if (event.isNotEmpty()) {
                    when (event.substringBefore('\t')) {
                        "A" -> playAudio(event)
                        "N" -> { speaker.text = event.substringAfter('\t'); speaker.visibility = if (speaker.text.isEmpty()) android.view.View.GONE else android.view.View.VISIBLE }
                        "F" -> stopAudio(event)
                        "T" -> {
                            val fields = event.split('\t', limit = 5)
                            val pc = fields[2].toInt()
                            val target = restorePc
                            if (target != null && pc != target) {
                                check(pc < target && fields[3].toBooleanStrict()) { "存档位置与当前脚本不匹配" }
                                nativeAdvance(fields[1].toLong())
                                handler.postDelayed(this, 50)
                                return
                            }
                            restorePc = null
                            val pendingSounds = restoredSounds.values.toList()
                            restoredSounds.clear()
                            pendingSounds.forEach(::playAudio)
                            currentPc = pc
                            val pixels = nativeTakeFrame()
                            val image = Bitmap.createBitmap(pixels, 2, pixels[0], pixels[0], pixels[1], Bitmap.Config.ARGB_8888)
                            background.setImageBitmap(image)
                            subtitle.text = fields[4]
                            waitId = if (fields[3].toBooleanStrict()) fields[1].toLong() else null
                            status.text = "真实脚本 · PC ${fields[2]} · " +
                                if (waitId != null) "点击字幕继续" else "第二十一句已显示"
                            subtitle.isClickable = waitId != null
                            saveButton.isEnabled = true
                        }
                        "D", "E" -> {
                            if (event.startsWith("E")) releaseAudio()
                            status.text = event.substringAfter('\t')
                            running = false
                            waitId = null
                            subtitle.isClickable = false
                        }
                        else -> error("Unknown native event")
                    }
                }
            } catch (e: Exception) {
                status.text = "运行失败：${e.message}"
                saveButton.isEnabled = false
                running = false
                waitId = null
                subtitle.isClickable = false
                releaseAudio()
                nativeStop()
            }
            if (running) handler.postDelayed(this, 50)
        }
    }
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val layout = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(32, 24, 32, 24)
            setBackgroundColor(Color.rgb(22, 26, 35))
        }
        status = TextView(this).apply {
            text = "AdvHD · 开场"
            setTextColor(Color.LTGRAY)
            textSize = 16f
        }
        gameRoot = File(requireNotNull(getExternalFilesDir(null)), "game")
        val start = Button(this).apply { text = "开始游戏" }
        val next = Button(this).apply {
            text = "继续剧情"
            setOnClickListener { if (waitId != null) subtitle.performClick() }
        }
        saveButton = Button(this).apply {
            text = "存档"
            isEnabled = false
            setOnClickListener {
                val pc = currentPc ?: return@setOnClickListener
                val saved = saves.edit().putInt("pc", pc).putString("sample", sampleIdentity(pc)).commit()
                if (saved) loadButton.isEnabled = true
                status.text = if (saved) "已存档 · PC $pc" else "写入存档失败"
            }
        }
        loadButton = Button(this).apply {
            text = "读档"
            isEnabled = saves.contains("pc")
            setOnClickListener {
                if (saves.getString("sample", null) != sampleIdentity(saves.getInt("pc", 0))) {
                    status.text = "游戏资源与存档记录不匹配"
                    return@setOnClickListener
                }
                try {
                    startOpening(saves.getInt("pc", 0))
                } catch (e: IllegalStateException) {
                    status.text = "读档失败：${e.message}"
                }
            }
        }
        subtitle = TextView(this).apply {
            textSize = 24f
            setTextColor(Color.WHITE)
            gravity = Gravity.CENTER_VERTICAL
            setPadding(24, 16, 24, 16)
            setBackgroundColor(Color.argb(190, 22, 26, 35))
            contentDescription = "游戏字幕，完整显示后点击继续"
            setOnClickListener {
                val id = waitId ?: return@setOnClickListener
                waitId = null
                isClickable = false
                saveButton.isEnabled = false
                try {
                    nativeAdvance(id)
                    status.text = "正在执行下一句…"
                } catch (e: Exception) {
                    status.text = "输入失败：${e.message}"
                    running = false
                    nativeStop()
                }
            }
            isClickable = false
        }
        start.setOnClickListener {
            try {
                startOpening()
            } catch (e: IllegalStateException) {
                status.text = "开始失败：${e.message}"
            }
        }
        layout.addView(status, LinearLayout.LayoutParams(-1, -2))
        val menu = LinearLayout(this).apply {
            for (button in listOf(start, next, saveButton, loadButton)) {
                addView(button, LinearLayout.LayoutParams(0, -2, 1f))
            }
        }
        layout.addView(menu, LinearLayout.LayoutParams(-1, -2))
        speaker = TextView(this).apply {
            gravity = Gravity.CENTER_HORIZONTAL
            setTextColor(Color.WHITE)
            textSize = 20f
            visibility = android.view.View.GONE
        }
        layout.addView(speaker, LinearLayout.LayoutParams(-1, -2))
        val scene = FrameLayout(this)
        background = ImageView(this).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            contentDescription = "Rust 虚拟机当前场景"
        }
        scene.addView(background, FrameLayout.LayoutParams(-1, -1))
        scene.addView(subtitle, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
        layout.addView(scene, LinearLayout.LayoutParams(-1, 0, 1f))
        setContentView(layout)
    }
    override fun onResume() {
        super.onResume()
        foreground = true
        for (voice in audioVoices.toList()) {
            if (voice.ready && voice.started) voice.player.start()
            voice.fade?.resume()
        }
    }

    override fun onPause() {
        foreground = false
        for (voice in audioVoices) {
            voice.fade?.pause()
            if (voice.ready && voice.started) voice.player.pause()
        }
        super.onPause()
    }

    override fun onDestroy() {
        releaseAudio()
        running = false
        handler.removeCallbacks(poll)
        nativeStop()
        super.onDestroy()
    }
}
