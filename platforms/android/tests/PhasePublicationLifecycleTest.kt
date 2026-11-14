/** Run Test-PhasePublicationLifecycle.ps1; it extracts the actual production helper automatically. */
fun main() {
    fun mismatch(block: () -> Unit) {
        var rejected = false
        try { block() } catch (_: IllegalStateException) { rejected = true }
        check(rejected) { "Unexpected phase identity must remain an error" }
    }
    check(acceptPhasePublication(5, null, null, null, 5, 10))
    check(acceptPhasePublication(5, 10, null, null, 5, 10))
    // Actual failure: T is consumed before its queued S/PS publication arrives.
    check(!acceptPhasePublication(null, null, 5, null, 5, 10))
    check(!acceptPhasePublication(null, null, 5, 10, 5, 10))
    mismatch { acceptPhasePublication(null, null, 5, 10, 5, 11) }
    mismatch { acceptPhasePublication(null, null, 5, null, 6, 10) }
    mismatch { acceptPhasePublication(null, null, null, null, 5, 10) }
    // B/T can reuse a numeric ID; an active new epoch must never be retired.
    mismatch { acceptPhasePublication(0, 20, 0, 10, 0, 10) }
    check(acceptPhasePublication(0, null, null, null, 0, 20))
    check(acceptPhasePublication(5, null, null, null, 5, null))
    check(!acceptPhasePublication(null, null, 5, null, 5, null))
    mismatch { acceptPhasePublication(6, null, null, null, 5, 10) }
    println("12 phase publication lifecycle checks passed")
}
