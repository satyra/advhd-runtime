package org.advhd.probe

/** Source gain in the original 0..1000 volume units, sampled from the device clock. */
internal class AudioGainRamp(
    val base: Int,
    val target: Int,
    val durationMs: Long,
    private val startedAtMs: Long,
) {
    fun elapsed(nowMs: Long): Long = (nowMs - startedAtMs) and 0xffff_ffffL

    fun gainAt(nowMs: Long): Int {
        val time = elapsed(nowMs)
        return if (time >= durationMs) target else interpolate(time, durationMs)
    }

    fun baseForRetarget(nowMs: Long, newDurationMs: Long): Int =
        interpolate(elapsed(nowMs).coerceAtMost(newDurationMs), newDurationMs)

    private fun interpolate(time: Long, duration: Long): Int =
        base + ((target - base).toDouble() / duration * time).toInt()
}

internal data class BgmDuckState(val active: Boolean, val rate: Int) {
    fun target(scriptBase: Int): Int = if (active) (scriptBase * (rate / 1000f)).toInt() else scriptBase

    fun transitionMs(previous: BgmDuckState, starting: Boolean): Long? =
        if (this == previous) null else if (active != previous.active && !starting) 100L else 0L
}

internal data class AudioSourceIdentity(val archive: String, val offset: Long, val length: Long, val ordinal: Int) {
    init {
        check(archive.isNotEmpty() && offset >= 0 && length > 0 && ordinal > 0) { "音源身份无效" }
    }

    companion object {
        fun fromPlay(fields: List<String>, ordinal: Int) =
            AudioSourceIdentity(fields[2], fields[3].toLong(), fields[4].toLong(), ordinal)
    }
}

internal data class AudioGainCheckpoint(
    val audio: AudioSourceIdentity,
    val base: Int,
    val target: Int,
    val elapsedMs: Long,
    val durationMs: Long,
    val scriptBase: Int,
    val duck: BgmDuckState?,
    val explicit: Boolean,
) {
    val restoredBase: Int get() = restoredBase(target)

    fun restoredBase(liveTarget: Int): Int =
        if (durationMs == 0L) liveTarget
        else if (target == 0) 0
        else (base.toDouble() * (liveTarget.toDouble() / target)).toInt()

    fun restore(nowMs: Long): AudioGainRamp? = restore(nowMs, target)

    fun restore(nowMs: Long, liveTarget: Int): AudioGainRamp? =
        if (durationMs == 0L) null else AudioGainRamp(restoredBase(liveTarget), liveTarget, durationMs, nowMs - elapsedMs)

    companion object {
        fun sample(audio: AudioSourceIdentity, base: Int, ramp: AudioGainRamp?, nowMs: Long,
                   scriptBase: Int, duck: BgmDuckState?, explicit: Boolean): AudioGainCheckpoint {
            if (ramp == null) return AudioGainCheckpoint(audio, base, base, 0L, 0L, scriptBase, duck, explicit)
            val elapsed = ramp.elapsed(nowMs)
            return if (elapsed >= ramp.durationMs) AudioGainCheckpoint(audio, ramp.target, ramp.target, 0L, 0L, scriptBase, duck, explicit)
                else AudioGainCheckpoint(audio, ramp.base, ramp.target, elapsed, ramp.durationMs, scriptBase, duck, explicit)
        }

    }
}

internal data class AudioSceneCheckpoint(
    val duck: BgmDuckState,
    val voices: Map<String, AudioSourceIdentity>,
    val gains: Map<String, AudioGainCheckpoint>,
) {
    fun encode(): String = buildString {
        append(listOf("G1", duck.active, duck.rate).joinToString("\t"))
        for ((slot, voice) in voices.toSortedMap()) {
            append('\n').append(listOf("V", slot, voice.offset, voice.length, voice.ordinal).joinToString("\t"))
        }
        for ((slot, state) in gains.toSortedMap()) {
            val id = state.audio
            append('\n').append(listOf("L", slot, id.archive, id.offset, id.length, id.ordinal, state.base,
                state.target, state.elapsedMs, state.durationMs, state.scriptBase, state.explicit).joinToString("\t"))
        }
    }

    companion object {
        fun decode(value: String?): AudioSceneCheckpoint? {
            if (value == null) return null
            val lines = value.split('\n')
            val header = lines.first().split('\t')
            check(header.size == 3 && header[0] == "G1") { "音量存档版本不支持" }
            val duck = BgmDuckState(readFlag(header[1]), header[2].toInt())
            check(duck.rate in 0..1000) { "背景音乐压低比例无效" }
            val voices = mutableMapOf<String, AudioSourceIdentity>()
            val gains = mutableMapOf<String, AudioGainCheckpoint>()
            for (line in lines.drop(1)) {
                val fields = line.split('\t')
                if (fields[0] == "V") {
                    check(fields.size == 5 && fields[1].isNotEmpty()) { "语音存档格式错误" }
                    val voice = AudioSourceIdentity("Voice.arc", fields[2].toLong(), fields[3].toLong(), fields[4].toInt())
                    check(voices.put(fields[1], voice) == null) { "语音存档包含重复槽位" }
                    continue
                }
                check(fields.size == 12 && fields[0] == "L" && fields[1].isNotEmpty()) { "音量存档格式错误" }
                val audio = AudioSourceIdentity(fields[2], fields[3].toLong(), fields[4].toLong(), fields[5].toInt())
                val base = fields[6].toInt()
                val target = fields[7].toInt()
                val elapsed = fields[8].toLong()
                val duration = fields[9].toLong()
                val scriptBase = fields[10].toInt()
                val explicit = readFlag(fields[11])
                val trackDuck = duck.takeIf { audio.archive == "Bgm.arc" }
                check(base in 0..1_000_000 && scriptBase in 0..1000 &&
                    target == (trackDuck?.target(scriptBase) ?: scriptBase) && (explicit || trackDuck != null) &&
                    ((duration == 0L && elapsed == 0L && base == target) ||
                        (duration in 1..0xffff_ffffL && elapsed in 0 until duration))) { "音量存档参数无效" }
                check(gains.put(fields[1], AudioGainCheckpoint(audio, base, target, elapsed, duration, scriptBase, trackDuck, explicit)) == null) {
                    "音量存档包含重复槽位"
                }
            }
            return AudioSceneCheckpoint(duck, voices, gains)
        }

        private fun readFlag(value: String): Boolean {
            check(value == "true" || value == "false") { "音量存档标志无效" }
            return value == "true"
        }
    }
}
