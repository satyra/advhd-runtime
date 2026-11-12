package org.advhd.probe

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.view.MotionEvent
import android.view.View
import kotlin.math.roundToInt

internal class OriginalOpacityView(
    context: Context,
    private val data: IntArray,
    initial: IntArray,
    initialSpeed: (Int) -> Int,
    private val changeSpeed: (Int, Int) -> Int,
    private val changeOpacity: (Int) -> IntArray,
) : View(context) {
    private data class Sprite(val bitmap: Bitmap, val bounds: RectF)
    private data class Speed(val action: Int, val hit: RectF, val travel: RectF, val knob: Sprite, var value: Int)

    private var offset = 0
    private fun rect(): RectF {
        val x = data[offset++].toFloat()
        val y = data[offset++].toFloat()
        return RectF(x, y, x + data[offset++], y + data[offset++])
    }
    private fun sprite(): Sprite {
        val rect = rect()
        val w = rect.width().toInt()
        val h = rect.height().toInt()
        val bitmap = Bitmap.createBitmap(data, offset, w, w, h, Bitmap.Config.ARGB_8888)
        offset += w * h
        return Sprite(bitmap, rect)
    }

    private val hit = rect()
    private val travel = rect()
    private val background = sprite()
    private val preview = sprite()
    private val knob = sprite()
    private val fill = sprite()
    private val speeds = List(2) {
        val action = data[offset++]
        Speed(action, rect(), rect(), sprite(), initialSpeed(action))
    }
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG)
    private var alpha = initial[0]
    private var fillWidth = initial[1]
    private var dragging = false
    private var draggingSpeed: Speed? = null
    private val scale get() = minOf(width / 1280f, height / 720f)
    private val left get() = (width - 1280 * scale) / 2f
    private val top get() = (height - 720 * scale) / 2f

    init {
        contentDescription = "原版设置 · 对话框不透明度"
    }

    override fun onDraw(canvas: Canvas) {
        canvas.save()
        canvas.translate(left, top)
        canvas.scale(scale, scale)
        paint.alpha = 255
        canvas.drawBitmap(background.bitmap, null, background.bounds, paint)
        paint.alpha = alpha
        canvas.drawBitmap(preview.bitmap, null, preview.bounds, paint)
        paint.alpha = 255
        canvas.save()
        canvas.clipRect(fill.bounds.left, fill.bounds.top,
            fill.bounds.left + fillWidth, fill.bounds.bottom)
        canvas.drawBitmap(fill.bitmap, null, fill.bounds, paint)
        canvas.restore()
        val x = travel.left + (travel.width() - knob.bounds.width()) * alpha / 255f
        val position = RectF(knob.bounds).apply { offsetTo(x, top) }
        canvas.drawBitmap(knob.bitmap, null, position, paint)
        for (speed in speeds) {
            val x = speed.travel.left + (speed.travel.width() - speed.knob.bounds.width()) * speed.value / 100
            canvas.drawBitmap(speed.knob.bitmap, null, RectF(speed.knob.bounds).apply { offsetTo(x, top) }, paint)
        }
        canvas.restore()
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val x = (event.x - left) / scale
        val y = (event.y - top) / scale
        if (event.actionMasked == MotionEvent.ACTION_DOWN) {
            dragging = hit.contains(x, y)
            draggingSpeed = speeds.firstOrNull { it.hit.contains(x, y) }
        }
        val speed = draggingSpeed
        if (speed != null) {
            if (event.actionMasked == MotionEvent.ACTION_UP) {
                val fraction = (x - speed.travel.left - speed.knob.bounds.width() / 2) /
                    (speed.travel.width() - speed.knob.bounds.width())
                speed.value = changeSpeed(speed.action, (fraction.coerceIn(0f, 1f) * 100).roundToInt())
                draggingSpeed = null
                invalidate()
                performClick()
            } else if (event.actionMasked == MotionEvent.ACTION_CANCEL) draggingSpeed = null
            return true
        }
        if (!dragging) return false
        when (event.actionMasked) {
            MotionEvent.ACTION_CANCEL -> dragging = false
            MotionEvent.ACTION_UP -> {
                dragging = false
                performClick()
            }
        }
        if (event.actionMasked != MotionEvent.ACTION_CANCEL) {
            val fraction = (x - travel.left - knob.bounds.width() / 2) /
                (travel.width() - knob.bounds.width())
            val percent = (fraction.coerceIn(0f, 1f) * 100).roundToInt()
            if ((alpha * 100f / 255).roundToInt() != percent) {
                val values = changeOpacity(percent)
                alpha = values[0]
                fillWidth = values[1]
                invalidate()
            }
        }
        return true
    }

    override fun performClick(): Boolean {
        super.performClick()
        return true
    }
}
