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
    private lateinit var background: ImageView
    private lateinit var saveButton: Button
    private lateinit var loadButton: Button
    private var waitId: Long? = null
    private var currentPc: Int? = null
    private var restorePc: Int? = null
    private val saves by lazy { getSharedPreferences("opening_checkpoint_v1", MODE_PRIVATE) }

    private fun sampleIdentity(): String =
        listOf("AdvHD.cmv", "Chip1.arc", "Chip2.arc", "Chip3.arc", "Chip4.arc",
            "Chip7.arc", "Rio.arc", "Bgm.arc", "Se.arc").joinToString(":") {
            val file = File(gameRoot, it)
            "${file.length()}@${file.lastModified()}"
        }

    private fun startOpening(target: Int? = null) {
        handler.removeCallbacks(poll)
        nativeStop()
        releaseMusic()
        running = false
        waitId = null
        currentPc = null
        restorePc = target
        subtitle.isClickable = false
        saveButton.isEnabled = false
        background.setImageDrawable(null)
        subtitle.text = ""
        nativeStart(gameRoot.absolutePath)
        running = true
        status.text = if (target == null) "正在开始游戏…" else "正在恢复存档…"
        handler.post(poll)
    }
    private var running = false
    private lateinit var gameRoot: File
    private var music: MediaPlayer? = null
    private var musicReady = false
    private var musicFade: ValueAnimator? = null
    private var foreground = false

    private fun releaseMusic() {
        val fade = musicFade
        musicFade = null
        fade?.cancel()
        music?.release()
        music = null
        musicReady = false
    }

    private fun playMusic(event: String) {
        val fields = event.split('\t')
        releaseMusic()
        val player = MediaPlayer()
        music = player
        player.setAudioAttributes(AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_GAME)
            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
            .build())
        FileInputStream(File(gameRoot, "Bgm.arc")).use {
            player.setDataSource(it.fd, fields[1].toLong(), fields[2].toLong())
        }
        player.isLooping = fields[3].toBooleanStrict()
        player.setOnPreparedListener {
            musicReady = true
            if (foreground) it.start()
        }
        player.setOnErrorListener { _, what, extra ->
            releaseMusic()
            status.text = "BGM 播放失败（$what/$extra）"
            true
        }
        player.prepareAsync()
    }
    private fun stopMusic(fadeMillis: Long) {
        val player = music ?: return
        if (fadeMillis == 0L) {
            releaseMusic()
            return
        }
        val fade = ValueAnimator.ofFloat(1f, 0f).apply {
            duration = fadeMillis
            interpolator = LinearInterpolator()
            addUpdateListener {
                val gain = it.animatedValue as Float
                player.setVolume(gain, gain)
            }
            addListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(animation: Animator) {
                    if (musicFade === animation) {
                        musicFade = null
                        releaseMusic()
                    }
                }
            })
        }
        musicFade = fade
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
                        "B" -> playMusic(event)
                        "F" -> stopMusic(event.substringAfter('\t').toLong())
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
                            currentPc = pc
                            val pixels = nativeTakeFrame()
                            val image = Bitmap.createBitmap(pixels, 2, pixels[0], pixels[0], pixels[1], Bitmap.Config.ARGB_8888)
                            background.setImageBitmap(image)
                            subtitle.text = fields[4]
                            waitId = if (fields[3].toBooleanStrict()) fields[1].toLong() else null
                            status.text = "真实脚本 · PC ${fields[2]} · " +
                                if (waitId != null) "点击字幕继续" else "第十六句已显示"
                            subtitle.isClickable = waitId != null
                            saveButton.isEnabled = true
                        }
                        "D", "E" -> {
                            if (event.startsWith("E")) releaseMusic()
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
                releaseMusic()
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
                val saved = saves.edit().putInt("pc", pc).putString("sample", sampleIdentity()).commit()
                if (saved) loadButton.isEnabled = true
                status.text = if (saved) "已存档 · PC $pc" else "写入存档失败"
            }
        }
        loadButton = Button(this).apply {
            text = "读档"
            isEnabled = saves.contains("pc")
            setOnClickListener {
                if (saves.getString("sample", null) != sampleIdentity()) {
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
        if (musicReady) music?.start()
        musicFade?.resume()
    }

    override fun onPause() {
        foreground = false
        musicFade?.pause()
        if (musicReady) music?.pause()
        super.onPause()
    }

    override fun onDestroy() {
        releaseMusic()
        running = false
        handler.removeCallbacks(poll)
        nativeStop()
        super.onDestroy()
    }
}
