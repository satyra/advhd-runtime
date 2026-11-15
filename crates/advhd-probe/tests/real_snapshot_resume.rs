#![cfg(feature = "lua-menu")]

#[path = "support/snapshot_route.rs"]
mod snapshot_route;

#[test]
#[ignore = "requires licensed original archives and SHA-verified local movie EOF frames"]
fn original_anna_final_twelve_pages_and_last_page_resume_without_replay() {
    let op = std::path::PathBuf::from(
        std::env::var_os("ADVHD_OP_EOF_FRAME").expect("ADVHD_OP_EOF_FRAME"),
    );
    let ed = std::path::PathBuf::from(
        std::env::var_os("ADVHD_ED_EOF_FRAME").expect("ADVHD_ED_EOF_FRAME"),
    );
    let artifacts = std::env::var_os("ADVHD_SNAPSHOT_ARTIFACT_DIR").map(std::path::PathBuf::from);
    snapshot_route::validate(
        &advhd_probe::OpeningFiles::from_env(),
        &op,
        &ed,
        artifacts.as_deref(),
    );
}

#[test]
#[ignore = "requires licensed original opening archives"]
fn original_opening_motion_snapshot_preserves_ticks_and_does_not_mutate_on_render() {
    let artifacts = std::env::var_os("ADVHD_SNAPSHOT_ARTIFACT_DIR").map(std::path::PathBuf::from);
    snapshot_route::validate_opening_motion(
        &advhd_probe::OpeningFiles::from_env(),
        artifacts.as_deref(),
    );
}

#[test]
#[ignore = "requires licensed original opening archives"]
fn fresh_j11_first_text_snapshot_keeps_nine_pages_under_identical_tick_inputs() {
    let artifacts = std::env::var_os("ADVHD_SNAPSHOT_ARTIFACT_DIR").map(std::path::PathBuf::from);
    snapshot_route::validate_fresh_j11(
        &advhd_probe::OpeningFiles::from_env(),
        artifacts.as_deref(),
    );
}
