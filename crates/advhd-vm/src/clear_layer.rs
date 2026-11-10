/// Candidate AdvHD 1.9.9.10 event cancellation predicate used by opcode 0x37.
///
/// Names are decoded UTF-16 code units without their terminating NUL. The
/// selector is an exact, case-sensitive name here: `*` is not a wildcard in
/// the event queue, even though the preceding scene operation treats it as one.
/// Keep unmatched events in their existing order. Call separately for the
/// original selector and each name returned by associated-layer removal.
///
/// This is only the event-filter rule, not scene removal or opcode execution.
pub fn clear_layer_cancels_event(kind: u32, name: &[u16], selector: &[u16]) -> bool {
    matches!(kind, 5 | 7 | 10 | 11) && name == selector
}
