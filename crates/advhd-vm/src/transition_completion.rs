//! Event 6 consumption after queue matching, separate from clock completion.

/// Operations on an initialized scene. Resource queries use the host's already
/// validated resource snapshot; this interface does not perform fallible I/O.
/// Implementations must perform the cleanup/reset operations, not acknowledge
/// them before their scene state has actually changed.
pub trait TransitionCompletionHost {
    /// Native 499120: controller and captured-layer cleanup.
    fn clear_transition_capture(&mut self);
    fn has_mos(&mut self) -> bool;
    fn notify_mos(&mut self, present: bool);
    /// Native 493770(0), then 49B5A0(1). The native type-12 layer behavior is
    /// still backend-owned, not emulated by an empty default implementation.
    fn reset_special_layers(&mut self);
}

/// The caller removes a matched registration before entering this function,
/// as the native queue dispatcher does. Unmatched events do not clear capture.
/// `scene == None` is the verified matched-event early-exit path only.
pub fn consume_matched_transition(
    scene: Option<&mut impl TransitionCompletionHost>,
    notifications: bool,
    transition_active: &mut bool,
) {
    let Some(scene) = scene else { return };
    scene.clear_transition_capture();
    let has_mos = scene.has_mos();
    if notifications {
        scene.notify_mos(has_mos);
    }
    scene.reset_special_layers();
    *transition_active = false;
}

/// Native 472F0D: asynchronous completion with no matching registration.
pub fn consume_unmatched_transition(
    scene: &mut impl TransitionCompletionHost,
    notifications: bool,
    transition_active: &mut bool,
) {
    scene.reset_special_layers();
    let has_mos = scene.has_mos();
    if notifications {
        scene.notify_mos(has_mos);
    }
    *transition_active = false;
}
