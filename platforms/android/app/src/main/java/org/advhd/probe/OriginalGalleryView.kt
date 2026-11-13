package org.advhd.probe

import android.content.Context
import android.graphics.Bitmap
import android.view.MotionEvent
import android.widget.FrameLayout
import android.widget.ImageView

/** The runtime supplies original artwork, hit rectangles and enabled actions. */
internal class OriginalGalleryView(
    context: Context,
    activate: (Int) -> Unit,
    private val pointer: (Int, Float, Float) -> Unit,
) : FrameLayout(context) {
    private var enabled = emptySet<Int>()
    private var browser = false
    private val picture = ImageView(context).apply { scaleType = ImageView.ScaleType.FIT_CENTER }
    private val controls = OriginalMenu(context, { it in enabled }, activate)
    init {
        setBackgroundColor(android.graphics.Color.BLACK)
        addView(picture, LayoutParams(-1, -1))
        addView(controls, LayoutParams(-1, -1))
    }

    fun enter(durationMs: Long) {
        alpha = 0f
        controls.inputEnabled = false
        postOnAnimation {
            animate().alpha(1f).setDuration(durationMs)
                .setInterpolator(android.view.animation.LinearInterpolator())
                .withEndAction { controls.inputEnabled = true }.start()
        }
    }

    fun refresh(frame: IntArray, buttons: IntArray, info: String) {
        val fields = info.split('\n')
        contentDescription = fields[0]
        browser = fields[1] == "browser"
        enabled = fields[2].split(',').filter { it.isNotEmpty() }.map { it.toInt() }.toSet()
        picture.setImageBitmap(Bitmap.createBitmap(frame, 2, frame[0], frame[0], frame[1], Bitmap.Config.ARGB_8888))
        controls.setArtwork(buttons)
        controls.invalidate()
        android.util.Log.d("AdvHDGallery", "Presented ${fields[0]} enabled=${fields[2]}")
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_BUTTON_RELEASE &&
            event.actionButton == MotionEvent.BUTTON_SECONDARY) {
            pointer(1, 0f, 0f)
            return true
        }
        if (browser && event.actionMasked == MotionEvent.ACTION_SCROLL) {
            pointer(2, event.getAxisValue(MotionEvent.AXIS_VSCROLL), 0f)
            return true
        }
        return super.dispatchGenericMotionEvent(event)
    }
}
