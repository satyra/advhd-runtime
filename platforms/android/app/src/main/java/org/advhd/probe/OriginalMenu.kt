package org.advhd.probe

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.view.MotionEvent
import android.view.KeyEvent
import android.view.View

internal class OriginalMenu(
    context: Context,
    private val enabled: (Int) -> Boolean,
    private val activate: (Int) -> Unit,
) : View(context) {
    private data class Sprite(val bitmap: Bitmap, val x: Int, val y: Int)
    private data class Entry(val action: Int, val hit: RectF, val normal: Sprite, val focused: Sprite, val disabled: Sprite?)
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG)
    private var entries = emptyList<Entry>()
    private var pressed: Entry? = null
    private var inside = false
    private data class HitMask(val width: Int, val height: Int, val pixels: IntArray)
    private var hitMasks = emptyMap<Int, HitMask>()
    var inputEnabled = true
    var keyboardSelectedAction = 0
        private set
    var useNormalAlphaHitTest = false
    var drawingActions: Set<Int>? = null
    var fadingActions: Set<Int> = emptySet()
    var contentAlpha: Float = 1f

    fun setHitMasks(data: IntArray) {
        var offset = 1
        hitMasks = buildMap {
            repeat(data[0]) {
                val action = data[offset++]; val width = data[offset++]; val height = data[offset++]
                val end = offset + width * height
                put(action, HitMask(width, height, data.copyOfRange(offset, end)))
                offset = end
            }
        }
        check(offset == data.size)
    }

    fun setArtwork(data: IntArray) {
        var offset = 1
        fun sprite(): Sprite? {
            val width = data[offset++]
            if (width == 0) return null
            val height = data[offset++]
            val x = data[offset++]
            val y = data[offset++]
            val bitmap = Bitmap.createBitmap(data, offset, width, width, height, Bitmap.Config.ARGB_8888)
            offset += width * height
            return Sprite(bitmap, x, y)
        }
        entries = List(data[0]) {
            val action = data[offset++]
            val x = data[offset++]
            val y = data[offset++]
            val w = data[offset++]
            val h = data[offset++]
            Entry(action, RectF(x.toFloat(), y.toFloat(), (x + w).toFloat(), (y + h).toFloat()),
                requireNotNull(sprite()), requireNotNull(sprite()), sprite())
        }
        if (entries.none { it.action == keyboardSelectedAction }) keyboardSelectedAction = 0
    }

    fun setKeyboardSelection(action: Int) {
        require(entries.any { it.action == action && enabled(action) }) { "Missing keyboard action $action" }
        keyboardSelectedAction = action
        invalidate()
    }

    /** Direction and activation are interpreted by the original dialog Lua. */
    fun handleConfirmationKey(event: KeyEvent, navigate: (String, Int) -> IntArray): Boolean {
        val key = when (event.keyCode) {
            KeyEvent.KEYCODE_DPAD_LEFT -> "LEFT"
            KeyEvent.KEYCODE_DPAD_RIGHT -> "RIGHT"
            KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> "ENTER"
            KeyEvent.KEYCODE_SPACE -> "SPACE"
            else -> return false
        }
        if (!inputEnabled || event.action != KeyEvent.ACTION_DOWN) return true
        val result = navigate(key, keyboardSelectedAction)
        if (result[0] != 0) setKeyboardSelection(result[0])
        if (result[1] != 0) activate(result[1])
        return true
    }

    private val scale get() = minOf(width / 1280f, height / 720f)
    private val leftEdge get() = (width - 1280 * scale) / 2f
    private val topEdge get() = (height - 720 * scale) / 2f

    fun actionCenter(action: Int): android.graphics.PointF {
        val hit = entries.single { it.action == action }.hit
        return android.graphics.PointF(leftEdge + hit.centerX() * scale, topEdge + hit.centerY() * scale)
    }

    override fun onDraw(canvas: Canvas) {
        canvas.save()
        canvas.translate(leftEdge, topEdge)
        canvas.scale(scale, scale)
        for (entry in entries) {
            if (drawingActions?.contains(entry.action) == false) continue
            paint.alpha = if (entry.action in fadingActions) (255 * contentAlpha).toInt() else 255
            val sprite = when {
                !enabled(entry.action) -> entry.disabled ?: continue
                pressed === entry && inside -> entry.focused
                pressed == null && entry.action == keyboardSelectedAction -> entry.focused
                else -> entry.normal
            }
            val (bitmap, x, y) = sprite
            canvas.drawBitmap(bitmap, null, RectF(x.toFloat(), y.toFloat(),
                (x + bitmap.width).toFloat(), (y + bitmap.height).toFloat()), paint)
        }
        paint.alpha = 255
        canvas.restore()
    }

    private fun hit(event: MotionEvent): Entry? {
        val x = (event.x - leftEdge) / scale
        val y = (event.y - topEdge) / scale
        return entries.firstOrNull {
            if (!it.hit.contains(x, y)) false else {
                val mask = hitMasks[it.action]
                if (mask == null && useNormalAlphaHitTest) {
                    val sprite = it.normal
                    val mx = (x - sprite.x).toInt()
                    val my = (y - sprite.y).toInt()
                    (sprite.bitmap.getPixel(mx, my) ushr 24) >= 3
                } else if (mask == null) true else {
                    val mx = ((x - it.hit.left) * mask.width / it.hit.width()).toInt()
                    val my = ((y - it.hit.top) * mask.height / it.hit.height()).toInt()
                    mask.pixels[my * mask.width + mx] != 0
                }
            }
        }
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val entry = hit(event)
        if (!inputEnabled) return entry != null
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                if (entry == null) return false
                pressed = entry.takeIf { enabled(it.action) }
                inside = pressed != null
            }
            MotionEvent.ACTION_MOVE -> inside = entry != null && entry === pressed
            MotionEvent.ACTION_UP -> {
                val selected = pressed
                pressed = null
                inside = false
                if (selected != null && selected === entry && enabled(selected.action)) {
                    performClick()
                    activate(selected.action)
                }
            }
            MotionEvent.ACTION_CANCEL, MotionEvent.ACTION_POINTER_DOWN -> {
                pressed = null
                inside = false
            }
        }
        invalidate()
        return true
    }

    override fun performClick(): Boolean {
        super.performClick()
        return true
    }
}
