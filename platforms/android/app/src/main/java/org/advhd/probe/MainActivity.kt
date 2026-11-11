package org.advhd.probe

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
class MainActivity : Activity() {
    companion object { init { System.loadLibrary("advhd_android_probe") } }
    private external fun nativeStart(root: String, script: String, restoreTo: Int, choices: String, foreground: Boolean)
    private external fun nativeChoose(pc: Int, id: Int)
    private external fun nativeForeground(foreground: Boolean)
    private external fun nativePoll(): String
    private external fun nativeTakeFrame(): IntArray
    private external fun nativeAdvance(id: Long)
    private external fun nativeStop()
    private external fun nativeMovieResult(pixels: IntArray?, error: String?)
    private external fun nativeSystemSound(root: String, cue: String): String
    private external fun nativeSystemArtwork(root: String, title: Boolean): IntArray
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var status: TextView
    private lateinit var subtitle: TextView
    private lateinit var speaker: TextView
    private lateinit var background: ImageView
    private var movie: MoviePlayback? = null
    private var titleBackground: Bitmap? = null
    private lateinit var transitionOverlay: ImageView
    private lateinit var messageBackground: ImageView
    private var originalMessageBackground = false
    private var messageScale = 1f
    private var capturedFrame: Bitmap? = null
    private var crossfade: ValueAnimator? = null
    private lateinit var saveButton: Button
    private lateinit var loadButton: Button
    private var waitId: Long? = null
    private var currentPc: Int? = null
    private var currentScript = "CO_01"
    private var restoreScript = "CO_01"
    private var choiceHistory = ""
    private var choiceDialog: AlertDialog? = null
    private var dialogueHidden = false
    private var dataActionsDisabled = false
    private var parallelTextDisplayed = false
    private var gesturesDisabled = false
    private var restorePc: Int? = null
    private val dialogueHistory = mutableListOf<String>()
    private var currentSpeaker = ""
    private val restoredSounds = mutableMapOf<String, String>()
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

