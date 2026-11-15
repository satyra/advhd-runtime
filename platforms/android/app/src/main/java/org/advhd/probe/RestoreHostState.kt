package org.advhd.probe

/** Interpreted Runtime state, not script commands. Parse fully before installing. */
internal data class RestoreHostState(
    val speaker: String,
    val speakerAlphaTouched: Boolean,
    val history: List<String>,
    val gestures: Pair<Boolean, Boolean>?,
    val callbackAllowed: Boolean?,
    val resources: String?,
    val gallery: Set<String>,
    val loopOrdinals: Map<String, Int>,
    val voiceOrdinals: Map<String, Int>,
    val gainBases: Map<String, Int>,
    val sounds: List<Pair<String, Int>>,
) {
    fun soundsFor(enablePan: Boolean): Map<String, String> = linkedMapOf<String, String>().also { result ->
        for ((command, disabledPan) in sounds) {
            val fields = command.split('\t').toMutableList()
            if (!enablePan) fields[9] = disabledPan.toString()
            result[fields[1]] = fields.joinToString("\t")
        }
    }

    companion object {
        fun decode(event: String): RestoreHostState {
            val reader = Fields(event)
            check(reader.next() == "V1") { "Unsupported host state version" }
            val speaker = reader.next()
            val touched = reader.boolean()
            val history = reader.strings()
            val gestures = if (reader.boolean()) reader.boolean() to reader.boolean() else null
            val callback = if (reader.boolean()) reader.boolean() else null
            val resources = if (reader.boolean()) reader.next() else null
            val gallery = reader.strings().toSet()
            val loops = reader.mapping()
            val voices = reader.mapping()
            val gains = reader.mapping()
            check(loops.values.all { it > 0 } && voices.values.all { it > 0 }) { "Invalid audio ordinal" }
            val slots = mutableSetOf<String>()
            val sounds = List(reader.count()) {
                val command = reader.next()
                val fields = command.split('\t')
                check(fields.size == 12 && fields[0] == "A" && slots.add(fields[1])) { "Invalid host audio state" }
                fields[3].toLong()
                fields[4].toLong()
                val repeats = fields[5].toInt()
                fields[6].toInt()
                fields[7].toLong()
                fields[8].toLong()
                fields[9].toInt()
                fields[10].toInt()
                check(fields[11] == "0" || fields[11] == "1") { "Invalid audio association" }
                check(repeats != -1 || fields[1] in loops) { "Missing loop ordinal" }
                check(fields[2] != "Voice.arc" || fields[1] in voices) { "Missing voice ordinal" }
                check(fields[1] !in gains || repeats == -1) { "Gain without loop source" }
                command to reader.next().toInt()
            }
            check(gains.keys.all { it in slots }) { "Gain without retained source" }
            reader.finish()
            return RestoreHostState(speaker, touched, history, gestures, callback, resources,
                gallery, loops, voices, gains, sounds)
        }
    }

    private class Fields(private val payload: String) {
        private var cursor = "HOST_STATE\t".length
        init { check(payload.startsWith("HOST_STATE\t")) { "Invalid host state header" } }
        fun next(): String {
            val separator = payload.indexOf(':', cursor)
            check(separator >= cursor) { "Missing host state field length" }
            val length = payload.substring(cursor, separator).toInt()
            val start = separator + 1
            check(length >= 0 && length <= payload.length - start) { "Invalid host state field length" }
            cursor = start + length
            return payload.substring(start, cursor)
        }
        fun boolean() = next().toBooleanStrict()
        fun count(): Int = next().toInt().also {
            check(it >= 0 && it <= (payload.length - cursor) / 2) { "Invalid host state item count" }
        }
        fun strings(): List<String> = List(count()) { next() }
        fun mapping(): Map<String, Int> = linkedMapOf<String, Int>().also { values ->
            repeat(count()) {
                val key = next()
                check(values.put(key, next().toInt()) == null) { "Duplicate host state key" }
            }
        }
        fun finish() { check(cursor == payload.length) { "Trailing host state data" } }
    }
}
