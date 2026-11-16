package org.advhd.probe

import android.content.res.Resources
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.BitmapShader
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.drawable.BitmapDrawable

/** Keeps the complete CPU image for saves; uses tiles for partial changes and one bitmap for full changes. */
class SceneFrameDrawable(resources: Resources, pixels: IntArray) : BitmapDrawable(
    resources, Bitmap.createBitmap(pixels[0], pixels[1], Bitmap.Config.ARGB_8888)
) {
    // Test-only opt-in; ordinary rendering does not read a clock or count tiles.
    var diagnosticsEnabled = false
    private val diagnostics = LongArray(9)

    fun resetDiagnostics() { diagnostics.fill(0) }
    fun diagnosticsSnapshot(): LongArray = diagnostics.copyOf()

    private class Tile(val x: Int, val y: Int, val width: Int, val height: Int,
                       val left: Int, val top: Int, val image: Bitmap) {
        val destination = RectF(left.toFloat(), top.toFloat(),
            (left + image.width).toFloat(), (top + image.height).toFloat())
        val shader = BitmapShader(image, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP).apply {
            setLocalMatrix(Matrix().apply { setTranslate(left.toFloat(), top.toFloat()) })
        }
    }

    private val previous = IntArray(bitmap.width * bitmap.height + 2)
    private val tilePaint = Paint()
    private val tiles = buildList {
        for (y in 0 until bitmap.height step 256) for (x in 0 until bitmap.width step 256) {
            val width = minOf(256, bitmap.width - x)
            val height = minOf(256, bitmap.height - y)
            val left = maxOf(0, x - 1)
            val top = maxOf(0, y - 1)
            val right = minOf(bitmap.width, x + width + 1)
            val bottom = minOf(bitmap.height, y + height + 1)
            add(Tile(x, y, width, height, left, top,
                Bitmap.createBitmap(right - left, bottom - top, Bitmap.Config.ARGB_8888)))
        }
    }

    private val changedTiles = BooleanArray(tiles.size)
    private var fullFrame = true
    private var tilesStale = true

    init { update(pixels, true) }

    fun update(pixels: IntArray) = update(pixels, false)

    private fun update(pixels: IntArray, initial: Boolean) {
        val measured = diagnosticsEnabled
        val started = if (measured) System.nanoTime() else 0L
        require(pixels[0] == bitmap.width && pixels[1] == bitmap.height)
        // Repeated VM frames still count as updates, but need no tile scan,
        // CPU image copy, or redraw when every source pixel is unchanged.
        if (!initial && pixels.contentEquals(previous)) {
            if (measured) {
                diagnostics[0]++
                diagnostics[1] += System.nanoTime() - started
                diagnostics[8]++
            }
            return
        }
        var left = bitmap.width
        var top = bitmap.height
        var right = 0
        var bottom = 0
        var changedCount = 0
        for ((index, tile) in tiles.withIndex()) {
            var changed = initial
            for (row in tile.top until tile.top + tile.image.height) {
                if (changed) break
                val start = row * bitmap.width + tile.left
                for (offset in start until start + tile.image.width) {
                    if (previous[offset + 2] != pixels[offset + 2]) { changed = true; break }
                }
            }
            changedTiles[index] = changed
            if (changed) {
                changedCount++
                left = minOf(left, tile.x)
                top = minOf(top, tile.y)
                right = maxOf(right, tile.x + tile.width)
                bottom = maxOf(bottom, tile.y + tile.height)
            }
        }
        // A fully changed frame is already being written to the CPU bitmap;
        // drawing it directly avoids duplicating all tile writes and uploads.
        fullFrame = changedCount == tiles.size
        if (fullFrame) {
            tilesStale = true
        } else {
            for ((index, tile) in tiles.withIndex()) {
                if (!tilesStale && !changedTiles[index]) continue
                tile.image.setPixels(pixels, 2 + tile.top * bitmap.width + tile.left,
                    bitmap.width, 0, 0, tile.image.width, tile.image.height)
                if (measured) {
                    diagnostics[4]++
                    diagnostics[5] += tile.image.width.toLong() * tile.image.height * 4
                }
            }
            tilesStale = false
        }
        // The full CPU image remains immediately available to saves/captures, but
        // unchanged pixels need no repeated ARGB conversion or bitmap write.
        if (right > left) bitmap.setPixels(pixels, 2 + top * bitmap.width + left,
            bitmap.width, left, top, right - left, bottom - top)
        System.arraycopy(pixels, 0, previous, 0, previous.size)
        invalidateSelf()
        if (measured) {
            diagnostics[0]++
            diagnostics[1] += System.nanoTime() - started
            if (right > left) diagnostics[6] += (right - left).toLong() * (bottom - top) * 4
            diagnostics[7] += previous.size.toLong() * 4
        }
    }

    override fun draw(canvas: Canvas) {
        val measured = diagnosticsEnabled
        val started = if (measured) System.nanoTime() else 0L
        // Software rasterization quantizes translated bitmap sampling differently.
        // It has no GPU-upload cost to avoid; preserve the original full-image path.
        // At extreme minification a tile can also collapse below one output pixel.
        if (fullFrame || !canvas.isHardwareAccelerated || bounds.width() < (bitmap.width + 255) / 256 ||
            bounds.height() < (bitmap.height + 255) / 256) {
            super.draw(canvas)
            if (measured) recordDraw(started)
            return
        }
        val checkpoint = canvas.save()
        canvas.translate(bounds.left.toFloat(), bounds.top.toFloat())
        canvas.scale(bounds.width().toFloat() / bitmap.width, bounds.height().toFloat() / bitmap.height)
        tilePaint.set(paint)
        for (tile in tiles) {
            val clip = canvas.save()
            canvas.clipRect(tile.x, tile.y, tile.x + tile.width, tile.y + tile.height)
            tilePaint.shader = tile.shader
            canvas.drawRect(tile.destination, tilePaint)
            canvas.restoreToCount(clip)
        }
        canvas.restoreToCount(checkpoint)
        if (measured) recordDraw(started)
    }

    private fun recordDraw(started: Long) {
        diagnostics[2]++
        diagnostics[3] += System.nanoTime() - started
    }
}
