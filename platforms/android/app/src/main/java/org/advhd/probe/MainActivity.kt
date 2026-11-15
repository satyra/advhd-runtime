package org.advhd.probe

import android.view.KeyEvent

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.app.Activity
import android.app.AlertDialog
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.TypedValue
import android.util.Base64
import android.graphics.Color
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.BitmapDrawable
import android.widget.ImageView
import android.widget.FrameLayout
import android.view.Gravity
import android.view.Choreographer
import android.view.animation.LinearInterpolator
import android.widget.Button
import android.widget.ArrayAdapter
import android.widget.LinearLayout
import android.widget.TextView
import java.io.File
import java.io.FileInputStream
import java.io.ByteArrayOutputStream
import java.util.Date
import kotlin.math.roundToInt

/** Development still-frame/text adapter, not the production scene renderer.
 * Rust owns decoding, VM state, history and the input wait. Android lays out
 * Unicode text and sends a single request-scoped user click back through JNI.
 */
private fun acceptPhasePublication(
    activeId: Long?, activeEpoch: Long?, consumedId: Long?, consumedEpoch: Long?,
    incomingId: Long, incomingEpoch: Long?
): Boolean {
    if (activeId == null && consumedId == incomingId &&
        (consumedEpoch == null || consumedEpoch == incomingEpoch)) return false
    check(activeId == incomingId) { "相位存档边界与当前等待不匹配" }
    check(activeEpoch == null || activeEpoch == incomingEpoch) { "相位存档能力与当前等待不匹配" }
    return true
}

class MainActivity : Activity() {
    companion object { init { System.loadLibrary("advhd_android_probe") } }
    private val snapshotEvents = ArrayList<String>()
    private external fun nativeStart(root: String, script: String, restoreTo: Int, restoreMarker: Int, choices: String, foreground: Boolean, journal: String, checkpointRoot: String, entry: String, expectedResources: String, cacheRecord: String): Long
    private external fun nativeParallelSkip(sessionId: Long, active: Boolean)
    private external fun nativeChoose(pc: Int, id: Int)
    private external fun nativeForeground(foreground: Boolean)
    private external fun nativePoll(): String
    private external fun nativeTakeFrame(reuse: IntArray?): IntArray
    private external fun nativeSavePhase(id: Long, slot: Int, epoch: Long)
    private external fun nativePruneSnapshots(cacheRoot: String, liveRecords: String)
    private external fun nativeCacheSnapshot(id: Long, script: String, pc: Int, marker: Int, choices: String, journal: String, entry: String, resources: String, cacheRecord: String)
    private external fun nativeAdvance(id: Long)
    private external fun nativeAdvanceAnimation(id: Long)
    private external fun nativeStop()
    private external fun nativeMovieResult(pixels: IntArray?, error: String?)
    private external fun nativeSystemSound(root: String, cue: String): String
    private external fun nativeTitleEntrance(root: String, effect: Int): String
    private external fun nativeSettingsButtons(root: String, page: Int, effect: Int, skipAll: Boolean, readColor: Boolean, releaseOptions: Int, clickVoice: Boolean, drawSkipIcon: Boolean, secondaryButton: Int, aspect: Int, cursor: Int, character: Int, dataPage: Int, gestureDisabled: Boolean, fullscreen: Boolean, editMask: Int, playInBackground: Boolean, enablePan: Boolean, confirmMask: Int, mouseAutoMove: Boolean): IntArray
    private external fun nativeGestureArtwork(root: String): IntArray
    private external fun nativeGestureAssign(root: String, current: IntArray, before: Int, target: Int, action: Int): IntArray
    private external fun nativeShortcutArtwork(root: String): IntArray
    private external fun nativeDataPageArtwork(root: String, tab: Int): IntArray
    private external fun nativeDeleteAction(root: String, tab: Int, page: Int, action: Int, editing: Boolean, marked: IntArray): IntArray
    private external fun nativeDataPageAction(root: String, tab: Int, page: Int, action: Int, exists: Boolean): IntArray
    private external fun nativeSkipIndicator(root: String, skipAll: Boolean, releaseAtChoice: Boolean): IntArray
    private external fun nativeSettingsPageOne(root: String, hasResume: Boolean): IntArray
    private external fun nativeVolumeScreen(root: String, character: Int): IntArray
    private external fun nativeVolumeAction(root: String, action: Int, percent: Int, character: Int): Int
    private external fun nativeVoiceCharacter(slot: String): Int
    private external fun nativeAudioSample(root: String, action: Int, character: Int): String
    private external fun nativeEffectSpeed(mode: Int)
    private external fun nativeClickVoice(enabled: Boolean)
    private external fun nativeEffectDuration(duration: Long): Long
    private external fun nativeSettingsDefaults(root: String): String
    private external fun nativeSettingsAction(root: String, action: Int, checked: Boolean): Int
    private external fun nativeOpacityScreen(root: String): IntArray
    private external fun nativeOpacityCallback(root: String, percent: Int): IntArray
    private external fun nativeTextSpeed(root: String, action: Int, percent: Int): Int
    private external fun nativeAutoWait(percent: Int, units: Int): Long
    private external fun nativeGlyphDelay(percent: Int): Int
    private external fun nativeSystemArtwork(root: String, title: Boolean): IntArray
    private external fun nativeMenu(root: String, title: Boolean): IntArray
    private external fun nativeGalleryOpen(root: String, flags: String): String
    private external fun nativeGalleryResumeScene(root: String, flags: String): String
    private external fun nativeGalleryAction(action: Int): String
    private external fun nativeGalleryPointer(kind: Int, x: Float, y: Float): String
    private external fun nativeGalleryFrame(): IntArray
    private external fun nativeGalleryButtons(): IntArray
    private external fun nativeGalleryInfo(): String
    private external fun nativeGalleryLayers(): IntArray
    private external fun nativeGalleryFadeSample(duration: Int, elapsed: Int): IntArray
    private external fun nativeGalleryHitMasks(): IntArray
    private external fun nativeGalleryLegacyFlags(flags: String, completed: Boolean): String
    private external fun nativeStoryReturnKind(entry: String): Int
    private external fun nativeGalleryClose()
    private external fun nativeConfirmOpen(root: String, kind: Int, mask: Int, skip: Boolean, replay: Boolean, effect: Int): String
    private external fun nativeConfirmLayers(): IntArray
    private external fun nativeConfirmButtons(): IntArray
    private external fun nativeConfirmKey(key: String, selectedAction: Int): IntArray
    private external fun nativeConfirmAction(action: Int): String
    private external fun nativeConfirmClose()
    private external fun nativeTextStyle(root: String): IntArray
    private var originalTextStyle: IntArray? = null
    private var confirmationDialog: android.app.Dialog? = null

    private val handler = Handler(Looper.getMainLooper())
    private lateinit var status: TextView
    private lateinit var subtitle: OriginalTextView
    private lateinit var speaker: TextView
    private lateinit var background: ImageView
    private var movie: MoviePlayback? = null
    private var titleBackground: Bitmap? = null
    private var titleEntrance: ValueAnimator? = null
    private lateinit var transitionOverlay: ImageView
    private lateinit var messageBackground: ImageView
    private lateinit var sceneView: FrameLayout
    private lateinit var virtualMouse: AppMouseCursor
    private val hidePointer = Runnable {
        virtualMouse.hide()
        android.util.Log.d("AdvHDMenu", "Original cursor hidden")
    }
    private lateinit var skipIndicator: ImageView
    private val skipBitmaps = mutableMapOf<Pair<Boolean, Boolean>, Bitmap>()
    private lateinit var titleMenu: OriginalMenu
    private lateinit var messageMenu: OriginalMenu
    private var messageMenuReady = false
    private var lastVoiceEvent: String? = null
    private var originalMessageBackground = false
    private var messageScale = 1f
    private var capturedFrame: Bitmap? = null
    private var crossfade: ValueAnimator? = null
    private lateinit var saveButton: Button
    private lateinit var loadButton: Button
    private lateinit var hostMenuButton: Button
    private var waitId: Long? = null
    private var animationWait = false
    private var animationWaitLegacy = false
    private var sessionRequiresJournal = false
    private val checkpointRequiresJournal: Boolean get() = callbackRequiresJournal || animationWait || sessionRequiresJournal
    private var currentPc: Int? = null
    private var currentScript = "CO_01"
    private var restoreScript = "CO_01"
    private var storyEntry = "S1:opening"
    private var storyResources = ""
    private var choiceHistory = ""
    private var choiceDialog: AlertDialog? = null
    private var windowEffectAlphas = floatArrayOf(1f, 1f, 1f, 1f, 1f)
    private var windowEffectActive = false
    private var windowEffectOpen = false
    private var dialogueHidden = false
    private var dataActionsDisabled = false
    private var parallelTextDisplayed = false
    private var parallelCheckpointPublished = false
    private var parallelPhaseAvailable = false
    private var phaseCheckpointEpoch: Long? = null
    private var consumedPhaseWaitId: Long? = null
    private var consumedPhaseEpoch: Long? = null
    private data class PhaseSave(val slot: Int, val id: Long, val pc: Int, val script: String, val preview: String, val epoch: Long)
    private var pendingPhaseSave: PhaseSave? = null
    private var phaseAdvanceQueued = false
    private var refreshSettingsData: (() -> Unit)? = null
    private val parallelCheckpointBlocked: Boolean
        get() = parallelTextDisplayed && !(parallelCheckpointPublished && checkpointRequiresJournal && checkpointJournal.isNotEmpty() && checkpointImage != null)
    private var callbackCheckpointBlocked = false
    private var callbackRequiresJournal = false
    private var checkpointMarkerIdentity = ""
    private var checkpointJournal = ""
    private var checkpointImage: Bitmap? = null
    private var restoringJournal = false
    private var ownsNativeSession = false
    private var nativeSessionId = 0L
    // Only synchronous presentation borrows this array. Drawable/checkpoints
    // own their pixels; captures and title handoffs request independent arrays.
    private var frameScratch: IntArray? = null

    private fun stopOwnedSession() {
        frameScratch = null
        poll.resetBatch()
        if (restorePc != null) currentPc = null
        discardRestore()
        finishRestoreProfile("discarded")
        if (ownsNativeSession) {
            ownsNativeSession = false
            nativeSessionId = 0L
            nativeStop()
        }
    }

    private fun invalidateJournalBoundary() {
        parallelPhaseAvailable = false
        phaseCheckpointEpoch = null
        parallelCheckpointPublished = false
        checkpointMarkerIdentity = ""
        checkpointJournal = ""
        checkpointImage = null
        callbackCheckpointBlocked = checkpointRequiresJournal
    }

    private fun postPhaseAdvance(id: Long, epoch: Long) {
        if (!phaseAdvanceQueued) return
        phaseAdvanceQueued = false
        val sessionId = nativeSessionId
        handler.post {
            if (running && ownsNativeSession && nativeSessionId == sessionId &&
                waitId == id && phaseCheckpointEpoch == epoch) {
                subtitle.performClick()
            }
        }
    }

    private var gesturesDisabled = false
    private var restorePc: Int? = null
    private class RestoreProfile(val slot: Int, val startedNs: Long) {
        val events = linkedMapOf<String, Int>()
        var framesApplied = 0
        var targetTextReceived = false
    }
    private var restoreProfile: RestoreProfile? = null

    private fun profileRestoreStage(stage: String, detail: String = "") {
        val profile = restoreProfile ?: return
        val elapsedUs = (System.nanoTime() - profile.startedNs) / 1_000L
        android.util.Log.d("AdvHDRestore", "RESTORE_PROFILE_ANDROID slot=${profile.slot} stage=$stage elapsed_us=$elapsedUs $detail")
    }

    private fun finishRestoreProfile(stage: String) {
        val profile = restoreProfile ?: return
        profileRestoreStage(stage, "frames_applied=${profile.framesApplied} events=${profile.events.entries.joinToString(",") { "${it.key}:${it.value}" }}")
        restoreProfile = null
    }
    private var restoreMarker = 0
    private val pendingRestoreGalleryFlags = mutableSetOf<String>()
    private val pendingRestoreSeenPages = mutableSetOf<String>()
    private val dialogueHistory = mutableListOf<String>()
    private var currentSpeaker = ""
    private val restoredSounds = mutableMapOf<String, String>()
    private val loopOrdinals = mutableMapOf<String, Int>()
    private val replayedGainBases = mutableMapOf<String, Int>()
    private var restoredAudio: AudioSceneCheckpoint? = null
    private val saves by lazy { getSharedPreferences("opening_checkpoint_v1", MODE_PRIVATE) }
    private fun annaCompletionKey() = "anna_completed:${sampleIdentity(0, "ANNA_1_11")}"

    private fun sampleIdentity(pc: Int, script: String = "CO_01", missingRouteArchive: Boolean = false): String =
        (listOf("AdvHD.cmv", "Chip1.arc", "Chip2.arc", "Chip3.arc", "Chip4.arc",
            "Chip7.arc", "Rio.arc", "Bgm.arc", "Se.arc") +
            (if (pc >= 9435) listOf("Voice.arc") else emptyList()) +
            (if (pc >= 19090 || script != "CO_01") listOf("Chip5.arc") else emptyList()) +
            (if (script != "CO_01") listOf("Voice.arc", "Chip6.arc", "Chip9.arc", "OP.cmv") else emptyList()) +
            (if (script == "ANNA_1_11") listOf("ED_01.cmv") else emptyList())).joinToString(":") {
            if (missingRouteArchive && it == "Chip6.arc") return@joinToString "0@0"
            val file = File(gameRoot, it)
            "${file.length()}@${file.lastModified()}"
        }

    private enum class Playback { Manual, Automatic, ReadOnly, SkipAll }
    private var playback = Playback.Manual
        set(value) {
            if (field == value) return
            field = value
            // ReadOnly uses the UI's displayed page. E6 may decide before that page is received.
            if (nativeSessionId != 0L) nativeParallelSkip(nativeSessionId, value == Playback.SkipAll)
        }
    private var settingsOpen = false
    private var gestureStartX = 0f
    private var gestureStartY = 0f
    private var gestureStartedAt = 0L
    private fun gestureAssignments(): IntArray =
        intArrayOf(6, 0, 5, 2).mapIndexed { index, value -> settings.getInt("gesture_${index + 1}", value) }.toIntArray()
    private var textReveal: ValueAnimator? = null
    private var revealingText: CharSequence = ""
    private var displayedWasSeen = false
    private var seenIdentity = ""
    private var seenPages = mutableSetOf<String>()
    private val settings by lazy { getSharedPreferences("player_settings", MODE_PRIVATE) }
    private val automaticAdvance = object : Runnable {
        override fun run() {
            if (gesturesDisabled || !mayAdvanceAutomatically()) return
            if (playback == Playback.Automatic && audioSlots.values.any { it.spoken }) {
                handler.postDelayed(this, 250)
            } else {
                android.util.Log.d("AdvHDInput", "automatic advance request id=$waitId pc=$currentPc playback=$playback")
                subtitle.performClick()
            }
        }
    }

    private fun mayAdvanceAutomatically(): Boolean =
        playback != Playback.Manual && foreground && !settingsOpen && confirmationDialog == null &&
            (hasWindowFocus() || !activityResumed && playInBackground()) && textReveal == null &&
            waitId != null && !animationWait && subtitle.visibility == android.view.View.VISIBLE &&
            (playback != Playback.ReadOnly || displayedWasSeen)

    private fun scheduleAutomaticAdvance() {
        if (restoringJournal) return
        refreshSkipIndicator()
        handler.removeCallbacks(automaticAdvance)
        if (mayAdvanceAutomatically()) {
            val delay = when {
                playback != Playback.Automatic -> 250L
                !originalMessageBackground -> settings.getInt("auto_seconds", 3) * 1000L
                else -> nativeAutoWait(settings.getInt("auto_speed", 80), subtitle.text.length)
            }
            handler.postDelayed(automaticAdvance, delay)
        }
    }

    private fun refreshSkipIndicator() {
        if (!::skipIndicator.isInitialized) return
        val skipping = playback == Playback.SkipAll || playback == Playback.ReadOnly
        if (!skipping || !settings.getBoolean("draw_skip_icon", true) ||
            !running || dialogueHidden || !originalMessageBackground) {
            skipIndicator.visibility = android.view.View.GONE
            return
        }
        val state = (playback == Playback.SkipAll) to settings.getBoolean("release_skip_at_choice", false)
        val bitmap = skipBitmaps.getOrPut(state) {
            val data = nativeSkipIndicator(gameRoot.absolutePath, state.first, state.second)
            val overlay = Bitmap.createBitmap(1280, 720, Bitmap.Config.ARGB_8888)
            val canvas = android.graphics.Canvas(overlay)
            var offset = 0
            while (offset < data.size) {
                val x = data[offset++]
                val y = data[offset++]
                val width = data[offset++]
                val height = data[offset++]
                val sprite = Bitmap.createBitmap(data, offset, width, width, height, Bitmap.Config.ARGB_8888)
                canvas.drawBitmap(sprite, x.toFloat(), y.toFloat(), null)
                offset += width * height
            }
            overlay
        }
        skipIndicator.setImageBitmap(bitmap)
        skipIndicator.visibility = android.view.View.VISIBLE
    }

    private fun finishTextReveal(): Boolean {
        val animation = textReveal ?: return false
        textReveal = null
        animation.cancel()
        subtitle.text = revealingText
        return true
    }

