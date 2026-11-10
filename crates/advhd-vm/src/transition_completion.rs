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

/// The dispatcher selected a registration by index (e.g. incoming type 0 with
/// node +64 != 0), then removed it. This is NOT ordinary type-6 completion:
/// matching type 6 removes its registration inside 520600 and returns -1.
/// `scene == None` is the verified selected-registration early-exit path.
pub fn consume_selected_transition(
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

/// Native 472F0D: ordinary completion after matcher returns -1, including a
/// type-6 match that already removed its empty-callback wait registration.
pub fn consume_transition_notification(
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
