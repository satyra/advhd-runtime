package org.advhd.probe

import android.app.Activity
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.graphics.Color
import android.graphics.Bitmap
import android.widget.ImageView
import android.widget.FrameLayout
import android.view.Gravity
import android.view.View
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import java.io.File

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
    private var waitId: Long? = null
    private var running = false
    private val poll = object : Runnable {
        override fun run() {
            if (!running) return
            try {
                val event = nativePoll()
                if (event.isNotEmpty()) {
                    when (event.substringBefore('\t')) {
                        "T" -> {
                            val fields = event.split('\t', limit = 5)
                            val pixels = nativeTakeFrame()
                            val image = Bitmap.createBitmap(pixels, 2, pixels[0], pixels[0], pixels[1], Bitmap.Config.ARGB_8888)
                            background.setImageBitmap(image)
                            subtitle.text = fields[4]
                            waitId = if (fields[3].toBooleanStrict()) fields[1].toLong() else null
                            status.text = "真实脚本 · PC ${fields[2]} · " +
                                if (waitId != null) "点击字幕继续" else "第十六句已显示"
                            subtitle.isClickable = waitId != null
                        }
                        "D", "E" -> {
                            status.text = event.substringAfter('\t')
                            running = false
                            waitId = null
                            subtitle.isClickable = false
                        }
                        else -> error("Unknown native event")
                    }
                }
            } catch (e: Exception) {
                status.text = "验证失败：${e.message}"
                running = false
                waitId = null
                subtitle.isClickable = false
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
            text = "AdvHD 场景调试 · 真实图层静态帧与字幕\n转场逐帧显示、设备音频尚未接入"
            setTextColor(Color.LTGRAY)
            textSize = 16f
        }
        val start = Button(this).apply { text = "运行开场验证" }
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
                val root = File(requireNotNull(getExternalFilesDir(null)), "game")
                nativeStart(root.absolutePath)
                running = true
                start.visibility = View.GONE
                status.text = "Rust 正在从 PC0 执行真实开场…"
                handler.post(poll)
            } catch (e: Exception) { status.text = e.message }
        }
        layout.addView(status, LinearLayout.LayoutParams(-1, -2))
        layout.addView(start, LinearLayout.LayoutParams(-1, -2))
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
    override fun onDestroy() {
        running = false
        handler.removeCallbacks(poll)
        nativeStop()
        super.onDestroy()
    }
}
