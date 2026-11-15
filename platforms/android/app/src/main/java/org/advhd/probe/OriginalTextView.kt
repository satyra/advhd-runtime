package org.advhd.probe

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.widget.TextView
import kotlin.math.roundToInt

/** Original glyph edge: max coverage over the logical-pixel neighbourhood, then body. */
internal class OriginalTextView(context: Context) : TextView(context) {
    var logicalScale = 1f
    var edgePixels = 0
    var edgeColor = -1
    private var body: Bitmap? = null
    private var edge: Bitmap? = null
    private var pixels = IntArray(0)
    private var coverage = IntArray(0)
    private val imagePaint = Paint(Paint.FILTER_BITMAP_FLAG)

    override fun onDraw(canvas: Canvas) {
        if (edgePixels == 0 || width == 0 || height == 0) {
            super.onDraw(canvas)
            return
        }
        val logicalWidth = (width / logicalScale).roundToInt()
        val logicalHeight = (height / logicalScale).roundToInt()
        if (body?.width != logicalWidth || body?.height != logicalHeight) {
            body?.recycle(); edge?.recycle()
            body = Bitmap.createBitmap(logicalWidth, logicalHeight, Bitmap.Config.ARGB_8888)
            edge = Bitmap.createBitmap(logicalWidth, logicalHeight, Bitmap.Config.ARGB_8888)
            pixels = IntArray(logicalWidth * logicalHeight)
            coverage = IntArray(pixels.size)
        }
        val bodyImage = requireNotNull(body)
        val edgeImage = requireNotNull(edge)
        bodyImage.eraseColor(0)
        val logicalCanvas = Canvas(bodyImage)
        logicalCanvas.scale(1f / logicalScale, 1f / logicalScale)
        super.onDraw(logicalCanvas)
        bodyImage.getPixels(pixels, 0, logicalWidth, 0, 0, logicalWidth, logicalHeight)
        dilateCoverage(pixels, coverage, logicalWidth, logicalHeight, edgePixels, edgeColor)
        edgeImage.setPixels(coverage, 0, logicalWidth, 0, 0, logicalWidth, logicalHeight)
        val destination = RectF(0f, 0f, width.toFloat(), height.toFloat())
        canvas.drawBitmap(edgeImage, null, destination, imagePaint)
        canvas.drawBitmap(bodyImage, null, destination, imagePaint)
    }

    companion object {
        @JvmStatic
        fun dilateCoverage(source: IntArray, destination: IntArray, width: Int, height: Int, radius: Int, color: Int) {
            require(source.size == width * height && destination.size == source.size)
            require(radius == 1) { "Only the verified one-pixel original glyph edge is supported" }
            for (y in 0 until height) for (x in 0 until width) {
                var alpha = 0
                for (dy in maxOf(0, y - 1)..minOf(height - 1, y + 1)) {
                    for (dx in maxOf(0, x - 1)..minOf(width - 1, x + 1)) {
                        alpha = maxOf(alpha, source[dy * width + dx] ushr 24)
                    }
                }
                destination[y * width + x] = (alpha shl 24) or (color and 0xffffff)
            }
        }
    }
}
