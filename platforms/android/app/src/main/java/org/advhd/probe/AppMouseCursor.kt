package org.advhd.probe

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.app.Activity
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PointF
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.PointerIcon
import android.view.View
import android.view.Window
import android.view.animation.LinearInterpolator
import android.widget.FrameLayout

/** App-owned mouse position: drawing, hit tests and drag events share one coordinate. */
internal class AppMouseCursor(private val activity: Activity, private val autoMove: () -> Boolean,
    private val movement: () -> Unit) {
    private val surfaces = mutableMapOf<Window, CursorSurface>()
    private val returnPoints = mutableMapOf<Window, PointF>()
    private var physicalKnown = false
    private var physicalX = 0f
    private var physicalY = 0f
    var x = 0f
        private set
    var y = 0f
        private set
    var active = false
        private set
    var visible = false
        private set
    private var animation: ValueAnimator? = null
    private var blockedPress = false
    private var primaryPress = false

    fun attach(window: Window) {
        if (surfaces.containsKey(window)) return
        val root = window.decorView as FrameLayout
        val layer = CursorSurface(window)
        surfaces[window] = layer
        root.overlay.add(layer)
        fun layoutCursor() { layer.layout(0, 0, root.width, root.height) }
        root.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> layoutCursor() }
        layoutCursor()
        root.pointerIcon = PointerIcon.getSystemIcon(activity, PointerIcon.TYPE_NULL)
        root.viewTreeObserver.addOnWindowFocusChangeListener { invalidate() }
        root.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(view: View) = Unit
            override fun onViewDetachedFromWindow(view: View) {
                surfaces.remove(window)
                root.overlay.remove(layer)
                returnPoints.remove(window)?.let { warp(it.x, it.y, 100) }
            }
        })
        val original = window.callback
        window.callback = object : Window.Callback by original {
            override fun dispatchTouchEvent(event: MotionEvent): Boolean = dispatch(event, true) { original.dispatchTouchEvent(it) }
            override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean = dispatch(event) { original.dispatchGenericMotionEvent(it) }
            override fun dispatchKeyEvent(event: KeyEvent): Boolean {
                val result = original.dispatchKeyEvent(event)
                if (event.action == KeyEvent.ACTION_UP &&
                    (event.keyCode == KeyEvent.KEYCODE_DPAD_LEFT || event.keyCode == KeyEvent.KEYCODE_DPAD_RIGHT) &&
                    returnPoints.containsKey(window) && active && autoMove()) {
                    window.currentFocus?.let { moveTo(it, 100) }
                }
                return result
            }
        }
    }

    fun focusDefault(window: Window, target: View) {
        target.post {
            if (!active || !autoMove() || !target.isAttachedToWindow) return@post
            returnPoints.putIfAbsent(window, PointF(x, y))
            target.requestFocusFromTouch()
            moveTo(target, 250)
        }
    }

    fun show() { visible = true; invalidate() }
    fun focusMenu(window: Window, target: OriginalMenu, action: Int) {
        target.post {
            if (!active || !autoMove() || !target.isAttachedToWindow) return@post
            returnPoints.putIfAbsent(window, PointF(x, y))
            val origin = IntArray(2)
            target.getLocationOnScreen(origin)
            val center = target.actionCenter(action)
            warp(origin[0] + center.x, origin[1] + center.y, 250)
        }
    }
    fun hide() { visible = false; invalidate() }
    fun close() { cancelMove(); surfaces.clear(); returnPoints.clear() }

    private fun moveTo(target: View, duration: Long) {
        val origin = IntArray(2)
        target.getLocationOnScreen(origin)
        warp(origin[0] + target.width / 2f, origin[1] + target.height / 2f, duration)
    }

    private fun warp(targetX: Float, targetY: Float, duration: Long) {
        cancelMove()
        val startX = x
        val startY = y
        visible = true
        val move = ValueAnimator.ofFloat(0f, 1f).apply {
            this.duration = duration
            interpolator = LinearInterpolator()
            addUpdateListener {
                val fraction = it.animatedValue as Float
                x = startX + (targetX - startX) * fraction
                y = startY + (targetY - startY) * fraction
                invalidate()
            }
            addListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(ended: Animator) {
                    if (animation === ended) animation = null
                }
            })
        }
        animation = move
        move.start()
        movement()
        android.util.Log.d("AdvHDMouse", "warp target=$targetX,$targetY duration=$duration")
    }

    private fun cancelMove() { val old = animation; animation = null; old?.cancel() }
    private fun invalidate() { surfaces.values.forEach { it.invalidate() } }

    private fun dispatch(event: MotionEvent, touch: Boolean = false, forward: (MotionEvent) -> Boolean): Boolean {
        if (!event.isFromSource(android.view.InputDevice.SOURCE_MOUSE)) {
            if (event.actionMasked == MotionEvent.ACTION_DOWN && event.isFromSource(android.view.InputDevice.SOURCE_TOUCHSCREEN)) {
                active = false
                physicalKnown = false
                blockedPress = false
                primaryPress = false
                hide()
                cancelMove()
            }
            return forward(event)
        }
        val rawX = event.rawX
        val rawY = event.rawY
        if (!physicalKnown) { x = rawX; y = rawY; physicalKnown = true }
        val dx = if (active) rawX - physicalX else 0f
        val dy = if (active) rawY - physicalY else 0f
        physicalX = rawX
        physicalY = rawY
        active = true
        if (dx != 0f || dy != 0f) {
            cancelMove()
            x += dx
            y += dy
        }
        val home = activity.window.decorView
        val origin = IntArray(2)
        home.getLocationOnScreen(origin)
        x = x.coerceIn(origin[0].toFloat(), (origin[0] + home.width - 1).toFloat())
        y = y.coerceIn(origin[1].toFloat(), (origin[1] + home.height - 1).toFloat())
        movement()
        if (event.actionMasked == MotionEvent.ACTION_DOWN && animation != null) blockedPress = true
        if (blockedPress && (event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL)) {
            blockedPress = false
            return true
        }
        if (blockedPress) return true
        val translated = MotionEvent.obtain(event)
        translated.offsetLocation(x - rawX, y - rawY)
        if (touch && event.actionMasked == MotionEvent.ACTION_DOWN) primaryPress = event.isButtonPressed(MotionEvent.BUTTON_PRIMARY)
        // Android's mouse-specific View routing retains the physical cursor coordinate.
        // Primary presses and drags use the ordinary coordinate hit-test path instead.
        if (touch && primaryPress) {
            translated.source = android.view.InputDevice.SOURCE_TOUCHSCREEN
        }
        if (touch && (event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL)) primaryPress = false
        try { return forward(translated) } finally { translated.recycle() }
    }

    private inner class CursorSurface(private val owner: Window) : View(activity) {
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val arrow = Path().apply {
            moveTo(0f, 0f); lineTo(0f, 22f); lineTo(5f, 17f); lineTo(10f, 26f)
            lineTo(14f, 24f); lineTo(9f, 15f); lineTo(17f, 15f); close()
        }
        init { importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO; setWillNotDraw(false) }
        override fun onResolvePointerIcon(event: MotionEvent, pointerIndex: Int): PointerIcon =
            PointerIcon.getSystemIcon(context, PointerIcon.TYPE_NULL)
        override fun onHoverEvent(event: MotionEvent): Boolean = true
        override fun onDraw(canvas: Canvas) {
            if (!active || !visible || !owner.decorView.hasWindowFocus()) return
            val origin = IntArray(2)
            getLocationOnScreen(origin)
            canvas.save()
            canvas.translate(this@AppMouseCursor.x - origin[0], this@AppMouseCursor.y - origin[1])
            canvas.scale(resources.displayMetrics.density, resources.displayMetrics.density)
            paint.color = Color.WHITE
            paint.style = Paint.Style.STROKE
            paint.strokeWidth = 2f
            canvas.drawPath(arrow, paint)
            paint.color = Color.BLACK
            paint.style = Paint.Style.FILL
            canvas.drawPath(arrow, paint)
            canvas.restore()
        }
    }
}
