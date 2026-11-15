package org.advhd.probe

import android.content.SharedPreferences
import android.util.Log

/** Called on the activity thread, which owns these preference writes. */
internal fun commitPreferenceEdit(preferences: SharedPreferences, edit: SharedPreferences.Editor): Boolean {
    val previous = preferences.all
    if (edit.commit()) return true

    // Android publishes the candidate map before disk I/O and keeps it on failure.
    // Restore that map even when the original I/O failure still prevents a disk write.
    val rollback = preferences.edit().clear()
    for ((key, value) in previous) {
        when (value) {
            is Boolean -> rollback.putBoolean(key, value)
            is Int -> rollback.putInt(key, value)
            is Long -> rollback.putLong(key, value)
            is Float -> rollback.putFloat(key, value)
            is String -> rollback.putString(key, value)
            is Set<*> -> rollback.putStringSet(key, value.map { it as String }.toSet())
            else -> error("Unsupported preference type: $key")
        }
    }
    val persisted = rollback.commit()
    Log.e("AdvHDSave", "Preference write failed; previous memory restored, rollback persisted=$persisted")
    return false
}