    private inner class NativeTextStyle(private val logicalHeight: Int, private val weight: Int) : android.text.style.MetricAffectingSpan() {
        private fun apply(paint: android.text.TextPaint) {
            paint.textSize = logicalHeight * messageScale
            paint.typeface = android.graphics.Typeface.create(paint.typeface,
                if (weight == 700) android.graphics.Typeface.BOLD else android.graphics.Typeface.NORMAL)
        }
        override fun updateDrawState(paint: android.text.TextPaint) = apply(paint)
        override fun updateMeasureState(paint: android.text.TextPaint) = apply(paint)
    }

    private fun styleDialogueText(text: String, definitions: String): CharSequence {
        val styled = android.text.SpannableString(text)
        if (definitions.isNotEmpty()) for (definition in definitions.split(';')) {
            val fields = definition.split(':').map(String::toInt)
            styled.setSpan(NativeTextStyle(fields[2], fields[3]), fields[0], fields[1], android.text.Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        }
        return styled
    }

    private fun showDialogueText(text: CharSequence, immediate: Boolean) {
        finishTextReveal()
        val delay = nativeGlyphDelay(settings.getInt("message_speed", 95))
        val count = Character.codePointCount(text, 0, text.length)
        if (immediate || delay == 0 || count <= 1 || playback == Playback.SkipAll || playback == Playback.ReadOnly) {
            subtitle.text = text
            return
        }
        revealingText = text
        subtitle.text = text.subSequence(0, Character.offsetByCodePoints(text, 0, 1))
        val animation = ValueAnimator.ofInt(1, count).apply {
            duration = (count - 1).toLong() * delay
            interpolator = LinearInterpolator()
            addUpdateListener {
                subtitle.text = text.subSequence(0, Character.offsetByCodePoints(text, 0, it.animatedValue as Int))
            }
            addListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(ended: Animator) {
                    if (textReveal !== ended) return
                    textReveal = null
                    subtitle.text = text
                    scheduleAutomaticAdvance()
                }
            })
        }
        textReveal = animation
        animation.start()
    }

    private fun persistOriginalDefaults() {
        val values = nativeSettingsDefaults(gameRoot.absolutePath).lineSequence().associate { line ->
            val fields = line.split('\t')
            fields[0] to fields[1].toInt()
        }
        val edit = settings.edit()
        for ((source, target) in listOf(
            "g_autospeed" to "auto_speed", "g_msgspeed" to "message_speed",
            "g_effectSpeed" to "effect_speed", "g_zoomMode" to "aspect_mode",
            "g_MouseRButton" to "secondary_button", "g_messageWindowType" to "message_window_type",
            "g_sysVoiceChar" to "system_voice_character")) edit.putInt(target, values.getValue(source))
        for ((source, target) in listOf(
            "g_allskip" to "skip_all", "g_selectReleaseSkip" to "release_skip_at_choice",
            "g_selectReleaseAuto" to "release_auto_at_choice", "g_drawSkipIcon" to "draw_skip_icon",
            "g_mouseAutoMove" to "mouse_auto_move", "g_skipConfirm" to "skip_confirmation",
            "g_deactiveMode" to "play_in_background", "g_ReadColorChange" to "read_color",
            "g_clickVoice" to "click_voice", "g_enablePan" to "enable_pan",
            "g_bgvVoiceMute" to "bgv_voice_mute", "g_gestureDisable" to "gesture_disabled")) {
            edit.putBoolean(target, values.getValue(source) != 0)
        }
        edit.putInt("cursor_mode", if (values.getValue("g_hideCursorOn") == 0) 2 else values.getValue("g_hideCursor"))
        edit.putInt("dialogue_alpha", values.getValue("g_messagealpha") * 255 / 100)
        edit.putInt("volume_318", values.getValue("g_bgmCutPer") * 10)
        for ((channel, action) in listOf("bgm" to 310, "se" to 312, "systemse" to 324,
            "movie" to 314, "systemVoice" to 326, "bgv" to 322, "char" to 316)) {
            edit.putInt("volume_$action", values.getValue("volume.$channel"))
        }
        for ((index, channel) in listOf("charHIN", "charANN", "charIYO", "charCRE", "charRIR",
            "charMUT", "charMIM", "charNIN", "charMUN").withIndex()) {
            edit.putInt("voice_character_${index + 1}", values.getValue("volume.$channel"))
        }
        for (index in 1..4) edit.putInt("gesture_$index", values.getValue("gesture.$index"))
        for (index in 0..8) edit.putBoolean("skip_confirm_$index", values.getValue("confirm.$index") != 0)
        check(edit.commit()) { "写入原版默认设置失败" }
        android.util.Log.d("AdvHDMenu", "Original default settings applied values=${values.size}")
    }

    private fun showSettings(startPage: Int = 1) {
        if (settingsOpen) return
        nativeEffectSpeed(settings.getInt("effect_speed", 0))
        val root = gameRoot.absolutePath
        val dialog = android.app.Dialog(this, android.R.style.Theme_Material_NoActionBar_Fullscreen)
        val content = FrameLayout(this)
        var closing = false
        fun closeSettings(cancel: Boolean) {
            if (closing) return
            closing = true
            if (cancel) playSystemCue("cancel")
            val duration = nativeEffectDuration(500)
            android.util.Log.d("AdvHDMenu", "Settings erase durationMs=$duration")
            content.animate().alpha(0f).setDuration(duration)
                .setInterpolator(LinearInterpolator()).withEndAction { dialog.dismiss() }.start()
        }
        var page = startPage
        var dataPage = 1
        var dataEditing = false
        var marked = intArrayOf()
        var character = 1
        fun showPage() {
            val body = if (page == 1) {
                ImageView(this).apply {
                    setImageBitmap(nativeBitmap(nativeSettingsPageOne(root, (1..90).any { checkpointPc(it) != null })))
                    scaleType = ImageView.ScaleType.FIT_CENTER
                    contentDescription = "原版设置 · 系统"
                }
            } else if (page == 3) {
                OriginalVolumeView(this, nativeVolumeScreen(root, character), {
                    if (it == 320) characterVolume(character) / 10 else volumeSetting(it) / 10
                }) { action, percent ->
                    try {
                        val volume = nativeVolumeAction(root, action, percent, character)
                        val edit = settings.edit()
                        if (action == 320) edit.putInt("voice_character_$character", volume)
                        else edit.putInt("volume_$action", volume)
                        if (action == 316) for (key in settings.all.keys) {
                            if (key.startsWith("voice_character_")) edit.remove(key)
                        }
                        edit.apply()
                        if (action == 318) refreshBgmCut()
                        audioVoices.filter { it.ready }.forEach(::applyVolume)
                        movie?.volume = movieVolume()
                        android.util.Log.d("AdvHDMenu", "Original P3 volume action=$action value=$volume")
                        volume / 10
                    } catch (error: IllegalStateException) {
                        android.util.Log.e("AdvHDMenu", "Volume callback failed: $action", error)
                        if (action == 320) characterVolume(character) / 10 else volumeSetting(action) / 10
                    }
                }
            } else if (page == 6) {
                ImageView(this).apply {
                    setImageBitmap(nativeBitmap(nativeShortcutArtwork(root)))
                    scaleType = ImageView.ScaleType.FIT_CENTER
                    contentDescription = "原版快捷键说明"
                }
            } else if (page == 7) {
                OriginalGestureView(this, nativeGestureArtwork(root), gestureAssignments(),
                    !settings.getBoolean("gesture_disabled", false)) { before, target, action ->
                    val current = gestureAssignments()
                    try {
                        val assignments = nativeGestureAssign(root, current, before, target, action)
                        val edit = settings.edit()
                        assignments.forEachIndexed { index, value -> edit.putInt("gesture_${index + 1}", value) }
                        edit.apply()
                        android.util.Log.d("AdvHDMenu", "Original gesture assignment=${assignments.joinToString(",")}")
                        assignments
                    } catch (error: IllegalStateException) {
                        android.util.Log.e("AdvHDMenu", "Original gesture assignment failed", error)
                        current
                    }
                }
            } else if (page == 4 || page == 5) {
                ImageView(this).apply {
                    setImageBitmap(nativeBitmap(nativeDataPageArtwork(root, page)))
                    scaleType = ImageView.ScaleType.FIT_CENTER
                    contentDescription = if (page == 4) "原版存档页" else "原版读档页"
                }
            } else {
                val savedPercent = (settings.getInt("dialogue_alpha", 204) * 100f / 255f).roundToInt()
                OriginalOpacityView(this, nativeOpacityScreen(root), nativeOpacityCallback(root, savedPercent),
                    { action -> if (action == 207) settings.getInt("message_speed", 95) else settings.getInt("auto_speed", 80) },
                    { action, percent ->
                        val value = nativeTextSpeed(root, action, percent)
                        if (action == 207) {
                            settings.edit().putInt("message_speed", value).apply()
                            android.util.Log.d("AdvHDMenu", "Original text speed=$value delayMs=${nativeGlyphDelay(value)}")
                        } else {
                            settings.edit().putInt("auto_speed", value).apply()
                            android.util.Log.d("AdvHDMenu", "Original auto speed=$value")
                        }
                        value
                    }) { percent ->
                    val values = nativeOpacityCallback(root, percent)
                    settings.edit().putInt("dialogue_alpha", values[0]).apply()
                    applyDialogueSettings()
                    android.util.Log.d("AdvHDMenu", "Original P2 opacity percent=$percent alpha=${values[0]}")
                    values
                }
            }
            val buttons = OriginalMenu(this, { action ->
                if (action == 10) {
                    page != 4 && page != 5 && page != 6
                } else if (action in 450..459) {
                    checkpointPc((dataPage - 1) * 10 + action - 449) != null
                } else if (action == 495) {
                    !dataActionsDisabled && dataPage != 10
                } else if (action == 496) {
                    marked.isNotEmpty() && dataPage != 10
                } else if (action == 410 && dataEditing) {
                    false
                } else if (action in 431..440) {
                    val slot = dataSlotAt(dataPage, action - 431)
                    if (page == 4) waitId != null && !parallelCheckpointBlocked && !callbackCheckpointBlocked && !dataActionsDisabled
                    else !dataActionsDisabled && slot != null && checkpointPc(slot) != null
                } else true
            }) { action ->
                if (closing) return@OriginalMenu
                if (action == 11) {
                    closeSettings(false)
                    return@OriginalMenu
                }
                try {
                    if (action == 10 || action == 12 || action == 13) {
                        when (nativeSettingsAction(root, action, false)) {
                            10 -> AlertDialog.Builder(this).setMessage("恢复默认设置？")
                                .setPositiveButton("恢复") { _, _ ->
                                    persistOriginalDefaults()
                                    character = 1
                                    audioSlots["ConfTestVoice"]?.let(::releaseVoice)
                                    audioSlots["ConfTestSE"]?.let(::releaseVoice)
                                    nativeEffectSpeed(settings.getInt("effect_speed", 0))
                                    nativeClickVoice(settings.getBoolean("click_voice", false))
                                    applyDialogueSettings()
                                    applyAspectMode()
                                    showPointer()
                                    audioVoices.filter { it.ready }.forEach(::applyVolume)
                                    movie?.volume = movieVolume()
                                    showPage()
                                }.setNegativeButton("取消") { _, _ -> playSystemCue("cancel") }.showWithMouse(true)
                            12 -> confirmStoryReturn { dialog.dismiss() }
                            13 -> confirmAction(0, "退出游戏？", "退出", ::finish)
                        }
                        return@OriginalMenu
                    }
                    if (action in 450..459 || action in 470..479 || action in 495..497) {
                        val result = nativeDeleteAction(root, page, dataPage, action, dataEditing, marked)
                        dataEditing = result[0] != 0
                        marked = result.copyOfRange(2, result.size)
                        android.util.Log.d("AdvHDMenu", "Original delete action=$action marked=${marked.joinToString()}")
                        if (result[1] != 0) {
                            confirmAction(8, "删除选中的 ${marked.size} 个存档？", "删除") {
                                val deleted = nativeDeleteAction(root, page, dataPage, 498, dataEditing, marked)
                                val edit = saves.edit()
                                for (index in deleted) {
                                    for (field in listOf("pc", "script", "choices", "sample", "date", "preview", "thumbnail", "marker", "journal", "entry", "gain_state", "cache_id")) {
                                        edit.remove(checkpointKey(index, field))
                                    }
                                }
                                if (edit.commit()) {
                                    pruneSnapshotCache()
                                    marked = intArrayOf()
                                    dataEditing = false
                                    showPage()
                                } else {
                                    status.text = "删除存档失败"
                                    playSystemCue("error")
                                }
                            }
                        } else showPage()
                        return@OriginalMenu
                    }
                    if (action in 401..410 || action in 431..440) {
                        val slot = dataSlotAt(dataPage, action - 431)
                        val (operation, number) = nativeDataPageAction(root, page, dataPage, action,
                            action >= 431 && slot != null && checkpointPc(slot) != null)
                        android.util.Log.d("AdvHDMenu", "Original data action=$action operation=$operation number=$number")
                        when (operation) {
                            0 -> { dataPage = number; showPage() }
                            1 -> { saveCheckpoint(number); showPage() }
                            2, 3 -> {
                                val save = operation == 2
                                confirmAction(if (save) 5 else if (dataPage == 10 && action >= 436) 7 else 6, when {
                                    save -> "覆盖存档 $number？"
                                    dataPage == 10 && action <= 435 -> "读取自动存档 ${action - 430}？"
                                    dataPage == 10 -> "读取快速存档 ${action - 435}？"
                                    else -> "读取存档 $number？"
                                }, if (save) "覆盖" else "读档") {
                                    if (save) {
                                        saveCheckpoint(number)
                                        showPage()
                                    } else {
                                        dialog.dismiss()
                                        handler.post { loadCheckpoint(number) }
                                    }
                                }
                            }
                        }
                        return@OriginalMenu
                    }
                    if (action in 350..352) {
                        playAudio(nativeAudioSample(root, action, character),
                            previewCharacter = if (action == 352) character else 0)
                        return@OriginalMenu
                    }
                    val option = when (action) {
                        in 150..158 -> "skip_confirm_${action - 150}"
                        101, 102 -> "fullscreen"
                        203 -> "release_skip_at_choice"
                        205 -> "release_auto_at_choice"
                        else -> null
                    }
                    val value = nativeSettingsAction(root, action, option != null && settings.getBoolean(option, false))
                    if (option != null) settings.edit().putBoolean(option, value != 0).apply()
                    when (action) {
                        in 1..7 -> {
                            if (page != value) {
                                marked = intArrayOf()
                                dataEditing = false
                            }
                            page = value
                            if (page == 4 && dataPage == 10) dataPage = 9
                        }
                        101, 102 -> applyFullscreen()
                        770, 771 -> settings.edit().putBoolean("gesture_disabled", value != 0).apply()
                        in 109..111 -> {
                            settings.edit().putInt("effect_speed", value).apply()
                            nativeEffectSpeed(value)
                        }
                        117, 118 -> settings.edit().putBoolean("draw_skip_icon", value != 0).apply()
                        112, 113 -> settings.edit().putBoolean("mouse_auto_move", value != 0).apply()
                        121, 122 -> settings.edit().putBoolean("play_in_background", value != 0).apply()
                        in 123..126 -> settings.edit().putInt("secondary_button", value).apply()
                        in 103..106 -> {
                            settings.edit().putInt("aspect_mode", value).apply()
                            applyAspectMode()
                        }
                        116, 127, 128 -> {
                            settings.edit().putInt("cursor_mode", value).apply()
                            showPointer()
                        }
                        201, 202 -> settings.edit().putBoolean("skip_all", value != 0).apply()
                        213, 214 -> {
                            settings.edit().putBoolean("read_color", value != 0).apply()
                            applyDialogueSettings()
                        }
                        301, 302 -> {
                            settings.edit().putBoolean("click_voice", value != 0).apply()
                            nativeClickVoice(value != 0)
                        }
                        303, 304 -> {
                            settings.edit().putBoolean("enable_pan", value != 0).apply()
                            audioVoices.filter { it.ready }.forEach(::applyVolume)
                        }
                        in 330..338 -> {
                            character = value
                            audioSlots["ConfTestVoice"]?.let(::releaseVoice)
                        }
                    }
                    android.util.Log.d("AdvHDMenu", "Original settings action=$action value=$value")
                    showPage()
                } catch (error: IllegalStateException) {
                    android.util.Log.e("AdvHDMenu", "Original settings action failed: $action", error)
                    android.widget.Toast.makeText(this, "设置更新失败", android.widget.Toast.LENGTH_SHORT).show()
                }
            }.apply {
                setArtwork(nativeSettingsButtons(root, page, settings.getInt("effect_speed", 0),
                    settings.getBoolean("skip_all", false), settings.getBoolean("read_color", true),
                    (if (settings.getBoolean("release_skip_at_choice", false)) 1 else 0) +
                        (if (settings.getBoolean("release_auto_at_choice", false)) 2 else 0),
                    settings.getBoolean("click_voice", false), settings.getBoolean("draw_skip_icon", true),
                    settings.getInt("secondary_button", 0), settings.getInt("aspect_mode", 0),
                    settings.getInt("cursor_mode", 0), character, dataPage,
                    settings.getBoolean("gesture_disabled", false), settings.getBoolean("fullscreen", false),
                    if (dataEditing) (0..9).fold(0) { mask, index ->
                        if ((dataPage - 1) * 10 + index + 1 in marked) mask or (1 shl index) else mask
                    } else -1, playInBackground(), settings.getBoolean("enable_pan", true),
                    (0..8).fold(0) { mask, index -> if (settings.getBoolean("skip_confirm_$index", false)) mask or (1 shl index) else mask }, settings.getBoolean("mouse_auto_move", true)))
                contentDescription = "原版设置页签"
            }
            content.removeAllViews()
            content.addView(body, FrameLayout.LayoutParams(-1, -1))
            content.addView(buttons, FrameLayout.LayoutParams(-1, -1))
            if (page == 4 || page == 5) content.addView(dataSlotDetails(dataPage), FrameLayout.LayoutParams(-1, -1))
            content.addView(Button(this).apply {
                text = "关闭"
                setOnClickListener { closeSettings(false) }
            }, FrameLayout.LayoutParams(-2, -2, Gravity.TOP or Gravity.LEFT))
        }
        try {
            showPage()
        } catch (error: IllegalStateException) {
            android.util.Log.w("AdvHDMenu", "Original settings unavailable", error)
            if (startPage == 4 || startPage == 5) chooseCheckpoint(startPage == 4) else showHostSettings()
            return
        }
        refreshSettingsData = { if (page == 4 || page == 5) showPage() }
        dialog.setContentView(content)
        dialog.window?.setBackgroundDrawableResource(android.R.color.transparent)
        dialog.window?.clearFlags(android.view.WindowManager.LayoutParams.FLAG_DIM_BEHIND)
        // The original in-game settings lifecycle requests GAME_PAUSED(0)
        // on entry and GAME_UNPAUSED(0) after the closing transition.
        settingsOpen = true
        if (waitId != null) {
            if (ownsNativeSession) nativeForeground(false)
            android.util.Log.d("AdvHDMenu", "Settings suspended gameplay pc=$currentPc")
        }
        scheduleAutomaticAdvance()
        dialog.setOnKeyListener { _, key, event ->
            if (key != KeyEvent.KEYCODE_BACK) false
            else {
                if (event.action == KeyEvent.ACTION_UP) closeSettings(true)
                true
            }
        }
        dialog.setOnDismissListener {
            refreshSettingsData = null
            content.removeAllViews()
            audioSlots["ConfTestSE"]?.let(::releaseVoice)
            audioSlots["ConfTestVoice"]?.let(::releaseVoice)
            settingsOpen = false
            if (ownsNativeSession) nativeForeground(foreground)
            refreshBgmCut()
            if (waitId != null) {
                android.util.Log.d("AdvHDMenu", "Settings released gameplay pc=$currentPc")
            }
            scheduleAutomaticAdvance()
        }
        dialog.show()
        virtualMouse.attach(requireNotNull(dialog.window))
    }

    private fun dataSlotDetails(dataPage: Int): android.view.View {
        val rows = (1..10).map { index ->
            val slot = dataSlotAt(dataPage, index - 1)
            val jpeg = slot?.let { saves.getString(checkpointKey(it, "thumbnail"), null) }
                ?.let { Base64.decode(it, Base64.NO_WRAP) }
            val image = jpeg?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }
            val pc = slot?.let(::checkpointPc)
            val label = when {
                dataPage != 10 -> "存档 $slot"
                index <= 5 -> "自动存档 $index"
                else -> "快速存档 ${index - 5}"
            }
            (if (pc == null) label else "$label · PC $pc") to image
        }
        return object : android.view.View(this) {
            private val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG or android.graphics.Paint.FILTER_BITMAP_FLAG)
            override fun onDraw(canvas: android.graphics.Canvas) {
                val scale = minOf(width / 1280f, height / 720f)
                canvas.save()
                canvas.translate((width - 1280 * scale) / 2, (height - 720 * scale) / 2)
                canvas.scale(scale, scale)
                rows.forEachIndexed { index, (label, image) ->
                    val x = 74f + (index % 5) * 228
                    val y = 99f + (index / 5) * 228
                    if (image != null) {
                        canvas.drawBitmap(image, null, android.graphics.RectF(x + 15, y + 31, x + 205, y + 137), paint)
                    }
                    paint.color = Color.WHITE
                    paint.textSize = 17f
                    canvas.drawText(label, x + 12, y + 184, paint)
                }
                canvas.restore()
            }
        }
    }

    private fun showHostSettings() {
        val choices = arrayOf("字幕大小", "对话框不透明度", "自动播放间隔")
        AlertDialog.Builder(this)
            .setTitle("设置")
            .setItems(choices) { _, index ->
                val (key, values, labels) = when (index) {
                    0 -> Triple("text_size", intArrayOf(20, 24, 28), arrayOf("20", "24", "28"))
                    1 -> Triple("dialogue_alpha", intArrayOf(128, 190, 255), arrayOf("50%", "75%", "100%"))
                    else -> Triple("auto_seconds", intArrayOf(2, 3, 5), arrayOf("2 秒", "3 秒", "5 秒"))
                }
                AlertDialog.Builder(this)
                    .setTitle(choices[index])
                    .setSingleChoiceItems(labels, values.indexOf(settings.getInt(key, values[1]))) { dialog, choice ->
                        settings.edit().putInt(key, values[choice]).apply()
                        applyDialogueSettings()
                        dialog.dismiss()
                    }.setNegativeButton("取消", null).showWithMouse()
            }.setNegativeButton("关闭", null).showWithMouse()
    }

    private fun applyAspectMode() {
        val width = sceneView.width / 1280f
        val height = sceneView.height / 720f
        val fit = minOf(width, height)
        if (fit <= 0f) return
        val (x, y) = when (settings.getInt("aspect_mode", 0)) {
            1 -> (width / fit) to (height / fit)
            2 -> (maxOf(width, height) / fit).let { it to it }
            3 -> (1f / fit).let { it to it }
            else -> 1f to 1f
        }
        for (view in listOf(background, transitionOverlay)) {
            view.scaleX = x
            view.scaleY = y
        }
    }

    @Suppress("DEPRECATION")
    private fun applyFullscreen() {
        val enabled = settings.getBoolean("fullscreen", false)
        window.decorView.systemUiVisibility = if (enabled) {
            android.view.View.SYSTEM_UI_FLAG_FULLSCREEN or
                android.view.View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or android.view.View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
        } else 0
    }

    private fun showPointer() {
        handler.removeCallbacks(hidePointer)
        virtualMouse.show()
        val delay = when (settings.getInt("cursor_mode", 0)) {
            0 -> 5000L
            1 -> 30000L
            else -> return
        }
        handler.postDelayed(hidePointer, delay)
    }

    private fun applyDialogueSettings() {
        val size = settings.getInt("text_size", originalTextStyle?.get(6) ?: 24).toFloat()
        if (originalMessageBackground) {
            subtitle.setTextSize(TypedValue.COMPLEX_UNIT_PX, size * messageScale)
            val readColor = settings.getBoolean("read_color", true) && displayedWasSeen
            val style = requireNotNull(originalTextStyle)
            subtitle.setTextColor(style[if (readColor) 1 else 0])
            subtitle.edgeColor = style[if (readColor) 3 else 2]
            subtitle.edgePixels = style[4]
            subtitle.logicalScale = messageScale
            subtitle.setShadowLayer(0f, 0f, 0f, Color.TRANSPARENT)
        } else {
            subtitle.textSize = size
        }
        val alpha = settings.getInt("dialogue_alpha", 204)
        subtitle.setBackgroundColor(if (originalMessageBackground) Color.TRANSPARENT else Color.argb(alpha, 22, 26, 35))
        if (originalMessageBackground) messageBackground.alpha = alpha / 255f * windowEffectAlphas[0]
    }

    private fun showMessageBackground(visible: Boolean) {
        messageBackground.visibility = if (originalMessageBackground && visible) {
            android.view.View.VISIBLE
        } else {
            android.view.View.INVISIBLE
        }
        messageMenu.visibility = if (messageMenuReady && visible) android.view.View.VISIBLE else android.view.View.GONE
        refreshSkipIndicator()
    }

    private fun startGame() {
        try {
            startOpening()
        } catch (e: IllegalStateException) {
            status.text = "开始失败：${e.message}"
        }
    }

    private fun AlertDialog.Builder.showWithMouse(focusPositive: Boolean = false): AlertDialog {
        val dialog = show()
        val dialogWindow = requireNotNull(dialog.window)
        virtualMouse.attach(dialogWindow)
        if (focusPositive) virtualMouse.focusDefault(dialogWindow, dialog.getButton(AlertDialog.BUTTON_POSITIVE))
        return dialog
    }

    private fun confirmAction(kind: Int, message: String, label: String, confirmed: () -> Unit) {
        if (confirmationDialog != null) return
        val mask = (0..8).fold(0) { value, i -> if (settings.getBoolean("skip_confirm_$i", false)) value or (1 shl i) else value }
        val spec = nativeConfirmOpen(gameRoot.absolutePath, kind, mask,
            settings.getBoolean("skip_confirmation", false), running && nativeStoryReturnKind(storyEntry) == 2,
            nativeEffectDuration(1000).toInt()).lines()
        if (spec[0].substringBefore('\t').toBooleanStrict()) {
            nativeConfirmClose()
            confirmed()
            return
        }
        val dialog = android.app.Dialog(this)
        confirmationDialog = dialog
        dialog.requestWindowFeature(android.view.Window.FEATURE_NO_TITLE)
        val content = FrameLayout(this)
        val artwork = OriginalArtworkView(this, nativeConfirmLayers()).apply {
            contentDescription = message
        }
        content.addView(artwork, FrameLayout.LayoutParams(-1, -1))
        lateinit var controls: OriginalMenu
        var confirmationMask = mask
        val effects = spec.drop(1).map { row -> row.split('\t').map(String::toDouble) }
        val opacity = effects.single { it[0] == 1.0 }
        val scaleEffects = effects.filter { it[0] == 2.0 }
        var closing = false
        var keyboardActivation = false
        var entrance: ValueAnimator? = null
        fun activate(action: Int) {
            if (closing) return
            val response = nativeConfirmAction(action).split('\t')
            val updated = response[1].toInt()
            if (updated != confirmationMask) {
                val edit = settings.edit()
                for (i in 0..8) edit.putBoolean("skip_confirm_$i", updated and (1 shl i) != 0)
                check(commitPreferenceEdit(settings, edit)) { "无法保存确认选项" }
                confirmationMask = updated
            }
            if (!keyboardActivation) playSystemCue(if (response[2].isNotEmpty()) "cancel" else "ok")
            when (response[0]) {
                "open" -> controls.setArtwork(nativeConfirmButtons()).also { controls.invalidate() }
                "yes", "no" -> {
                    closing = true
                    controls.inputEnabled = false
                    entrance?.cancel()
                    content.alpha = 1f
                    content.animate().alpha(0f).setDuration(opacity[6].toLong())
                        .setInterpolator(LinearInterpolator()).withEndAction {
                            dialog.dismiss()
                            if (response[0] == "yes") confirmed()
                        }.start()
                }
            }
        }
        controls = OriginalMenu(this, { true }, ::activate).apply {
            useNormalAlphaHitTest = true
            inputEnabled = false
            setArtwork(nativeConfirmButtons())
            setKeyboardSelection(spec[0].substringAfter('\t').toInt())
            contentDescription = "原版确认按钮 · $label"
        }
        content.addView(controls, FrameLayout.LayoutParams(-1, -1))
        val modal = FrameLayout(this)
        modal.addView(content, FrameLayout.LayoutParams(-1, -1))
        dialog.setContentView(modal)
        dialog.setCanceledOnTouchOutside(false)
        dialog.setCancelable(false)
        dialog.setOnKeyListener { _, key, event ->
            if (key == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) {
                if (controls.inputEnabled) activate(2)
                true
            } else {
                keyboardActivation = true
                try {
                    controls.handleConfirmationKey(event) { keyName, selected ->
                        nativeConfirmKey(keyName, selected).also { result ->
                            if (result[0] != 0 && result[0] != selected) {
                                virtualMouse.focusMenu(requireNotNull(dialog.window), controls, result[0])
                            }
                        }
                    }
                } finally { keyboardActivation = false }
            }
        }
        dialog.setOnDismissListener {
            content.animate().cancel()
            entrance?.cancel()
            nativeConfirmClose()
            confirmationDialog = null
            if (ownsNativeSession) nativeForeground(foreground && !settingsOpen)
            scheduleAutomaticAdvance()
        }
        if (ownsNativeSession) nativeForeground(false)
        handler.removeCallbacks(automaticAdvance)
        dialog.show()
        val surface = requireNotNull(dialog.window)
        surface.setBackgroundDrawable(android.graphics.drawable.ColorDrawable(Color.TRANSPARENT))
        surface.clearFlags(android.view.WindowManager.LayoutParams.FLAG_DIM_BEHIND)
        surface.setLayout(-1, -1)
        modal.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
            val sceneOrigin = IntArray(2); val modalOrigin = IntArray(2)
            sceneView.getLocationOnScreen(sceneOrigin); modal.getLocationOnScreen(modalOrigin)
            val layout = content.layoutParams as FrameLayout.LayoutParams
            val left = sceneOrigin[0] - modalOrigin[0]; val top = sceneOrigin[1] - modalOrigin[1]
            if (layout.width != sceneView.width || layout.height != sceneView.height || layout.leftMargin != left || layout.topMargin != top) {
                content.layoutParams = FrameLayout.LayoutParams(sceneView.width, sceneView.height).apply { leftMargin = left; topMargin = top }
            }
        }
        virtualMouse.attach(surface)
        virtualMouse.focusMenu(surface, controls, spec[0].substringAfter('\t').toInt())
        content.alpha = 0f
        val duration = opacity[6].toLong()
        entrance = ValueAnimator.ofFloat(0f, duration.toFloat()).apply {
            this.duration = duration
            interpolator = LinearInterpolator()
            addUpdateListener { animation ->
                val elapsed = (animation.animatedValue as Float).toDouble()
                content.alpha = (if (duration == 0L) opacity[4] else opacity[4] * elapsed / duration).toFloat()
                var remaining = elapsed
                var x = 1.0; var y = 1.0
                for (effect in scaleEffects) {
                    val fraction = if (effect[6] == 0.0) 1.0 else (remaining / effect[6]).coerceIn(0.0, 1.0)
                    x += effect[1] * fraction; y += effect[2] * fraction
                    remaining = (remaining - effect[6]).coerceAtLeast(0.0)
                }
                content.scaleX = x.toFloat(); content.scaleY = y.toFloat()
            }
            addListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(animation: Animator) { if (!closing) controls.inputEnabled = true }
            })
            start()
        }
    }

    private fun confirmStoryReturn() = confirmStoryReturn {}

    private fun confirmStoryReturn(beforeReturn: () -> Unit) {
        val kind = nativeStoryReturnKind(if (running) storyEntry else "S1:opening")
        confirmAction(kind, if (kind == 2) "返回场景回想？" else "返回标题？", "返回") {
            beforeReturn()
            clearOpening()
            if (kind == 2) {
                showTitleWithMusic(false)
                showGallery(true)
                status.text = "AdvHD · 场景回想"
            } else showTitle()
        }
    }

    private fun showGallery() = showGallery(false)

    private fun showGallery(resumeScene: Boolean) {
        if (settingsOpen) return
        nativeEffectSpeed(settings.getInt("effect_speed", 0))
        val root = gameRoot.absolutePath
        val storedFlags = settings.getStringSet("gallery_flags_v1", emptySet()).orEmpty().sorted().joinToString(",")
        val flags = nativeGalleryLegacyFlags(storedFlags, saves.getBoolean(annaCompletionKey(), false))
        if (flags != storedFlags) check(settings.edit().putStringSet("gallery_flags_v1", flags.split(',').filter { it.isNotEmpty() }.toSet()).commit()) { "鉴赏记录保存失败" }
        val initial = try { if (resumeScene) nativeGalleryResumeScene(root, flags) else nativeGalleryOpen(root, flags) } catch (e: IllegalStateException) {
            status.text = "鉴赏加载失败：${e.message}"
            return
        }
        val dialog = android.app.Dialog(this, android.R.style.Theme_Material_NoActionBar_Fullscreen)
        var closed = false
        var restartTitleMusic = true
        var launchEntry: String? = null
        var fadingMusic: AudioVoice? = null
        fun close() {
            if (!closed) { closed = true; dialog.dismiss() }
        }
        lateinit var view: OriginalGalleryView
        fun applyResult(result: String) {
            var tabFade: Long? = null
            for (event in result.lines()) when {
                event.startsWith("CLOSE\t") -> { restartTitleMusic = event.substringAfter('\t').toBooleanStrict(); close() }
                event == "QUIT" -> confirmAction(0, "退出游戏？", "退出", ::finish)
                event.startsWith("START\t") -> {
                    val fields = event.split('\t')
                    launchEntry = fields[1]
                    fadingMusic = audioSlots[fields[2]]
                    stopAudio("F\t${fields[2]}\t${fields[3]}")
                    close()
                }
                event.startsWith("F\t") -> stopAudio(event)
                event.startsWith("A\t") -> playAudio(event)
                event.startsWith("E\t") -> view.enter(nativeEffectDuration(event.substringAfter('\t').toLong()))
                event.startsWith("TAB_FADE\t") -> tabFade = nativeEffectDuration(event.substringAfter('\t').toLong())
            }
            if (!closed) view.refresh(nativeGalleryFrame(), nativeGalleryButtons(), nativeGalleryInfo(), nativeGalleryLayers(), nativeGalleryHitMasks(), tabFade)
        }
        fun action(value: Int) {
            if (!view.acceptsInput) return
            try {
                playSystemCue("ok")
                applyResult(nativeGalleryAction(value))
            } catch (e: IllegalStateException) {
                android.util.Log.e("AdvHDGallery", "Gallery action=$value failed", e)
                AlertDialog.Builder(this).setMessage("鉴赏操作失败：${e.message}").setPositiveButton("确定", null).show()
            }
        }
        view = OriginalGalleryView(this, ::action, ::nativeGalleryFadeSample) { kind, x, y ->
            try {
                val result = nativeGalleryPointer(kind, x, y)
                if (kind == 1 && result.isNotEmpty()) playSystemCue("cancel")
                applyResult(result)
            }
            catch (e: IllegalStateException) {
                android.util.Log.e("AdvHDGallery", "Gallery pointer failed", e)
                status.text = "鉴赏操作失败：${e.message}"
            }
        }
        dialog.setContentView(view)
        dialog.setOnKeyListener { _, key, event ->
            if (key == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) {
                action(-1); true
            } else false
        }
        dialog.setOnDismissListener {
            nativeGalleryClose()
            settingsOpen = false
            val entry = launchEntry
            if (entry != null) {
                try { startStory(null, "", "", 0, "", entry, "", fadingMusic) }
                catch (e: IllegalStateException) { showTitle(); status.text = "鉴赏剧情启动失败：${e.message}" }
            } else {
                if (restartTitleMusic) audioSlots["systembgm"]?.let(::releaseVoice)
                showTitleWithMusic(restartTitleMusic)
                android.util.Log.d("AdvHDGallery", "Closed to title")
            }
        }
        settingsOpen = true
        applyResult(initial)
        dialog.show()
        virtualMouse.attach(requireNotNull(dialog.window))
    }

    private fun titleAction(action: Int) {
        when (action) {
            100 -> startGame()
            110 -> (1..90).filter { checkpointPc(it) != null }
                .maxByOrNull { saves.getLong(checkpointKey(it, "date"), 0L) }?.let(::loadCheckpoint)
            101 -> showSettings(5)
            102 -> showSettings()
            103 -> showGallery()
            104 -> confirmAction(0, "退出游戏？", "退出", ::finish)
        }
    }

    private fun messageAction(action: Int) {
        when (action) {
            1 -> showSettings()
            2, 3 -> {
                val requested = when {
                    action != 2 -> Playback.Automatic
                    settings.getBoolean("skip_all", false) -> Playback.SkipAll
                    else -> Playback.ReadOnly
                }
                playback = if (playback == requested) Playback.Manual else requested
                scheduleAutomaticAdvance()
            }
            4 -> lastVoiceEvent?.let { playAudio(it) }
            5 -> AlertDialog.Builder(this).setTitle("剧情回看")
                .setMessage(dialogueHistory.joinToString("\n\n"))
                .setPositiveButton("关闭", null).showWithMouse()
            6 -> {
                dialogueHidden = true
                subtitle.visibility = android.view.View.INVISIBLE
                speaker.visibility = android.view.View.GONE
                showMessageBackground(false)
            }
            7 -> saveCheckpoint(0)
            8 -> confirmAction(7, "读取快速存档？", "读档") { loadCheckpoint(0) }
            9 -> showSettings(4)
            10 -> showSettings(5)
        }
    }

    private fun noteDisplayedPage(pc: Int) {
        val key = if (currentScript == "CO_01") pc.toString() else "$currentScript@$pc"
        displayedWasSeen = key in seenPages || key in pendingRestoreSeenPages
        if (!displayedWasSeen) {
            if (restorePc != null) {
                pendingRestoreSeenPages.add(key)
            } else {
                seenPages.add(key)
                settings.edit().putString("seen_identity", seenIdentity)
                    .putStringSet("seen_pages", seenPages.toSet()).apply()
            }
        }
        if (playback == Playback.ReadOnly && !displayedWasSeen) playback = Playback.Manual
    }

    private fun updatedGalleryFlags(discovered: Collection<String>): Set<String>? {
        val flags = settings.getStringSet("gallery_flags_v1", emptySet()).orEmpty().toMutableSet()
        return flags.takeIf { it.addAll(discovered) }
    }

    private fun recordGalleryFlags(flags: Collection<String>) {
        if (restorePc != null) {
            pendingRestoreGalleryFlags.addAll(flags)
            return
        }
        val updated = updatedGalleryFlags(flags) ?: return
        check(settings.edit().putStringSet("gallery_flags_v1", updated).commit()) { "鉴赏记录保存失败" }
        android.util.Log.d("AdvHDGallery", "Progress persisted flags=${updated.size}")
    }

    private fun installHostState(event: String) {
        check(restorePc != null) { "Host state outside restore session" }
        val state = RestoreHostState.decode(event)
        val sounds = state.soundsFor(settings.getBoolean("enable_pan", true))
        // No playback or persistent progress commit until the existing target boundary.
        currentSpeaker = state.speaker
        if (state.speakerAlphaTouched) speaker.alpha = 1f
        dialogueHistory.clear()
        dialogueHistory.addAll(state.history)
        state.gestures?.let { (gestures, data) ->
            gesturesDisabled = gestures
            dataActionsDisabled = data
        }
        state.callbackAllowed?.let { callbackRequiresJournal = !it }
        state.resources?.let { storyResources = it }
        pendingRestoreGalleryFlags.addAll(state.gallery)
        loopOrdinals.clear()
        loopOrdinals.putAll(state.loopOrdinals)
        voiceOrdinals.clear()
        voiceOrdinals.putAll(state.voiceOrdinals)
        replayedGainBases.clear()
        replayedGainBases.putAll(state.gainBases)
        restoredSounds.clear()
        restoredSounds.putAll(sounds)
        if (state.callbackAllowed != null) {
            callbackCheckpointBlocked = checkpointRequiresJournal && checkpointJournal.isEmpty()
        }
        if (state.gestures != null || state.callbackAllowed != null) {
            saveButton.isEnabled = !dataActionsDisabled && waitId != null && !parallelCheckpointBlocked && !callbackCheckpointBlocked
            messageMenu.invalidate()
        }
        if (state.gestures != null) loadButton.isEnabled = !dataActionsDisabled
        profileRestoreStage("host_state_installed", "history=${state.history.size} sounds=${sounds.size}")
    }

    private fun finishRestore() {
        profileRestoreStage("finish_restore_begin")
        // The replay endpoint can arrive before the saved audio identities are validated.
        playRestoredSounds()
        profileRestoreStage("audio_restored")
        val flags = pendingRestoreGalleryFlags.takeIf { it.isNotEmpty() }?.let(::updatedGalleryFlags)
        val pages = if (pendingRestoreSeenPages.isEmpty()) null else seenPages + pendingRestoreSeenPages
        val commitProgress = flags != null || pages != null
        profileRestoreStage("preferences_begin", "commit=$commitProgress")
        if (commitProgress) {
            val edit = settings.edit()
            if (flags != null) edit.putStringSet("gallery_flags_v1", flags)
            if (pages != null) edit.putString("seen_identity", seenIdentity).putStringSet("seen_pages", pages)
            check(commitPreferenceEdit(settings, edit)) { "读档进度保存失败" }
            if (pages != null) seenPages.addAll(pendingRestoreSeenPages)
            if (flags != null) android.util.Log.d("AdvHDGallery", "Progress persisted flags=${flags.size}")
        }
        profileRestoreStage("preferences_complete", "committed=$commitProgress")
        discardRestore()
        finishRestoreProfile("complete")
    }

    private fun discardRestore() {
        restoringJournal = false
        restorePc = null
        restoreMarker = 0
        pendingRestoreGalleryFlags.clear()
        pendingRestoreSeenPages.clear()
        restoredSounds.clear()
        replayedGainBases.clear()
        restoredAudio = null
    }

    private fun playSystemCue(cue: String) {
        try {
            playAudio(nativeSystemSound(gameRoot.absolutePath, cue), systemCue = true)
        } catch (e: IllegalStateException) {
            status.text = "界面音效失败：${e.message}"
        } catch (e: java.io.IOException) {
            status.text = "界面音效失败：${e.message}"
        }
    }

    private fun checkpointKey(slot: Int, field: String): String =
        if (slot == 1) field else "slot_${slot}_$field"

    private fun pruneSnapshotCache() {
        val slotKey = Regex("slot_(\\d+)_pc")
        val records = saves.all.keys.mapNotNull { key ->
            if (key == "pc") 1 else slotKey.matchEntire(key)?.groupValues?.get(1)?.toIntOrNull()
        }.filter { checkpointPc(it) != null }.map(::checkpointCacheIdentity).distinct().sorted()
        nativePruneSnapshots(File(filesDir, "engine-snapshots").absolutePath, records.joinToString("\n"))
    }

    private fun checkpointCacheIdentity(slot: Int): String {
        saves.getString(checkpointKey(slot, "cache_id"), null)?.let { return it }
        // Legacy records have no UUID. Bind every existing field, including gain
        // and date, without modifying the original preference record.
        val hash = java.security.MessageDigest.getInstance("SHA-256")
        for (field in listOf("pc", "script", "choices", "sample", "date", "preview", "thumbnail", "marker", "journal", "entry", "gain_state")) {
            val value = saves.all[checkpointKey(slot, field)]?.toString().orEmpty().toByteArray(Charsets.UTF_8)
            hash.update(field.toByteArray(Charsets.UTF_8))
            hash.update(java.nio.ByteBuffer.allocate(4).putInt(value.size).array())
            hash.update(value)
        }
        return "legacy-" + hash.digest().joinToString("") { "%02x".format(it.toInt() and 255) }
    }

    private fun checkpointPc(slot: Int): Int? =
        saves.getInt(checkpointKey(slot, "pc"), -1).takeIf { it >= 0 }

    private fun dataSlotAt(page: Int, index: Int): Int? = when {
        page != 10 -> (page - 1) * 10 + index + 1
        index < 5 -> 201 + index
        index == 5 -> 0
        else -> 95 + index
    }

    private fun saveCheckpoint(slot: Int) {
        if (restoringJournal || dataActionsDisabled || parallelCheckpointBlocked || callbackCheckpointBlocked) return
        if (pendingPhaseSave != null) return
        val pc = currentPc ?: return
        val name = if (animationWait) "" else speaker.text.toString()
        val text = if (animationWait) "动画等待 · $currentScript PC$pc" else (if (textReveal != null) revealingText else subtitle.text).toString()
        val preview = if (name.isEmpty()) text else "$name　$text"
        if (parallelPhaseAvailable) {
            val id = checkNotNull(waitId)
            val epoch = checkNotNull(phaseCheckpointEpoch)
            pendingPhaseSave = PhaseSave(slot, id, pc, currentScript, preview, epoch)
            saveButton.isEnabled = false
            nativeSavePhase(id, slot, epoch)
            return
        }
        writeCheckpoint(slot, pc, currentScript, preview, automatic = false)
    }

    private fun writeCheckpoint(slot: Int, pc: Int, script: String, preview: String, automatic: Boolean, marker: Int = 0) {
        val validJournalBoundary = if (marker != 0) checkpointMarkerIdentity == "$script:$pc:$marker"
            else checkpointMarkerIdentity.isEmpty() && waitId != null && pc == currentPc && script == currentScript
        if (restoringJournal || callbackCheckpointBlocked || (checkpointRequiresJournal && !validJournalBoundary)) {
            android.util.Log.d("AdvHDSave", "Checkpoint unavailable while callback replay is unsupported: slot=$slot script=$script pc=$pc")
            return
        }
        val failedGainSlot = failedAudioLoops.entries.firstOrNull { it.value }?.key
        if (failedGainSlot != null) {
            status.text = "音源播放失败，无法保存音量状态：$failedGainSlot"
            return
        }
        if (audioSlots.values.any { it.volumeAdjusted && it.starting }) {
            status.text = "音源淡入期间的音量状态暂不可存档"
            return
        }
        val gainState = captureAudioGain()
        val frame = if (checkpointRequiresJournal) checkNotNull(checkpointImage) else (background.drawable as BitmapDrawable).bitmap
        val thumbnail = Bitmap.createScaledBitmap(frame, 160, 90, true)
        val jpeg = ByteArrayOutputStream()
        if (!thumbnail.compress(Bitmap.CompressFormat.JPEG, 80, jpeg)) {
            status.text = "无法生成存档缩略图"
            playSystemCue("error")
            return
        }
        val edit = saves.edit()
        val cacheRecord = java.util.UUID.randomUUID().toString()
        val history = when (slot) {
            0 -> listOf(0, 101, 102, 103, 104)
            201 -> (201..205).toList()
            else -> emptyList()
        }
        for (index in history.lastIndex downTo 1) {
            val source = history[index - 1]
            val destination = history[index]
            val previousPc = checkpointPc(source) ?: continue
            edit.putInt(checkpointKey(destination, "pc"), previousPc)
            edit.putLong(checkpointKey(destination, "date"), saves.getLong(checkpointKey(source, "date"), 0L))
            edit.putInt(checkpointKey(destination, "marker"), saves.getInt(checkpointKey(source, "marker"), 0))
            for (field in listOf("script", "choices", "sample", "preview", "thumbnail", "journal", "entry", "gain_state", "cache_id")) {
                edit.putString(checkpointKey(destination, field), saves.getString(checkpointKey(source, field), null))
            }
        }
        val saved = commitPreferenceEdit(saves, edit
            .putInt(checkpointKey(slot, "pc"), pc)
            .putInt(checkpointKey(slot, "marker"), marker)
            .putString(checkpointKey(slot, "script"), script)
            .putString(checkpointKey(slot, "entry"), storyEntry)
            .putString(checkpointKey(slot, "choices"), choiceHistory)
            .putString(checkpointKey(slot, "journal"), if (checkpointRequiresJournal) checkpointJournal else "")
            .putString(checkpointKey(slot, "gain_state"), gainState)
            .putString(checkpointKey(slot, "cache_id"), cacheRecord)
            .putString(checkpointKey(slot, "sample"), if (storyEntry == "S1:opening") sampleIdentity(pc, script) else storyResources)
            .putLong(checkpointKey(slot, "date"), System.currentTimeMillis())
            .putString(checkpointKey(slot, "preview"), preview)
            .putString(checkpointKey(slot, "thumbnail"), Base64.encodeToString(jpeg.toByteArray(), Base64.NO_WRAP)))
        if (saved) pruneSnapshotCache()
        if (saved && nativeSessionId != 0L) {
            nativeCacheSnapshot(nativeSessionId, script, pc, marker, choiceHistory,
                if (checkpointRequiresJournal) checkpointJournal else "", storyEntry,
                if (storyEntry == "S1:opening") "" else storyResources, cacheRecord)
        }
        loadButton.isEnabled = checkpointPc(1) != null
        if (!saved || !automatic) {
            status.text = if (saved) "已存档 · PC $pc" else "写入存档失败"
            playSystemCue(if (saved) "qsave" else "error")
        }
        if (automatic) android.util.Log.d("AdvHDSave", "Automatic save slot=$slot script=$script pc=$pc saved=$saved")
    }

    private fun loadCheckpoint(slot: Int) {
        val restoreStartedNs = System.nanoTime()
        if (dataActionsDisabled) return
        val pc = checkpointPc(slot) ?: return
        restoreProfile = RestoreProfile(slot, restoreStartedNs)
        profileRestoreStage("load_checkpoint_begin")
        val script = saves.getString(checkpointKey(slot, "script"), "CO_01") ?: "CO_01"
        val savedSample = saves.getString(checkpointKey(slot, "sample"), null)
        val entry = saves.getString(checkpointKey(slot, "entry"), "S1:opening")!!
        val journal = saves.getString(checkpointKey(slot, "journal"), "").orEmpty()
        val beforeRouteArchive = script.startsWith("CO_") || script in setOf("ANNA_1_01", "ANNA_1_02", "ANNA_1_03")
        val matchesAddedRouteArchive = beforeRouteArchive && savedSample == sampleIdentity(pc, script, missingRouteArchive = true)
        // Journal saves validate resource contents in Rust; copying identical files
        // can change their timestamps without changing the saved game.
        if (entry == "S1:opening" && journal.isEmpty() && savedSample != sampleIdentity(pc, script) && !matchesAddedRouteArchive) {
            status.text = "游戏资源与存档记录不匹配"
            finishRestoreProfile("resource_mismatch")
            return
        }
        try {
            val choices = saves.getString(checkpointKey(slot, "choices"), "").orEmpty()
            if (entry != "S1:opening" && savedSample.isNullOrEmpty()) throw IllegalStateException("鉴赏剧情存档缺少资源指纹")
            val gain = AudioSceneCheckpoint.decode(saves.getString(checkpointKey(slot, "gain_state"), null))
            startStory(pc, script, choices, saves.getInt(checkpointKey(slot, "marker"), 0), journal, entry,
                if (entry == "S1:opening") "" else savedSample!!, null, gain, checkpointCacheIdentity(slot))
            playSystemCue("qload")
        } catch (e: IllegalStateException) {
            finishRestoreProfile("load_failed")
            status.text = "读档失败：${e.message}"
        } catch (e: NumberFormatException) {
            finishRestoreProfile("load_failed")
            status.text = "读档失败：音量存档数字格式错误"
        }
    }

    private fun chooseCheckpoint(save: Boolean) {
        if (dataActionsDisabled || (save && (parallelCheckpointBlocked || callbackCheckpointBlocked))) return
        val slots = (1..90).filter { save || checkpointPc(it) != null }
        if (slots.isEmpty()) {
            status.text = "没有可读取的存档"
            return
        }
        val labels = slots.map { slot ->
            val script = saves.getString(checkpointKey(slot, "script"), "CO_01")
            val detail = checkpointPc(slot)?.let {
                if (script == "CO_01") "PC $it" else "$script · PC $it"
            } ?: "空"
            "存档 $slot · $detail"
        }
        val dateFormat = android.text.format.DateFormat.getMediumDateFormat(this)
        val timeFormat = android.text.format.DateFormat.getTimeFormat(this)
        val rows = slots.map { slot ->
            val date = saves.getLong(checkpointKey(slot, "date"), 0L)
            val preview = saves.getString(checkpointKey(slot, "preview"), null)
            val image = saves.getString(checkpointKey(slot, "thumbnail"), null)?.let {
                val jpeg = Base64.decode(it, Base64.NO_WRAP)
                BitmapFactory.decodeByteArray(jpeg, 0, jpeg.size)
            }
            val description = if (date == 0L) "" else {
                val instant = Date(date)
                "${dateFormat.format(instant)} ${timeFormat.format(instant)}\n${preview.orEmpty()}"
            }
            description to image
        }
        val adapter = object : ArrayAdapter<String>(this, android.R.layout.simple_list_item_2, android.R.id.text1, labels) {
            override fun getView(position: Int, convertView: android.view.View?, parent: android.view.ViewGroup): android.view.View {
                val view = super.getView(position, convertView, parent)
                val (description, image) = rows[position]
                view.findViewById<TextView>(android.R.id.text2).text = description
                val title = view.findViewById<TextView>(android.R.id.text1)
                val icon = image?.let { BitmapDrawable(resources, it).apply {
                    val width = (96 * resources.displayMetrics.density).roundToInt()
                    setBounds(0, 0, width, width * 9 / 16)
                } }
                title.compoundDrawablePadding = (8 * resources.displayMetrics.density).roundToInt()
                title.setCompoundDrawablesRelative(icon, null, null, null)
                return view
            }
        }
        AlertDialog.Builder(this@MainActivity)
            .setTitle(if (save) "选择存档位置" else "选择要读取的存档")
            .setAdapter(adapter) { _, index ->
                val slot = slots[index]
                if (save && checkpointPc(slot) != null) {
                    confirmAction(5, "覆盖存档 $slot？", "覆盖") { saveCheckpoint(slot) }
                } else if (save) {
                    saveCheckpoint(slot)
                } else {
                    loadCheckpoint(slot)
                }
            }
            .setNegativeButton("取消", null)
            .showWithMouse()
    }

    private fun clearOpening() = clearOpeningKeeping(null)

    private fun clearOpeningKeeping(preservedAudio: AudioVoice?) {
        finishTextReveal()
        titleEntrance?.cancel()
        titleEntrance = null
        background.alpha = 1f
        titleMenu.alpha = 1f
        titleMenu.inputEnabled = true
        cancelPoll()
        handler.removeCallbacks(automaticAdvance)
        choiceDialog?.dismiss()
        choiceDialog = null
        playback = Playback.Manual
        movie?.stop()
        movie = null
        stopOwnedSession()
        audioVoices.toList().filter { it !== preservedAudio }.forEach(::releaseVoice)
        running = false
        waitId = null
        animationWait = false
        animationWaitLegacy = false
        sessionRequiresJournal = false
        currentPc = null
        dialogueHidden = false
        windowEffectAlphas.fill(1f)
        windowEffectActive = false
        windowEffectOpen = false
        subtitle.alpha = 1f
        speaker.alpha = 1f
        messageMenu.alpha = 1f
        messageMenu.isEnabled = true
        dataActionsDisabled = false
        loadButton.isEnabled = checkpointPc(1) != null
        parallelTextDisplayed = false
        parallelCheckpointPublished = false
        parallelPhaseAvailable = false
        phaseCheckpointEpoch = null
        consumedPhaseWaitId = null
        consumedPhaseEpoch = null
        pendingPhaseSave = null
        phaseAdvanceQueued = false
        callbackCheckpointBlocked = false
        callbackRequiresJournal = false
        checkpointMarkerIdentity = ""
        checkpointJournal = ""
        checkpointImage = null
        gesturesDisabled = false
        dialogueHistory.clear()
        loopOrdinals.clear()
        failedAudioLoops.clear()
        registeredVoiceSlots.clear()
        voiceOrdinals.clear()
        bgmDuck = BgmDuckState(false, volumeSetting(318))
        lastVoiceEvent = null
        subtitle.isClickable = false
        saveButton.isEnabled = false
        background.setImageDrawable(null)
        titleMenu.visibility = android.view.View.GONE
        clearCrossfade()
        capturedFrame = null
        subtitle.text = ""
        subtitle.visibility = android.view.View.VISIBLE
        showMessageBackground(false)
        currentSpeaker = ""
        speaker.text = ""
        speaker.visibility = android.view.View.GONE
    }

    private fun startOpening(target: Int? = null, script: String = "CO_01", choices: String = "", marker: Int = 0) {
        startOpening(target, script, choices, marker, "")
    }

    private fun startOpening(target: Int?, script: String, choices: String, marker: Int, journal: String) =
        startStory(target, script, choices, marker, journal, "S1:opening", "", null)

    private fun startStory(target: Int?, script: String, choices: String, marker: Int, journal: String, entry: String,
                           expectedResources: String, preservedAudio: AudioVoice?,
                           gain: AudioSceneCheckpoint? = null, cacheRecord: String = "") {
        if (target == null) finishRestoreProfile("replaced_by_story_start")
        val startingRestoreProfile = restoreProfile
        restoreProfile = null
        clearOpeningKeeping(preservedAudio)
        restoreProfile = startingRestoreProfile
        snapshotEvents.clear()
        pruneSnapshotCache()
        storyEntry = entry
        storyResources = ""
        background.contentDescription = "Rust 虚拟机当前场景"
        currentScript = script
        choiceHistory = choices
        seenIdentity = sampleIdentity(9435)
        seenPages = if (settings.getString("seen_identity", "") == seenIdentity) {
            settings.getStringSet("seen_pages", emptySet()).orEmpty().toMutableSet()
        } else {
            mutableSetOf()
        }
        nativeEffectSpeed(settings.getInt("effect_speed", 0))
        nativeClickVoice(settings.getBoolean("click_voice", false))
        profileRestoreStage("native_start_begin")
        nativeSessionId = nativeStart(gameRoot.absolutePath, script, target ?: 0, marker, choices, foreground, journal, File(filesDir, "movie-checkpoints").absolutePath, entry, expectedResources, cacheRecord)
        profileRestoreStage("native_start_returned", "session=$nativeSessionId")
        ownsNativeSession = true
        restoredAudio = gain
        restoringJournal = journal.isNotEmpty()
        restorePc = target
        restoreMarker = marker
        restoreScript = script
        running = true
        status.text = if (target == null) "正在开始游戏…" else "正在恢复存档…"
        handler.post(poll)
    }
    private var running = false
    private lateinit var gameRoot: File
    private class AudioVoice(val player: MediaPlayer, val spoken: Boolean, val channel: Int, val character: Int) {
        var pan = 0
        var sourceChannels = 2
        var associatedPan = false
        var ready = false
        var startRequested = false
        var started = false
        var gain = 1f
        var scriptBase = 1000
        var sourceBase = 1000
        var bgmDuck: BgmDuckState? = null
        var starting = false
        var loopIdentity: AudioSourceIdentity? = null
        var volumeAdjusted = false
        var pendingSavedGain: AudioGainCheckpoint? = null
        var gainRamp: AudioGainRamp? = null
        var fade: ValueAnimator? = null
    }

    private val audioSlots = mutableMapOf<String, AudioVoice>()
    private val audioVoices = mutableSetOf<AudioVoice>()
    private val failedAudioLoops = mutableMapOf<String, Boolean>()
    private val registeredVoiceSlots = mutableMapOf<String, AudioSourceIdentity>()
    private val voiceOrdinals = mutableMapOf<String, Int>()
    private var bgmDuck = BgmDuckState(false, 1000)
    private val audioGainTick = object : Runnable {
        override fun run() {
            val now = android.os.SystemClock.elapsedRealtime()
            for (voice in audioVoices) {
                if (voice.gainRamp == null) continue
                sampleAudioGain(voice, now)
                if (voice.ready) applyVolume(voice)
            }
            if (foreground && audioVoices.any { it.gainRamp != null }) handler.postDelayed(this, 16L)
        }
    }
    private var foreground = false
    private var activityResumed = false
    private fun playInBackground() = settings.getBoolean("play_in_background", true)

    private fun defaultVolume(action: Int): Int = when (action) {
        310, 314 -> 500
        312, 316, 318, 324, 326 -> 800
        else -> 1000
    }

    private fun volumeSetting(action: Int): Int =
        settings.getInt("volume_$action", defaultVolume(action))

    private fun characterVolume(character: Int): Int =
        settings.getInt("voice_character_$character", volumeSetting(316))

    private fun applyVolume(voice: AudioVoice) {
        val channelBase = when (voice.channel) {
            316, 326 -> 1000
            else -> defaultVolume(voice.channel)
        }
        val channelVolume = if (voice.character == 0) volumeSetting(voice.channel)
            else characterVolume(voice.character)
        val gain = (voice.gain * (volumeSetting(308) / 1000f) *
            (channelVolume.toFloat() / channelBase)).coerceIn(0f, 1f)
        val pan = if (!voice.associatedPan || settings.getBoolean("enable_pan", true)) voice.pan.coerceIn(-1000, 1000) / 1000f else 0f
        if (voice.sourceChannels == 1) {
            voice.player.setVolume(gain * 0.5f * (1f - pan), gain * 0.5f * (1f + pan))
        } else voice.player.setVolume(gain, gain)
    }

    private fun sampleAudioGain(voice: AudioVoice, now: Long) {
        val ramp = voice.gainRamp ?: return
        voice.gain = ramp.gainAt(now) / 1000f
        if (ramp.elapsed(now) >= ramp.durationMs) {
            voice.gainRamp = null
            voice.sourceBase = ramp.target
        }
    }

    private fun updateAudioGain(event: String) {
        val fields = event.split('\t')
        val slot = fields[1]
        val scriptBase = fields[2].toInt()
        val duration = fields[3].toLong()
        if (restorePc != null) {
            if (restoredSounds[slot]?.split('\t')?.get(5) == "-1") replayedGainBases[slot] = scriptBase
            return
        }
        val voice = audioSlots[slot]
        if (voice == null) {
            if (slot in failedAudioLoops) failedAudioLoops[slot] = true
            return
        }
        check(voice.loopIdentity != null) { "脚本音量调整不支持非循环音源：$slot" }
        voice.volumeAdjusted = true
        voice.scriptBase = scriptBase
        val target = voice.bgmDuck?.target(scriptBase) ?: scriptBase
        requestAudioGain(voice, target, duration)
        android.util.Log.d("AdvHDAudio", "volume slot=$slot base=${voice.gainRamp?.base ?: voice.sourceBase} target=$target duration_ms=$duration")
    }

    private fun requestAudioGain(voice: AudioVoice, target: Int, duration: Long) {
        val now = android.os.SystemClock.elapsedRealtime()
        resumeSavedAudioGain(voice, now)
        if (voice.starting || duration == 0L) {
            voice.gainRamp = null
            voice.sourceBase = target
            val fraction = voice.fade?.animatedFraction ?: 0f
            voice.gain = if (!voice.starting) target / 1000f
                else if (voice.fade != null) (fraction * target).toInt() / 1000f
                else if (voice.gain == 0f) 0f else target / 1000f
            if (voice.ready) applyVolume(voice)
        } else {
            val base = voice.gainRamp?.baseForRetarget(now, duration) ?: voice.sourceBase
            voice.gainRamp = AudioGainRamp(base, target, duration, now)
            voice.gain = base / 1000f
            handler.removeCallbacks(audioGainTick)
            if (foreground) audioGainTick.run()
        }
    }

    private fun resumeSavedAudioGain(voice: AudioVoice, now: Long) {
        val saved = voice.pendingSavedGain ?: return
        voice.pendingSavedGain = null
        val target = voice.bgmDuck?.target(saved.scriptBase) ?: saved.scriptBase
        voice.sourceBase = saved.restoredBase(target)
        voice.gain = voice.sourceBase / 1000f
        voice.gainRamp = saved.restore(now, target)
    }

    private fun captureAudioGain(): String {
        val now = android.os.SystemClock.elapsedRealtime()
        val gains = audioSlots.filterValues(::tracksAudioGain).mapValues { (_, voice) ->
            val saved = voice.pendingSavedGain
            val target = voice.bgmDuck?.target(voice.scriptBase) ?: voice.scriptBase
            val base = saved?.restoredBase(target) ?: voice.sourceBase
            val ramp = saved?.restore(now, target) ?: voice.gainRamp
            AudioGainCheckpoint.sample(checkNotNull(voice.loopIdentity), base, ramp, now,
                voice.scriptBase, voice.bgmDuck, voice.volumeAdjusted)
        }
        return AudioSceneCheckpoint(bgmDuck, registeredVoiceSlots, gains).encode()
    }

    private fun tracksAudioGain(voice: AudioVoice): Boolean =
        voice.volumeAdjusted || (voice.loopIdentity != null && voice.bgmDuck != null && !voice.starting &&
            (voice.bgmDuck?.active == true || voice.gainRamp != null || voice.pendingSavedGain != null))

    private fun playRestoredSounds() {
        val saved = restoredAudio
        val gains = saved?.gains.orEmpty()
        val explicit = gains.filterValues { it.explicit }.mapValues { (_, gain) -> gain.scriptBase }
        check(replayedGainBases == explicit) {
            "读档音量状态缺失或脚本值不符：脚本=$replayedGainBases 存档=$explicit"
        }
        for ((slot, gain) in gains) {
            val fields = checkNotNull(restoredSounds[slot]).split('\t')
            check(fields[5] == "-1" && AudioSourceIdentity.fromPlay(fields, loopOrdinals.getValue(slot)) == gain.audio) {
                "读档音量音源身份不符：$slot"
            }
        }
        val sounds = restoredSounds.toMap()
        val replayedVoices = mutableMapOf<String, AudioSourceIdentity>()
        for ((slot, event) in sounds) {
            val fields = event.split('\t')
            if (fields[2] == "Voice.arc") {
                replayedVoices[slot] = AudioSourceIdentity.fromPlay(fields, voiceOrdinals.getValue(slot))
            }
        }
        val voices = saved?.voices ?: replayedVoices
        for ((slot, voice) in voices) {
            check(replayedVoices[slot] == voice) { "读档语音音源身份不符：$slot" }
        }
        val rate = volumeSetting(318)
        bgmDuck = BgmDuckState(rate != 1000 && (saved?.duck?.active ?: voices.isNotEmpty()), rate)
        restoredSounds.clear()
        replayedGainBases.clear()
        restoredAudio = null
        for ((slot, sound) in sounds) {
            if (slot !in replayedVoices || slot in voices) playAudio(sound, restored = true, savedGain = gains[slot])
        }
        registeredVoiceSlots.putAll(voices)
    }

    private fun updateAudioPan(event: String) {
        val fields = event.split('\t')
        val slot = fields[1]
        val associated = fields[3] == "1"
        fun appliedPan(wasAssociated: Boolean): Int =
            if (wasAssociated && !associated && !settings.getBoolean("enable_pan", true)) 0 else fields[2].toInt()
        audioSlots[slot]?.let { voice ->
            voice.pan = appliedPan(voice.associatedPan)
            voice.associatedPan = associated
            if (voice.ready) applyVolume(voice)
        }
        fun updateSaved(saved: String): String {
            val old = saved.split('\t').toMutableList()
            old[9] = appliedPan(old[11] == "1").toString()
            old[11] = fields[3]
            return old.joinToString("\t")
        }
        restoredSounds[slot]?.let { restoredSounds[slot] = updateSaved(it) }
        lastVoiceEvent?.let { if (it.split('\t')[1] == slot) lastVoiceEvent = updateSaved(it) }
    }

    private fun setBgmDuck(active: Boolean) {
        val duck = BgmDuckState(active, volumeSetting(318))
        if (bgmDuck == duck) return
        bgmDuck = duck
        for ((slot, voice) in audioSlots) {
            val previous = voice.bgmDuck ?: continue
            val duration = duck.transitionMs(previous, voice.starting) ?: continue
            val target = duck.target(voice.scriptBase)
            requestAudioGain(voice, target, duration)
            voice.bgmDuck = duck
            android.util.Log.d("AdvHDAudio", "duck slot=$slot active=${duck.active} rate=${duck.rate} target=$target duration_ms=$duration")
        }
    }

    private fun refreshBgmCut() {
        if (registeredVoiceSlots.isNotEmpty()) setBgmDuck(volumeSetting(318) != 1000)
    }

    private fun movieVolume(): Float = (volumeSetting(308) / 1000f) * (volumeSetting(314) / 1000f)

    private fun startVoiceIfForeground(voice: AudioVoice) {
        voice.startRequested = true
        if (foreground) {
            voice.player.start()
            voice.started = true
        }
    }

    private fun releaseVoice(voice: AudioVoice) {
        val fade = voice.fade
        voice.fade = null
        voice.gainRamp = null
        val slot = audioSlots.entries.firstOrNull { it.value === voice }?.key
        if (slot != null) {
            audioSlots.remove(slot)
            registeredVoiceSlots.remove(slot)
        }
        audioVoices.remove(voice)
        fade?.cancel()
        voice.player.release()
    }

    private fun releaseAudio() {
        handler.removeCallbacks(audioGainTick)
        audioVoices.toList().forEach(::releaseVoice)
    }

    private fun audioPlaybackFailed(slot: String, voice: AudioVoice, what: Int, extra: Int) {
        val current = audioSlots[slot] === voice
        if (current && voice.loopIdentity != null) {
            failedAudioLoops[slot] = tracksAudioGain(voice)
        }
        releaseVoice(voice)
        if (current) status.text = "音频播放失败（$what/$extra）"
    }

    private fun playScriptAudio(event: String) {
        val fields = event.split('\t')
        val slot = fields[1]
        val voice = if (fields[2] == "Voice.arc") {
            val ordinal = (voiceOrdinals[slot] ?: 0) + 1
            voiceOrdinals[slot] = ordinal
            AudioSourceIdentity.fromPlay(fields, ordinal)
        } else null
        playAudio(event)
        if (restorePc != null) return
        if (voice != null) registeredVoiceSlots[slot] = voice
        if ((fields[2] == "Voice.arc" || fields[2] == "Se.arc") && volumeSetting(318) != 1000) {
            setBgmDuck(true)
        }
    }

    private fun playAudio(event: String, systemCue: Boolean = false, previewCharacter: Int = 0,
                          restored: Boolean = false, savedGain: AudioGainCheckpoint? = null) {
        val fields = event.split('\t')
        val slot = fields[1]
        val archive = fields[2]
        val music = archive == "Bgm.arc"
        val repeats = fields[5].toInt()
        if (!systemCue) failedAudioLoops.remove(slot)
        if (repeats == -1 && !systemCue && !restored) {
            loopOrdinals[slot] = (loopOrdinals[slot] ?: 0) + 1
        }
        if (!systemCue && !restored && restorePc != null) {
            restoredSounds.remove(slot)
            replayedGainBases.remove(slot)
            if (music || archive == "Voice.arc" || repeats == -1) {
                restoredSounds[slot] = event
            }
            return
        }
        audioSlots[slot]?.let(::releaseVoice)
        val channel = when {
            music -> 310
            systemCue || slot == "systemse" -> 324
            archive == "Voice.arc" -> 316
            archive == "SysVoice.arc" -> 326
            archive == "Se.arc" -> 312
            else -> 0
        }
        val character = if (previewCharacter != 0) previewCharacter else if (channel == 316) nativeVoiceCharacter(slot) else 0
        val player = MediaPlayer()
        val voice = AudioVoice(player, archive == "Voice.arc", channel, character)
        val fadeTicks = if (savedGain == null) fields[7].toLong() else 0L
        val delayTicks = if (savedGain == null) fields[8].toLong() else 0L
        voice.loopIdentity = if (repeats == -1 && !systemCue) AudioSourceIdentity.fromPlay(fields, loopOrdinals.getValue(slot)) else null
        voice.scriptBase = savedGain?.scriptBase ?: fields[6].toInt()
        voice.bgmDuck = if (music) bgmDuck else null
        val target = voice.bgmDuck?.target(voice.scriptBase) ?: voice.scriptBase
        voice.sourceBase = savedGain?.restoredBase(target) ?: target
        voice.volumeAdjusted = savedGain?.explicit == true
        voice.pendingSavedGain = savedGain
        voice.starting = fadeTicks != 0L || delayTicks != 0L
        voice.gain = if (fadeTicks == 0L) voice.sourceBase / 1000f else 0f
        voice.pan = fields[9].toInt()
        voice.sourceChannels = fields[10].toInt()
        voice.associatedPan = fields[11] == "1"
        player.setOnPreparedListener {
            if (audioSlots[slot] !== voice) return@setOnPreparedListener
            voice.ready = true
            val now = android.os.SystemClock.elapsedRealtime()
            resumeSavedAudioGain(voice, now)
            sampleAudioGain(voice, now)
            applyVolume(voice)
            if (fadeTicks == 0L && delayTicks == 0L) {
                startVoiceIfForeground(voice)
            } else {
                val fade = ValueAnimator.ofFloat(0f, 1f).apply {
                    startDelay = delayTicks
                    duration = fadeTicks
                    interpolator = LinearInterpolator()
                    addListener(object : AnimatorListenerAdapter() {
                        override fun onAnimationStart(animation: Animator) {
                            if (voice.fade === animation) startVoiceIfForeground(voice)
                        }
                        override fun onAnimationEnd(animation: Animator) {
                            if (voice.fade === animation) {
                                voice.fade = null
                                voice.starting = false
                            }
                        }
                    })
                    addUpdateListener { animation ->
                        if (voice.fade !== animation) return@addUpdateListener
                        voice.gain = (animation.animatedFraction * voice.sourceBase).toInt() / 1000f
                        applyVolume(voice)
                    }
                }
                voice.fade = fade
                fade.start()
                if (!foreground) fade.pause()
            }
            if (voice.gainRamp != null && foreground) {
                handler.removeCallbacks(audioGainTick)
                audioGainTick.run()
            }
        }
        var remainingReplays = repeats
        player.setOnCompletionListener {
            if (remainingReplays > 0) {
                remainingReplays--
                android.util.Log.d("AdvHDAudio", "repeat slot=$slot remaining=$remainingReplays")
                startVoiceIfForeground(voice)
            } else {
                releaseVoice(voice)
            }
        }
        player.setOnErrorListener { _, what, extra ->
            audioPlaybackFailed(slot, voice, what, extra)
            true
        }
        try {
            player.setAudioAttributes(AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_GAME)
                .setContentType(if (music) AudioAttributes.CONTENT_TYPE_MUSIC else if (archive == "Voice.arc") AudioAttributes.CONTENT_TYPE_SPEECH else AudioAttributes.CONTENT_TYPE_SONIFICATION)
                .build())
            FileInputStream(File(gameRoot, archive)).use {
                player.setDataSource(it.fd, fields[3].toLong(), fields[4].toLong())
            }
            player.isLooping = repeats == -1
            player.prepareAsync()
        } catch (error: Exception) {
            player.release()
            throw error
        }
        audioSlots[slot] = voice
        audioVoices.add(voice)
        if (archive == "Voice.arc" && slot != "ConfTestVoice") {
            lastVoiceEvent = event
            messageMenu.invalidate()
        }
        android.util.Log.d("AdvHDAudio", "prepare slot=$slot archive=$archive offset=${fields[3]}")
    }

    private fun stopAudio(event: String) {
        val fields = event.split('\t')
        failedAudioLoops.remove(fields[1])
        registeredVoiceSlots.remove(fields[1])
        restoredSounds.remove(fields[1])
        replayedGainBases.remove(fields[1])
        val voice = audioSlots.remove(fields[1]) ?: return
        val fadeMillis = fields[2].toLong()
        if (fadeMillis == 0L || !voice.started) {
            releaseVoice(voice)
            return
        }
        val now = android.os.SystemClock.elapsedRealtime()
        resumeSavedAudioGain(voice, now)
        // The device's start/stop envelope takes ownership of the source gain.
        voice.gainRamp?.let { ramp ->
            voice.sourceBase = ramp.target
            voice.gain = ramp.target / 1000f
            voice.gainRamp = null
        }
        val previousFade = voice.fade
        voice.fade = null
        voice.starting = false
        previousFade?.cancel()
        val fade = ValueAnimator.ofFloat(voice.gain, 0f).apply {
            duration = fadeMillis
            interpolator = LinearInterpolator()
            addUpdateListener { animation ->
                if (voice.fade !== animation) return@addUpdateListener
                voice.gain = animation.animatedValue as Float
                applyVolume(voice)
            }
            addListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(animation: Animator) {
                    if (voice.fade === animation) {
                        voice.fade = null
                        releaseVoice(voice)
                    }
                }
            })
        }
        voice.fade = fade
        fade.start()
        if (!foreground) fade.pause()
    }

    private fun nativeBitmap(pixels: IntArray): Bitmap =
        Bitmap.createBitmap(pixels, 2, pixels[0], pixels[0], pixels[1], Bitmap.Config.ARGB_8888)

    private fun applyNativeFrame(): IntArray {
        val pixels = nativeTakeFrame(frameScratch)
        frameScratch = pixels
        val current = background.drawable as? SceneFrameDrawable
        if (current != null && current.bitmap.width == pixels[0] && current.bitmap.height == pixels[1]) {
            current.update(pixels)
        } else {
            background.setImageDrawable(SceneFrameDrawable(resources, pixels))
        }
        restoreProfile?.let { it.framesApplied++ }
        return pixels
    }

    private fun clearCrossfade() {
        val active = crossfade
        crossfade = null
        active?.cancel()
        transitionOverlay.setImageDrawable(null)
    }

    private fun startCrossfade(duration: Long, delay: Long) {
        val capture = checkNotNull(capturedFrame) { "转场缺少捕获画面" }
        transitionOverlay.setImageBitmap(capture)
        transitionOverlay.alpha = 1f
        val animator = ValueAnimator.ofFloat(1f, 0f).apply {
            this.duration = duration
            startDelay = delay
            interpolator = LinearInterpolator()
            addUpdateListener { transitionOverlay.alpha = it.animatedValue as Float }
            addListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(animation: Animator) {
                    if (crossfade === animation) {
                        crossfade = null
                        transitionOverlay.setImageDrawable(null)
                    }
                }
            })
        }
        crossfade = animator
        animator.start()
        if (!foreground) animator.pause()
    }

    private fun showStoryChoices(event: String) {
        val fields = event.split('\t')
        val script = fields[1]
        val pc = fields[2].toInt()
        val autosave = fields[3].toBooleanStrict()
        val options = fields.drop(4).chunked(2)
        applyNativeFrame()
        if (!restoringJournal && restoreMarker == 0 && restorePc == pc && restoreScript == script) {
            finishRestore()
        }
        if (autosave) writeCheckpoint(201, pc, script, options.joinToString(" / ") { it[1] }, automatic = true)
        waitId = null
        animationWait = false
        animationWaitLegacy = false
        currentPc = null
        subtitle.isClickable = false
        saveButton.isEnabled = false
        choiceDialog = AlertDialog.Builder(this)
            .setTitle("选择剧情路线")
            .setItems(options.map { it[1] }.toTypedArray()) { _, index ->
                val release = when (playback) {
                    Playback.Automatic -> settings.getBoolean("release_auto_at_choice", false)
                    Playback.ReadOnly, Playback.SkipAll -> settings.getBoolean("release_skip_at_choice", false)
                    Playback.Manual -> false
                }
                if (release) playback = Playback.Manual
                val id = options[index][0].toInt()
                val choice = "$script:$pc:$id"
                choiceHistory = choiceHistory.trimEnd().let { if (it.isEmpty()) choice else "$it\n$choice" }
                nativeChoose(pc, id)
                choiceDialog = null
            }
            .setCancelable(false)
            .showWithMouse()
    }

    private fun returnToPreviousChoice() {
        if (dataActionsDisabled) return
        val history = choiceHistory.trimEnd().lines()
        val choice = history.last().split(':')
        val pc = choice.getOrNull(1)?.toIntOrNull() ?: return
        val script = choice[0]
        confirmAction(3, "返回上一个剧情选项？", "返回") {
            startStory(pc, script, history.dropLast(1).joinToString("\n"), 0, "", storyEntry, storyResources, null)
        }
    }

    private val poll = object : Runnable {
        private var batch: String? = null
        private var batchCursor = 0

        fun resetBatch() {
            batch = null
            batchCursor = 0
        }

        private fun nextEvent(): String {
            if (batch == null) {
                val event = nativePoll()
                if (!event.startsWith("EVENT_BATCH\t")) return event
                batch = event
                batchCursor = "EVENT_BATCH\t".length
            }
            val payload = checkNotNull(batch)
            val separator = payload.indexOf(':', batchCursor)
            check(separator >= batchCursor) { "Invalid native event batch length" }
            val length = payload.substring(batchCursor, separator).toInt()
            check(length > 0 && length <= payload.length - separator - 1) { "Invalid native event batch payload" }
            val start = separator + 1
            batchCursor = start + length
            val event = payload.substring(start, batchCursor)
            if (batchCursor == payload.length) resetBatch()
            return event
        }

        override fun run() {
            if (!running) return
            var hadEvent = false
            try {
                if (restorePc == null && bgmDuck.active && registeredVoiceSlots.isEmpty()) setBgmDuck(false)
                // A restore batch shares the exact live event handler. Yield
                // between events after 4 ms so input/cancellation stays responsive.
                val batchDeadline = android.os.SystemClock.elapsedRealtimeNanos() + 4_000_000L
                var drainMetadata: Boolean
                do {
                    val event = nextEvent()
                    hadEvent = event.isNotEmpty()
                    // These commands carry no frame or input boundary. Keep their
                    // order, but do not spend a whole display interval on each
                    // gain/pan/window update ahead of the corresponding image.
                    drainMetadata = when (event.substringBefore('\t')) {
                        "P", "AV", "WF", "N" -> true
                        else -> false
                    }
                    if (hadEvent) {
                        restoreProfile?.let { profile ->
                            val type = event.substringBefore('\t')
                            profile.events[type] = (profile.events[type] ?: 0) + 1
                        }
                        when (event.substringBefore('\t')) {
                            "CACHE_READY", "CACHE_ERROR", "SNAPSHOT_HIT", "SNAPSHOT_MISS", "CACHE_PRUNED" -> {
                                if (snapshotEvents.size == 256) snapshotEvents.removeAt(0)
                                snapshotEvents.add(event)
                                android.util.Log.d("AdvHDSnapshot", event)
                                if (event.startsWith("CACHE_READY\t")) pruneSnapshotCache()
                            }
                            "WF" -> {
                                val values = event.split('\t')
                                windowEffectOpen = values[1].toBooleanStrict()
                                windowEffectActive = values[2].toBooleanStrict()
                                for (i in 0..4) windowEffectAlphas[i] = values[4 + i].toFloat()
                                messageBackground.alpha = settings.getInt("dialogue_alpha", 204) / 255f * windowEffectAlphas[0]
                                messageMenu.alpha = windowEffectAlphas[1]
                                messageMenu.isEnabled = windowEffectOpen
                                subtitle.alpha = windowEffectAlphas[2]
                                speaker.alpha = windowEffectAlphas[3]
                                if (!dialogueHidden) {
                                    showMessageBackground(true)
                                    subtitle.visibility = android.view.View.VISIBLE
                                }
                                if (values[3].toBooleanStrict()) speaker.visibility = android.view.View.INVISIBLE
                                android.util.Log.d("AdvHDWindow", event)
                            }
                            "HOST_STATE" -> installHostState(event)
                            "A" -> playScriptAudio(event)
                            "AV" -> updateAudioGain(event)
                            "P" -> updateAudioPan(event)
                            "N" -> {
                                currentSpeaker = event.substringAfter('\t')
                                speaker.alpha = 1f
                                if (restorePc == null) {
                                    speaker.text = currentSpeaker
                                    speaker.visibility = if (dialogueHidden || currentSpeaker.isEmpty()) android.view.View.GONE else android.view.View.VISIBLE
                                }
                            }
                            "F" -> stopAudio(event)
                            "H" -> dialogueHistory.add(event.substringAfter('\t'))
                            "VC" -> {
                                lastVoiceEvent = null
                                messageMenu.invalidate()
                            }
                            "I" -> {
                                dialogueHistory.clear()
                                currentSpeaker = ""
                            }
                            "J" -> {
                                finishTextReveal()
                                subtitle.text = ""
                            }
                            "B" -> {
                                val fields = event.split('\t')
                                val script = fields[1]
                                val pc = fields[2].toInt()
                                val autosave = fields[3].toBooleanStrict()
                                val marker = fields[4].toInt()
                                clearCrossfade()
                                applyNativeFrame()
                                checkpointMarkerIdentity = ""
                                if (fields.size == 7) {
                                    sessionRequiresJournal = fields[5].toBooleanStrict()
                                    checkpointJournal = fields[6]
                                    checkpointMarkerIdentity = "$script:$pc:${fields[4]}"
                                    checkpointImage = if (checkpointRequiresJournal && checkpointJournal.isNotEmpty())
                                        (background.drawable as BitmapDrawable).bitmap.copy(Bitmap.Config.ARGB_8888, false) else null
                                    callbackCheckpointBlocked = checkpointRequiresJournal && checkpointJournal.isEmpty()
                                }
                                if (!restoringJournal && restoreMarker == marker && restorePc == pc && restoreScript == script) {
                                    finishRestore()
                                }
                                if (autosave) {
                                    writeCheckpoint(201, pc, script, "自动存档 · $script PC$pc", automatic = true, marker = marker)
                                }
                                android.util.Log.d("AdvHDSave", "Automatic marker script=$script pc=$pc save=${fields[3]}")
                            }
                            "K" -> showStoryChoices(event)
                            "C" -> capturedFrame = nativeBitmap(nativeTakeFrame(null))
                            "VCANCEL" -> {
                                clearCrossfade()
                                capturedFrame = null
                            }
                            "M" -> {
                                val fields = event.split('\t')
                                val pc = fields[1]
                                val started = android.os.SystemClock.elapsedRealtimeNanos()
                                // Motion hashes are diagnostic only; avoid a full-frame scan
                                // on every UI update. Published picture/text boundaries retain hashes.
                                applyNativeFrame()
                                android.util.Log.d("AdvHDFrame", "motion pc=$pc")
                                if (fields.size >= 3) {
                                    val applyUs = (android.os.SystemClock.elapsedRealtimeNanos() - started) / 1000
                                    val logicalTime = if (fields.size == 4) " logical_ms=${fields[3]}" else ""
                                    android.util.Log.d("AdvHDPerf", "pc=$pc render_us=${fields[2]} apply_us=$applyUs$logicalTime")
                                }
                                val label = "演出 · PC $pc"
                                if (waitId == null && status.text != label) status.text = label
                            }
                            "V" -> {
                                val fields = event.split('\t')
                                clearCrossfade()
                                val pixels = applyNativeFrame().contentHashCode()
                                android.util.Log.d("AdvHDFrame", "picture pc=${fields[1]} pixels=$pixels")
                                val duration = fields[2].toLong()
                                if (duration != 0L) startCrossfade(nativeEffectDuration(duration), nativeEffectDuration(fields[3].toLong()))
                                if (!parallelTextDisplayed || waitId == null) {
                                    finishTextReveal()
                                    subtitle.text = ""
                                    subtitle.visibility = android.view.View.INVISIBLE
                                    showMessageBackground(false)
                                    speaker.visibility = android.view.View.GONE
                                }
                                status.text = "演出 · PC ${fields[1]}"
                            }
                            "T" -> {
                                consumedPhaseWaitId = null
                                consumedPhaseEpoch = null
                                animationWait = false
                                animationWaitLegacy = false
                                invalidateJournalBoundary()
                                val fields = event.split('\t', limit = 8)
                                val pc = fields[2].toInt()
                                dialogueHistory.add(if (currentSpeaker.isEmpty()) fields[7] else "$currentSpeaker\n${fields[7]}")
                                val script = fields[4]
                                val target = restorePc
                                val profile = restoreProfile
                                val profileTargetText = target != null && pc == target && script == restoreScript && restoreMarker == 0 &&
                                    profile?.targetTextReceived == false
                                if (profileTargetText) {
                                    profile?.targetTextReceived = true
                                    profileRestoreStage("target_t_received", "script=$script pc=$pc")
                                }
                                if (!restoringJournal && target != null && (restoreMarker != 0 || pc != target || script != restoreScript)) {
                                    check(fields[3].toBooleanStrict()) { "存档位置与当前脚本不匹配" }
                                    nativeAdvance(fields[1].toLong())
                                    handler.post(this)
                                    return
                                }
                                if (speaker.text.toString() != currentSpeaker) speaker.text = currentSpeaker
                                currentPc = pc
                                currentScript = script
                                noteDisplayedPage(pc)
                                applyDialogueSettings()
                                clearCrossfade()
                                val pixels = applyNativeFrame()
                                if (profileTargetText) profileRestoreStage("target_frame_applied", "actual_display=false")
                                val pixelHash = pixels.contentHashCode()
                                android.util.Log.d("AdvHDFrame", "pc=$pc pixels=$pixelHash script=$script")
                                showDialogueText(styleDialogueText(fields[7], fields[6]), target != null)
                                subtitle.visibility = if (dialogueHidden) android.view.View.INVISIBLE else android.view.View.VISIBLE
                                showMessageBackground(!dialogueHidden)
                                speaker.visibility = if (dialogueHidden || speaker.text.isEmpty()) android.view.View.GONE else android.view.View.VISIBLE
                                waitId = if (fields[3].toBooleanStrict()) fields[1].toLong() else null
                                status.text = "真实脚本 · PC ${fields[2]} · " +
                                    (if (script != "CO_01") "$script · " else "") +
                                    if (waitId != null) "点击字幕继续" else "当前片段已结束"
                                subtitle.isClickable = waitId != null
                                parallelTextDisplayed = fields[5].toBooleanStrict()
                                saveButton.isEnabled = !dataActionsDisabled && !parallelCheckpointBlocked && !callbackCheckpointBlocked
                                messageMenu.invalidate()
                                if (!restoringJournal && target != null) finishRestore()
                                scheduleAutomaticAdvance()
                            }
                            "G" -> {
                                val fields = event.split('\t')
                                gesturesDisabled = fields[1].toBooleanStrict()
                                dataActionsDisabled = fields[2].toBooleanStrict()
                                saveButton.isEnabled = !dataActionsDisabled && waitId != null && !parallelCheckpointBlocked && !callbackCheckpointBlocked
                                loadButton.isEnabled = !dataActionsDisabled
                                messageMenu.invalidate()
                            }
                            "L" -> {
                                callbackRequiresJournal = !event.substringAfter('\t').toBooleanStrict()
                                callbackCheckpointBlocked = checkpointRequiresJournal && checkpointJournal.isEmpty()
                                saveButton.isEnabled = !dataActionsDisabled && waitId != null && !parallelCheckpointBlocked && !callbackCheckpointBlocked
                                messageMenu.invalidate()
                            }
                            "W" -> {
                                consumedPhaseWaitId = null
                                consumedPhaseEpoch = null
                                animationWait = false
                                animationWaitLegacy = false
                                invalidateJournalBoundary()
                                applyNativeFrame()
                                val fields = event.split('\t')
                                finishTextReveal()
                                if (fields[2].toBooleanStrict()) subtitle.text = ""
                                waitId = fields[1].toLong()
                                subtitle.visibility = if (dialogueHidden) android.view.View.INVISIBLE else android.view.View.VISIBLE
                                subtitle.isClickable = true
                                saveButton.isEnabled = !dataActionsDisabled && !parallelCheckpointBlocked && !callbackCheckpointBlocked
                                status.text = "真实脚本 · PC $currentPc · 点击字幕继续"
                                messageMenu.invalidate()
                                scheduleAutomaticAdvance()
                            }
                            "Z" -> {
                                consumedPhaseWaitId = null
                                consumedPhaseEpoch = null
                                val fields = event.split('\t')
                                animationWait = true
                                animationWaitLegacy = !fields[4].toBooleanStrict()
                                invalidateJournalBoundary()
                                finishTextReveal()
                                clearCrossfade()
                                applyNativeFrame()
                                waitId = fields[1].toLong()
                                currentPc = fields[2].toInt()
                                currentScript = fields[3]
                                parallelTextDisplayed = false
                                subtitle.text = ""
                                subtitle.visibility = android.view.View.INVISIBLE
                                subtitle.isClickable = false
                                speaker.visibility = android.view.View.GONE
                                showMessageBackground(false)
                                handler.removeCallbacks(automaticAdvance)
                                saveButton.isEnabled = false
                                status.text = "动画等待 · PC $currentPc · 点击画面继续" +
                                    if (animationWaitLegacy) "（旧版存档路径，此处不可存档）" else ""
                                messageMenu.invalidate()
                            }
                            "Z-" -> {
                                val id = event.substringAfter('\t').toLong()
                                if (animationWait && waitId == id) {
                                    animationWait = false
                                    animationWaitLegacy = false
                                    waitId = null
                                    invalidateJournalBoundary()
                                    saveButton.isEnabled = false
                                    messageMenu.invalidate()
                                    status.text = "正在继续演出…"
                                }
                            }
                            "RESOURCE" -> storyResources = event.substringAfter('\t')
                            "GAL" -> recordGalleryFlags(event.substringAfter('\t').split(',').filter { it.isNotEmpty() })
                            "Y" -> {
                                status.text = "正在校验游戏资源… ${event.substringAfter('\t')}%"
                            }
                            "RP" -> if (restorePc != null) {
                                status.text = "正在恢复存档… 已重建 ${event.substringAfter('\t')} 页剧情"
                            }
                            "S" -> {
                                checkpointMarkerIdentity = ""
                                val fields = event.split('\t', limit = 4)
                                sessionRequiresJournal = fields[2].toBooleanStrict()
                                checkpointJournal = fields[3]
                                checkpointImage = if (checkpointRequiresJournal && checkpointJournal.isNotEmpty())
                                    (background.drawable as BitmapDrawable).bitmap.copy(Bitmap.Config.ARGB_8888, false) else null
                                callbackCheckpointBlocked = checkpointRequiresJournal && checkpointJournal.isEmpty()
                                saveButton.isEnabled = waitId != null && !dataActionsDisabled && !parallelCheckpointBlocked && !callbackCheckpointBlocked
                                messageMenu.invalidate()
                            }
                            "PS" -> {
                                val fields = event.split('\t')
                                val id = fields[1].toLong()
                                val available = fields[2].toBooleanStrict()
                                val epoch = if (available) fields[3].toLong() else null
                                if (acceptPhasePublication(waitId, phaseCheckpointEpoch,
                                        consumedPhaseWaitId, consumedPhaseEpoch, id, epoch)) {
                                    check(checkpointRequiresJournal && checkpointJournal.isNotEmpty() && checkpointImage != null) { "并行存档缺少完整发布状态" }
                                    parallelCheckpointPublished = true
                                    parallelPhaseAvailable = available
                                    phaseCheckpointEpoch = epoch
                                    saveButton.isEnabled = !dataActionsDisabled && !callbackCheckpointBlocked
                                    messageMenu.invalidate()
                                } else {
                                    android.util.Log.d("AdvHDInput", "Expired phase publication ignored id=$id epoch=$epoch after consumed wait")
                                }
                            }
                            "PE" -> {
                                val id = event.substringAfter('\t').toLong()
                                if (!animationWait && waitId == id) {
                                    invalidateJournalBoundary()
                                    callbackCheckpointBlocked = true
                                    saveButton.isEnabled = false
                                    messageMenu.invalidate()
                                }
                            }
                            "PF" -> {
                                val fields = event.split('\t', limit = 5)
                                val id = fields[1].toLong()
                                val slot = fields[2].toInt()
                                val epoch = fields[3].toLong()
                                check(waitId == id) { "演出存档与当前等待不匹配" }
                                applyNativeFrame()
                                checkpointMarkerIdentity = ""
                                checkpointJournal = fields[4]
                                sessionRequiresJournal = true
                                checkpointImage = (background.drawable as BitmapDrawable).bitmap.copy(Bitmap.Config.ARGB_8888, false)
                                callbackCheckpointBlocked = false
                                parallelCheckpointPublished = true
                                parallelPhaseAvailable = true
                                phaseCheckpointEpoch = epoch
                                if (slot >= 0) {
                                    val request = checkNotNull(pendingPhaseSave) { "演出存档缺少对应请求" }
                                    check(request.id == id && request.epoch == epoch && request.slot == slot && request.pc == currentPc && request.script == currentScript) { "演出存档请求身份不匹配" }
                                    pendingPhaseSave = null
                                    writeCheckpoint(slot, request.pc, request.script, request.preview, automatic = false)
                                    refreshSettingsData?.invoke()
                                }
                                saveButton.isEnabled = !dataActionsDisabled && waitId != null
                                messageMenu.invalidate()
                                postPhaseAdvance(id, epoch)
                            }
                            "PX" -> {
                                val fields = event.split('\t')
                                val slot = fields[1].toInt()
                                val epoch = fields[2].toLong()
                                val request = pendingPhaseSave
                                if (request?.slot == slot && request.epoch == epoch) {
                                    pendingPhaseSave = null
                                    status.text = "当前演出状态无法保存，请稍后重试"
                                    saveButton.isEnabled = waitId != null && !dataActionsDisabled && !parallelCheckpointBlocked && !callbackCheckpointBlocked
                                    postPhaseAdvance(request.id, request.epoch)
                                }
                            }
                            "O" -> {
                                finishRestore()
                                scheduleAutomaticAdvance()
                            }
                            "Q" -> {
                                try {
                                    val player = MoviePlayback(handler)
                                    player.foreground = foreground
                                    player.prepare(File(gameRoot, event.substringAfter('\t')))
                                    player.volume = movieVolume()
                                    movie = player
                                    nativeMovieResult(null, null)
                                } catch (error: Exception) {
                                    nativeMovieResult(null, error.message ?: "影片准备失败")
                                } catch (error: UnsatisfiedLinkError) {
                                    nativeMovieResult(null, "当前 APK 缺少影片解码器")
                                }
                            }
                            "U" -> {
                                val fields = event.split('\t')
                                val presentMovie = !fields[3].toBooleanStrict()
                                clearCrossfade()
                                subtitle.visibility = android.view.View.INVISIBLE
                                speaker.visibility = android.view.View.GONE
                                showMessageBackground(false)
                                saveButton.isEnabled = false
                                loadButton.isEnabled = false
                                if (presentMovie) status.text = "影片播放 · PC ${fields[1]}"
                                checkNotNull(movie).start(presentMovie,
                                    { bitmap -> background.setImageBitmap(bitmap) },
                                    { pixels, error ->
                                        movie = null
                                        loadButton.isEnabled = !dataActionsDisabled
                                        nativeMovieResult(pixels, error)
                                    }
                                )
                            }
                            "RG" -> {
                                check(restorePc == null) { "读档未到达存档位置即返回场景回想" }
                                val returnedTitle = nativeBitmap(nativeTakeFrame(null))
                                clearOpening()
                                titleBackground = returnedTitle
                                showTitleWithMusic(false)
                                showGallery(true)
                                status.text = "AdvHD · 场景回想"
                                return
                            }
                            "R" -> {
                                check(restorePc == null) { "读档未到达存档位置即返回标题" }
                                val returnedTitle = nativeBitmap(nativeTakeFrame(null))
                                val annaCompleted = event.substringAfter('\t').toBooleanStrict()
                                if (annaCompleted) saves.edit().putBoolean(annaCompletionKey(), true).apply()
                                clearOpening()
                                titleBackground = returnedTitle
                                showTitle()
                                status.text = "AdvHD · 标题"
                                return
                            }
                            "D", "E" -> {
                                finishRestoreProfile("native_terminated")
                                val failedRestore = restorePc != null
                                if (event.startsWith("E") || failedRestore) releaseAudio()
                                if (failedRestore) {
                                    saveButton.isEnabled = false
                                    stopOwnedSession()
                                }
                                val message = event.substringAfter('\t')
                                status.text = if (failedRestore && event.startsWith("D")) "读档未到达存档位置：$message" else message
                                running = false
                                waitId = null
                                subtitle.isClickable = false
                            }
                            else -> error("Unknown native event")
                        }
                    }
                } while (running && (batch != null || drainMetadata) && android.os.SystemClock.elapsedRealtimeNanos() < batchDeadline)
            } catch (e: Exception) {
                resetBatch()
                finishRestoreProfile("poll_failed")
                status.text = "运行失败：${e.message}"
                saveButton.isEnabled = false
                running = false
                waitId = null
                subtitle.isClickable = false
                releaseAudio()
                stopOwnedSession()
            }
            if (running) {
                if (restorePc != null && hadEvent) handler.post(this)
                else schedulePoll()
            }
        }
    }

    private val pollFrame = Choreographer.FrameCallback { poll.run() }

    private fun schedulePoll() {
        if (!running) return
        if (restorePc == null && foreground) Choreographer.getInstance().postFrameCallback(pollFrame)
        // The bounded native queue may refill just after an empty poll. During
        // foreground recovery, a 10 ms retry stalls the worker at thousands of
        // historical boundaries. Live rendering remains vsync-driven.
        else handler.postDelayed(poll, if (restorePc != null && foreground) 1 else 50)
    }

    private fun cancelPoll() {
        handler.removeCallbacks(poll)
        Choreographer.getInstance().removeFrameCallback(pollFrame)
    }
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val layout = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(32, 24, 32, 24)
            setBackgroundColor(Color.rgb(22, 26, 35))
        }
        status = TextView(this).apply {
            text = "AdvHD · 开场"
            setTextColor(Color.LTGRAY)
            textSize = 16f
        }
        gameRoot = File(requireNotNull(getExternalFilesDir(null)), "game")
        if (settings.all.isEmpty() && File(gameRoot, "Script.arc").isFile) persistOriginalDefaults()
        virtualMouse = AppMouseCursor(this, { settings.getBoolean("mouse_auto_move", true) }, ::showPointer)
        val start = Button(this).apply { text = "开始游戏" }
        val next = Button(this).apply {
            text = "继续剧情"
            setOnClickListener { if (waitId != null) subtitle.performClick() }
        }
        saveButton = Button(this).apply {
            text = "存档"
            isEnabled = false
            isSoundEffectsEnabled = false
            setOnClickListener { saveCheckpoint(1) }
        }
        loadButton = Button(this).apply {
            text = "读档"
            isEnabled = checkpointPc(1) != null
            isSoundEffectsEnabled = false
            setOnClickListener { loadCheckpoint(1) }
        }
        val slots = Button(this).apply {
            text = "菜单"
            setOnClickListener {
                val actions = buildList {
                    if (saveButton.isEnabled) add("存档")
                    add("读档")
                    add("设置")
                    if (currentPc != null && restorePc == null) {
                        add("剧情回看")
                        if (waitId != null) {
                            if (playback == Playback.Manual) {
                                add("自动播放")
                                add("已读自动继续")
                            } else {
                                add("停止自动播放")
                            }
                        }
                        add(if (dialogueHidden) "显示对话" else "隐藏对话")
                        add("返回开始画面")
                    }
                }
                AlertDialog.Builder(this@MainActivity).setItems(actions.toTypedArray()) { _, index ->
                    when (actions[index]) {
                        "存档" -> chooseCheckpoint(true)
                        "读档" -> chooseCheckpoint(false)
                        "设置" -> showSettings()
                        "自动播放", "已读自动继续", "停止自动播放" -> {
                            playback = when (actions[index]) {
                                "自动播放" -> Playback.Automatic
                                "已读自动继续" -> if (displayedWasSeen) Playback.ReadOnly else Playback.Manual
                                else -> Playback.Manual
                            }
                            scheduleAutomaticAdvance()
                        }
                        "剧情回看" -> AlertDialog.Builder(this@MainActivity)
                            .setTitle("剧情回看")
                            .setMessage(dialogueHistory.joinToString("\n\n"))
                            .setPositiveButton("关闭", null).showWithMouse()
                        "隐藏对话" -> {
                            dialogueHidden = true
                            subtitle.visibility = android.view.View.INVISIBLE
                            showMessageBackground(false)
                            speaker.visibility = android.view.View.INVISIBLE
                        }
                        "显示对话" -> {
                            dialogueHidden = false
                            subtitle.visibility = android.view.View.VISIBLE
                            showMessageBackground(true)
                            speaker.visibility = if (speaker.text.isEmpty()) android.view.View.GONE else android.view.View.VISIBLE
                        }
                        "返回开始画面" -> confirmAction(1, "返回开始画面？", "返回") {
                                clearOpening()
                                showTitle()
                                status.text = "AdvHD · 开场"
                            }
                    }
                }.showWithMouse()
            }
        }
        hostMenuButton = slots
        subtitle = OriginalTextView(this).apply {
            textSize = 24f
            setTextColor(Color.WHITE)
            gravity = Gravity.CENTER_VERTICAL
            setPadding(24, 16, 24, 16)
            setBackgroundColor(Color.argb(190, 22, 26, 35))
            contentDescription = "游戏字幕，完整显示后点击继续"
            setOnClickListener {
                if (settingsOpen || restoringJournal) return@setOnClickListener
                if (!animationWait && finishTextReveal()) {
                    scheduleAutomaticAdvance()
                    return@setOnClickListener
                }
                if (pendingPhaseSave != null) {
                    phaseAdvanceQueued = true
                    return@setOnClickListener
                }
                val id = waitId ?: return@setOnClickListener
                consumedPhaseWaitId = id
                consumedPhaseEpoch = phaseCheckpointEpoch
                android.util.Log.d("AdvHDInput", "${if (animationWait) "animation" else "subtitle"} advance id=$id pc=$currentPc script=$currentScript playback=$playback callback_checkpoint_blocked=$callbackCheckpointBlocked")
                val advancingAnimation = animationWait
                val legacyAnimation = animationWaitLegacy
                animationWait = false
                animationWaitLegacy = false
                invalidateJournalBoundary()
                waitId = null
                messageMenu.invalidate()
                this@MainActivity.handler.removeCallbacks(automaticAdvance)
                isClickable = false
                saveButton.isEnabled = false
                try {
                    if (advancingAnimation) nativeAdvanceAnimation(id) else nativeAdvance(id)
                    status.text = if (legacyAnimation) "旧版存档的动画输入后暂不可存档，请从新开局建立新版存档" else "正在执行下一句…"
                    if (legacyAnimation) android.widget.Toast.makeText(this@MainActivity, "旧版存档的动画输入后暂不可存档，请从新开局建立新版存档", android.widget.Toast.LENGTH_LONG).show()
                } catch (e: Exception) {
                    status.text = "输入失败：${e.message}"
                    running = false
                    stopOwnedSession()
                }
            }
            isClickable = false
        }
        start.setOnClickListener { startGame() }
        layout.addView(status, LinearLayout.LayoutParams(-1, -2))
        val menu = LinearLayout(this).apply {
            for (button in listOf(start, next, saveButton, loadButton, slots)) {
                addView(button, LinearLayout.LayoutParams(0, -2, 1f))
            }
        }
        layout.addView(menu, LinearLayout.LayoutParams(-1, -2))
        speaker = TextView(this).apply {
            gravity = Gravity.CENTER_HORIZONTAL
            setTextColor(Color.WHITE)
            textSize = 20f
            visibility = android.view.View.GONE
        }
        layout.addView(speaker, LinearLayout.LayoutParams(-1, -2))
        val scene = FrameLayout(this)
        sceneView = scene
        scene.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> applyAspectMode() }
        background = ImageView(this).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            contentDescription = "Rust 虚拟机当前场景"
            setOnClickListener { if (animationWait) subtitle.performClick() else scene.performClick() }
        }
        scene.addView(background, FrameLayout.LayoutParams(-1, -1))
        transitionOverlay = ImageView(this).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            importantForAccessibility = android.view.View.IMPORTANT_FOR_ACCESSIBILITY_NO
        }
        scene.addView(transitionOverlay, FrameLayout.LayoutParams(-1, -1))
        messageBackground = ImageView(this).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            visibility = android.view.View.INVISIBLE
            contentDescription = "原版对话框背景"
        }
        scene.addView(messageBackground, FrameLayout.LayoutParams(-1, -1))
        scene.addView(subtitle, FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
        messageMenu = OriginalMenu(this, { action ->
            when (action) {
                1, 5, 6 -> waitId != null && !gesturesDisabled
                2 -> waitId != null && !gesturesDisabled && (displayedWasSeen || settings.getBoolean("skip_all", false))
                3 -> waitId != null && !gesturesDisabled
                4 -> waitId != null && lastVoiceEvent != null
                7, 9 -> waitId != null && !dataActionsDisabled && !parallelCheckpointBlocked && !callbackCheckpointBlocked
                8 -> waitId != null && !dataActionsDisabled && checkpointPc(0) != null
                10 -> waitId != null && !dataActionsDisabled && (1..90).any { checkpointPc(it) != null }
                else -> false
            }
        }, ::messageAction).apply {
            contentDescription = "原版游戏内菜单"
            visibility = android.view.View.GONE
        }
        scene.addView(messageMenu, FrameLayout.LayoutParams(-1, -1))
        skipIndicator = ImageView(this).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            contentDescription = "原版跳过提示"
            visibility = android.view.View.GONE
        }
        scene.addView(skipIndicator, FrameLayout.LayoutParams(-1, -1))
        titleMenu = OriginalMenu(this, { action ->
            when (action) {
                100, 102, 103, 104 -> true
                101 -> checkpointPc(0) != null || (1..90).any { checkpointPc(it) != null }
                110 -> (1..90).any { checkpointPc(it) != null }
                else -> false
            }
        }, ::titleAction).apply {
            contentDescription = "原版标题按钮"
            visibility = android.view.View.GONE
        }
        scene.addView(titleMenu, FrameLayout.LayoutParams(-1, -1))
        scene.setOnClickListener {
            if (dialogueHidden) {
                dialogueHidden = false
                subtitle.visibility = android.view.View.VISIBLE
                showMessageBackground(true)
                speaker.visibility = if (speaker.text.isEmpty()) android.view.View.GONE else android.view.View.VISIBLE
            }
        }
        scene.isSoundEffectsEnabled = false
        if (File(gameRoot, "SysGraphic.arc").isFile) {
            try {
                messageBackground.setImageBitmap(nativeBitmap(nativeSystemArtwork(gameRoot.absolutePath, title = false)))
                originalTextStyle = nativeTextStyle(gameRoot.absolutePath)
                originalMessageBackground = true
                scene.addOnLayoutChangeListener { _, l, t, r, b, oldL, oldT, oldR, oldB ->
                    val width = r - l
                    val height = b - t
                    if (width != oldR - oldL || height != oldB - oldT) {
                        val scale = minOf(width / 1280f, height / 720f)
                        messageScale = scale
                        val left = (width - 1280 * scale) / 2f
                        val top = (height - 720 * scale) / 2f
                        subtitle.layoutParams = FrameLayout.LayoutParams(
                            (810 * scale).roundToInt(), (140 * scale).roundToInt(),
                            Gravity.TOP or Gravity.LEFT
                        ).apply {
                            leftMargin = (left + 195 * scale).roundToInt()
                            topMargin = (top + 570 * scale).roundToInt()
                        }
                        subtitle.setPadding((100 * scale).roundToInt(), (5 * scale).roundToInt(),
                            (20 * scale).roundToInt(), (5 * scale).roundToInt())
                        applyDialogueSettings()
                    }
                }
                subtitle.gravity = Gravity.TOP
                subtitle.includeFontPadding = false
            } catch (e: IllegalStateException) {
                status.text = "原版对话框加载失败：${e.message}"
            }
            try {
                titleBackground = nativeBitmap(nativeSystemArtwork(gameRoot.absolutePath, title = true))
                titleMenu.setArtwork(nativeMenu(gameRoot.absolutePath, title = true))
                messageMenu.setArtwork(nativeMenu(gameRoot.absolutePath, title = false))
                messageMenuReady = true
                menu.visibility = android.view.View.GONE
                showTitle()
                status.text = "AdvHD · 标题"
            } catch (e: IllegalStateException) {
                status.text = "原版标题画面加载失败：${e.message}"
            }
        }
        applyDialogueSettings()
        layout.addView(scene, LinearLayout.LayoutParams(-1, 0, 1f))
        setContentView(layout)
        virtualMouse.attach(window)
    }

    private fun showTitle() = showTitleWithMusic(true)

    private fun showTitleWithMusic(restartMusic: Boolean) {
        val title = titleBackground ?: return
        background.setImageBitmap(title)
        background.contentDescription = "原版标题画面"
        titleMenu.visibility = android.view.View.VISIBLE
        val entrance = try {
            nativeTitleEntrance(gameRoot.absolutePath, settings.getInt("effect_speed", 0)).split('\n', limit = 2)
        } catch (e: IllegalStateException) {
            android.util.Log.w("AdvHDMenu", "Title entrance unavailable", e)
            return
        }
        val durationMs = entrance[0].toLong()
        background.alpha = 0f
        titleMenu.alpha = 0f
        titleMenu.inputEnabled = false
        val animation = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = durationMs
            interpolator = LinearInterpolator()
            addUpdateListener {
                val opacity = it.animatedValue as Float
                background.alpha = opacity
                titleMenu.alpha = opacity
            }
            addListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(animator: Animator) {
                    titleEntrance = null
                    titleMenu.inputEnabled = true
                    titleMenu.invalidate()
                    android.util.Log.d("AdvHDMenu", "Title entrance ended")
                }
            })
        }
        titleEntrance = animation
        val observer = background.viewTreeObserver
        observer.addOnPreDrawListener(object : android.view.ViewTreeObserver.OnPreDrawListener {
            override fun onPreDraw(): Boolean {
                background.viewTreeObserver.removeOnPreDrawListener(this)
                // Submit the initial frame before spending the transition's time budget.
                background.postOnAnimation {
                    if (titleEntrance !== animation) return@postOnAnimation
                    try {
                        if (restartMusic) playAudio(entrance[1], systemCue = true)
                    } catch (e: java.io.IOException) {
                        android.util.Log.w("AdvHDMenu", "Title music could not be opened", e)
                    }
                    animation.start()
                    if (!foreground) animation.pause()
                    android.util.Log.d("AdvHDMenu", "Title entrance started durationMs=$durationMs")
                }
                return true
            }
        })
    }

    @Deprecated("Back opens the runtime menu while a game is active")
    override fun onBackPressed() {
        if (running && currentPc != null && messageMenuReady) hostMenuButton.performClick()
        else super.onBackPressed()
    }

    override fun dispatchGenericMotionEvent(event: android.view.MotionEvent): Boolean {
        if (event.actionMasked != android.view.MotionEvent.ACTION_BUTTON_PRESS ||
            event.actionButton != android.view.MotionEvent.BUTTON_SECONDARY ||
            !running || waitId == null || settingsOpen || gesturesDisabled) {
            return super.dispatchGenericMotionEvent(event)
        }
        when (settings.getInt("secondary_button", 0)) {
            0 -> if (dialogueHidden) {
                dialogueHidden = false
                subtitle.visibility = android.view.View.VISIBLE
                showMessageBackground(true)
                speaker.visibility = if (speaker.text.isEmpty()) android.view.View.GONE else android.view.View.VISIBLE
            } else messageAction(6)
            1 -> if (!dialogueHidden) messageAction(1)
            2 -> if (!dialogueHidden && !dataActionsDisabled && !parallelCheckpointBlocked && !callbackCheckpointBlocked) messageAction(9)
            3 -> if (!dialogueHidden && !dataActionsDisabled && (1..90).any { checkpointPc(it) != null }) messageAction(10)
        }
        return true
    }

    override fun dispatchTouchEvent(event: android.view.MotionEvent): Boolean {
        if (event.actionMasked == android.view.MotionEvent.ACTION_DOWN) {
            gestureStartX = event.x
            gestureStartY = event.y
            gestureStartedAt = android.os.SystemClock.uptimeMillis()
        }
        if (event.actionMasked != android.view.MotionEvent.ACTION_UP) {
            return super.dispatchTouchEvent(event)
        }
        val dx = event.x - gestureStartX
        val dy = event.y - gestureStartY
        val threshold = android.view.ViewConfiguration.get(this).scaledTouchSlop * 4
        if (maxOf(kotlin.math.abs(dx), kotlin.math.abs(dy)) < threshold) return super.dispatchTouchEvent(event)
        if (android.os.SystemClock.uptimeMillis() - gestureStartedAt < 300 || waitId == null ||
            gesturesDisabled || settingsOpen || settings.getBoolean("gesture_disabled", false)) {
            android.util.Log.d("AdvHDMenu", "Gesture blocked pc=$currentPc wait=$waitId scriptDisabled=$gesturesDisabled settingsOpen=$settingsOpen")
            return super.dispatchTouchEvent(event)
        }
        val direction = if (kotlin.math.abs(dx) > kotlin.math.abs(dy)) {
            if (dx > 0) 1 else 3
        } else if (dy > 0) 2 else 0
        val cancelled = android.view.MotionEvent.obtain(event)
        cancelled.action = android.view.MotionEvent.ACTION_CANCEL
        super.dispatchTouchEvent(cancelled)
        cancelled.recycle()
        val action = gestureAssignments()[direction]
        android.util.Log.d("AdvHDMenu", "Gesture direction=${direction + 1} action=$action")
        when (action) {
            0 -> messageAction(2)
            1 -> {
                playback = if (playback == Playback.SkipAll) Playback.Manual else Playback.SkipAll
                scheduleAutomaticAdvance()
            }
            2 -> messageAction(3)
            3 -> messageAction(5)
            4 -> messageAction(1)
            5 -> messageAction(7)
            6 -> if (checkpointPc(0) != null) messageAction(8)
            7 -> messageAction(9)
            8 -> messageAction(10)
            9 -> confirmStoryReturn()
            10 -> moveTaskToBack(true)
            12 -> if (dialogueHidden) {
                dialogueHidden = false
                subtitle.visibility = android.view.View.VISIBLE
                showMessageBackground(true)
                speaker.visibility = if (speaker.text.isEmpty()) android.view.View.GONE else android.view.View.VISIBLE
            } else messageAction(6)
            11 -> {
                settings.edit().putBoolean("fullscreen", !settings.getBoolean("fullscreen", false)).apply()
                applyFullscreen()
            }
            13 -> returnToPreviousChoice()
        }
        return true
    }

    override fun onResume() {
        super.onResume()
        activityResumed = true
        foreground = true
        cancelPoll()
        schedulePoll()
        if (ownsNativeSession) nativeForeground(!settingsOpen && confirmationDialog == null)
        movie?.foreground = true
        crossfade?.resume()
        titleEntrance?.resume()
        handler.removeCallbacks(audioGainTick)
        audioGainTick.run()
        for (voice in audioVoices.toList()) {
            if (voice.ready && voice.startRequested) startVoiceIfForeground(voice)
            voice.fade?.resume()
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) applyFullscreen()
        if (::subtitle.isInitialized) scheduleAutomaticAdvance()
    }

    override fun onPause() {
        activityResumed = false
        if (playInBackground() && !settingsOpen) {
            scheduleAutomaticAdvance()
            super.onPause()
            return
        }
        foreground = false
        cancelPoll()
        schedulePoll()
        if (ownsNativeSession) nativeForeground(false)
        movie?.foreground = false
        crossfade?.pause()
        titleEntrance?.pause()
        handler.removeCallbacks(automaticAdvance)
        handler.removeCallbacks(audioGainTick)
        for (voice in audioVoices) {
            voice.fade?.pause()
            if (voice.ready && voice.started) voice.player.pause()
        }
        super.onPause()
    }

    override fun onDestroy() {
        confirmationDialog?.dismiss()
        handler.removeCallbacks(hidePointer)
        if (::virtualMouse.isInitialized) virtualMouse.close()
        finishTextReveal()
        titleEntrance?.cancel()
        titleEntrance = null
        movie?.stop()
        releaseAudio()
        running = false
        cancelPoll()
        stopOwnedSession()
        handler.removeCallbacks(automaticAdvance)
        clearCrossfade()
        capturedFrame = null
        super.onDestroy()
    }
}
