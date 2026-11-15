package org.advhd.probe

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.view.View

/** Interpreted original UI leaf textures; preserve their alpha until final composition. */
internal class OriginalArtworkView(context: Context, data: IntArray) : View(context) {
    private data class Part(val image: Bitmap, val bounds: RectF)
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG)
    private val parts: List<Part>
    init {
        var offset = 1
        parts = List(data[0]) {
            val width = data[offset++]; val height = data[offset++]
            val x = data[offset++]; val y = data[offset++]
            val bitmap = Bitmap.createBitmap(data, offset, width, width, height, Bitmap.Config.ARGB_8888)
            offset += width * height
            Part(bitmap, RectF(x.toFloat(), y.toFloat(), (x + width).toFloat(), (y + height).toFloat()))
        }
        check(offset == data.size)
    }
    override fun onDraw(canvas: Canvas) {
        val scale = minOf(width / 1280f, height / 720f)
        canvas.save()
        canvas.translate((width - 1280 * scale) / 2, (height - 720 * scale) / 2)
        canvas.scale(scale, scale)
        for (part in parts) canvas.drawBitmap(part.image, null, part.bounds, paint)
        canvas.restore()
    }
}