    private enum class Playback { Manual, Automatic, ReadOnly }
    private var playback = Playback.Manual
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
                subtitle.performClick()
            }
        }
    }

    private fun mayAdvanceAutomatically(): Boolean =
        playback != Playback.Manual && foreground && hasWindowFocus() &&
            waitId != null && subtitle.visibility == android.view.View.VISIBLE &&
            (playback != Playback.ReadOnly || displayedWasSeen)

    private fun scheduleAutomaticAdvance() {
        handler.removeCallbacks(automaticAdvance)
        if (mayAdvanceAutomatically()) {
            val delay = if (playback == Playback.ReadOnly) 250 else settings.getInt("auto_seconds", 3) * 1000
            handler.postDelayed(automaticAdvance, delay.toLong())
        }
    }

    private fun showSettings() {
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
                    }.setNegativeButton("取消", null).show()
            }.setNegativeButton("关闭", null).show()
    }

    private fun applyDialogueSettings() {
        val size = settings.getInt("text_size", 24).toFloat()
        if (originalMessageBackground) {
            subtitle.setTextSize(TypedValue.COMPLEX_UNIT_PX, size * messageScale)
            subtitle.setShadowLayer(2 * messageScale, 0f, 0f, Color.BLACK)
        } else {
            subtitle.textSize = size
        }
        val alpha = settings.getInt("dialogue_alpha", 190)
        subtitle.setBackgroundColor(if (originalMessageBackground) Color.TRANSPARENT else Color.argb(alpha, 22, 26, 35))
        if (originalMessageBackground) messageBackground.alpha = alpha / 255f
    }

    private fun showMessageBackground(visible: Boolean) {
        messageBackground.visibility = if (originalMessageBackground && visible) {
            android.view.View.VISIBLE
        } else {
            android.view.View.INVISIBLE
        }
    }

    private fun noteDisplayedPage(pc: Int) {
        val key = if (currentScript == "CO_01") pc.toString() else "$currentScript@$pc"
        displayedWasSeen = key in seenPages
        if (seenPages.add(key)) {
            settings.edit().putString("seen_identity", seenIdentity)
                .putStringSet("seen_pages", seenPages.toSet()).apply()
        }
        if (playback == Playback.ReadOnly && !displayedWasSeen) playback = Playback.Manual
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

    private fun checkpointPc(slot: Int): Int? =
        saves.getInt(checkpointKey(slot, "pc"), -1).takeIf { it >= 0 }

    private fun saveCheckpoint(slot: Int) {
        if (dataActionsDisabled || parallelTextDisplayed) return
        val pc = currentPc ?: return
        val frame = (background.drawable as BitmapDrawable).bitmap
        val thumbnail = Bitmap.createScaledBitmap(frame, 160, 90, true)
        val jpeg = ByteArrayOutputStream()
        if (!thumbnail.compress(Bitmap.CompressFormat.JPEG, 80, jpeg)) {
            status.text = "无法生成存档缩略图"
            playSystemCue("error")
            return
        }
        val name = speaker.text.toString()
        val preview = if (name.isEmpty()) subtitle.text.toString() else "$name　${subtitle.text}"
        val saved = saves.edit()
            .putInt(checkpointKey(slot, "pc"), pc)
            .putString(checkpointKey(slot, "script"), currentScript)
            .putString(checkpointKey(slot, "choices"), choiceHistory)
            .putString(checkpointKey(slot, "sample"), sampleIdentity(pc, currentScript))
            .putLong(checkpointKey(slot, "date"), System.currentTimeMillis())
            .putString(checkpointKey(slot, "preview"), preview)
            .putString(checkpointKey(slot, "thumbnail"), Base64.encodeToString(jpeg.toByteArray(), Base64.NO_WRAP))
            .commit()
        loadButton.isEnabled = checkpointPc(1) != null
        status.text = if (saved) "已存档 · PC $pc" else "写入存档失败"
        playSystemCue(if (saved) "qsave" else "error")
    }

    private fun loadCheckpoint(slot: Int) {
        if (dataActionsDisabled) return
        val pc = checkpointPc(slot) ?: return
        val script = saves.getString(checkpointKey(slot, "script"), "CO_01") ?: "CO_01"
        val savedSample = saves.getString(checkpointKey(slot, "sample"), null)
        val beforeRouteArchive = script.startsWith("CO_") || script in setOf("ANNA_1_01", "ANNA_1_02", "ANNA_1_03")
        val matchesAddedRouteArchive = beforeRouteArchive && savedSample == sampleIdentity(pc, script, missingRouteArchive = true)
        if (savedSample != sampleIdentity(pc, script) && !matchesAddedRouteArchive) {
            status.text = "游戏资源与存档记录不匹配"
            return
        }
        try {
            val choices = saves.getString(checkpointKey(slot, "choices"), "").orEmpty()
            startOpening(pc, script, choices)
            playSystemCue("qload")
        } catch (e: IllegalStateException) {
            status.text = "读档失败：${e.message}"
        }
    }

    private fun chooseCheckpoint(save: Boolean) {
        if (dataActionsDisabled || (save && parallelTextDisplayed)) return
        val slots = (1..8).filter { save || checkpointPc(it) != null }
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
                    AlertDialog.Builder(this@MainActivity)
                        .setMessage("覆盖存档 $slot？")
                        .setPositiveButton("覆盖") { _, _ -> saveCheckpoint(slot) }
                        .setNegativeButton("取消") { _, _ -> playSystemCue("cancel") }
                        .show()
                } else if (save) {
                    saveCheckpoint(slot)
                } else {
                    loadCheckpoint(slot)
                }
            }
            .setNegativeButton("取消", null)
            .show()
    }

    private fun clearOpening() {
        handler.removeCallbacks(poll)
        handler.removeCallbacks(automaticAdvance)
        choiceDialog?.dismiss()
        choiceDialog = null
        playback = Playback.Manual
        movie?.stop()
        movie = null
        nativeStop()
        releaseAudio()
        running = false
        waitId = null
        currentPc = null
        dialogueHidden = false
        dataActionsDisabled = false
        parallelTextDisplayed = false
        gesturesDisabled = false
        restorePc = null
        dialogueHistory.clear()
        restoredSounds.clear()
        subtitle.isClickable = false
        saveButton.isEnabled = false
        background.setImageDrawable(null)
        clearCrossfade()
        capturedFrame = null
        subtitle.text = ""
        subtitle.visibility = android.view.View.VISIBLE
        showMessageBackground(false)
        currentSpeaker = ""
        speaker.text = ""
        speaker.visibility = android.view.View.GONE
    }

    private fun startOpening(target: Int? = null, script: String = "CO_01", choices: String = "") {
        clearOpening()
        background.contentDescription = "Rust 虚拟机当前场景"
        restorePc = target
        restoreScript = script
        currentScript = "CO_01"
        choiceHistory = choices
        seenIdentity = sampleIdentity(9435)
        seenPages = if (settings.getString("seen_identity", "") == seenIdentity) {
            settings.getStringSet("seen_pages", emptySet()).orEmpty().toMutableSet()
        } else {
            mutableSetOf()
        }
        nativeStart(gameRoot.absolutePath, script, target ?: 0, choices, foreground)
        running = true
        status.text = if (target == null) "正在开始游戏…" else "正在恢复存档…"
        handler.post(poll)
    }
    private var running = false
    private lateinit var gameRoot: File
    private class AudioVoice(val player: MediaPlayer, val spoken: Boolean) {
        var ready = false
        var started = false
        var gain = 1f
        var fade: ValueAnimator? = null
    }

    private val audioSlots = mutableMapOf<String, AudioVoice>()
    private val audioVoices = mutableSetOf<AudioVoice>()
    private var foreground = false

    private fun releaseVoice(voice: AudioVoice) {
        val fade = voice.fade
        voice.fade = null
        fade?.cancel()
        audioSlots.values.remove(voice)
        audioVoices.remove(voice)
        voice.player.release()
    }

    private fun releaseAudio() {
        audioVoices.toList().forEach(::releaseVoice)
    }

    private fun playAudio(event: String, systemCue: Boolean = false) {
        val fields = event.split('\t')
        val slot = fields[1]
        val archive = fields[2]
        val music = archive == "Bgm.arc"
        val repeats = fields[5].toInt()
        if (!systemCue && restorePc != null) {
            if (music || archive == "Voice.arc" || repeats == -1) {
                restoredSounds[slot] = event
            }
            return
        }
        audioSlots[slot]?.let(::releaseVoice)
        val player = MediaPlayer()
        val voice = AudioVoice(player, archive == "Voice.arc")
        audioSlots[slot] = voice
        audioVoices.add(voice)
        player.setAudioAttributes(AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_GAME)
            .setContentType(if (music) AudioAttributes.CONTENT_TYPE_MUSIC else if (archive == "Voice.arc") AudioAttributes.CONTENT_TYPE_SPEECH else AudioAttributes.CONTENT_TYPE_SONIFICATION)
            .build())
        FileInputStream(File(gameRoot, archive)).use {
            player.setDataSource(it.fd, fields[3].toLong(), fields[4].toLong())
        }
        player.isLooping = repeats == -1
        player.setOnPreparedListener {
            voice.ready = true
            val base = fields[6].toInt()
            val fadeTicks = fields[7].toLong()
            val delayTicks = fields[8].toLong()
            voice.gain = if (fadeTicks == 0L) base / 1000f else 0f
            it.setVolume(voice.gain, voice.gain)
            if (fadeTicks == 0L && delayTicks == 0L) {
                voice.started = true
                if (foreground) it.start()
            } else {
                val fade = ValueAnimator.ofInt(0, base).apply {
                    startDelay = delayTicks
                    duration = fadeTicks
                    interpolator = LinearInterpolator()
                    addListener(object : AnimatorListenerAdapter() {
                        override fun onAnimationStart(animation: Animator) {
                            voice.started = true
                            if (foreground) player.start()
                        }
                    })
                    addUpdateListener { animation ->
                        voice.gain = (animation.animatedValue as Int) / 1000f
                        player.setVolume(voice.gain, voice.gain)
                    }
                }
                voice.fade = fade
                fade.start()
                if (!foreground) fade.pause()
            }
        }
        var remainingReplays = repeats
        player.setOnCompletionListener {
            if (remainingReplays > 0) {
                remainingReplays--
                android.util.Log.d("AdvHDAudio", "repeat slot=$slot remaining=$remainingReplays")
                if (foreground) it.start()
            } else {
                releaseVoice(voice)
            }
        }
        player.setOnErrorListener { _, what, extra ->
            releaseVoice(voice)
            status.text = "音频播放失败（$what/$extra）"
            true
        }
        player.prepareAsync()
        android.util.Log.d("AdvHDAudio", "prepare slot=$slot archive=$archive offset=${fields[3]}")
    }

    private fun stopAudio(event: String) {
        val fields = event.split('\t')
        restoredSounds.remove(fields[1])
        val voice = audioSlots.remove(fields[1]) ?: return
        val fadeMillis = fields[2].toLong()
        if (fadeMillis == 0L) {
            releaseVoice(voice)
            return
        }
        voice.fade?.cancel()
        val fade = ValueAnimator.ofFloat(voice.gain, 0f).apply {
            duration = fadeMillis
            interpolator = LinearInterpolator()
            addUpdateListener {
                val gain = it.animatedValue as Float
                voice.gain = gain
                voice.player.setVolume(gain, gain)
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

    private fun applyNativeFrame(): Int {
        val pixels = nativeTakeFrame()
        background.setImageBitmap(nativeBitmap(pixels))
        return pixels.contentHashCode()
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
        val options = fields.drop(3).chunked(2)
        waitId = null
        currentPc = null
        subtitle.isClickable = false
        saveButton.isEnabled = false
        choiceDialog = AlertDialog.Builder(this)
            .setTitle("选择剧情路线")
            .setItems(options.map { it[1] }.toTypedArray()) { _, index ->
                val id = options[index][0].toInt()
                val choice = "$script:$pc:$id"
                choiceHistory = choiceHistory.trimEnd().let { if (it.isEmpty()) choice else "$it\n$choice" }
                nativeChoose(pc, id)
                choiceDialog = null
            }
            .setCancelable(false)
            .show()
    }

    private val poll = object : Runnable {
        override fun run() {
            if (!running) return
            var hadEvent = false
            try {
                val event = nativePoll()
                hadEvent = event.isNotEmpty()
                if (hadEvent) {
                    when (event.substringBefore('\t')) {
                        "A" -> playAudio(event)
                        "N" -> {
                            currentSpeaker = event.substringAfter('\t')
                            if (restorePc == null) {
                                speaker.text = currentSpeaker
                                speaker.visibility = if (dialogueHidden || currentSpeaker.isEmpty()) android.view.View.GONE else android.view.View.VISIBLE
                            }
                        }
                        "F" -> stopAudio(event)
                        "S" -> android.util.Log.i("AdvHDText", "Native span preserved, presentation pending: " + event.substringAfter('\t'))
                        "H" -> dialogueHistory.add(event.substringAfter('\t'))
                        "I" -> {
                            dialogueHistory.clear()
                            currentSpeaker = ""
                        }
                        "J" -> subtitle.text = ""
                        "K" -> showStoryChoices(event)
                        "C" -> capturedFrame = nativeBitmap(nativeTakeFrame())
                        "M" -> {
                            val pc = event.substringAfter('\t')
                            val pixels = applyNativeFrame()
                            android.util.Log.d("AdvHDFrame", "motion pc=$pc pixels=$pixels")
                            if (waitId == null) status.text = "演出 · PC $pc"
                        }
                        "V" -> {
                            val fields = event.split('\t')
                            clearCrossfade()
                            val pixels = applyNativeFrame()
                            android.util.Log.d("AdvHDFrame", "picture pc=${fields[1]} pixels=$pixels")
                            val duration = fields[2].toLong()
                            if (duration != 0L) startCrossfade(duration, fields[3].toLong())
                            if (!parallelTextDisplayed || waitId == null) {
                                subtitle.text = ""
                                subtitle.visibility = android.view.View.INVISIBLE
                                showMessageBackground(false)
                                speaker.visibility = android.view.View.GONE
                            }
                            status.text = "演出 · PC ${fields[1]}"
                        }
                        "T" -> {
                            val fields = event.split('\t', limit = 7)
                            val pc = fields[2].toInt()
                            dialogueHistory.add(if (currentSpeaker.isEmpty()) fields[6] else "$currentSpeaker\n${fields[6]}")
                            val script = fields[4]
                            val target = restorePc
                            if (target != null && (pc != target || script != restoreScript)) {
                                check(fields[3].toBooleanStrict()) { "存档位置与当前脚本不匹配" }
                                nativeAdvance(fields[1].toLong())
                                handler.post(this)
                                return
                            }
                            restorePc = null
                            if (speaker.text.toString() != currentSpeaker) speaker.text = currentSpeaker
                            val pendingSounds = restoredSounds.values.toList()
                            restoredSounds.clear()
                            pendingSounds.forEach { playAudio(it) }
                            currentPc = pc
                            currentScript = script
                            noteDisplayedPage(pc)
                            clearCrossfade()
                            val pixelHash = applyNativeFrame()
                            android.util.Log.d("AdvHDFrame", "pc=$pc pixels=$pixelHash script=$script")
                            subtitle.text = fields[6]
                            subtitle.visibility = if (dialogueHidden) android.view.View.INVISIBLE else android.view.View.VISIBLE
                            showMessageBackground(!dialogueHidden)
                            speaker.visibility = if (dialogueHidden || speaker.text.isEmpty()) android.view.View.GONE else android.view.View.VISIBLE
                            waitId = if (fields[3].toBooleanStrict()) fields[1].toLong() else null
                            status.text = "真实脚本 · PC ${fields[2]} · " +
                                (if (script != "CO_01") "$script · " else "") +
                                if (waitId != null) "点击字幕继续" else "当前片段已结束"
                            subtitle.isClickable = waitId != null
                            parallelTextDisplayed = fields[5].toBooleanStrict()
                            saveButton.isEnabled = !dataActionsDisabled && !parallelTextDisplayed
                            scheduleAutomaticAdvance()
                        }
                        "G" -> {
                            val fields = event.split('\t')
                            gesturesDisabled = fields[1].toBooleanStrict()
                            dataActionsDisabled = fields[2].toBooleanStrict()
                            saveButton.isEnabled = !dataActionsDisabled && waitId != null
                            loadButton.isEnabled = !dataActionsDisabled
                        }
                        "Q" -> {
                            try {
                                val player = MoviePlayback(handler)
                                player.foreground = foreground
                                player.prepare(File(gameRoot, event.substringAfter('\t')))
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
                        "R" -> {
                            val returnedTitle = nativeBitmap(nativeTakeFrame())
                            val annaCompleted = event.substringAfter('\t').toBooleanStrict()
                            if (annaCompleted) saves.edit().putBoolean(annaCompletionKey(), true).apply()
                            clearOpening()
                            titleBackground = returnedTitle
                            showTitle()
                            status.text = if (annaCompleted) "安娜线已通关" else "AdvHD · 开场"
                            loadButton.isEnabled = true
                            return
                        }
                        "D", "E" -> {
                            if (event.startsWith("E")) releaseAudio()
                            status.text = event.substringAfter('\t')
                            running = false
                            waitId = null
                            subtitle.isClickable = false
                        }
                        else -> error("Unknown native event")
                    }
                }
            } catch (e: Exception) {
                status.text = "运行失败：${e.message}"
                saveButton.isEnabled = false
                running = false
                waitId = null
                subtitle.isClickable = false
                releaseAudio()
                nativeStop()
            }
            if (running) {
                if (restorePc != null && hadEvent) handler.post(this)
                else handler.postDelayed(this, if (restorePc != null) 10 else 50)
            }
        }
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
                            .setPositiveButton("关闭", null).show()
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
                        "返回开始画面" -> AlertDialog.Builder(this@MainActivity)
                            .setMessage("返回开始画面？")
                            .setPositiveButton("返回") { _, _ ->
                                clearOpening()
                                showTitle()
                                status.text = "AdvHD · 开场"
                            }
                            .setNegativeButton("取消", null).show()
                    }
                }.show()
            }
        }
        subtitle = TextView(this).apply {
            textSize = 24f
            setTextColor(Color.WHITE)
            gravity = Gravity.CENTER_VERTICAL
            setPadding(24, 16, 24, 16)
            setBackgroundColor(Color.argb(190, 22, 26, 35))
            contentDescription = "游戏字幕，完整显示后点击继续"
            setOnClickListener {
                val id = waitId ?: return@setOnClickListener
                waitId = null
                handler.removeCallbacks(automaticAdvance)
                isClickable = false
                saveButton.isEnabled = false
                try {
                    nativeAdvance(id)
                    status.text = "正在执行下一句…"
                } catch (e: Exception) {
                    status.text = "输入失败：${e.message}"
                    running = false
                    nativeStop()
                }
            }
            isClickable = false
        }
        start.setOnClickListener {
            try {
                startOpening()
            } catch (e: IllegalStateException) {
                status.text = "开始失败：${e.message}"
            }
        }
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
        background = ImageView(this).apply {
            scaleType = ImageView.ScaleType.FIT_CENTER
            contentDescription = "Rust 虚拟机当前场景"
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
        if (File(gameRoot, "SysGraphic.arc").isFile) {
            try {
                messageBackground.setImageBitmap(nativeBitmap(nativeSystemArtwork(gameRoot.absolutePath, title = false)))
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
                showTitle()
                if (saves.getBoolean(annaCompletionKey(), false)) status.text = "安娜线已通关"
            } catch (e: IllegalStateException) {
                status.text = "原版标题画面加载失败：${e.message}"
            }
        }
        applyDialogueSettings()
        layout.addView(scene, LinearLayout.LayoutParams(-1, 0, 1f))
        setContentView(layout)
    }

    private fun showTitle() {
        val title = titleBackground ?: return
        background.setImageBitmap(title)
        background.contentDescription = "原版标题画面"
    }

    override fun onResume() {
        super.onResume()
        foreground = true
        nativeForeground(true)
        movie?.foreground = true
        crossfade?.resume()
        for (voice in audioVoices.toList()) {
            if (voice.ready && voice.started) voice.player.start()
            voice.fade?.resume()
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (::subtitle.isInitialized) scheduleAutomaticAdvance()
    }

    override fun onPause() {
        foreground = false
        nativeForeground(false)
        movie?.foreground = false
        crossfade?.pause()
        handler.removeCallbacks(automaticAdvance)
        for (voice in audioVoices) {
            voice.fade?.pause()
            if (voice.ready && voice.started) voice.player.pause()
        }
        super.onPause()
    }

    override fun onDestroy() {
        movie?.stop()
        releaseAudio()
        running = false
        handler.removeCallbacks(poll)
        nativeStop()
        handler.removeCallbacks(automaticAdvance)
        clearCrossfade()
        capturedFrame = null
        super.onDestroy()
    }
}
