package org.advhd.probe

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.view.MotionEvent
import android.view.View

internal class OriginalGestureView(
    context: Context,
    data: IntArray,
    private var assignments: IntArray,
    private val enabled: Boolean,
    private val assign: (Int, Int, Int) -> IntArray,
) : View(context) {
    private val palette = List(14) { rect(data, it * 4) }
    private val drops = List(4) { rect(data, (14 + it) * 4) }
    private val background = Bitmap.createBitmap(data, 72, 1280, 1280, 720, Bitmap.Config.ARGB_8888)
    private val icons: List<Bitmap>
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG)
    private var source = -1
    private var action = -1
    private var x = 0f
    private var y = 0f
    private val scale get() = minOf(width / 1280f, height / 720f)
    private val leftEdge get() = (width - 1280f * scale) / 2f
    private val topEdge get() = (height - 720f * scale) / 2f

    init {
        var offset = 72 + 1280 * 720
        icons = List(14) {
            val w = data[offset++]
            val h = data[offset++]
            Bitmap.createBitmap(data, offset, w, w, h, Bitmap.Config.ARGB_8888).also { offset += w * h }
        }
        contentDescription = "原版手势设置"
    }

    private fun rect(data: IntArray, offset: Int): RectF {
        val x = data[offset].toFloat()
        val y = data[offset + 1].toFloat()
        return RectF(x, y, x + data[offset + 2], y + data[offset + 3])
    }

    override fun onDraw(canvas: Canvas) {
        canvas.save()
        canvas.translate(leftEdge, topEdge)
        canvas.scale(scale, scale)
        canvas.drawBitmap(background, null, RectF(0f, 0f, 1280f, 720f), paint)
        for ((index, rect) in drops.withIndex()) {
            if (action >= 0 && source == index + 1) continue
            icons.getOrNull(assignments[index])?.let { canvas.drawBitmap(it, null, rect, paint) }
        }
        icons.getOrNull(action)?.let { canvas.drawBitmap(it, x - it.width / 2f, y - it.height / 2f, paint) }
        canvas.restore()
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (!enabled) return false
        x = (event.x - leftEdge) / scale
        y = (event.y - topEdge) / scale
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                val index = drops.indexOfFirst { it.contains(x, y) }
                source = if (index < 0) -1 else index + 1
                action = if (index < 0) palette.indexOfFirst { it.contains(x, y) } else assignments[index]
                if (action < 0) return false
            }
            MotionEvent.ACTION_UP -> {
                val target = drops.indexOfFirst { it.contains(x, y) }
                if (target >= 0 && action >= 0 && source != target + 1) {
                    assignments = assign(source, target + 1, action)
                    performClick()
                }
                action = -1
            }
            MotionEvent.ACTION_CANCEL -> action = -1
        }
        invalidate()
        return true
    }

    override fun performClick(): Boolean {
        super.performClick()
        return true
    }
}
