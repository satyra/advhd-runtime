package org.advhd.probe

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.view.MotionEvent
import android.view.View
import kotlin.math.roundToInt

internal class OriginalVolumeView(
    context: Context,
    data: IntArray,
    initial: (Int) -> Int,
    private val change: (Int, Int) -> Int,
) : View(context) {
    private data class Slider(val action: Int, val hit: RectF, val travel: RectF,
        val knob: RectF, val bitmap: Bitmap, var percent: Int)

    private val background = Bitmap.createBitmap(data, 1, 1280, 1280, 720, Bitmap.Config.ARGB_8888)
    private val sliders: List<Slider>
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG)
    private var active: Slider? = null
    private val scale get() = minOf(width / 1280f, height / 720f)
    private val left get() = (width - 1280 * scale) / 2f
    private val top get() = (height - 720 * scale) / 2f

    init {
        var offset = 1 + 1280 * 720
        fun rect(): RectF {
            val x = data[offset++].toFloat()
            val y = data[offset++].toFloat()
            return RectF(x, y, x + data[offset++], y + data[offset++])
        }
        sliders = List(data[0]) {
            val action = data[offset++]
            val hit = rect()
            val travel = rect()
            val knob = rect()
            val w = knob.width().toInt()
            val h = knob.height().toInt()
            val bitmap = Bitmap.createBitmap(data, offset, w, w, h, Bitmap.Config.ARGB_8888)
            offset += w * h
            Slider(action, hit, travel, knob, bitmap, initial(action))
        }
        contentDescription = "原版设置 · 音量"
    }

    override fun onDraw(canvas: Canvas) {
        canvas.save()
        canvas.translate(left, top)
        canvas.scale(scale, scale)
        canvas.drawBitmap(background, null, RectF(0f, 0f, 1280f, 720f), paint)
        for (slider in sliders) {
            val x = slider.travel.left + (slider.travel.width() - slider.knob.width()) * slider.percent / 100
            val rect = RectF(slider.knob).apply { offsetTo(x, top) }
            canvas.drawBitmap(slider.bitmap, null, rect, paint)
        }
        canvas.restore()
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val x = (event.x - left) / scale
        val y = (event.y - top) / scale
        if (event.actionMasked == MotionEvent.ACTION_DOWN) active = sliders.firstOrNull { it.hit.contains(x, y) }
        val slider = active ?: return false
        if (event.actionMasked == MotionEvent.ACTION_UP) {
            val fraction = (x - slider.travel.left - slider.knob.width() / 2) /
                (slider.travel.width() - slider.knob.width())
            val percent = (fraction.coerceIn(0f, 1f) * 100).roundToInt()
            slider.percent = change(slider.action, percent)
            invalidate()
            active = null
            performClick()
        } else if (event.actionMasked == MotionEvent.ACTION_CANCEL) {
            active = null
        }
        return true
    }

    override fun performClick(): Boolean {
        super.performClick()
        return true
    }
}
