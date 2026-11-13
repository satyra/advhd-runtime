package org.advhd.probe

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.os.SystemClock
import android.view.MotionEvent
import android.view.View
import android.widget.FrameLayout
import android.widget.ImageView

/** All artwork, layer grouping and opacity samples come from the Rust runtime. */
internal class OriginalGalleryView(
    context: Context,
    activate: (Int) -> Unit,
    private val sampleFade: (Int, Int) -> IntArray,
    private val pointer: (Int, Float, Float) -> Unit,
) : FrameLayout(context) {
    private data class Sprite(val x: Int, val y: Int, val bitmap: Bitmap)
    private class Art(context: Context) : View(context) {
        var sprites = emptyList<Sprite>()
        private val paint = Paint(Paint.FILTER_BITMAP_FLAG)
        override fun onDraw(canvas: Canvas) {
            val scale = minOf(width / 1280f, height / 720f)
            canvas.save()
            canvas.translate((width - 1280 * scale) / 2, (height - 720 * scale) / 2)
            canvas.scale(scale, scale)
            for ((x, y, bitmap) in sprites) canvas.drawBitmap(bitmap, null,
                RectF(x.toFloat(), y.toFloat(), (x + bitmap.width).toFloat(), (y + bitmap.height).toFloat()), paint)
            canvas.restore()
        }
    }
    private var enabled = emptySet<Int>()
    private var browser = false
    private var buttonData = intArrayOf(0)
    private var contentActions = emptySet<Int>()
    private var tabTick: Runnable? = null
    private val picture = ImageView(context).apply { scaleType = ImageView.ScaleType.FIT_CENTER }
    private val base = Art(context)
    private val outgoing = FrameLayout(context)
    private val content = Art(context)
    private val logo = Art(context)
    private val controls = OriginalMenu(context, { it in enabled }, activate)
    val acceptsInput: Boolean get() = controls.inputEnabled
    init {
        setBackgroundColor(android.graphics.Color.BLACK)
        for (view in listOf(picture, base, outgoing, content, logo, controls)) addView(view, LayoutParams(-1, -1))
    }

    fun enter(durationMs: Long) {
        animate().cancel()
        alpha = 0f
        controls.inputEnabled = false
        postOnAnimation {
            animate().alpha(1f).setDuration(durationMs)
                .setInterpolator(android.view.animation.LinearInterpolator())
                .withEndAction { controls.inputEnabled = true }.start()
        }
    }

    fun refresh(frame: IntArray, buttons: IntArray, info: String, layers: IntArray, masks: IntArray, fadeMs: Long?) {
        tabTick?.let(::removeCallbacks)
        tabTick = null
        outgoing.removeAllViews()
        if (fadeMs != null) {
            check(contentActions.isNotEmpty()) { "Tab fade requires an existing menu page" }
            val previousEnabled = enabled
            outgoing.addView(Art(context).apply { sprites = content.sprites }, LayoutParams(-1, -1))
            outgoing.addView(OriginalMenu(context, { it in previousEnabled }, {}).apply {
                inputEnabled = false
                drawingActions = contentActions
                setArtwork(buttonData)
            }, LayoutParams(-1, -1))
        }
        val fields = info.split('\n')
        contentDescription = fields[0]
        browser = fields[1] == "browser"
        enabled = fields[2].split(',').filter { it.isNotEmpty() }.map { it.toInt() }.toSet()
        contentActions = fields[3].split(',').filter { it.isNotEmpty() }.map { it.toInt() }.toSet()
        var offset = 1
        val groups = List(layers[0]) {
            List(layers[offset++]) {
                val x = layers[offset++]; val y = layers[offset++]
                val width = layers[offset++]; val height = layers[offset++]
                val bitmap = Bitmap.createBitmap(layers, offset, width, width, height, Bitmap.Config.ARGB_8888)
                offset += width * height
                Sprite(x, y, bitmap)
            }
        }
        check(offset == layers.size)
        picture.visibility = if (groups.isEmpty()) VISIBLE else GONE
        if (groups.isEmpty()) {
            picture.setImageBitmap(Bitmap.createBitmap(frame, 2, frame[0], frame[0], frame[1], Bitmap.Config.ARGB_8888))
            base.sprites = emptyList(); content.sprites = emptyList(); logo.sprites = emptyList()
        } else {
            check(groups.size == 3)
            picture.setImageDrawable(null)
            base.sprites = groups[0]; content.sprites = groups[1]; logo.sprites = groups[2]
        }
        buttonData = buttons
        controls.setArtwork(buttons)
        controls.setHitMasks(masks)
        controls.fadingActions = contentActions
        content.alpha = 1f; logo.alpha = 1f; controls.contentAlpha = 1f
        listOf(base, content, logo, controls).forEach { it.invalidate() }
        if (fadeMs != null) {
            controls.inputEnabled = false
            val duration = fadeMs.toInt()
            var started = -1L
            fun sample(elapsed: Int): Boolean {
                val value = sampleFade(duration, elapsed)
                outgoing.alpha = value[0] / 65535f
                content.alpha = value[1] / 65535f
                controls.contentAlpha = value[1] / 65535f
                logo.alpha = value[2] / 65535f
                controls.invalidate()
                return value[3] != 0
            }
            sample(0)
            val tick = object : Runnable {
                override fun run() {
                    if (started < 0) started = SystemClock.uptimeMillis()
                    if (sample((SystemClock.uptimeMillis() - started).toInt())) {
                        outgoing.removeAllViews()
                        controls.inputEnabled = true
                        tabTick = null
                        android.util.Log.d("AdvHDGallery", "Tab fade complete duration=$duration")
                    } else postOnAnimation(this)
                }
            }
            tabTick = tick
            postOnAnimation(tick)
        }
        android.util.Log.d("AdvHDGallery", "Presented ${fields[0]} enabled=${fields[2]}")
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_BUTTON_RELEASE && event.actionButton == MotionEvent.BUTTON_SECONDARY) {
            if (acceptsInput) pointer(1, 0f, 0f)
            return true
        }
        if (browser && event.actionMasked == MotionEvent.ACTION_SCROLL) {
            if (acceptsInput) pointer(2, event.getAxisValue(MotionEvent.AXIS_VSCROLL), 0f)
            return true
        }
        return super.dispatchGenericMotionEvent(event)
    }

    override fun onDetachedFromWindow() {
        tabTick?.let(::removeCallbacks)
        tabTick = null
        animate().cancel()
        controls.inputEnabled = false
        super.onDetachedFromWindow()
    }
}
