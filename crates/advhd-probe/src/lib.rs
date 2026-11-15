//! Development-only original-opening regression probe, not a production game host.
//! The same CPU fixtures run in desktop tests and the Android subtitle probe.
#[cfg(feature = "lua-menu")]
pub mod after_gallery;
mod blur;
#[cfg(feature = "lua-menu")]
pub mod scene_replay;
pub mod story_entry;
pub use story_entry::StoryEntry;
#[cfg(feature = "lua-menu")]
pub mod cg_browser;
mod frame;
#[cfg(feature = "lua-menu")]
pub mod gallery;
pub mod gallery_animation;
#[cfg(feature = "lua-menu")]
pub mod gallery_runtime;
#[cfg(feature = "lua-menu")]
pub mod gallery_screen;
mod indexed_archive;
#[cfg(feature = "lua-menu")]
pub mod lua_confirm;
#[cfg(feature = "lua-menu")]
mod lua_menu;
#[cfg(feature = "lua-menu")]
pub mod lua_text_style;
mod menu;
pub mod menu_layers;
mod pna_transform;
mod session_resources;
mod state_codec;
use advhd_archive::WillV2Archive;
use advhd_script::{Decoder, Footer8Envelope, Profile};
pub use frame::{prepare_discarded_frame, CapturedTransition, Frame, MaskedTransition};
#[cfg(feature = "lua-menu")]
pub use lua_menu::{
    auto_text_wait, message_glyph_delay, opening_opacity_callback, opening_opacity_screen,
    opening_title_entrance, scene_effect_rate, settings_action, settings_audio_sample,
    settings_buttons, settings_data_action, settings_data_art, settings_defaults,
    settings_delete_action, settings_gesture_art, settings_gesture_assign, settings_page_artwork,
    settings_shortcut_art, settings_skip_indicator, settings_text_speed, settings_voice_character,
    settings_volume_action, settings_volume_screen, SettingsButtonState,
};
pub use menu::{opening_menu, MenuButton};
use std::{
    collections::BTreeMap,
    env,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};
const MAX_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;

/// Encoding is a source-archive contract for this licensed sample, never guessed
/// from bytes: the AdvHD.cmv translation patch is GBK; Rio/Rio1 originals CP932.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
enum SampleTextEncoding {
    PatchGbk,
    OriginalCp932,
}
impl SampleTextEncoding {
    fn decode(self, bytes: &[u8]) -> Result<Vec<u16>, &'static str> {
        let (encoding, error) = match self {
            Self::PatchGbk => (encoding_rs::GBK, "invalid GBK translation-patch text"),
            Self::OriginalCp932 => (encoding_rs::SHIFT_JIS, "invalid CP932 original-script text"),
        };
        encoding
            .decode_without_bom_handling_and_without_replacement(bytes)
            .ok_or(error)
            .map(|text| text.encode_utf16().collect())
    }
}

pub struct OpeningFiles {
    pub opening: PathBuf,
    pub graphics: PathBuf,
    pub next_graphics: Option<PathBuf>,
    pub calls: PathBuf,
    pub bgm: Option<PathBuf>,
    pub se: Option<PathBuf>,
    pub entry: String,
}
impl OpeningFiles {
    pub fn from_env() -> Self {
        Self {
            opening: env::var_os("ADVHD_ARCHIVE_PATH").unwrap().into(),
            graphics: env::var_os("ADVHD_GRAPHICS_ARCHIVE_PATH").unwrap().into(),
            next_graphics: env::var_os("ADVHD_NEXT_GRAPHICS_ARCHIVE_PATH").map(Into::into),
            calls: env::var_os("ADVHD_CALL_ARCHIVE_PATH").unwrap().into(),
            bgm: env::var_os("ADVHD_BGM_ARCHIVE_PATH").map(Into::into),
            se: env::var_os("ADVHD_SE_ARCHIVE_PATH").map(Into::into),
            entry: env::var("ADVHD_REFERENCE_ENTRY").unwrap(),
        }
    }
    pub fn sample_directory(dir: &Path) -> Self {
        Self {
            opening: dir.join("AdvHD.cmv"),
            graphics: dir.join("Chip2.arc"),
            next_graphics: Some(dir.join("Chip7.arc")),
            calls: dir.join("Rio.arc"),
            bgm: Some(dir.join("Bgm.arc")),
            se: Some(dir.join("Se.arc")),
            entry: "co_01.ws2".into(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProbeScope {
    /// Retain immutable asset/index results only for this running session.
    pub session_resource_cache: bool,
    /// Emit cache accounting to stderr when the scene session is dropped.
    pub resource_cache_diagnostics: bool,
    pub include_transition: bool,
    pub include_next_layer: bool,
    pub include_bgm: bool,
    pub include_sound: bool,
    pub include_pna: bool,
    pub include_pna_play: bool,
    pub extended_stop: usize,
    pub retain_history_checkpoints: bool,
    /// The device host consumes AudioPlayback and owns decoding and playback.
    pub delegate_audio_playback: bool,
    pub transferred_text_limit: Option<usize>,
    /// Follow root-script transfers without imposing a diagnostic page limit.
    pub follow_script_transfers: bool,
    /// New input-timer selection is disabled when replaying J1/J2 sessions.
    pub timer_input_enabled: bool,
    /// Empty-callback PNA input selection is enabled only for new J4 sessions.
    pub pna_input_enabled: bool,
    /// J6 original Lua window timelines; old journals keep their event contract.
    pub window_effects_enabled: bool,
    pub parallel_callbacks_enabled: bool,
    /// Opt in to J7 stable scheduler phase checkpoints.
    pub phase_checkpoint_enabled: bool,
    /// J8 extends phase checkpoints to scene effects and pure animation input.
    pub scene_phase_checkpoint_enabled: bool,
    /// J9 composes verified mixed scene effects and advances shake in animation waits.
    pub mixed_scene_phase_checkpoint_enabled: bool,
    /// J10: actual mode-0 capture stage and verified active source replacement.
    pub staged_scene_capture_enabled: bool,
    /// J11 records the explicitly requested E6 skip decision.
    pub parallel_skip_enabled: bool,
}
impl ProbeScope {
    pub fn through_composited_transitions() -> Self {
        Self {
            extended_stop: 0x359d1,
            ..Self::through_layer_mask_sequence()
        }
    }

    pub fn through_layer_mask_sequence() -> Self {
        Self {
            extended_stop: 0x214d3,
            ..Self::through_scene_shake_sequence()
        }
    }

    pub fn through_scene_shake_sequence() -> Self {
        Self {
            extended_stop: 0x13c57,
            ..Self::through_camera_sequence()
        }
    }

    pub fn through_camera_sequence() -> Self {
        Self {
            extended_stop: 0xe016,
            ..Self::through_masked_scene_sequence()
        }
    }

    pub fn through_masked_scene_sequence() -> Self {
        Self {
            extended_stop: 0xb57f,
            ..Self::through_scene_blur_sequence()
        }
    }

    pub fn through_scene_blur_sequence() -> Self {
        Self {
            extended_stop: 0x91e3,
            ..Self::through_next_courtyard_scene()
        }
    }

    pub fn through_next_courtyard_scene() -> Self {
        Self {
            extended_stop: 0x7652,
            ..Self::through_courtyard_exchange()
        }
    }

    pub fn through_courtyard_exchange() -> Self {
        Self {
            extended_stop: 0x6d78,
            ..Self::through_memory_scene()
        }
    }

    pub fn through_memory_scene() -> Self {
        Self {
            extended_stop: 26200,
            ..Self::through_white_flash()
        }
    }

    pub fn through_white_flash() -> Self {
        Self {
            extended_stop: 23883,
            ..Self::through_tilted_character()
        }
    }

    pub fn through_tilted_character() -> Self {
        Self {
            extended_stop: 23146,
            ..Self::through_face_scene()
        }
    }

    pub fn through_face_scene() -> Self {
        Self {
            extended_stop: 20494,
            ..Self::through_character_scene()
        }
    }

    pub fn through_character_scene() -> Self {
        Self {
            extended_stop: 18965,
            ..Self::through_courtyard()
        }
    }

    pub fn through_courtyard() -> Self {
        Self {
            extended_stop: 17619,
            ..Self::after_item_bloom()
        }
    }

    pub fn after_item_bloom() -> Self {
        Self {
            extended_stop: 15516,
            ..Self::after_item_reveal()
        }
    }

    pub fn after_item_reveal() -> Self {
        Self {
            extended_stop: 15085,
            ..Self::through_item_reveal()
        }
    }

    pub fn through_item_reveal() -> Self {
        Self {
            extended_stop: 14605,
            ..Self::after_parallel_title()
        }
    }

    pub fn after_parallel_title() -> Self {
        Self {
            extended_stop: 13351,
            ..Self::after_first_parallel_title()
        }
    }

    pub fn after_first_parallel_title() -> Self {
        Self {
            extended_stop: 11648,
            ..Self::before_parallel_title()
        }
    }

    pub fn before_parallel_title() -> Self {
        Self {
            extended_stop: 10870,
            ..Self::through_rain_removal()
        }
    }

    pub fn through_rain_removal() -> Self {
        Self {
            extended_stop: 10503,
            ..Self::first_twenty_one_pages()
        }
    }

    pub fn first_twenty_one_pages() -> Self {
        Self {
            extended_stop: 10269,
            ..Self::first_seventeen_pages()
        }
    }

    pub fn first_seventeen_pages() -> Self {
        Self {
            extended_stop: 9435,
            ..Self::first_sixteen_pages()
        }
    }

    pub fn through_opening_bgm_stop() -> Self {
        Self {
            extended_stop: 8396,
            ..Self::first_sixteen_pages()
        }
    }

    pub fn first_sixteen_pages() -> Self {
        Self {
            extended_stop: 8334,
            ..Self::first_fifteen_pages()
        }
    }
    pub fn first_fifteen_pages() -> Self {
        Self {
            extended_stop: 7931,
            ..Self::first_thirteen_pages()
        }
    }
    pub fn first_thirteen_pages() -> Self {
        Self {
            extended_stop: 7478,
            ..Self::first_nine_pages()
        }
    }
    pub fn first_nine_pages() -> Self {
        Self {
            extended_stop: 5169,
            ..Self::first_three_pages()
        }
    }
    pub fn first_three_pages() -> Self {
        Self {
            extended_stop: 3301,
            ..Self::first_two_pages()
        }
    }
    pub fn first_two_pages() -> Self {
        Self {
            session_resource_cache: true,
            resource_cache_diagnostics: false,
            include_transition: true,
            include_next_layer: true,
            include_bgm: true,
            include_sound: true,
            include_pna: true,
            include_pna_play: true,
            extended_stop: 2323,
            retain_history_checkpoints: true,
            delegate_audio_playback: false,
            transferred_text_limit: None,
            follow_script_transfers: false,
            timer_input_enabled: true,
            pna_input_enabled: true,
            window_effects_enabled: false,
            parallel_callbacks_enabled: true,
            phase_checkpoint_enabled: false,
            scene_phase_checkpoint_enabled: false,
            mixed_scene_phase_checkpoint_enabled: false,
            staged_scene_capture_enabled: false,
            parallel_skip_enabled: false,
        }
    }
}
/// Presenter is called with text produced by the actual VM. It returns true
/// only for a real Advance gesture. `can_continue=false` is the probe boundary.
/// False while input is requested cancels the probe without advancing the VM.
pub fn run_opening_probe(
    files: &OpeningFiles,
    scope: ProbeScope,
    mut present: impl FnMut(&advhd_vm::TextSubmission, advhd_vm::TextWait, bool) -> bool,
) -> bool {
    run_opening_scene_probe(files, scope, |text, wait, can_continue, _| {
        present(text, wait, can_continue)
    })
}

pub fn run_opening_scene_probe(
    files: &OpeningFiles,
    scope: ProbeScope,
    present: impl FnMut(&advhd_vm::TextSubmission, advhd_vm::TextWait, bool, Frame) -> bool,
) -> bool {
    run_opening_scene_probe_with_audio(files, scope, present, |_| {})
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct AudioPlayback {
    pub slot: String,
    pub archive: &'static str,
    pub offset: u64,
    pub length: u64,
    pub repeats: i16,
    pub base_volume: u16,
    pub fade_in_ticks: u32,
    pub delay_ticks: u32,
    pub pan: i16,
    pub source_channels: u8,
    pub associated_pan: bool,
}

/// Sample LegacyGame g_SysSEName and its systemse route.
pub fn opening_system_sound(root: &Path, cue: &str) -> Result<AudioPlayback, String> {
    let name = match cue {
        "cursor" => "SYS01.ogg",
        "cancel" | "error" => "SYS02.ogg",
        "ok" | "qsave" | "qload" => "SYS03.ogg",
        _ => return Err(format!("unknown system sound cue: {cue}")),
    };
    let (payload, offset) =
        read_streamed_resource(&root.join("Se.arc"), name).map_err(|error| error.to_string())?;
    Ok(AudioPlayback {
        slot: "systemse".into(),
        archive: "Se.arc",
        offset,
        length: payload.len() as u64,
        repeats: 0,
        base_volume: 1000,
        fade_in_ticks: 0,
        delay_ticks: 0,
        pan: 0,
        source_channels: advhd_audio::vorbis_channels(&payload).map_err(|e| format!("{e:?}"))?,
        associated_pan: false,
    })
}

/// Original default, non-novel message background for the sample's UI type.
/// LegacyGame creates Msg01 from SYS_MSW and selects MswLay.back1 (record 95).
pub fn opening_message_background(root: &Path) -> Result<Frame, String> {
    let (bytes, _) = read_streamed_resource(&root.join("SysGraphic.arc"), "SYS_MSW.pna")
        .map_err(|error| error.to_string())?;
    let pna = advhd_image::Pna::parse(&bytes).map_err(|error| format!("{error:?}"))?;
    let (width, panel_height) = pna.canvas_size();
    let part = pna.records().get(95).ok_or("SYS_MSW background missing")?;
    if (width, panel_height) != (1280, 196)
        || (part.x(), part.y(), part.width(), part.height()) != (0, 0, width, panel_height)
        || part.raw_record()[..4] != [0; 4]
    {
        return Err("Unsupported SYS_MSW background layout".into());
    }
    let panel = advhd_image::decode_png_rgba8(part.payload(), Default::default())
        .map_err(|error| format!("{error:?}"))?;
    if (panel.width(), panel.height()) != (width, panel_height) {
        return Err("SYS_MSW background PNG size mismatch".into());
    }
    let height = 720;
    let mut argb = vec![0; (width * (height - panel_height)) as usize];
    argb.extend(
        panel
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[r, g, b, a]| i32::from_be_bytes([a, r, g, b])),
    );
    Ok(Frame {
        width,
        height,
        argb,
    })
}

/// Non-trial title artwork selected by LegacyGame.TitleMenuInit.
pub fn opening_title_background(root: &Path) -> Result<Frame, String> {
    let mut layer = menu_layers::MenuLayer::load(root, "SysGraphic.arc", "SYS_Title.pna")?;
    let (width, height) = layer.canvas();
    if (width, height) != (1280, 720) {
        return Err("Unsupported SYS_Title canvas".into());
    }
    for index in [87, 45, 0] {
        layer.initialize(index, true)?;
    }
    let mut frame = Frame::black(width, height);
    layer.draw(&mut frame);
    Ok(frame)
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AudioEvent {
    Play(AudioPlayback),
    Stop {
        slot: String,
        fade_ticks: u32,
    },
    Volume {
        slot: String,
        base_volume: u16,
        fade_ticks: u32,
    },
    Speaker {
        name: String,
    },
    ArchivedText {
        text: String,
    },
    Pan {
        slot: String,
        value: i16,
        associated: bool,
    },
}

pub fn run_opening_scene_probe_with_audio(
    files: &OpeningFiles,
    scope: ProbeScope,
    present: impl FnMut(&advhd_vm::TextSubmission, advhd_vm::TextWait, bool, Frame) -> bool,
    on_audio: impl FnMut(AudioEvent),
) -> bool {
    run_opening_scene_probe_with_updates(files, scope, present, on_audio, |_| true)
}

/// Scene frames are composed only when requested by the host. Hosts may
/// suppress intermediate pictures and pacing during checkpoint replay.
pub enum TransitionPresentation<'a> {
    Masked {
        progress: f32,
    },
    Captured {
        progress: f32,
    },
    Zoom {
        render: &'a dyn Fn() -> Frame,
    },
    Frame {
        render: &'a dyn Fn() -> Frame,
    },
    MaskedTarget {
        progress: f32,
        render: &'a dyn Fn() -> Frame,
    },
    CapturedTarget {
        progress: f32,
        render: &'a dyn Fn() -> Frame,
    },
}

pub enum SceneUpdate<'a> {
    /// Optional samples between existing scene publications.
    /// Never a script event, journal observation/decision, clock tick or draw RNG
    /// sample. The host may omit these while replaying or catching up.
    TransitionPresentation {
        pc: usize,
        presentation: TransitionPresentation<'a>,
    },
    /// Optional optimization boundary; not a WS2 effect or journal decision.
    SnapshotOpportunity {
        script: &'a str,
        pc: usize,
        next_pc: usize,
        capture: &'a mut bool,
    },
    /// Owned immutable pre-dispatch state. Encoding is deferred until a save
    /// or a successfully migrated legacy checkpoint actually needs it.
    SnapshotBoundary {
        script: &'a str,
        pc: usize,
        next_pc: usize,
        encode: std::rc::Rc<dyn Fn() -> Result<Vec<u8>, String>>,
    },
    WindowOpacity {
        alphas: [f32; 5],
        open: bool,
        active: bool,
        close_name: bool,
    },
    /// Current true permanent flags in the original range 1000..4000.
    /// The host retains discoveries across playthroughs and checkpoint replay.
    GalleryFlags {
        flags: &'a [u16],
    },
    Capture {
        render: &'a dyn Fn() -> Frame,
        replace_active_source: Option<ScenePhaseTransition>,
    },
    Picture {
        pc: usize,
        fade: Option<SceneFade>,
        render: &'a dyn Fn() -> Frame,
    },
    Motion {
        pc: usize,
        render: &'a dyn Fn() -> Frame,
    },
    /// Idle presentation may drop intermediate frames to catch up with the
    /// host clock. Completion frames must still be presented.
    IdleMotion {
        pc: usize,
        final_frame: bool,
        logical_elapsed_ms: u64,
        render: &'a dyn Fn() -> Frame,
    },
    MaskedStart {
        pc: usize,
        effect: MaskedTransition,
        mask: &'a advhd_image::DecodedImage,
        render: &'a dyn Fn() -> Frame,
    },
    MaskedProgress {
        pc: usize,
        progress: f32,
        complete: bool,
        target: Option<&'a dyn Fn() -> Frame>,
        finish_render: Option<&'a dyn Fn(Frame) -> Frame>,
    },
    CapturedTransitionStart {
        pc: usize,
        effect: CapturedTransition,
        render: &'a dyn Fn() -> Frame,
    },
    /// E6 canceled the actual controller; this is not a completion notification.
    TransitionCanceled {
        pc: usize,
    },
    /// A captured effect was decoded but the VM did not start its controller.
    /// Only historical replay bookkeeping may observe this; never present a start.
    UnstartedCapturedTransition {
        pc: usize,
    },
    /// Queried only at the initial E6 skip decision, never inferred from text speed.
    ParallelSkip(&'a mut bool),
    /// Cancellation only: no logical time or replay observation.
    PollCancellation,
    CapturedTransitionProgress {
        pc: usize,
        progress: f32,
        complete: bool,
        target: Option<&'a dyn Fn() -> Frame>,
        finish_render: Option<&'a dyn Fn(Frame) -> Frame>,
    },
    ParallelTextVisible {
        id: u64,
        parallel: bool,
        /// A published root T can replay the active E6 from this exact boundary.
        root_checkpoint: bool,
    },
    PhaseCheckpointEnd {
        id: u64,
    },
    TextPhaseTransition {
        transition: Option<ScenePhaseTransition>,
        render: &'a dyn Fn() -> Frame,
        finish_render: Option<&'a dyn Fn(Frame) -> Frame>,
    },
    ParallelPhase {
        id: u64,
        /// False for unverified combinations; the host must reject saving.
        can_checkpoint: bool,
        transition: Option<ScenePhaseTransition>,
        render: &'a dyn Fn() -> Frame,
        finish_render: Option<&'a dyn Fn(Frame) -> Frame>,
    },
    PollParallelText {
        id: u64,
        /// Ordinary PC-only restoration must not invent an input that changes
        /// the original non-text wait timeline. Recorded/live inputs may do so.
        can_auto_advance: bool,
        advance: &'a mut bool,
    },
    TextWaitRemaining {
        id: u64,
        clear_page: bool,
        render: &'a dyn Fn() -> Frame,
    },
    /// A real animation input registration, independent of any text token.
    AnimationWait {
        script: &'a str,
        pc: usize,
        id: u64,
        render: &'a dyn Fn() -> Frame,
        transition: Option<ScenePhaseTransition>,
        finish_render: Option<&'a dyn Fn(Frame) -> Frame>,
        /// Preserve shared scene-effect history after this input boundary ends.
        scene_effect_history: bool,
    },
    AnimationPhase {
        id: u64,
        can_checkpoint: bool,
        transition: Option<ScenePhaseTransition>,
        render: &'a dyn Fn() -> Frame,
        finish_render: Option<&'a dyn Fn(Frame) -> Frame>,
        /// Preserve shared scene-effect history after this input boundary ends.
        scene_effect_history: bool,
    },
    PollAnimationWait {
        id: u64,
        advance: &'a mut bool,
    },
    AnimationWaitEnd {
        id: u64,
    },
    /// A recorded text gesture also changed native animation waits. This is
    /// derived runtime state, not an additional host input decision.
    AnimationInputAccepted,
    /// The VM actually consumed a message registration, rather than a timer
    /// swallowing the gesture while retaining the displayed message.
    TextPageConsumed,
    AnimationMotion {
        pc: usize,
        render: &'a dyn Fn() -> Frame,
    },
    CheckpointAvailability(bool),
    AutoSave {
        script: &'a str,
        pc: usize,
        ordinal: u32,
        enabled: bool,
        render: &'a dyn Fn() -> Frame,
    },
    Choice {
        script: &'a str,
        pc: usize,
        options: &'a [(u16, String)],
        autosave: bool,
        selection: &'a mut Option<u16>,
        render: &'a dyn Fn() -> Frame,
    },
    ShortcutRestrictions {
        gestures_disabled: bool,
        data_disabled: bool,
    },
    MoviePrepare {
        resource: &'a str,
    },
    MoviePlay {
        pc: usize,
        mode: u8,
        last: &'a mut Option<Frame>,
    },
    ClearDialogue,
    ClearTextHistory,
    ClickVoice(&'a mut bool),
    SceneGallery {
        frame: Frame,
    },
    TitleMenu {
        completed_anna: bool,
        frame: Frame,
    },
    Tick(u32),
    EffectTick(u32),
    /// Pacing newly exposed animation waits outside the old effect loop.
    /// Legacy J1 replays exclude this new observation.
    AnimationTick(u32),
}

// Original VariableSize.lua persistent flag range; also contains route completion flags.
const GALLERY_FLAG_RANGES: [(usize, usize); 1] = [(1000, 4000)];
const GALLERY_FLAG_COUNT: usize = 3000;

fn gallery_flags_changed(flags: &[bool], previous: &[bool; GALLERY_FLAG_COUNT]) -> bool {
    let mut offset = 0;
    for (start, end) in GALLERY_FLAG_RANGES {
        let count = end - start;
        if flags[start..end] != previous[offset..offset + count] {
            return true;
        }
        offset += count;
    }
    false
}

fn capture_gallery_flags(flags: &[bool], previous: &mut [bool; GALLERY_FLAG_COUNT]) -> Vec<u16> {
    let mut offset = 0;
    let mut unlocked = Vec::new();
    for (start, end) in GALLERY_FLAG_RANGES {
        let count = end - start;
        previous[offset..offset + count].copy_from_slice(&flags[start..end]);
        unlocked.extend(
            (start..end)
                .filter(|&index| flags[index])
                .map(|index| index as u16),
        );
        offset += count;
    }
    unlocked
}

#[cfg(test)]
mod gallery_flag_tests {
    use super::*;

    #[test]
    fn script_flag_writes_report_all_permanent_flags() {
        let body = [
            0x0b, 0x06, 0x04, 1, // BGM01: 1030.
            0x0b, 0xdc, 0x05, 1, // EV_CO01 group: 1500.
            0x0e, 0x60, 0x06, 2, 0, 1, // CG differences: 1632..1634.
            0x0b, 0xe7, 0x03, 1, // Message skip 999 is unrelated.
            0x0b, 0x06, 0x04, 0, // A subsequent clear remains observable.
            0x0b, 0xf0, 0x03, 1, // Route completion 1008.
            0x0b, 0x9f, 0x0f, 1, // Last permanent flag 3999.
        ];
        let program = advhd_vm::NativeProgram::decode(&body, 8).unwrap();
        let mut vm = advhd_vm::NativeControlVm::new(&program, vec![false; 4000], 0).unwrap();
        let mut previous = [false; GALLERY_FLAG_COUNT];
        assert!(capture_gallery_flags(vm.flags(), &mut previous).is_empty());
        for expected in [vec![1030], vec![1030, 1500], vec![1030, 1500, 1632, 1633]] {
            vm.step().unwrap();
            assert!(gallery_flags_changed(vm.flags(), &previous));
            assert_eq!(capture_gallery_flags(vm.flags(), &mut previous), expected);
            assert!(!gallery_flags_changed(vm.flags(), &previous));
        }
        vm.step().unwrap();
        assert!(!gallery_flags_changed(vm.flags(), &previous));
        vm.step().unwrap();
        assert!(gallery_flags_changed(vm.flags(), &previous));
        assert_eq!(
            capture_gallery_flags(vm.flags(), &mut previous),
            [1500, 1632, 1633]
        );
        vm.step().unwrap();
        assert_eq!(
            capture_gallery_flags(vm.flags(), &mut previous),
            [1008, 1500, 1632, 1633]
        );
        vm.step().unwrap();
        assert_eq!(
            capture_gallery_flags(vm.flags(), &mut previous),
            [1008, 1500, 1632, 1633, 3999]
        );
    }
}

/// Composition required for an already interpreted asynchronous scene transition.
#[derive(Debug, Clone, Copy)]
pub enum ScenePhaseTransition {
    Captured { progress: f32 },
    Masked { progress: f32 },
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct ScenePhaseEffects {
    mixed: bool,
    staged_capture: bool,
    random: u32,
    last_shake: Option<advhd_vm::SceneShakeFrame>,
    capture_verified: bool,
}
fn next_shake_random(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(214013).wrapping_add(2531011);
    (*state >> 16) & 0x7fff
}
impl ScenePhaseEffects {
    fn draw(&mut self, vm: &advhd_vm::NativeScriptVm<'_, '_>) -> Option<advhd_vm::SceneShakeFrame> {
        let transform = vm.scene_shake().and_then(|shake| {
            shake.draw_frame(2, [1280, 720], || next_shake_random(&mut self.random))
        });
        self.last_shake = transform;
        transform
    }
}

struct AnimationInputContext<'a> {
    scene_effect_history: bool,
    script: &'a str,
    phase: Option<(bool, Option<ScenePhaseTransition>)>,
    mixed: bool,
    finish_render: Option<&'a dyn Fn(Frame) -> Frame>,
}

/// No controller update, random draw or retained scene state belongs to this
/// optional presentation path. Active shake and named effects keep old cadence.
fn present_read_only_scene(
    pc: usize,
    noise: &advhd_vm::noise::NamedEffects,
    shake: Option<&advhd_vm::SceneShake>,
    presentation: TransitionPresentation<'_>,
    update: &mut impl FnMut(SceneUpdate<'_>) -> bool,
) -> bool {
    if noise.effects().is_empty() && !shake.is_some_and(|shake| shake.active()) {
        update(SceneUpdate::TransitionPresentation { pc, presentation })
    } else {
        true
    }
}

/// Keep the original one-in-four publications, including the unique completion,
/// distinct from additional read-only host samples at the intervening ticks.
fn present_blocking_transition_tick(
    pc: usize,
    tick_index: u64,
    complete: bool,
    presentation_only_allowed: bool,
    presentation: TransitionPresentation<'_>,
    update: &mut impl FnMut(SceneUpdate<'_>) -> bool,
) -> bool {
    if tick_index % 4 == 3 || complete {
        update(match presentation {
            TransitionPresentation::Masked { progress } => SceneUpdate::MaskedProgress {
                pc,
                progress,
                complete,
                target: None,
                finish_render: None,
            },
            TransitionPresentation::Captured { progress } => {
                SceneUpdate::CapturedTransitionProgress {
                    pc,
                    progress,
                    complete,
                    target: None,
                    finish_render: None,
                }
            }
            TransitionPresentation::Zoom { render } => SceneUpdate::Motion { pc, render },
            TransitionPresentation::Frame { .. }
            | TransitionPresentation::MaskedTarget { .. }
            | TransitionPresentation::CapturedTarget { .. } => {
                unreachable!("not a blocking transition sample")
            }
        })
    } else if presentation_only_allowed {
        update(SceneUpdate::TransitionPresentation { pc, presentation })
    } else {
        true
    }
}

/// Publish a stable, replayable wait boundary before polling its input. The
/// controller and native wait remain alive after input until their frame update.
fn poll_animation_input<P, S>(
    vm: &mut advhd_vm::NativeScriptVm<'_, '_>,
    scene: &mut advhd_vm::SceneState<advhd_vm::StandardGraphic<P>, S>,
    published: &mut Option<u64>,
    context: AnimationInputContext<'_>,
    render: impl Fn(&advhd_vm::SceneState<advhd_vm::StandardGraphic<P>, S>) -> Frame,
    update: &mut impl FnMut(SceneUpdate<'_>) -> bool,
) -> bool {
    let token = vm.pending_animation_input();
    if *published != token {
        if let Some(id) = published.take() {
            if !update(SceneUpdate::AnimationWaitEnd { id }) {
                return false;
            }
        }
        if let Some(id) = token {
            let location = vm.location();
            if !update(SceneUpdate::AnimationWait {
                scene_effect_history: context.scene_effect_history,
                script: context.script,
                pc: location.pc,
                id,
                render: &|| render(scene),
                transition: context
                    .mixed
                    .then_some(context.phase)
                    .flatten()
                    .and_then(|p| p.1),
                finish_render: context.finish_render,
            }) {
                return false;
            }
            *published = Some(id);
        }
    }
    if let Some(id) = token {
        if let Some((can_checkpoint, transition)) = context.phase {
            if !update(SceneUpdate::AnimationPhase {
                scene_effect_history: context.scene_effect_history,
                id,
                can_checkpoint,
                transition,
                finish_render: context.finish_render,
                render: &|| render(scene),
            }) {
                return false;
            }
        }
        let mut advance = false;
        if !update(SceneUpdate::PollAnimationWait {
            id,
            advance: &mut advance,
        }) {
            return false;
        }
        if advance {
            assert!(vm
                .interrupt_animation_waits(scene, id)
                .unwrap_or_else(|error| {
                    panic!("animation input at {:?}, id={id}: {error:?}", vm.location())
                }));
            *published = None;
            if !update(SceneUpdate::AnimationWaitEnd { id }) {
                return false;
            }
        }
    }
    true
}

// T and retained W publish the same interpreted scene phase. Preparing the
// frame does not tick any controller or draw another random sample.
fn publish_remaining_text(
    update: &mut impl FnMut(SceneUpdate<'_>) -> bool,
    id: u64,
    clear_page: bool,
    staged: bool,
    transition: Option<ScenePhaseTransition>,
    render: &dyn Fn() -> Frame,
) -> bool {
    if staged
        && !update(SceneUpdate::TextPhaseTransition {
            transition,
            render,
            finish_render: None,
        })
    {
        return false;
    }
    update(SceneUpdate::TextWaitRemaining {
        id,
        clear_page,
        render,
    })
}

#[derive(Clone, Copy)]
pub struct SceneFade {
    pub duration_ticks: u32,
    pub delay_ticks: u32,
}

pub fn run_opening_scene_probe_with_updates(
    files: &OpeningFiles,
    scope: ProbeScope,
    mut present: impl FnMut(&advhd_vm::TextSubmission, advhd_vm::TextWait, bool, Frame) -> bool,
    on_audio: impl FnMut(AudioEvent),
    update: impl FnMut(SceneUpdate<'_>) -> bool,
) -> bool {
    run_opening_scene_probe_with_lazy_frames(
        files,
        scope,
        |text, wait, can_continue, render| present(text, wait, can_continue, render()),
        on_audio,
        update,
    )
}

/// Checkpoint replay can advance text waits without composing off-screen frames.
pub fn run_opening_scene_probe_with_lazy_frames(
    files: &OpeningFiles,
    scope: ProbeScope,
    present: impl FnMut(&advhd_vm::TextSubmission, advhd_vm::TextWait, bool, &dyn Fn() -> Frame) -> bool,
    on_audio: impl FnMut(AudioEvent),
    update: impl FnMut(SceneUpdate<'_>) -> bool,
) -> bool {
    run_scene_probe_with_lazy_frames(
        files,
        scope,
        &StoryEntry::Opening,
        present,
        on_audio,
        update,
    )
}

pub fn run_scene_probe_with_lazy_frames(
    files: &OpeningFiles,
    scope: ProbeScope,
    entry: &StoryEntry,
    present: impl FnMut(&advhd_vm::TextSubmission, advhd_vm::TextWait, bool, &dyn Fn() -> Frame) -> bool,
    on_audio: impl FnMut(AudioEvent),
    update: impl FnMut(SceneUpdate<'_>) -> bool,
) -> bool {
    run_scene_probe_impl(files, scope, entry, None, false, present, on_audio, update)
}

/// Validate the versioned continuation contract before restoring host state.
/// The persistent envelope additionally authenticates the complete payload hash.
pub fn validate_scene_snapshot(
    scope: ProbeScope,
    entry: &StoryEntry,
    bytes: &[u8],
) -> Result<(), String> {
    state_codec::validate(scope, entry, bytes)
}

/// Restore an owned core state at its exact pre-text dispatch continuation.
/// Host presentation queues and the decision-journal prefix are a separate,
/// simultaneous checkpoint and must be restored by the caller.
pub fn run_scene_probe_with_state(
    files: &OpeningFiles,
    scope: ProbeScope,
    entry: &StoryEntry,
    resume: Option<&[u8]>,
    present: impl FnMut(&advhd_vm::TextSubmission, advhd_vm::TextWait, bool, &dyn Fn() -> Frame) -> bool,
    on_audio: impl FnMut(AudioEvent),
    update: impl FnMut(SceneUpdate<'_>) -> bool,
) -> bool {
    run_scene_probe_impl(files, scope, entry, resume, true, present, on_audio, update)
}
#[allow(clippy::too_many_arguments)]
fn run_scene_probe_impl(
    files: &OpeningFiles,
    scope: ProbeScope,
    entry: &StoryEntry,
    resume: Option<&[u8]>,
    snapshots_enabled: bool,
    mut present: impl FnMut(
        &advhd_vm::TextSubmission,
        advhd_vm::TextWait,
        bool,
        &dyn Fn() -> Frame,
    ) -> bool,
    mut on_audio: impl FnMut(AudioEvent),
    mut update: impl FnMut(SceneUpdate<'_>) -> bool,
) -> bool {
    let restore_started = resume.map(|_| std::time::Instant::now());
    entry.validate().expect("valid story entry");
    let is_opening = matches!(entry, StoryEntry::Opening);
    #[cfg(feature = "lua-menu")]
    if let StoryEntry::After { selection, .. } = entry {
        after_gallery::after_gallery_launch_plan(files.calls.parent().unwrap(), *selection)
            .expect("verified AFTER original scripts");
    }
    #[cfg(feature = "lua-menu")]
    if let StoryEntry::Scene { selection, .. } = entry {
        scene_replay::scene_replay_launch_plan(files.calls.parent().unwrap(), *selection)
            .expect("verified Scene original scripts");
    }
    #[cfg(not(feature = "lua-menu"))]
    assert!(
        is_opening,
        "AFTER requires lua-menu original-sample validation"
    );
    let ProbeScope {
        session_resource_cache,
        resource_cache_diagnostics,
        include_transition,
        include_next_layer,
        include_bgm,
        include_sound,
        include_pna,
        include_pna_play,
        extended_stop,
        retain_history_checkpoints,
        delegate_audio_playback,
        transferred_text_limit,
        follow_script_transfers,
        timer_input_enabled,
        pna_input_enabled,
        window_effects_enabled,
        parallel_callbacks_enabled,
        phase_checkpoint_enabled,
        scene_phase_checkpoint_enabled,
        mixed_scene_phase_checkpoint_enabled,
        staged_scene_capture_enabled,
        parallel_skip_enabled,
    } = scope;
    assert!(
        !delegate_audio_playback || !retain_history_checkpoints,
        "device playback checkpoints retain metadata rather than CPU PCM"
    );
    #[cfg(feature = "lua-menu")]
    let window = std::cell::RefCell::new(window_effects_enabled.then(|| {
        window_runtime::WindowRuntime::load(files.calls.parent().unwrap())
            .expect("verified original window Lua")
    }));
    #[cfg(not(feature = "lua-menu"))]
    assert!(
        !window_effects_enabled,
        "Original window effects require lua-menu"
    );
    #[cfg(feature = "lua-menu")]
    let mut update = |event: SceneUpdate<'_>| {
        let delta = match &event {
            SceneUpdate::Tick(d) | SceneUpdate::EffectTick(d) | SceneUpdate::AnimationTick(d) => {
                Some(*d)
            }
            _ => None,
        };
        if !update(event) {
            return false;
        }
        if let Some(delta) = delta {
            if let Some(w) = window.borrow_mut().as_mut() {
                if w.advance(delta)
                    && !update(SceneUpdate::WindowOpacity {
                        alphas: w.alphas,
                        open: w.open,
                        active: w.active(),
                        close_name: w.close_name,
                    })
                {
                    return false;
                }
            }
        }
        true
    };
    let include_layer_order = extended_stop != 0;
    use advhd_script::native_graphics::GraphicsLoadParameters;
    use advhd_vm::*;
    use std::rc::Rc;
    #[derive(serde::Serialize, serde::Deserialize)]
    struct PnaFrame {
        origin: [i32; 2],
        encoded: Vec<u8>,
        #[serde(skip)]
        decoded: std::cell::OnceCell<Result<advhd_image::DecodedImage, String>>,
    }
    impl PnaFrame {
        fn image(&self) -> Result<&advhd_image::DecodedImage, &str> {
            self.decoded
                .get_or_init(|| {
                    advhd_image::decode_png_rgba8(&self.encoded, Default::default())
                        .map_err(|error| error.to_string())
                })
                .as_ref()
                .map_err(String::as_str)
        }
    }
    #[derive(Clone, serde::Serialize, serde::Deserialize)]
    enum ImagePayload {
        Standard(Rc<advhd_image::DecodedImage>),
        Movie {
            rgba: Option<Rc<[u8]>>,
        },
        PnaCharacter {
            canvas: (u32, u32),
            source: Rc<[u8]>,
            composite: Option<Rc<advhd_image::DecodedImage>>,
        },
        Pna {
            canvas: (u32, u32),
            images: Rc<[PnaFrame]>,
            prepared: Vec<i16>,
        },
    }
    impl ImagePayload {
        fn size(&self) -> (u32, u32) {
            match self {
                Self::Standard(p) => (p.width(), p.height()),
                Self::Movie { .. } => (1280, 720),
                Self::Pna { canvas, .. } | Self::PnaCharacter { canvas, .. } => *canvas,
            }
        }
    }
    #[derive(serde::Serialize, serde::Deserialize, Clone)]
    struct LayerDrawInstruction {
        issue: AdditiveDrawIssue,
        script: String,
        pc: usize,
        opcode: u8,
        operands: Vec<u8>,
    }

    #[derive(Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    enum AdditiveDrawIssue {
        Mask,
        Postprocessing,
    }

    impl AdditiveDrawIssue {
        const ALL: [Self; 2] = [Self::Mask, Self::Postprocessing];

        fn applies(self, graphic: &StandardGraphic<ImagePayload>) -> bool {
            graphic.kind == GraphicKind::Standard
                && graphic.option == 6
                && match self {
                    Self::Mask => graphic.secondary_mask.is_some(),
                    Self::Postprocessing => graphic
                        .effects
                        .iter()
                        .any(|effect| *effect != LayerEffect::Monochrome),
                }
        }
    }

    fn render_scene(
        scene: &SceneState<StandardGraphic<ImagePayload>, ()>,
        noise_effects: &noise::NamedEffects,
        host: &Host,
        pc: usize,
    ) -> Frame {
        let profile = host
            .profile_first_render
            .replace(false)
            .then(std::time::Instant::now);
        // Logical canvas is this sample's verified game configuration, not
        // the device's screen size. Android scales the completed canvas.
        let mut frame = Frame::black(1280, 720);
        let [camera_x, camera_y] = scene.camera_scale();
        let rain_layers: Vec<_> = noise_effects
            .effects()
            .values()
            .filter_map(|effect| {
                let noise::NamedEffect::Rain(rain) = effect else {
                    return None;
                };
                Some((rain, rain.attachment(scene.layer_order())))
            })
            .collect();
        for name in scene.layer_order() {
            let g = &scene.layer(name).unwrap().payload;
            if !g.enabled {
                continue;
            }
            assert_eq!(&g.vectors[1][..2], &[0.0; 2], "3D rotation unsupported");
            let layer_started = profile.map(|_| std::time::Instant::now());
            let (size, rgba, origin) = match &g.payload {
                ImagePayload::Standard(image)
                | ImagePayload::PnaCharacter {
                    composite: Some(image),
                    ..
                } => ([image.width(), image.height()], image.rgba(), [0.0; 2]),
                ImagePayload::Movie { rgba: Some(rgba) } => ([1280, 720], rgba.as_ref(), [0.0; 2]),
                ImagePayload::Movie { rgba: None } => continue,
                ImagePayload::PnaCharacter {
                    composite: None, ..
                } => continue,
                ImagePayload::Pna { canvas, images, .. } => {
                    let Some(index) = g.pna.as_ref().unwrap().visible_frame() else {
                        continue;
                    };
                    let selected = &images[usize::try_from(index).unwrap()];
                    let image = selected
                        .image()
                        .unwrap_or_else(|error| panic!("PNA frame {index} at PC {pc}: {error}"));
                    let size = [image.width(), image.height()];
                    let mut offset = selected.origin.map(|value| value as f32);
                    if selected.origin != [0, 0] || (size[0], size[1]) != *canvas {
                        // Native 489A7E reads signed offsets from the image record,
                        // and 489AA4/489AD7 write them to the child position.
                        // 4D36DF builds the parent canvas transform, then
                        // 4D3766 supplies it to the child's drawing path.
                        offset = crate::pna_transform::child_offset(
                            [canvas.0, canvas.1],
                            size,
                            offset,
                            [g.vectors[2][0] * camera_x, g.vectors[2][1] * camera_y],
                            g.vectors[1][2],
                        );
                    }
                    (size, image.rgba(), offset)
                }
            };
            let mask = g.secondary_mask.as_ref().map(|mask| {
                let ImagePayload::Standard(mask) = mask else {
                    unreachable!("layer mask loader uses PNG")
                };
                (mask.as_ref(), g.secondary_mask_offset)
            });
            let transform = crate::frame::LayerTransform {
                position: [g.vectors[0][0] + origin[0], g.vectors[0][1] + origin[1]],
                scale: [g.vectors[2][0] * camera_x, g.vectors[2][1] * camera_y],
                z_degrees: g.vectors[1][2],
            };
            if !transform.scale.contains(&0.0)
                && AdditiveDrawIssue::ALL.iter().any(|issue| issue.applies(g))
            {
                let source = host.unverified_layer_draws[name]
                    .iter()
                    .find(|source| source.issue.applies(g))
                    .unwrap();
                let layer = String::from_utf16_lossy(name);
                panic!(
                    "additive draw with a mask or postprocessing is unverified: script={} PC=0x{:X} opcode=0x{:02X} operands={:02X?} layer={layer:?} option={} effects={:?} mask={}",
                    source.script, source.pc, source.opcode, source.operands, g.option,
                    g.effects, mask.is_some(),
                );
            }
            let paint = crate::frame::LayerPaint {
                linear_sampling: matches!(g.option, 1 | 6),
                color: g.color,
                source_rect: g.source_rect,
                additive: g.kind == GraphicKind::Standard && g.option == 6,
            };
            if layer_started.is_some() {
                state_codec::profile(layer_started, &format!("image_ready layer={} size={size:?} option={} effects={:?} position={:?} scale={:?} z={} color={:?}", String::from_utf16_lossy(name), g.option, g.effects, transform.position, transform.scale, transform.z_degrees, g.color));
            }
            if let ImagePayload::Standard(image) = &g.payload {
                frame.standard_cached(
                    image,
                    transform,
                    paint,
                    &g.effects,
                    mask,
                    &mut host.filter_cache.borrow_mut(),
                );
            } else {
                frame.standard_transformed(size, rgba, transform, paint, &g.effects, mask);
            }
            if layer_started.is_some() {
                state_codec::profile(
                    layer_started,
                    &format!("layer_drawn layer={}", String::from_utf16_lossy(name)),
                );
            }
            for effect in noise_effects.effects().values() {
                match effect {
                    noise::NamedEffect::Noise(effect) if &effect.first_layer == name => {
                        assert_eq!(effect.first_layer, effect.second_layer);
                        frame.film_noise(effect);
                    }
                    _ => {}
                }
            }
            for &(rain, attachment) in &rain_layers {
                if attachment == Some(name) {
                    frame.rain(rain);
                }
            }
        }
        state_codec::profile(profile, "layers_drawn");
        frame.scene_effects(scene.effects());
        state_codec::profile(profile, "scene_effects");
        for (rain, attachment) in rain_layers {
            if attachment.is_none() {
                frame.rain(rain);
            }
        }
        if let Some(face) = host.face.as_deref() {
            frame.standard(
                [face.width(), face.height()],
                face.rgba(),
                [0.0, 451.0],
                [1.0; 2],
                [1.0; 4],
                &[],
            );
        }
        frame
    }
    struct Host {
        profile_first_render: std::cell::Cell<bool>,
        resources: Rc<std::cell::RefCell<session_resources::SessionResources>>,
        graphics_path: PathBuf,
        archive: indexed_archive::IndexedArchive,
        archive_name: Vec<u16>,
        notices: Vec<bool>,
        scene_snapshot: Vec<GraphicIdentity>,
        injected_capture: bool,
        selected_effect: Option<(u16, u8)>,
        special_resets: usize,
        next_archive: Option<PathBuf>,
        anna_archive: PathBuf,
        iyo_archive: PathBuf,
        general_graphics_archive: PathBuf,
        patch_graphics_archive: PathBuf,
        sd_archive: PathBuf,
        background_archive: PathBuf,
        character_archive: PathBuf,
        mask_archive: PathBuf,
        face_archive: PathBuf,
        face: Option<Rc<advhd_image::DecodedImage>>,
        filter_cache: std::cell::RefCell<crate::frame::LayerFilterCache>,
        mask: Option<Rc<advhd_image::DecodedImage>>,
        unverified_layer_draws: BTreeMap<Vec<u16>, Vec<LayerDrawInstruction>>,
    }
    impl Host {
        fn record_layer_draws(
            &mut self,
            scene: &SceneState<StandardGraphic<ImagePayload>, ()>,
            script: &str,
            instruction: advhd_script::Instruction<'_>,
            replaced_mask: Option<&[u16]>,
        ) {
            self.unverified_layer_draws
                .retain(|name, _| scene.layer(name).is_some());
            for name in scene.layer_order() {
                let graphic = &scene.layer(name).unwrap().payload;
                if !AdditiveDrawIssue::ALL
                    .iter()
                    .any(|issue| issue.applies(graphic))
                {
                    self.unverified_layer_draws.remove(name);
                    continue;
                }
                let issues = self.unverified_layer_draws.entry(name.clone()).or_default();
                issues.retain(|source| {
                    source.issue.applies(graphic)
                        && !(source.issue == AdditiveDrawIssue::Mask
                            && replaced_mask == Some(name.as_slice()))
                });
                // Preserve the earliest still-active cause of an unverified draw.
                for issue in AdditiveDrawIssue::ALL {
                    if issue.applies(graphic) && !issues.iter().any(|source| source.issue == issue)
                    {
                        issues.push(LayerDrawInstruction {
                            issue,
                            script: script.to_owned(),
                            pc: instruction.pc,
                            opcode: instruction.opcode,
                            operands: instruction.operands.to_vec(),
                        });
                    }
                }
            }
        }

        fn external_archive(&self, id: &GraphicIdentity) -> Result<&Path, String> {
            for path in [
                Some(&self.background_archive),
                Some(&self.character_archive),
                Some(&self.sd_archive),
                Some(&self.anna_archive),
                Some(&self.iyo_archive),
                Some(&self.general_graphics_archive),
                Some(&self.patch_graphics_archive),
                self.next_archive.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                let name: Vec<u16> = path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .encode_utf16()
                    .collect();
                if id.archive == name {
                    return Ok(path);
                }
            }
            Err("unconfigured graphics archive".into())
        }
    }
    impl GraphicsHost for Host {
        type Payload = ImagePayload;
        type Error = String;
        fn decode_layer_name(&mut self, name: &[u8]) -> Result<Vec<u16>, String> {
            if !name.is_ascii() {
                return Err("sample host only verifies ASCII names".into());
            }
            Ok(name.iter().map(|&b| u16::from(b)).collect())
        }
        fn resolve(
            &mut self,
            layer_name: &[u16],
            resource_name: &[u16],
        ) -> Result<ResolvedGraphic, String> {
            let resource = String::from_utf16(resource_name).map_err(|e| e.to_string())?;
            let resource_bytes = resource.as_bytes();
            let archive_name = if resource.eq_ignore_ascii_case("WHITE.PNG")
                || resource.eq_ignore_ascii_case("BLACK.PNG")
            {
                // Original ArcFileName.lua: WHITE.PNG and REPLAY_EXE BLACK.PNG use Graphic.arc.
                self.general_graphics_archive
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .encode_utf16()
                    .collect()
            } else if resource_bytes
                .get(..4)
                .is_some_and(|p| p.eq_ignore_ascii_case(b"ev_c"))
            {
                self.next_archive
                    .as_ref()
                    .ok_or("next archive is not configured")?
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .encode_utf16()
                    .collect()
            } else if resource_bytes
                .get(..4)
                .is_some_and(|p| p.eq_ignore_ascii_case(b"ev_s") || p.eq_ignore_ascii_case(b"ev_r"))
            {
                // Original getGraphicsArcFileName routes ev_s to Chip9.arc.
                self.sd_archive
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .encode_utf16()
                    .collect()
            } else if let Some(path) = match resource_bytes.get(..4) {
                Some(prefix) if prefix.eq_ignore_ascii_case(b"ev_a") => Some(&self.anna_archive),
                Some(prefix)
                    if prefix.eq_ignore_ascii_case(b"ev_i")
                        || prefix.eq_ignore_ascii_case(b"ev_g") =>
                {
                    Some(&self.iyo_archive)
                }
                Some(prefix) if prefix.eq_ignore_ascii_case(b"cut_") => {
                    Some(&self.patch_graphics_archive)
                }
                _ => None,
            } {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .encode_utf16()
                    .collect()
            } else if resource_bytes
                .get(..2)
                .is_some_and(|p| p.eq_ignore_ascii_case(b"bg"))
            {
                // Original getGraphicsArcFileName routes `bg` to Chip3.arc.
                self.background_archive
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .encode_utf16()
                    .collect()
            } else if resource_bytes
                .get(..2)
                .is_some_and(|p| p.eq_ignore_ascii_case(b"st"))
            {
                // Original getGraphicsArcFileName routes `st` to Chip4.arc.
                self.character_archive
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .encode_utf16()
                    .collect()
            } else {
                self.archive_name.clone()
            };
            Ok(ResolvedGraphic {
                layer_name: layer_name.to_vec(),
                identity: GraphicIdentity {
                    archive: archive_name,
                    resource: resource_name.to_vec(),
                },
            })
        }
        fn create_standard(
            &mut self,
            id: &GraphicIdentity,
            _: bool,
            _: u8,
        ) -> Result<Self::Payload, String> {
            let name = String::from_utf16(&id.resource).map_err(|e| e.to_string())?;
            if id.archive != self.archive_name {
                let path = self.external_archive(id)?.to_owned();
                let image = self.resources.borrow_mut().png(&path, &name)?;
                return Ok(ImagePayload::Standard(image));
            }
            let count = self.archive.matching_count(&name);
            if count != 1 {
                return Err(format!("expected unique graphics entry, got {count}"));
            }
            let image = self
                .resources
                .borrow_mut()
                .png_lazy(&self.graphics_path, &name, || {
                    self.archive
                        .unique_payload(&name)
                        .map_err(|error| error.to_string())
                })?;
            Ok(ImagePayload::Standard(image))
        }
        fn has_mos(&mut self, id: &GraphicIdentity) -> Result<bool, String> {
            let name = String::from_utf16(&id.resource).map_err(|e| e.to_string())?;
            let file = name.rsplit(['\\', '/']).next().unwrap();
            let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
            let companion = format!("{stem}.mos");
            if id.archive != self.archive_name {
                let path = self.external_archive(id)?.to_owned();
                return self.resources.borrow_mut().has_resource(&path, &companion);
            }
            Ok(self.archive.matching_count(&companion) != 0)
        }
        fn notify_mos(&mut self, present: bool) {
            self.notices.push(present);
        }
    }
    impl PnaGraphicsHost for Host {
        fn resolve_pna(
            &mut self,
            _layer: &[u16],
            resource: &[u16],
        ) -> Result<GraphicIdentity, String> {
            let resource_name = String::from_utf16(resource)
                .map_err(|e| e.to_string())?
                .to_ascii_lowercase();
            let archive = if resource_name.starts_with("st") {
                self.character_archive
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .encode_utf16()
                    .collect()
            } else if resource_name.starts_with("an") {
                self.archive_name.clone()
            } else {
                return Err("unverified PNA archive route".into());
            };
            Ok(GraphicIdentity {
                archive,
                resource: resource.to_vec(),
            })
        }
        fn create_pna(
            &mut self,
            id: &GraphicIdentity,
            _: bool,
            _: u8,
        ) -> Result<Self::Payload, String> {
            let name = String::from_utf16(&id.resource).map_err(|e| e.to_string())?;
            if id.archive != self.archive_name {
                let path = self.external_archive(id)?.to_owned();
                let source = self.resources.borrow_mut().pna_source(&path, &name)?;
                let pna = advhd_image::Pna::parse(&source).map_err(|e| e.to_string())?;
                return Ok(ImagePayload::PnaCharacter {
                    canvas: pna.canvas_size(),
                    source,
                    composite: None,
                });
            }
            if self.archive.matching_count(&name) != 1 {
                return Err("PNA archive identity mismatch".into());
            }
            let payload = self
                .archive
                .unique_payload(&name)
                .map_err(|error| error.to_string())?;
            let pna = advhd_image::Pna::parse(&payload).map_err(|e| e.to_string())?;
            let mut images = Vec::new();
            for record in pna.records() {
                if record.raw_record()[..4] != [0; 4] {
                    return Err("initial PNA child creation is unimplemented".into());
                }
                images.push(PnaFrame {
                    origin: [record.x(), record.y()],
                    encoded: record.payload().to_vec(),
                    decoded: std::cell::OnceCell::new(),
                });
            }
            Ok(ImagePayload::Pna {
                canvas: pna.canvas_size(),
                images: images.into(),
                prepared: Vec::new(),
            })
        }
    }
    impl FaceHost for Host {
        type Error = String;

        fn apply_face(&mut self, resource: Option<&str>) -> Result<(), String> {
            self.face = if let Some(resource) = resource {
                Some(
                    self.resources
                        .borrow_mut()
                        .png(&self.face_archive, resource)?,
                )
            } else {
                None
            };
            Ok(())
        }
    }
    impl PnaCharacterHost for Host {
        fn prepare_character_parts(
            &mut self,
            id: &GraphicIdentity,
            payload: &ImagePayload,
            indices: &[i16],
        ) -> Result<ImagePayload, String> {
            let ImagePayload::PnaCharacter { canvas, source, .. } = payload else {
                return Err("character part selection requires a static PNA".into());
            };
            let path = self.external_archive(id)?.to_owned();
            let name = String::from_utf16(&id.resource).map_err(|error| error.to_string())?;
            let composite = self
                .resources
                .borrow_mut()
                .character(&path, &name, source, indices)?;
            Ok(ImagePayload::PnaCharacter {
                canvas: *canvas,
                source: source.clone(),
                composite: Some(composite),
            })
        }
    }
    impl PnaAnimationHost for Host {
        fn prepare_pna_frames(
            &mut self,
            payload: &mut Self::Payload,
            frames: &[i16],
            deferred: bool,
        ) -> Result<u32, String> {
            let ImagePayload::Pna {
                images, prepared, ..
            } = payload
            else {
                return Err("not a PNA payload".into());
            };
            for &index in frames {
                let index = usize::try_from(index).map_err(|_| "negative PNA frame")?;
                let frame = images
                    .get(index)
                    .ok_or("PNA frame exceeds resource records")?;
                if !deferred {
                    frame.image()?;
                }
            }
            *prepared = frames.to_vec();
            // Explicit predecoded CPU resource fixture with zero preparation
            // ticks, not a renderer or measured original GPU upload duration.
            Ok(0)
        }
    }
    // This is a prepared-resource fixture for VM state tracing, not a renderer.
    // The actual prefetch loop and image capture are not simulated as supported.
    impl TransitionCompletionHost for Host {
        fn clear_transition_capture(&mut self) {
            self.mask = None; // native 499120 releases component+224
            self.injected_capture = false;
            self.selected_effect = None;
        }
        fn has_mos(&mut self) -> bool {
            self.scene_snapshot
                .clone()
                .iter()
                .any(|id| GraphicsHost::has_mos(self, id).unwrap())
        }
        fn notify_mos(&mut self, present: bool) {
            self.notices.push(present);
        }
        fn reset_special_layers(&mut self) {
            // This fixture's scene type only permits standard layers, so there
            // are no native type-12 objects to reset.
            self.special_resets += 1;
        }
    }
    impl TransitionHost for Host {
        type Error = String;
        fn prepare_transition_resources(&mut self) -> Result<(), String> {
            if self.scene_snapshot.is_empty() {
                return Err("prepared-state fixture lacks scene".into());
            }
            Ok(())
        }
        fn capture_present(&self) -> bool {
            self.injected_capture
        }
        fn effect_available(&self, index: u16) -> bool {
            // Live scene table and constructor (EDI = scene + 0x24) agree:
            // 0 -> 5160C0, 22 -> 5196F0, 38 -> 51CDB0; live table also has
            // 37 -> 51CC20 and 39 -> 51CF40. Controller state only, no pixels.
            matches!(
                index,
                0 | 5..=11 | 14..=17 | 22..=25 | 28 | 30..=32 | 36 | 37 | 38 | 39 | 100
                    ..=102
            ) || index == 13
        }
        fn select_transition(&mut self, index: u16, style: u8) -> Result<(), String> {
            if !matches!(
                (index, style),
                (
                    0 | 5..=11
                        | 14..=17
                        | 22
                        | 23..=24
                        | 25
                        | 28
                        | 30..=32
                        | 36
                        | 37
                        | 38
                        | 39
                        | 100..=102,
                    0
                ) | (15 | 17 | 22, 1)
                    | (13 | 17 | 22 | 100, 2)
            ) {
                return Err("unverified fixture effect/style".into());
            }
            if index == 100 && self.mask.is_none() {
                return Err("effect 100 requires decoded mask".into());
            }
            self.selected_effect = Some((index, style));
            Ok(())
        }
        fn clear_captured_layer(&mut self) {
            self.injected_capture = false;
        }
    }
    impl TransitionMaskHost for Host {
        type Error = String;
        fn load_transition_mask(&mut self, resource: &[u8]) -> Result<(), String> {
            // Actual ArcFileName Lua routes efmsk_ to Chip1.arc.
            if !resource
                .get(..6)
                .is_some_and(|p| p.eq_ignore_ascii_case(b"efmsk_"))
            {
                return Err("unverified transition resource route".into());
            }
            let name = std::str::from_utf8(resource).map_err(|e| e.to_string())?;
            let bytes = read_archive(&self.mask_archive).map_err(|e| e.to_string())?;
            let archive = WillV2Archive::parse(&bytes).map_err(|e| e.to_string())?;
            let entry = archive
                .entries()
                .iter()
                .find(|e| e.name().eq_ignore_ascii_case(name))
                .ok_or("mask missing")?;
            let decoded = advhd_image::decode_png_rgba8(entry.raw_payload(), Default::default())
                .map_err(|e| e.to_string())?;
            self.mask = Some(Rc::new(decoded));
            Ok(())
        }
    }
    #[derive(serde::Serialize, serde::Deserialize, Clone)]
    enum AsyncTransitionKind {
        Captured(CapturedTransition),
        Masked,
    }

    #[derive(serde::Serialize, serde::Deserialize, Clone)]
    struct AsyncSceneTransition {
        pc: usize,
        ticks: u32,
        kind: AsyncTransitionKind,
    }

    fn advance_scene_transition(
        vm: &mut NativeScriptVm<'_, '_>,
        host: &mut Host,
        scene: &SceneState<StandardGraphic<ImagePayload>, ()>,
        noise: &noise::NamedEffects,
        pending: &mut Option<AsyncSceneTransition>,
        phase_effects: &mut ScenePhaseEffects,
        update: &mut impl FnMut(SceneUpdate<'_>) -> bool,
    ) -> bool {
        let complete = vm.advance_transition(16).completion_event;
        if let Some(transition) = pending.as_mut() {
            transition.ticks += 1;
            if transition.ticks % 4 == 0 || complete {
                let pc = transition.pc;
                let progress = vm.transition_progress().unwrap_or(1.0);
                let transform = if phase_effects.mixed {
                    phase_effects.draw(vm)
                } else {
                    None
                };
                let render = || {
                    render_scene(scene, noise, host, pc).shake(if phase_effects.staged_capture {
                        transform
                    } else {
                        None
                    })
                };
                let finish = |frame: Frame| frame.shake(transform);
                let finish_render = (!phase_effects.staged_capture && transform.is_some())
                    .then_some(&finish as &dyn Fn(Frame) -> Frame);
                let event = match transition.kind {
                    AsyncTransitionKind::Captured(_) => SceneUpdate::CapturedTransitionProgress {
                        pc,
                        progress,
                        complete,
                        target: Some(&render),
                        finish_render,
                    },
                    AsyncTransitionKind::Masked => SceneUpdate::MaskedProgress {
                        pc,
                        progress,
                        complete,
                        target: Some(&render),
                        finish_render,
                    },
                };
                if !update(event) {
                    return false;
                }
            } else {
                // The ordinary publication above owns draw RNG, last_shake,
                // retained transition targets and journal observations. Between
                // those boundaries only sample the current deterministic scene.
                let pc = transition.pc;
                let progress = vm.transition_progress().expect("active transition clock");
                let render = || render_scene(scene, noise, host, pc);
                let presentation = match transition.kind {
                    AsyncTransitionKind::Captured(_) => TransitionPresentation::CapturedTarget {
                        progress,
                        render: &render,
                    },
                    AsyncTransitionKind::Masked => TransitionPresentation::MaskedTarget {
                        progress,
                        render: &render,
                    },
                };
                if !present_read_only_scene(pc, noise, vm.scene_shake(), presentation, update) {
                    return false;
                }
            }
        }
        if complete {
            *pending = None;
            assert!(vm.consume_transition_completion(host, true));
        }
        true
    }

    state_codec::profile(restore_started, "setup");
    let opening_path = files.opening.clone();
    let graphics_path = files.graphics.clone();
    let calls_path = files.calls.clone();
    let reference = files.entry.clone();
    let root_path = if is_opening {
        opening_path.clone()
    } else {
        calls_path.with_file_name("Rio1.arc")
    };
    let mut root_archive = indexed_archive::IndexedArchive::open(&root_path).unwrap();
    let root_payloads = root_archive.script_payloads().unwrap();
    state_codec::profile(restore_started, "root_archive_read");
    let initial_bytes = (!is_opening).then(|| read_archive(&calls_path).unwrap());
    let initial_archive = initial_bytes
        .as_ref()
        .map(|bytes| WillV2Archive::parse(bytes).unwrap());
    let reference = if is_opening {
        reference
    } else {
        "mainmenu.ws2".into()
    };
    let (initial_name, initial_payload): (String, std::borrow::Cow<'_, [u8]>) =
        if let Some(archive) = initial_archive.as_ref() {
            let entries: Vec<_> = archive
                .entries()
                .iter()
                .filter(|entry| entry.name().eq_ignore_ascii_case(&reference))
                .collect();
            assert_eq!(entries.len(), 1);
            (
                entries[0].name().to_owned(),
                std::borrow::Cow::Borrowed(entries[0].raw_payload()),
            )
        } else {
            assert_eq!(root_archive.matching_count(&reference), 1);
            let name = root_archive
                .entries
                .iter()
                .find(|entry| entry.name.eq_ignore_ascii_case(&reference))
                .unwrap()
                .name
                .clone();
            let payload = if let Some((_, payload)) = root_payloads
                .iter()
                .find(|(entry_name, _)| *entry_name == name)
            {
                std::borrow::Cow::Borrowed(payload.as_slice())
            } else {
                std::borrow::Cow::Owned(root_archive.unique_payload(&name).unwrap())
            };
            (name, payload)
        };
    let body: Vec<_> = Footer8Envelope::split_raw(&initial_payload)
        .unwrap()
        .encoded_body
        .iter()
        .map(|b| b.rotate_right(2))
        .collect();
    let mut script_identity = Path::new(&initial_name)
        .file_stem()
        .unwrap()
        .to_str()
        .unwrap()
        .to_ascii_uppercase();
    let program = NativeProgram::decode(&body, 1_000_000)
        .unwrap()
        .with_origin(script_identity.clone());
    struct ScriptArchive<'data, 'body> {
        payloads: BTreeMap<Vec<u8>, &'data [u8]>,
        bodies: BTreeMap<Vec<u8>, std::cell::OnceCell<Vec<u8>>>,
        programs: BTreeMap<Vec<u8>, std::cell::OnceCell<NativeProgram<'body>>>,
    }
    impl<'data, 'body> ScriptArchive<'data, 'body> {
        fn new(archive: &'data WillV2Archive<'data>) -> Self {
            Self::from_entries(
                archive
                    .entries()
                    .iter()
                    .map(|entry| (entry.name(), entry.raw_payload())),
            )
        }
        fn from_entries(entries: impl IntoIterator<Item = (&'data str, &'data [u8])>) -> Self {
            let mut payloads = BTreeMap::new();
            for (name, payload) in entries {
                let path = Path::new(name);
                let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                    continue;
                };
                if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("ws2"))
                {
                    payloads
                        .entry(stem.as_bytes().to_ascii_uppercase())
                        .or_insert(payload);
                }
            }
            let bodies = payloads
                .keys()
                .cloned()
                .map(|name| (name, std::cell::OnceCell::new()))
                .collect();
            let programs = payloads
                .keys()
                .cloned()
                .map(|name| (name, std::cell::OnceCell::new()))
                .collect();
            Self {
                payloads,
                bodies,
                programs,
            }
        }

        fn body(&'body self, name: &[u8]) -> Option<&'body [u8]> {
            let key = name.to_ascii_uppercase();
            let payload = self.payloads.get(&key)?;
            Some(self.bodies[&key].get_or_init(|| {
                Footer8Envelope::split_raw(payload)
                    .unwrap_or_else(|error| panic!("script {name:02x?}: {error:?}"))
                    .encoded_body
                    .iter()
                    .map(|byte| byte.rotate_right(2))
                    .collect()
            }))
        }

        fn identity(&self, program: &NativeProgram<'_>) -> Option<&str> {
            self.programs.iter().find_map(|(name, cell)| {
                cell.get()
                    .filter(|candidate| std::ptr::eq(*candidate, program))
                    .map(|_| std::str::from_utf8(name).expect("ASCII script name"))
            })
        }

        fn program(&'body self, name: &[u8], root: bool) -> Option<&'body NativeProgram<'body>> {
            let body = self.body(name)?;
            let key = name.to_ascii_uppercase();
            Some(self.programs[&key].get_or_init(|| {
                let program = NativeProgram::decode(body, 1_000_000)
                    .unwrap_or_else(|error| panic!("script {name:02x?}: {error:?}"));
                if root {
                    program.with_origin(String::from_utf8(key.clone()).unwrap())
                } else {
                    program
                }
            }))
        }
    }
    if let Some(limit) = transferred_text_limit {
        assert!(limit > 0);
    }
    let root_scripts = ScriptArchive::from_entries(
        root_payloads
            .iter()
            .map(|(name, payload)| (name.as_str(), payload.as_slice())),
    );
    let mut decoder = Decoder::new(&body, Profile::AdvHd19910Candidate);
    let call_name = if !is_opening {
        b"LAYER_ORDER".to_vec()
    } else {
        loop {
            let i = decoder.next_instruction().unwrap().unwrap();
            if i.opcode == 4 {
                break i.operands[..i.operands.len() - 1].to_vec();
            }
        }
    };
    let mut scan = Decoder::new(&body, Profile::AdvHd19910Candidate);
    if is_opening && include_next_layer {
        use advhd_script::native_animation::{AnimationParameters, AnimationWaitParameters};
        let mut animation_scan = Decoder::new(&body, Profile::AdvHd19910Candidate);
        let mut counts = [0; 2];
        while let Some(i) = animation_scan.next_instruction().unwrap() {
            match i.opcode {
                0x14 => break,
                0x47 => {
                    let p = AnimationParameters::parse(i.operands).unwrap();
                    assert_eq!(p.group, 1);
                    assert!(matches!(p.curve, 1 | 2));
                    assert_eq!(p.repeat, 0);
                    counts[0] += 1;
                }
                0x48 => {
                    let p = AnimationWaitParameters::parse(i.operands).unwrap();
                    assert!(p.repeat_override >= -1);
                    assert!(matches!(p.wait_mode, 0 | 2 | 3));
                    assert_eq!(p.flag, 0);
                    assert!(p.callback.is_empty());
                    counts[1] += 1;
                }
                _ => {}
            }
        }
        eprintln!("OPENING_ANIMATION_PARAMETERS create={} start={} parsed=true scope=linear_scan_not_execution", counts[0], counts[1]);
    }
    let mut graphics_names = Vec::new();
    while let Some(i) = scan.next_instruction().unwrap() {
        if i.opcode == 0x33 {
            graphics_names.push(
                GraphicsLoadParameters::parse(i.operands)
                    .unwrap()
                    .resource_name
                    .to_vec(),
            );
            if graphics_names.len() == 2 {
                break;
            }
        }
    }
    state_codec::profile(restore_started, "initial_program_ready");
    let calls_bytes = read_archive(&calls_path).unwrap();
    let calls = WillV2Archive::parse(&calls_bytes).unwrap();
    let call_scripts = ScriptArchive::new(&calls);
    // Callback programs need their own source identity for text/read tracking.
    let callback_scripts = ScriptArchive::new(&calls);
    let system_roots = Some(ScriptArchive::new(&calls));
    let transfer_scripts = |name: &[u8]| {
        // Verified getRioArcFileName routes for the sample's system scripts.
        match name {
            b"TITLE" | b"MAINMENU" | b"EVRET" | b"REPLAY_EXE" => system_roots.as_ref().unwrap(),
            _ => &root_scripts,
        }
    };

    let root_text_encoding = if is_opening {
        SampleTextEncoding::PatchGbk
    } else {
        SampleTextEncoding::OriginalCp932
    };
    let initial_text_encoding = if is_opening {
        SampleTextEncoding::PatchGbk
    } else {
        SampleTextEncoding::OriginalCp932
    };
    let text_encoding_for = |active: &NativeProgram<'_>| {
        if std::ptr::eq(active, &program) {
            initial_text_encoding
        } else if root_scripts.identity(active).is_some() {
            root_text_encoding
        } else if call_scripts.identity(active).is_some()
            || callback_scripts.identity(active).is_some()
            || system_roots.as_ref().unwrap().identity(active).is_some()
        {
            SampleTextEncoding::OriginalCp932
        } else {
            panic!("text program has no verified archive source");
        }
    };

    state_codec::profile(restore_started, "script_archives_ready");
    let graphics_archive = indexed_archive::IndexedArchive::open(&graphics_path).unwrap();
    state_codec::profile(restore_started, "graphics_archive_read");
    let resources = Rc::new(std::cell::RefCell::new(
        session_resources::SessionResources::new(
            session_resource_cache,
            resource_cache_diagnostics,
        ),
    ));
    let mut host = Host {
        profile_first_render: std::cell::Cell::new(resume.is_some()),
        resources: resources.clone(),
        graphics_path: graphics_path.clone(),
        archive: graphics_archive,
        archive_name: graphics_path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .encode_utf16()
            .collect(),
        notices: vec![],
        scene_snapshot: vec![],
        injected_capture: false,
        selected_effect: None,
        special_resets: 0,
        next_archive: if include_next_layer {
            files.next_graphics.clone()
        } else {
            None
        },
        sd_archive: graphics_path.with_file_name("Chip9.arc"),
        anna_archive: graphics_path.with_file_name("Chip6.arc"),
        iyo_archive: graphics_path.with_file_name("Chip8.arc"),
        general_graphics_archive: graphics_path.with_file_name("Graphic.arc"),
        patch_graphics_archive: files.opening.clone(),
        mask_archive: graphics_path.with_file_name("Chip1.arc"),
        face_archive: graphics_path.with_file_name("Chip5.arc"),
        face: None,
        filter_cache: Default::default(),
        background_archive: graphics_path.with_file_name("Chip3.arc"),
        character_archive: graphics_path.with_file_name("Chip4.arc"),
        mask: None,
        unverified_layer_draws: BTreeMap::new(),
    };
    let mut scene: SceneState<StandardGraphic<ImagePayload>, ()> = Default::default();
    // Explicit initial-state fixture, not a save-state importer. The observed
    // prefix writes its numeric inputs before using them. Capture is injected.
    // This profile follows the four original getVariableSize return values.
    let mut initial_flags = vec![false; 4000];
    // Original 46C900 -> 486CB0 -> 40F240 grows the empty numeric vector
    // and explicitly memset-zeroes all 300 floats, including system 200..300.
    // MAINMENU then clears only 0..200 on the selected AFTER branch.
    let mut initial_numbers = vec![0.0; 300];
    let entry_pc = match entry {
        StoryEntry::Opening => 0,
        StoryEntry::Scene {
            selection,
            permanent_flags,
        } => {
            for &flag in permanent_flags {
                initial_flags[usize::from(flag)] = true;
            }
            // Cold-title profile; the original branch sets flag127. No local reset.
            initial_numbers[99] = 2.0;
            initial_numbers[110] = f32::from(*selection);
            initial_numbers[101] = f32::from((*selection - 1) / 12 + 1);
            initial_numbers[103] = 2.0;
            0x29c
        }
        StoryEntry::After {
            selection,
            permanent_flags,
        } => {
            for &flag in permanent_flags {
                initial_flags[usize::from(flag)] = true;
            }
            initial_numbers[99] = f32::from(*selection);
            0x556
        }
    };
    let mut vm = NativeScriptVm::new(
        NativeControlVm::with_numbers(&program, initial_flags, initial_numbers, entry_pc).unwrap(),
        8,
    );
    if matches!(entry, StoryEntry::Scene { .. }) {
        vm.set_data_disabled(true);
        if resume.is_none()
            && !update(SceneUpdate::ShortcutRestrictions {
                gestures_disabled: false,
                data_disabled: true,
            })
        {
            return false;
        }
    }
    vm.set_timer_input_enabled(timer_input_enabled);
    vm.set_pna_input_enabled(pna_input_enabled);
    let mut audio = include_bgm.then(|| OpeningAudioFixture {
        resources,
        archive: files.bgm.clone().expect("configured Bgm archive"),
        voice: None,
        playback: Vec::new(),
        se_archive: include_sound.then(|| files.se.clone().expect("configured Se archive")),
        sounds: BTreeMap::new(),
        voice_key: "char".encode_utf16().collect(),
        other_voice_key: "bgv".encode_utf16().collect(),
        bgm_cut: 100,
        skip: false,
        mute: false,
        associated_scene_objects: 0,
        stored_sound_associations: 0,
        pan_table: if include_sound {
            advhd_vm::PanTable::parse(&streamed_resource_payload(&files.calls, "Pan.dat").unwrap())
                .unwrap()
        } else {
            Default::default()
        },
        pan_layers: Vec::new(),
        decode_pcm: !delegate_audio_playback,
        retain_detached_pcm: retain_history_checkpoints,
        detached_sounds: Vec::new(),
        detached_bgm: Vec::new(),
    });
    let mut opening_instructions = BTreeMap::new();
    let mut opening_decoder = Decoder::new(&body, Profile::AdvHd19910Candidate);
    while let Some(i) = opening_decoder.next_instruction().unwrap() {
        opening_instructions.insert(i.pc, i);
    }
    #[derive(Clone, serde::Serialize, serde::Deserialize)]
    struct NameFixture {
        encoding: SampleTextEncoding,
        text: Vec<u16>,
        visible: bool,
        #[serde(skip)]
        calls: Vec<&'static str>,
    }
    impl advhd_vm::SpeakerHost for NameFixture {
        type Error = ();
        fn translation_enabled(&self) -> bool {
            false
        }
        fn decode_name(&self, bytes: &[u8]) -> Result<Vec<u16>, ()> {
            self.encoding.decode(bytes).map_err(|_| ())
        }
        fn show_name_component(
            &mut self,
            _raw_name: &[u16],
            name: &[u16],
            alignment: u16,
        ) -> Result<bool, ()> {
            assert!(matches!(alignment, 0 | 1));
            // Explicit configured name-component fixture.
            self.text = name.to_vec();
            self.visible = true;
            self.calls.push("show_name_component");
            Ok(true)
        }
        fn clear_name_component_and_hide(&mut self) -> Result<(), ()> {
            self.text.clear();
            self.calls.push("clear_name_component");
            self.visible = false;
            self.calls.push("nameWindowVisible(false)");
            Ok(())
        }
    }
    // Explicit CPU fixture, not a loaded UI component or an executed Lua callback.
    let mut name_host = NameFixture {
        encoding: initial_text_encoding,
        text: vec![65],
        visible: true,
        calls: vec![],
    };
    // CPU message adapter, with explicit observed normal-mode configuration.
    // It retains real state; it does not call Lua or create GPU glyphs.
    #[derive(Clone, serde::Serialize, serde::Deserialize)]
    struct MessageComponent {
        text: Vec<u16>,
        active: bool,
        read_color: bool,
    }
    #[derive(Clone)]
    struct OpeningCheckpoint<'p, 'b> {
        vm: NativeScriptVm<'p, 'b>,
        scene: SceneState<StandardGraphic<ImagePayload>, ()>,
        audio: OpeningAudioFixture,
        read: BTreeMap<Vec<u16>, ReadLines>,
        pending: Vec<TextHistoryEntry>,
        current: TextSubmission,
        name: NameFixture,
        message: MessageComponent,
        captured_scene: Vec<GraphicIdentity>,
        transition_mask: Option<Rc<advhd_image::DecodedImage>>,
        face: Option<Rc<advhd_image::DecodedImage>>,
        capture_present: bool,
        selected_effect: Option<(u16, u8)>,
        special_resets: usize,
    }
    struct MessageHost<'a> {
        program: &'a NativeProgram<'a>,
        encoding: SampleTextEncoding,
        retain_history_checkpoints: bool,
        script: &'a str,
        scene: &'a SceneState<StandardGraphic<ImagePayload>, ()>,
        audio: &'a mut OpeningAudioFixture,
        name: &'a NameFixture,
        graphics: &'a Host,
        component: &'a mut MessageComponent,
        calls: &'a mut Vec<&'static str>,
    }
    impl MessageHost<'_> {
        fn capture_checkpoint<'p, 'b>(
            &self,
            vm: &NativeScriptVm<'p, 'b>,
            text: &TextState<Option<Rc<OpeningCheckpoint<'p, 'b>>>>,
            current: TextSubmission,
            message: MessageComponent,
        ) -> Result<Option<Rc<OpeningCheckpoint<'p, 'b>>>, &'static str> {
            if !std::ptr::eq(vm.active_program(), self.program) {
                return Err("script identity mismatch");
            }
            if !self.retain_history_checkpoints {
                return Ok(None);
            }
            Ok(Some(Rc::new(OpeningCheckpoint {
                vm: vm.clone(),
                scene: self.scene.clone(),
                audio: self.audio.clone(),
                read: text.read_lines.clone(),
                pending: text.history.pending().to_vec(),
                current,
                name: self.name.clone(),
                message,
                captured_scene: self.graphics.scene_snapshot.clone(),
                transition_mask: self.graphics.mask.clone(),
                face: self.graphics.face.clone(),
                capture_present: self.graphics.injected_capture,
                selected_effect: self.graphics.selected_effect,
                special_resets: self.graphics.special_resets,
            })))
        }
    }
    impl<'p, 'b: 'p> TextHost<'p, 'b> for MessageHost<'_> {
        type Error = &'static str;
        type Checkpoint = Option<Rc<OpeningCheckpoint<'p, 'b>>>;
        fn use_name_window(&self) -> bool {
            true
        }
        fn decode_text(&self, bytes: &[u8]) -> Result<Vec<u16>, Self::Error> {
            self.encoding.decode(bytes)
        }
        fn prepare_unvoiced_text(
            &self,
            text: &TextSubmission,
        ) -> Result<TextHistoryContext<Self::Checkpoint>, Self::Error> {
            if text.script != self.script.encode_utf16().collect::<Vec<_>>()
                || self.audio.skip
                || self.audio.mute
                || self.audio.associated_scene_objects != 0
                || self.audio.stored_sound_associations != 0
            {
                return Err("unsupported message configuration or voice association");
            }
            // This fixture represents the live normal branch: translation/auto/
            // overrides absent, message configuration exists, engine E0=0.
            // No previous source checkpoint before this first message.
            Ok(TextHistoryContext {
                mode: 0,
                source_checkpoint: None,
                metadata_index: 0,
            })
        }
        fn submit_and_capture(
            &mut self,
            vm: &NativeScriptVm<'p, 'b>,
            text: &TextState<Self::Checkpoint>,
        ) -> Result<Self::Checkpoint, Self::Error> {
            if !std::ptr::eq(vm.active_program(), self.program) {
                return Err("script identity mismatch");
            }
            let current = text.current.clone().unwrap();
            let message = MessageComponent {
                text: current.markup.text.clone(),
                active: true,
                read_color: current.was_read,
            };
            let saved = self.capture_checkpoint(vm, text, current, message.clone())?;
            *self.component = message;
            self.calls.extend([
                "setMessageColor(previous_read)",
                "submit_text",
                "activate_text",
                "capture_checkpoint",
            ]);
            Ok(saved)
        }
        fn archive_and_capture(
            &mut self,
            vm: &NativeScriptVm<'p, 'b>,
            text: &TextState<Self::Checkpoint>,
            submission: &TextSubmission,
        ) -> Result<Option<Self::Checkpoint>, Self::Error> {
            if !std::ptr::eq(vm.active_program(), self.program) {
                return Err("script identity mismatch");
            }
            let current = text.current.clone().ok_or("missing previous dialogue")?;
            let mut message = self.component.clone();
            message.read_color = submission.was_read;
            let saved = self.capture_checkpoint(vm, text, current, message)?;
            self.component.read_color = submission.was_read;
            self.calls
                .extend(["setMessageColor(previous_read)", "capture_archived_text"]);
            Ok(Some(saved))
        }
        fn complete_empty_page(&mut self, was_read: bool) -> Result<(), Self::Error> {
            AdvanceHost {
                audio: self.audio,
                message: self.component,
                calls: self.calls,
                clear_page: true,
                stop_voice: true,
            }
            .finish_unvoiced_page()?;
            self.component.read_color = was_read;
            Ok(())
        }
    }
    let mut text_state = TextState::default();
    let mut script_units: Vec<u16> = script_identity.encode_utf16().collect();
    // Derive addressable IDs from the actual decoded script, not a story constant.
    fn text_line_count(program: &NativeProgram<'_>) -> u32 {
        program
            .instructions()
            .iter()
            .filter(|i| i.opcode == 0x14)
            .map(|i| {
                advhd_script::native_text::TextParameters::parse(i.operands)
                    .unwrap()
                    .line_id
            })
            .max()
            .map_or(0, |line| line.checked_add(1).unwrap())
    }
    text_state.read_lines.insert(
        script_units.clone(),
        ReadLines::new(text_line_count(&program)),
    );
    let mut message = MessageComponent {
        text: vec![],
        active: false,
        read_color: false,
    };
    let mut message_calls = vec![];
    struct AdvanceHost<'a> {
        audio: &'a mut OpeningAudioFixture,
        message: &'a mut MessageComponent,
        calls: &'a mut Vec<&'static str>,
        clear_page: bool,
        stop_voice: bool,
    }
    impl TextAdvanceHost for AdvanceHost<'_> {
        type Error = &'static str;
        fn finish_unvoiced_page(&mut self) -> Result<(), Self::Error> {
            if self.stop_voice {
                if self.audio.stored_sound_associations != 0 {
                    return Err("stored voice associations require additional evidence");
                }
                let pattern = self.audio.voice_key.clone();
                self.audio
                    .stop_literal_matches(&pattern, AudioStop::Immediate)
                    .map_err(|_| "voice stop failed")?;
                self.calls.push("stop_click_voice");
            }
            if self.clear_page {
                self.message.text.clear();
                self.calls.push("clear_page");
            }
            self.calls.push("stopClickWaitAnimation");
            Ok(())
        }
    }
    let mut delivered_input = None;
    let mut prepared_title = None;
    let mut queued_input = None;
    let mut executed = vec![];
    let mut autosave_ordinal = 0u32;
    let mut noise_effects = noise::NamedEffects::default();
    let mut shake_draws = Vec::new();
    let mut shake_completions = 0;
    let mut unsealed_animation_batch = false;
    let mut parallel_boundary = false;
    let mut parallel_ticks = 0_u32;
    let mut idle_effect_ticks = 0_u32;
    let mut parallel_text_wait: Option<advhd_vm::TextWait> = None;
    let mut published_phase_root: Option<advhd_vm::TextWait> = None;
    let mut pacing_scene = false;
    let mut transferred = !is_opening;
    let mut after_prelude_reset = false;
    let mut transferred_texts = 0;
    let mut async_scene_transition: Option<AsyncSceneTransition> = None;
    let mut phase_effects = ScenePhaseEffects {
        mixed: mixed_scene_phase_checkpoint_enabled,
        staged_capture: staged_scene_capture_enabled,
        random: 1,
        last_shake: None,
        capture_verified: true,
    };
    // Counts WS2 dispatch attempts, excluding host scheduling and idle frames.
    // Bounded probes keep a whole-run budget; an unbounded transferred
    // story resets it only when the VM consumes an actual text page. Script
    // transfers alone cannot keep a no-input loop alive indefinitely.
    let mut execution_budget = 4000
        + opening_instructions.range(..extended_stop).count() * 4
        + if transferred_text_limit.is_some() {
            root_scripts
                .payloads
                .values()
                .map(|bytes| bytes.len())
                .sum::<usize>()
        } else {
            0
        };
    let mut execution_passes = 0;
    let mut callback_session = false;
    let mut timer_wait_ticks = 0;
    let mut timer_wait_pc = 0;
    let mut pna_wait_pc = 0;
    let mut animation_wait_pc = 0;
    let mut published_animation_input = None;
    #[derive(serde::Serialize, serde::Deserialize)]
    struct SavedHost {
        archive_name: Vec<u16>,
        notices: Vec<bool>,
        scene_snapshot: Vec<GraphicIdentity>,
        injected_capture: bool,
        selected_effect: Option<(u16, u8)>,
        special_resets: usize,
        face: Option<Rc<advhd_image::DecodedImage>>,
        mask: Option<Rc<advhd_image::DecodedImage>>,
        unverified_layer_draws: BTreeMap<Vec<u16>, Vec<LayerDrawInstruction>>,
    }
    #[derive(serde::Serialize, serde::Deserialize)]
    struct SavedCore {
        header: state_codec::Header,
        vm: advhd_vm::VmSnapshot,
        message_calls: Vec<String>,
        name_calls: Vec<String>,
        host: SavedHost,
        #[cfg(feature = "lua-menu")]
        window: Option<window_runtime::WindowRuntime>,
        scene: SceneState<StandardGraphic<ImagePayload>, ()>,
        text_state: TextState<()>,
        audio: Option<OpeningAudioFixture>,
        name_host: NameFixture,
        message: MessageComponent,
        script_identity: String,
        script_units: Vec<u16>,
        delivered_input: Option<TextWait>,
        prepared_title: Option<Frame>,
        queued_input: Option<TextWait>,
        executed: Vec<u8>,
        autosave_ordinal: u32,
        noise_effects: noise::NamedEffects,
        shake_draws: Vec<[f32; 2]>,
        shake_completions: usize,
        unsealed_animation_batch: bool,
        parallel_boundary: bool,
        parallel_ticks: u32,
        idle_effect_ticks: u32,
        parallel_text_wait: Option<TextWait>,
        published_phase_root: Option<TextWait>,
        pacing_scene: bool,
        transferred: bool,
        after_prelude_reset: bool,
        transferred_texts: usize,
        async_scene_transition: Option<AsyncSceneTransition>,
        phase_effects: ScenePhaseEffects,
        execution_budget: usize,
        execution_passes: usize,
        callback_session: bool,
        timer_wait_ticks: u32,
        timer_wait_pc: usize,
        pna_wait_pc: usize,
        animation_wait_pc: usize,
        published_animation_input: Option<u64>,
        gallery_flags: Vec<bool>,
    }
    let mut gallery_flags = [false; GALLERY_FLAG_COUNT];
    if resume.is_none()
        && !update(SceneUpdate::GalleryFlags {
            flags: &capture_gallery_flags(vm.control().flags(), &mut gallery_flags),
        })
    {
        return false;
    }
    let identify_program = |candidate: &NativeProgram<'_>| {
        if std::ptr::eq(candidate, &program) {
            return Some("initial".to_owned());
        }
        for (prefix, archive) in [
            ("root", &root_scripts),
            ("call", &call_scripts),
            ("callback", &callback_scripts),
            ("system", system_roots.as_ref().unwrap()),
        ] {
            if let Some(name) = archive.identity(candidate) {
                return Some(format!("{prefix}:{name}"));
            }
        }
        None
    };
    let resolve_program = |identity: &str| {
        if identity == "initial" {
            return Some(&program);
        }
        let (kind, name) = identity.split_once(':')?;
        match kind {
            "root" => root_scripts.program(name.as_bytes(), true),
            "call" => call_scripts.program(name.as_bytes(), false),
            "callback" => callback_scripts.program(name.as_bytes(), true),
            "system" => system_roots
                .as_ref()
                .unwrap()
                .program(name.as_bytes(), true),
            _ => None,
        }
    };
    state_codec::profile(restore_started, "initialized");
    let mut resume_pretext = resume.is_some();
    if let Some(bytes) = resume {
        validate_scene_snapshot(scope, entry, bytes).expect("validated core snapshot header");
        let saved: SavedCore = state_codec::decode(bytes).expect("valid core snapshot body");
        state_codec::profile(restore_started, "decoded");
        vm = saved
            .vm
            .restore(resolve_program)
            .expect("snapshot program references and execution PCs");
        assert_eq!(
            vm.location().opcode,
            Some(0x14),
            "snapshot continuation is not a text dispatch"
        );
        state_codec::profile(restore_started, "vm_restored");
        scene = saved.scene;
        text_state = saved.text_state.map_checkpoints(|_| None);
        audio = saved.audio;
        name_host = saved.name_host;
        message_calls = saved
            .message_calls
            .iter()
            .map(|s| state_codec::diagnostic_call(s).expect("snapshot text call identity"))
            .collect();
        name_host.calls = saved
            .name_calls
            .iter()
            .map(|s| state_codec::diagnostic_call(s).expect("snapshot name call identity"))
            .collect();
        message = saved.message;
        script_identity = saved.script_identity;
        script_units = saved.script_units;
        delivered_input = saved.delivered_input;
        prepared_title = saved.prepared_title;
        queued_input = saved.queued_input;
        executed = saved.executed;
        autosave_ordinal = saved.autosave_ordinal;
        noise_effects = saved.noise_effects;
        shake_draws = saved.shake_draws;
        shake_completions = saved.shake_completions;
        unsealed_animation_batch = saved.unsealed_animation_batch;
        parallel_boundary = saved.parallel_boundary;
        parallel_ticks = saved.parallel_ticks;
        idle_effect_ticks = saved.idle_effect_ticks;
        parallel_text_wait = saved.parallel_text_wait;
        published_phase_root = saved.published_phase_root;
        pacing_scene = saved.pacing_scene;
        transferred = saved.transferred;
        after_prelude_reset = saved.after_prelude_reset;
        transferred_texts = saved.transferred_texts;
        async_scene_transition = saved.async_scene_transition;
        phase_effects = saved.phase_effects;
        execution_budget = saved.execution_budget;
        execution_passes = saved.execution_passes;
        callback_session = saved.callback_session;
        timer_wait_ticks = saved.timer_wait_ticks;
        timer_wait_pc = saved.timer_wait_pc;
        pna_wait_pc = saved.pna_wait_pc;
        animation_wait_pc = saved.animation_wait_pc;
        published_animation_input = saved.published_animation_input;
        gallery_flags = saved
            .gallery_flags
            .try_into()
            .expect("snapshot gallery flag count");
        host.archive_name = saved.host.archive_name;
        host.notices = saved.host.notices;
        host.scene_snapshot = saved.host.scene_snapshot;
        host.injected_capture = saved.host.injected_capture;
        host.selected_effect = saved.host.selected_effect;
        host.special_resets = saved.host.special_resets;
        host.face = saved.host.face;
        host.mask = saved.host.mask;
        host.unverified_layer_draws = saved.host.unverified_layer_draws;
        #[cfg(feature = "lua-menu")]
        {
            *window.borrow_mut() = saved.window;
        }
        if let Some(a) = audio.as_mut() {
            assert!(
                !a.decode_pcm && !a.retain_detached_pcm,
                "snapshot audio is delegated"
            );
            a.resources = host.resources.clone();
            a.archive = files.bgm.clone().expect("snapshot Bgm archive");
            a.se_archive = include_sound.then(|| files.se.clone().expect("snapshot Se archive"));
        }
        // This table tracks the transferred root, not a temporary callback cursor.
        let root_program = if script_identity
            == Path::new(&reference)
                .file_stem()
                .unwrap()
                .to_str()
                .unwrap()
                .to_ascii_uppercase()
        {
            &program
        } else {
            transfer_scripts(script_identity.as_bytes())
                .program(script_identity.as_bytes(), true)
                .expect("snapshot root script")
        };
        opening_instructions.clear();
        for instruction in root_program.instructions() {
            opening_instructions.insert(instruction.pc, *instruction);
        }
    }
    state_codec::profile(restore_started, "installed");
    while resume_pretext || execution_passes < execution_budget {
        let phase_transition = async_scene_transition.as_ref().map(|transition| {
            let progress = vm
                .transition_progress()
                .expect("active scene transition clock");
            match transition.kind {
                AsyncTransitionKind::Captured(_) => ScenePhaseTransition::Captured { progress },
                AsyncTransitionKind::Masked => ScenePhaseTransition::Masked { progress },
            }
        });
        let phase_shake_active = vm.scene_shake().is_some_and(|shake| shake.active());
        let phase_shake = (scene_phase_checkpoint_enabled && phase_shake_active)
            .then_some(phase_effects.last_shake)
            .flatten();
        let phase_finish = |frame: Frame| frame.shake(phase_shake);
        let finish_render = (mixed_scene_phase_checkpoint_enabled
            && !staged_scene_capture_enabled
            && phase_shake.is_some())
        .then_some(&phase_finish as &dyn Fn(Frame) -> Frame);
        let phase_supported = if mixed_scene_phase_checkpoint_enabled {
            phase_transition.is_none()
                || (phase_effects.capture_verified
                    && vm
                        .scene_shake()
                        .is_none_or(|s| !s.active() || (s.kind(), s.stage()) == (3, 2)))
        } else if scene_phase_checkpoint_enabled {
            !(phase_transition.is_some() && phase_shake_active)
        } else {
            phase_transition.is_none() && !phase_shake_active
        };
        if !resume_pretext {
            if phase_checkpoint_enabled {
                if let Some(wait) = published_phase_root {
                    if parallel_text_wait.is_some_and(|current| current.id == wait.id) {
                        if !update(SceneUpdate::ParallelPhase {
                            id: wait.id,
                            can_checkpoint: phase_supported,
                            transition: phase_transition,
                            finish_render,
                            render: &|| {
                                render_scene(&scene, &noise_effects, &host, wait.from).shake(
                                    if mixed_scene_phase_checkpoint_enabled
                                        && !staged_scene_capture_enabled
                                    {
                                        None
                                    } else {
                                        phase_shake
                                    },
                                )
                            },
                        }) {
                            return false;
                        }
                    } else {
                        published_phase_root = None;
                        if scene_phase_checkpoint_enabled
                            && !update(SceneUpdate::PhaseCheckpointEnd { id: wait.id })
                        {
                            return false;
                        }
                    }
                }
            }
            if gallery_flags_changed(vm.control().flags(), &gallery_flags)
                && !update(SceneUpdate::GalleryFlags {
                    flags: &capture_gallery_flags(vm.control().flags(), &mut gallery_flags),
                })
            {
                return false;
            }
            update_sound_scene(&scene, &mut audio, &mut on_audio, |p| p.size());
            if !callback_session && vm.has_pna_callbacks() {
                callback_session = true;
                if !update(SceneUpdate::CheckpointAvailability(false)) {
                    return false;
                }
            }
            if !parallel_boundary
                && !vm.callback_batch_active()
                && vm.pending_pna_callback().is_some()
            {
                if vm
                    .dispatch_ready_pna_autoremove(&mut scene)
                    .unwrap_or_else(|error| {
                        panic!("PNA AUTOREMOVE at {:?}: {error:?}", vm.location())
                    })
                {
                    update_sound_scene(&scene, &mut audio, &mut on_audio, |p| p.size());
                    if !update(SceneUpdate::Motion {
                        pc: vm.location().pc,
                        render: &|| render_scene(&scene, &noise_effects, &host, vm.location().pc),
                    }) {
                        return false;
                    }
                } else {
                    let dispatch = vm
                        .dispatch_ready_pna_callback(|name| {
                            let name = String::from_utf16(name).expect("decoded callback name");
                            assert!(
                                name.is_ascii(),
                                "unverified callback archive name encoding: {name}"
                            );
                            callback_scripts.program(name.as_bytes(), true)
                        })
                        .unwrap_or_else(|error| {
                            panic!("PNA callback at {:?}: {error:?}", vm.location())
                        });
                    if matches!(dispatch, advhd_vm::PnaCallbackDispatch::Called { .. }) {
                        if !vm.parallel_active() {
                            parallel_text_wait = None;
                        }
                        queued_input = None;
                        if !update(SceneUpdate::CheckpointAvailability(false)) {
                            return false;
                        }
                    }
                }
            }
            // Ready callbacks dispatch before the global timer wait is queried.
            // Keep stepping the common scheduler instead of trapping callbacks in
            // the old opcode-12-only wait loop.
            if extended_stop > 1207
                && (vm.shake_wait_blocks_dispatch()
                    || vm.transition_wait_blocks_dispatch()
                    || vm.timer_wait_blocks_dispatch()
                    || ((callback_session || (pna_input_enabled && vm.has_pending_pna_wait()))
                        && (vm.pna_wait_blocks_dispatch() || vm.animation_wait_blocks_dispatch()))
                    || (timer_wait_ticks != 0 && vm.has_pending_animation_wait()))
                && !vm.callback_batch_active()
                && !vm.parallel_active()
                && parallel_text_wait.is_none()
            {
                let input_script = vm
                    .location()
                    .origin
                    .or_else(|| call_scripts.identity(vm.active_program()))
                    .expect("animation input source is in the loaded script map");
                if mixed_scene_phase_checkpoint_enabled
                    && vm.pending_animation_input().is_some()
                    && published_animation_input != vm.pending_animation_input()
                {
                    // Only an actual B publication draws; callback dispatch alone must not consume RNG.
                    phase_effects.draw(&vm);
                }
                let animation_transform = vm
                    .scene_shake()
                    .filter(|s| s.active())
                    .and(phase_effects.last_shake);
                let animation_finish = |frame: Frame| frame.shake(animation_transform);
                if !poll_animation_input(
                    &mut vm,
                    &mut scene,
                    &mut published_animation_input,
                    AnimationInputContext {
                        scene_effect_history: mixed_scene_phase_checkpoint_enabled
                            && (animation_transform.is_some() || phase_transition.is_some()),
                        script: input_script,
                        phase: scene_phase_checkpoint_enabled
                            .then_some((phase_supported, phase_transition)),
                        mixed: mixed_scene_phase_checkpoint_enabled,
                        finish_render: (mixed_scene_phase_checkpoint_enabled
                            && !staged_scene_capture_enabled
                            && animation_transform.is_some())
                        .then_some(&animation_finish as &dyn Fn(Frame) -> Frame),
                    },
                    |scene| {
                        render_scene(scene, &noise_effects, &host, animation_wait_pc).shake(
                            if mixed_scene_phase_checkpoint_enabled && !staged_scene_capture_enabled
                            {
                                None
                            } else if staged_scene_capture_enabled {
                                animation_transform
                            } else {
                                phase_shake
                            },
                        )
                    },
                    &mut update,
                ) {
                    return false;
                }
                // Selected type-2/type-10 removes its registration immediately. With no
                // remaining wait, native dispatch resumes without an extra frame.
                if !vm.timer_wait_blocks_dispatch()
                    && !vm.pna_wait_blocks_dispatch()
                    && !vm.animation_wait_blocks_dispatch()
                    && !vm.shake_wait_blocks_dispatch()
                    && !vm.transition_wait_blocks_dispatch()
                {
                    continue;
                }
                if !update(SceneUpdate::PollCancellation) {
                    return false;
                }
                timer_wait_ticks += 1;

                let effect_only_wait = !vm.timer_wait_blocks_dispatch()
                    && (vm.pna_wait_blocks_dispatch() || vm.animation_wait_blocks_dispatch());
                let wait_pc = if !effect_only_wait {
                    timer_wait_pc
                } else if vm.pna_wait_blocks_dispatch() {
                    pna_wait_pc
                } else {
                    animation_wait_pc
                };
                let tick = if effect_only_wait {
                    SceneUpdate::EffectTick(16)
                } else {
                    SceneUpdate::Tick(16)
                };
                let tick = if !pacing_scene
                    && !callback_session
                    && (timer_input_enabled || pna_input_enabled)
                {
                    SceneUpdate::AnimationTick(16)
                } else {
                    tick
                };
                if (pacing_scene || callback_session || timer_input_enabled || pna_input_enabled)
                    && !update(tick)
                {
                    return false;
                }
                let mixed_transition =
                    mixed_scene_phase_checkpoint_enabled && async_scene_transition.is_some();
                let shake_finished = vm.advance_scene_shake(16);
                if shake_finished {
                    shake_completions += 1;
                    vm.consume_scene_shake_completion();
                }
                if let Some(shake) = vm.scene_shake() {
                    assert!(shake
                        .draw_offset(1, || panic!("wrong stage consumed RNG"))
                        .is_none());
                    let mut random = [0, 19].into_iter();
                    if let Some(offset) = shake.draw_offset(2, || random.next().unwrap()) {
                        shake_draws.push(offset);
                    }
                }
                noise_effects.advance(16);
                let finished = vm.advance_animations(&mut scene, 16, 16, -1)
                    + vm.advance_pna_animations(&mut scene, 16);
                vm.consume_pna_events();
                update_sound_scene(&scene, &mut audio, &mut on_audio, |p| p.size());
                vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                    .unwrap();
                if !advance_scene_transition(
                    &mut vm,
                    &mut host,
                    &scene,
                    &noise_effects,
                    &mut async_scene_transition,
                    &mut phase_effects,
                    &mut update,
                ) {
                    return false;
                }
                vm.advance_timers(16);
                vm.consume_timer_events();
                let batch_ready = !vm.has_pending_timer_wait()
                    && !vm.has_pending_pna_wait()
                    && !vm.has_pending_animation_wait()
                    && !vm.has_pending_shake_wait()
                    && !vm.transition_wait_blocks_dispatch();
                if (pacing_scene || callback_session)
                    && !mixed_transition
                    && async_scene_transition.is_none()
                    && (finished != 0
                        || shake_finished
                        || ((timer_wait_ticks % 4 == 0 || batch_ready)
                            && (scene.animation_running()
                                || vm.scene_shake().is_some_and(|shake| shake.active())
                                || scene.layer_order().iter().any(|name| {
                                    scene.layer(name).unwrap().payload.animations.is_running()
                                }))))
                {
                    let transform = vm.scene_shake().and_then(|shake| {
                        shake.draw_frame(2, [1280, 720], || {
                            next_shake_random(&mut phase_effects.random)
                        })
                    });
                    phase_effects.last_shake = transform;
                    let render =
                        || render_scene(&scene, &noise_effects, &host, wait_pc).shake(transform);
                    if !update(SceneUpdate::Motion {
                        pc: wait_pc,
                        render: &render,
                    }) {
                        return false;
                    }
                }
                continue;
            }
            if published_animation_input.is_some()
                && vm.pending_animation_input().is_none()
                && !update(SceneUpdate::AnimationWaitEnd {
                    id: published_animation_input.take().unwrap(),
                })
            {
                return false;
            }
            if !vm.timer_wait_blocks_dispatch()
                && !vm.pna_wait_blocks_dispatch()
                && !vm.has_pending_animation_wait()
            {
                timer_wait_ticks = 0;
            }
            if let Some(wait) = parallel_text_wait {
                if !vm.parallel_active() || (parallel_boundary && parallel_ticks != 0) {
                    let mut advance = true;
                    if !update(SceneUpdate::PollParallelText {
                        id: wait.id,
                        can_auto_advance: !vm.text_input_changes_waits(wait),
                        advance: &mut advance,
                    }) {
                        return false;
                    }
                    if advance {
                        let mut stop_voice = true;
                        if !update(SceneUpdate::ClickVoice(&mut stop_voice)) {
                            return false;
                        }
                        let mut advance_host = AdvanceHost {
                            audio: audio.as_mut().unwrap(),
                            message: &mut message,
                            calls: &mut message_calls,
                            clear_page: text_state.current.as_ref().unwrap().markup.page_marker,
                            stop_voice,
                        };
                        let input_generation = vm.animation_input_generation();
                        let result = vm
                            .advance_text_with_animations(&mut scene, wait, &mut advance_host)
                            .unwrap_or_else(|error| {
                                panic!(
                                    "text/animation input at {:?}, wait={wait:?}: {error:?}",
                                    vm.location()
                                )
                            });
                        if vm.animation_input_generation() != input_generation
                            && !update(SceneUpdate::AnimationInputAccepted)
                        {
                            return false;
                        }
                        if matches!(
                            result,
                            TextAdvance::Resumed { .. } | TextAdvance::StillWaiting { .. }
                        ) {
                            published_phase_root = None;
                            if !update(SceneUpdate::TextPageConsumed) {
                                return false;
                            }
                            if transferred && transferred_text_limit.is_none() {
                                execution_passes = 0;
                            }
                        }
                        for event in advance_host.audio.playback.drain(..) {
                            on_audio(event);
                        }
                        match result {
                            TextAdvance::Resumed { .. } => parallel_text_wait = None,
                            TextAdvance::StillWaiting { wait } => {
                                parallel_text_wait = Some(wait);
                                if !update(SceneUpdate::ParallelTextVisible {
                                    id: wait.id,
                                    parallel: false,
                                    root_checkpoint: scene_phase_checkpoint_enabled
                                        && published_phase_root
                                            .is_some_and(|root| root.id == wait.id),
                                }) || !publish_remaining_text(
                                    &mut update,
                                    wait.id,
                                    text_state.current.as_ref().unwrap().markup.page_marker,
                                    staged_scene_capture_enabled,
                                    phase_transition,
                                    &|| {
                                        render_scene(
                                            &scene,
                                            &noise_effects,
                                            &host,
                                            vm.location().pc,
                                        )
                                        .shake(
                                            if staged_scene_capture_enabled {
                                                phase_shake
                                            } else {
                                                None
                                            },
                                        )
                                    },
                                ) {
                                    return false;
                                }
                            }
                            TextAdvance::Retained { wait } => {
                                parallel_text_wait = Some(wait);
                                if !update(SceneUpdate::ParallelTextVisible {
                                    id: wait.id,
                                    parallel: false,
                                    root_checkpoint: scene_phase_checkpoint_enabled
                                        && published_phase_root
                                            .is_some_and(|root| root.id == wait.id),
                                }) || !publish_remaining_text(
                                    &mut update,
                                    wait.id,
                                    false,
                                    staged_scene_capture_enabled,
                                    phase_transition,
                                    &|| {
                                        render_scene(
                                            &scene,
                                            &noise_effects,
                                            &host,
                                            vm.location().pc,
                                        )
                                        .shake(
                                            if staged_scene_capture_enabled {
                                                phase_shake
                                            } else {
                                                None
                                            },
                                        )
                                    },
                                ) {
                                    return false;
                                }
                            }
                            TextAdvance::Ignored => panic!("active text input rejected"),
                        }
                        continue;
                    } else if !vm.parallel_active() {
                        if !update(SceneUpdate::Tick(16)) {
                            return false;
                        }
                        let mixed_transition = mixed_scene_phase_checkpoint_enabled
                            && async_scene_transition.is_some();
                        let mixed_shake_finished =
                            mixed_scene_phase_checkpoint_enabled && vm.advance_scene_shake(16);
                        if mixed_shake_finished {
                            vm.consume_scene_shake_completion();
                        }
                        let rain_moved = noise_effects.advance(16);
                        vm.advance_timers(16);
                        vm.consume_timer_events();
                        let animation_moved = scene.animation_running();
                        let mut completed = 0;
                        if animation_moved {
                            completed += vm.advance_animations(&mut scene, 16, 16, -1);
                            completed += vm.advance_pna_animations(&mut scene, 16);
                            update_sound_scene(&scene, &mut audio, &mut on_audio, |p| p.size());
                            vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                                .unwrap();
                            vm.consume_pna_events();
                        }
                        if !advance_scene_transition(
                            &mut vm,
                            &mut host,
                            &scene,
                            &noise_effects,
                            &mut async_scene_transition,
                            &mut phase_effects,
                            &mut update,
                        ) {
                            return false;
                        }
                        if vm.scene_shake().is_some_and(|s| {
                            !scene_phase_checkpoint_enabled && !s.uses_frame_effect() && s.active()
                        }) && vm.advance_scene_shake(16)
                        {
                            shake_completions += 1;
                            vm.consume_scene_shake_completion();
                        }
                        idle_effect_ticks = idle_effect_ticks.wrapping_add(1);
                        if (animation_moved || (rain_moved && idle_effect_ticks.is_multiple_of(4)))
                            && (!scene_phase_checkpoint_enabled || async_scene_transition.is_none())
                            && !vm.scene_shake().is_some_and(|s| {
                                (scene_phase_checkpoint_enabled || s.uses_frame_effect())
                                    && s.active()
                            })
                        {
                            let render = || render_scene(&scene, &noise_effects, &host, wait.from);
                            if !update(SceneUpdate::IdleMotion {
                                pc: wait.from,
                                final_frame: completed != 0,
                                logical_elapsed_ms: u64::from(idle_effect_ticks) * 16,
                                render: &render,
                            }) {
                                return false;
                            }
                        }
                        if !mixed_transition
                            && (mixed_shake_finished
                                || vm.scene_shake().is_some_and(|s| {
                                    (scene_phase_checkpoint_enabled || s.uses_frame_effect())
                                        && s.active()
                                }))
                        {
                            let finished = if mixed_scene_phase_checkpoint_enabled {
                                mixed_shake_finished
                            } else {
                                vm.advance_scene_shake(16)
                            };
                            if finished && !mixed_scene_phase_checkpoint_enabled {
                                vm.consume_scene_shake_completion();
                            }
                            let shake = vm.scene_shake().unwrap();
                            if animation_moved || finished || shake.elapsed().is_multiple_of(64) {
                                let transform = shake.draw_frame(2, [1280, 720], || {
                                    next_shake_random(&mut phase_effects.random)
                                });
                                phase_effects.last_shake = transform;
                                let render = || {
                                    let frame =
                                        render_scene(&scene, &noise_effects, &host, wait.from);
                                    frame.shake(transform)
                                };
                                if !update(SceneUpdate::IdleMotion {
                                    pc: wait.from,
                                    final_frame: finished || completed != 0,
                                    logical_elapsed_ms: u64::from(idle_effect_ticks) * 16,
                                    render: &render,
                                }) {
                                    return false;
                                }
                            }
                        }
                        continue;
                    }
                }
            }
            if vm.parallel_child_dispatch_active()
                && !vm.callback_batch_active()
                && vm.parallel_wait_pending()
                && !parallel_boundary
            {
                parallel_boundary = true;
            }
            if parallel_boundary {
                if !update(SceneUpdate::PollCancellation) {
                    return false;
                }
                vm.observe_parallel_batch().unwrap();
                if parallel_ticks != 0 {
                    if (pacing_scene
                        || (parallel_callbacks_enabled
                            && (callback_session || parallel_text_wait.is_some())))
                        && !update(SceneUpdate::Tick(16))
                    {
                        return false;
                    }
                    vm.advance_timers(16);
                    vm.consume_timer_events();
                    noise_effects.advance(16);
                    let finished = vm.advance_animations(&mut scene, 16, 16, -1)
                        + if parallel_callbacks_enabled {
                            vm.advance_pna_animations(&mut scene, 16)
                        } else {
                            0
                        };
                    vm.consume_pna_events();
                    update_sound_scene(&scene, &mut audio, &mut on_audio, |p| p.size());
                    vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                        .unwrap();
                    let mixed_transition =
                        mixed_scene_phase_checkpoint_enabled && async_scene_transition.is_some();
                    let shake_finished =
                        mixed_scene_phase_checkpoint_enabled && vm.advance_scene_shake(16);
                    if shake_finished {
                        vm.consume_scene_shake_completion();
                    }
                    if !advance_scene_transition(
                        &mut vm,
                        &mut host,
                        &scene,
                        &noise_effects,
                        &mut async_scene_transition,
                        &mut phase_effects,
                        &mut update,
                    ) {
                        return false;
                    }
                    if pacing_scene
                        && !mixed_transition
                        && async_scene_transition.is_none()
                        && (finished != 0
                            || shake_finished
                            || (mixed_scene_phase_checkpoint_enabled
                                && parallel_ticks.is_multiple_of(4)
                                && vm.scene_shake().is_some_and(|s| s.active()))
                            || (parallel_ticks.is_multiple_of(4)
                                && scene.layer_order().iter().any(|name| {
                                    scene.layer(name).unwrap().payload.animations.is_running()
                                })))
                    {
                        let pc = vm.location().pc;
                        let transform = if mixed_scene_phase_checkpoint_enabled {
                            phase_effects.draw(&vm)
                        } else {
                            None
                        };
                        let render =
                            || render_scene(&scene, &noise_effects, &host, pc).shake(transform);
                        if !update(SceneUpdate::Motion {
                            pc,
                            render: &render,
                        }) {
                            return false;
                        }
                    }
                }
                parallel_ticks += 1;
                let mut skip_active = false;
                if parallel_skip_enabled
                    && vm.parallel_needs_skip_decision()
                    && !update(SceneUpdate::ParallelSkip(&mut skip_active))
                {
                    return false;
                }
                let transition_was_active = vm.transition_active();
                let dispatch_ready = vm
                    .dispatch_parallel_batch_with_skip(&mut host, skip_active)
                    .unwrap_or_else(|error| panic!("parallel at {:?}: {error:?}", vm.location()));
                if transition_was_active && !vm.transition_active() {
                    async_scene_transition = None;
                    if !update(SceneUpdate::TransitionCanceled {
                        pc: vm.location().pc,
                    }) {
                        return false;
                    }
                }
                if !dispatch_ready
                    || (vm.parallel_wait_pending() && vm.pending_pna_callback().is_none())
                {
                    continue;
                }
                parallel_boundary = false;
                if vm.parallel_child_dispatch_active() && vm.pending_pna_callback().is_some() {
                    // Original child dispatcher selects a ready callback before waits.
                    // Its cursor must not change until the previous batch is observed.
                    continue;
                }
            }
            let location = vm.location();
            vm.validate_callback_instruction()
                .unwrap_or_else(|error| panic!("callback instruction at {location:?}: {error:?}"));
            if vm.parallel_child_at_bound() {
                parallel_boundary = true;
                continue;
            }
            #[cfg(feature = "lua-menu")]
            if window_effects_enabled {
                let opcode = location.opcode.unwrap_or(0xff);
                let mut started = false;
                {
                    let mut state = window.borrow_mut();
                    let w = state.as_mut().unwrap();
                    if matches!(opcode, 0x14 | 0x15) && !w.active() && !w.open {
                        started = w.apply(true, false);
                    }
                }
                if started {
                    let state = window.borrow();
                    let w = state.as_ref().unwrap();
                    if !update(SceneUpdate::WindowOpacity {
                        alphas: w.alphas,
                        open: w.open,
                        active: w.active(),
                        close_name: w.close_name,
                    }) {
                        return false;
                    }
                }
                if window.borrow().as_ref().unwrap().blocks(opcode) {
                    if !update(SceneUpdate::Tick(16)) {
                        return false;
                    }
                    vm.advance_timers(16);
                    vm.consume_timer_events();
                    noise_effects.advance(16);
                    vm.advance_animations(&mut scene, 16, 16, -1);
                    vm.advance_pna_animations(&mut scene, 16);
                    vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                        .unwrap();
                    vm.consume_pna_events();
                    update_sound_scene(&scene, &mut audio, &mut on_audio, |p| p.size());
                    if mixed_scene_phase_checkpoint_enabled && vm.advance_scene_shake(16) {
                        vm.consume_scene_shake_completion();
                    }
                    if !advance_scene_transition(
                        &mut vm,
                        &mut host,
                        &scene,
                        &noise_effects,
                        &mut async_scene_transition,
                        &mut phase_effects,
                        &mut update,
                    ) {
                        return false;
                    }
                    if !mixed_scene_phase_checkpoint_enabled && vm.advance_scene_shake(16) {
                        vm.consume_scene_shake_completion();
                    }
                    continue;
                }
            }
            // No E6 or window idle tick above dispatched a WS2 instruction.
            execution_passes += 1;
            if unsealed_animation_batch {
                // Verified mode-3 intervals may also yield at an empty-callback PNA input wait.
                assert!(
                    matches!(
                        location.opcode,
                        Some(0x09 | 0x11 | 0x12 | 0x14 | 0x45 | 0x47 | 0x48 | 0x57)
                    ) || (pna_input_enabled && location.opcode == Some(0x52) && {
                        let p = advhd_script::native_pna::PnaPlayParameters::parse(
                            vm.active_instruction().unwrap().unwrap().operands,
                        )
                        .unwrap();
                        p.mode == 2 && p.callback.is_empty()
                    }),
                    "unverified animation batch boundary at {location:?}"
                );
            }
            if include_next_layer
                && !transferred
                && (location.opcode != Some(0x07)
                    || !(follow_script_transfers || transferred_text_limit.is_some()))
                && location.pc
                    == if include_layer_order {
                        extended_stop
                    } else if include_pna_play {
                        668
                    } else if include_pna {
                        635
                    } else if include_sound {
                        541
                    } else if include_bgm {
                        442
                    } else {
                        404
                    }
            {
                break;
            }
            if matches!(location.opcode, Some(0x07 | 0x0f))
                && (follow_script_transfers || transferred_text_limit.is_some() || !is_opening)
            {
                let target = if location.opcode == Some(0x07) {
                    let operands = vm.active_instruction().unwrap().unwrap().operands;
                    if let StoryEntry::After {
                        selection,
                        permanent_flags,
                    } = entry
                    {
                        if location.origin == Some("MAINMENU") {
                            assert!(
                                after_prelude_reset,
                                "AFTER launch missed original FD boundary"
                            );
                            let expected = match selection {
                                1 => b"ANNA_1_12".as_slice(),
                                2 => b"IYO_14",
                                3 => b"CLAIRE_13",
                                4 => b"RIRI_16",
                                5 => b"GRAND_1_15",
                                _ => unreachable!(),
                            };
                            assert_eq!(
                                operands[..operands.len() - 1].to_ascii_uppercase(),
                                expected
                            );
                            assert!(vm.control().flags()[..1000].iter().all(|flag| !flag));
                            assert!(vm.control().numbers()[..200]
                                .iter()
                                .all(|value| *value == 0.0));
                            assert!(permanent_flags
                                .iter()
                                .all(|flag| vm.control().flags()[usize::from(*flag)]));
                        }
                    }
                    vm.step(|name| transfer_scripts(name).program(name, true))
                        .unwrap_or_else(|error| {
                            panic!("script transfer at {location:?}: {error:?}")
                        });
                    &operands[..operands.len() - 1]
                } else {
                    let choices = vm
                        .choice_options()
                        .unwrap_or_else(|error| panic!("choice at {location:?}: {error:?}"));
                    assert!(!choices.is_empty(), "no visible choice at {location:?}");
                    let labels: Vec<_> = choices
                        .iter()
                        .map(|entry| {
                            let label = encoding_rs::SHIFT_JIS
                                .decode_without_bom_handling_and_without_replacement(entry.label)
                                .unwrap_or_else(|| {
                                    panic!(
                                        "choice label at {location:?} ID {} is not CP932",
                                        entry.id
                                    )
                                });
                            (entry.id, label.into_owned())
                        })
                        .collect();
                    let mut selection = None;
                    if !update(SceneUpdate::Choice {
                        script: &script_identity,
                        pc: location.pc,
                        options: &labels,
                        autosave: !vm.shortcut_restrictions().1,
                        selection: &mut selection,
                        render: &|| render_scene(&scene, &noise_effects, &host, location.pc),
                    }) {
                        return false;
                    }
                    let selection = selection
                        .unwrap_or_else(|| panic!("no choice confirmation at {location:?}"));
                    vm.choose_script(selection, |name| transfer_scripts(name).program(name, true))
                        .unwrap_or_else(|error| {
                            panic!("choice confirmation at {location:?}: {error:?}")
                        });
                    let action = choices
                        .iter()
                        .find(|entry| entry.id == selection)
                        .unwrap()
                        .action_operands;
                    &action[..action.len() - 1]
                };
                script_identity = vm.location().origin.unwrap().to_owned();
                script_units = script_identity.encode_utf16().collect();
                let mut target = Decoder::new(
                    transfer_scripts(target).body(target).unwrap(),
                    Profile::AdvHd19910Candidate,
                );
                opening_instructions.clear();
                while let Some(i) = target.next_instruction().unwrap() {
                    opening_instructions.insert(i.pc, i);
                }
                let lines = text_line_count(vm.active_program());
                text_state
                    .read_lines
                    .entry(script_units.clone())
                    .or_insert_with(|| ReadLines::new(lines));
                transferred = true;
                pacing_scene = true;
                executed.push(location.opcode.unwrap());
                continue;
            }
            if let Some(wait) = vm.pending_text() {
                assert_eq!(
                    queued_input.take(),
                    Some(wait),
                    "no Advance without presenter input"
                );
                assert!(extended_stop >= 2323);
                assert!(message.active);
                let mut stop_voice = true;
                if !update(SceneUpdate::ClickVoice(&mut stop_voice)) {
                    return false;
                }
                let mut input_host = AdvanceHost {
                    audio: audio.as_mut().unwrap(),
                    message: &mut message,
                    calls: &mut message_calls,
                    clear_page: text_state.current.as_ref().unwrap().markup.page_marker,
                    stop_voice,
                };
                let input_generation = vm.animation_input_generation();
                let result = vm
                    .advance_text_with_animations(&mut scene, wait, &mut input_host)
                    .unwrap_or_else(|error| {
                        panic!(
                            "text/animation input at {:?}, wait={wait:?}: {error:?}",
                            vm.location()
                        )
                    });
                if vm.animation_input_generation() != input_generation
                    && !update(SceneUpdate::AnimationInputAccepted)
                {
                    return false;
                }
                if matches!(
                    result,
                    TextAdvance::Resumed { .. } | TextAdvance::StillWaiting { .. }
                ) {
                    published_phase_root = None;
                    if !update(SceneUpdate::TextPageConsumed) {
                        return false;
                    }
                    if transferred && transferred_text_limit.is_none() {
                        execution_passes = 0;
                    }
                }
                for event in audio.as_mut().unwrap().playback.drain(..) {
                    on_audio(event);
                }
                delivered_input = Some(wait);
                if let TextAdvance::StillWaiting { wait } | TextAdvance::Retained { wait } = result
                {
                    parallel_text_wait = Some(wait);
                    if !update(SceneUpdate::ParallelTextVisible {
                        id: wait.id,
                        parallel: false,
                        root_checkpoint: scene_phase_checkpoint_enabled
                            && published_phase_root.is_some_and(|root| root.id == wait.id),
                    }) || !publish_remaining_text(
                        &mut update,
                        wait.id,
                        matches!(result, TextAdvance::StillWaiting { .. })
                            && text_state.current.as_ref().unwrap().markup.page_marker,
                        staged_scene_capture_enabled,
                        phase_transition,
                        &|| {
                            render_scene(&scene, &noise_effects, &host, vm.location().pc).shake(
                                if staged_scene_capture_enabled {
                                    phase_shake
                                } else {
                                    None
                                },
                            )
                        },
                    ) {
                        return false;
                    }
                } else {
                    assert!(matches!(result, TextAdvance::Resumed { .. }));
                }
                continue;
            }
            if location.opcode == Some(0x14)
                && vm.transition_active()
                && !(scene_phase_checkpoint_enabled && async_scene_transition.is_some())
            {
                // Legacy journals finished the transition before publishing T.
                // J8 keeps verified mode-0 controllers alive: native 471900/457860
                // dispatch text without draining their clocks (round112 oracle).
                loop {
                    if !update(SceneUpdate::PollCancellation) {
                        return false;
                    }
                    if async_scene_transition.is_some() && !update(SceneUpdate::EffectTick(16)) {
                        return false;
                    }
                    if !advance_scene_transition(
                        &mut vm,
                        &mut host,
                        &scene,
                        &noise_effects,
                        &mut async_scene_transition,
                        &mut phase_effects,
                        &mut update,
                    ) {
                        return false;
                    }
                    if !vm.transition_active() {
                        break;
                    }
                }
                assert!(
                    !vm.transition_active(),
                    "nonblocking transition exceeded frame budget"
                );
            }
        }
        resume_pretext = false;
        let location = vm.location();
        if matches!(location.opcode, Some(0x14 | 0x17)) {
            if snapshots_enabled && location.opcode == Some(0x14) {
                let instruction = vm.active_instruction().unwrap().unwrap();
                let boundary_script = location
                    .origin
                    .or_else(|| call_scripts.identity(vm.active_program()))
                    .expect("snapshot text identity");
                let mut capture = false;
                if !update(SceneUpdate::SnapshotOpportunity {
                    script: boundary_script,
                    pc: instruction.pc,
                    next_pc: instruction.next_pc,
                    capture: &mut capture,
                }) {
                    return false;
                }
                if capture {
                    assert!(
                        !retain_history_checkpoints && delegate_audio_playback,
                        "persistent snapshot requires delegated audio and nonrecursive history"
                    );
                    if let Some(a) = &audio {
                        assert!(
                            a.voice.as_ref().is_none_or(|v| v.pcm.is_none())
                                && a.sounds.values().all(|v| v.voice.is_none())
                                && a.detached_sounds.is_empty()
                                && a.detached_bgm.is_empty(),
                            "snapshot cannot discard PCM state"
                        );
                    }
                    let saved = SavedCore {
                        header: state_codec::Header::new(scope, entry),
                        vm: VmSnapshot::capture_with_program_ids(&vm, identify_program)
                            .expect("snapshot program identities"),
                        message_calls: message_calls.iter().map(|s| (*s).to_owned()).collect(),
                        name_calls: name_host.calls.iter().map(|s| (*s).to_owned()).collect(),
                        host: SavedHost {
                            archive_name: host.archive_name.clone(),
                            notices: host.notices.clone(),
                            scene_snapshot: host.scene_snapshot.clone(),
                            injected_capture: host.injected_capture,
                            selected_effect: host.selected_effect,
                            special_resets: host.special_resets,
                            face: host.face.clone(),
                            mask: host.mask.clone(),
                            unverified_layer_draws: host.unverified_layer_draws.clone(),
                        },
                        #[cfg(feature = "lua-menu")]
                        window: window.borrow().clone(),
                        scene: scene.clone(),
                        text_state: text_state.map_checkpoints(|c| {
                            assert!(c.is_none(), "snapshot history must not recurse");
                        }),
                        audio: audio.clone(),
                        name_host: name_host.clone(),
                        message: message.clone(),
                        script_identity: script_identity.clone(),
                        script_units: script_units.clone(),
                        delivered_input,
                        prepared_title: prepared_title.clone(),
                        queued_input,
                        executed: executed.clone(),
                        autosave_ordinal,
                        noise_effects: noise_effects.clone(),
                        shake_draws: shake_draws.clone(),
                        shake_completions,
                        unsealed_animation_batch,
                        parallel_boundary,
                        parallel_ticks,
                        idle_effect_ticks,
                        parallel_text_wait,
                        published_phase_root,
                        pacing_scene,
                        transferred,
                        after_prelude_reset,
                        transferred_texts,
                        async_scene_transition: async_scene_transition.clone(),
                        phase_effects: phase_effects.clone(),
                        execution_budget,
                        execution_passes,
                        callback_session,
                        timer_wait_ticks,
                        timer_wait_pc,
                        pna_wait_pc,
                        animation_wait_pc,
                        published_animation_input,
                        gallery_flags: gallery_flags.to_vec(),
                    };
                    let encode = Rc::new(move || state_codec::encode(&saved));
                    if !update(SceneUpdate::SnapshotBoundary {
                        script: boundary_script,
                        pc: instruction.pc,
                        next_pc: instruction.next_pc,
                        encode,
                    }) {
                        return false;
                    }
                }
            }

            let active_script = location
                .origin
                .or_else(|| call_scripts.identity(vm.active_program()))
                .expect("active text program has a source identity");
            let active_units: Vec<u16> = active_script.encode_utf16().collect();
            if !text_state.read_lines.contains_key(&active_units) {
                // Read bits retain the existing script-name identity. The initial
                // bounds must come from the exact body dispatching this text.
                text_state.read_lines.insert(
                    active_units.clone(),
                    ReadLines::new(text_line_count(vm.active_program())),
                );
            }
            let mut text_host = MessageHost {
                program: vm.active_program(),
                encoding: text_encoding_for(vm.active_program()),
                retain_history_checkpoints,
                script: active_script,
                scene: &scene,
                audio: audio.as_mut().unwrap(),
                name: &name_host,
                graphics: &host,
                component: &mut message,
                calls: &mut message_calls,
            };
            let result = vm
                .step_text(&mut text_state, &mut text_host, &active_units)
                .unwrap_or_else(|error| panic!("text at {location:?}: {error:?}"));
            if result == ScriptStepOutcome::TextHistoryCleared {
                if !update(SceneUpdate::ClearTextHistory) {
                    return false;
                }
                executed.push(0x17);
                continue;
            }
            if result == ScriptStepOutcome::EmptyTextPageCompleted {
                for event in audio.as_mut().unwrap().playback.drain(..) {
                    on_audio(event);
                }
                if !update(SceneUpdate::ClearDialogue) {
                    return false;
                }
                executed.push(0x14);
                continue;
            }
            if result == ScriptStepOutcome::TextArchived {
                let record = text_state.history.records().back().unwrap();
                let markup =
                    advhd_vm::TextMarkup::parse(&record.entries.last().unwrap().raw_text).unwrap();
                on_audio(AudioEvent::ArchivedText {
                    text: String::from_utf16(&markup.text).unwrap(),
                });
                executed.push(0x14);
                continue;
            }
            assert!(matches!(result, ScriptStepOutcome::TextDispatched(_)));
            if unsealed_animation_batch {
                vm.end_animation_dispatch_batch();
                unsealed_animation_batch = false;
            }
            // A callback may publish text while the older animation still waits.
            // Retire the pure-input UI before the new text's S snapshot; doing
            // this on the next scheduler pass would invalidate that fresh save.
            if let Some(id) = published_animation_input.take() {
                if !update(SceneUpdate::AnimationWaitEnd { id }) {
                    return false;
                }
            }
            executed.push(0x14);
            let wait = vm.pending_text().unwrap();
            let can_continue = if transferred {
                transferred_texts += 1;
                transferred_text_limit.is_none_or(|limit| transferred_texts < limit)
            } else {
                wait.next_pc < extended_stop
            };
            let shake = pacing_scene
                .then(|| vm.scene_shake())
                .flatten()
                .filter(|s| {
                    (scene_phase_checkpoint_enabled || s.uses_frame_effect()) && s.active()
                });
            let parallel_wait = can_continue
                && (vm.parallel_active()
                    || (scene_phase_checkpoint_enabled && async_scene_transition.is_some())
                    || shake.is_some()
                    || (pacing_scene && noise_effects.has_rain())
                    || scene.animation_running()
                    || vm.timers().iter().next().is_some()
                    || callback_session);
            if !update(SceneUpdate::CheckpointAvailability(!callback_session)) {
                return false;
            }
            if parallel_wait
                && !update(SceneUpdate::ParallelTextVisible {
                    id: wait.id,
                    parallel: vm.parallel_active(),
                    root_checkpoint: (vm.parallel_active() || scene_phase_checkpoint_enabled)
                        && !vm.parallel_child_dispatch_active(),
                })
            {
                return false;
            }
            let transform = shake.and_then(|s| {
                s.draw_frame(2, [1280, 720], || {
                    next_shake_random(&mut phase_effects.random)
                })
            });
            phase_effects.last_shake = transform;
            let render = || {
                let frame = render_scene(&scene, &noise_effects, &host, wait.from);
                frame.shake(
                    if mixed_scene_phase_checkpoint_enabled && !staged_scene_capture_enabled {
                        None
                    } else {
                        transform
                    },
                )
            };
            let text_finish = |frame: Frame| frame.shake(transform);
            if scene_phase_checkpoint_enabled {
                let transition = async_scene_transition.as_ref().and_then(|transition| {
                    if !mixed_scene_phase_checkpoint_enabled
                        && vm.scene_shake().is_some_and(|shake| shake.active()) {
                        eprintln!(
                            "TEXT_PHASE_COMPOSITION_UNVERIFIED location={location:?} wait={wait:?} reason=simultaneous scene shake and transition; retaining prior T presentation, phase save unavailable"
                        );
                        return None;
                    }
                    let progress = vm.transition_progress().expect("active scene transition clock");
                    Some(match transition.kind {
                        AsyncTransitionKind::Captured(_) => ScenePhaseTransition::Captured { progress },
                        AsyncTransitionKind::Masked => ScenePhaseTransition::Masked { progress },
                    })
                });
                if !update(SceneUpdate::TextPhaseTransition {
                    transition,
                    finish_render: (mixed_scene_phase_checkpoint_enabled
                        && !staged_scene_capture_enabled
                        && transform.is_some())
                    .then_some(&text_finish as &dyn Fn(Frame) -> Frame),
                    render: &render,
                }) {
                    return false;
                }
            }
            published_phase_root = None;
            let phase_root = (vm.parallel_active() || scene_phase_checkpoint_enabled)
                && !vm.parallel_child_dispatch_active();
            let advance = present(
                text_state.current.as_ref().unwrap(),
                wait,
                can_continue,
                &render,
            );
            if can_continue {
                if !advance {
                    return false;
                }
                if parallel_wait {
                    parallel_text_wait = Some(wait);
                    published_phase_root = phase_root.then_some(wait);
                    parallel_boundary = vm.parallel_active();
                } else {
                    queued_input = Some(wait);
                }
            } else {
                assert!(!advance, "input beyond bounded probe");
                if transferred {
                    return true;
                }
            }
            continue;
        }
        if location.opcode == Some(0x40) {
            let instruction = vm.active_instruction().unwrap().unwrap();
            let mut replaced_mask = None;
            vm.step_layer_mask(
                &mut scene,
                |bytes| {
                    if !bytes.is_ascii() {
                        return Err("unverified layer mask name encoding".to_owned());
                    }
                    Ok(bytes.iter().map(|&byte| u16::from(byte)).collect())
                },
                |layer, resource| {
                    let name = String::from_utf16(resource).map_err(|e| e.to_string())?;
                    // The sample's original Lua sends LAYERMASK_* to Chip1.
                    if !name.to_ascii_lowercase().starts_with("layermask_") {
                        return Err(format!("unverified layer mask archive route: {name}"));
                    }
                    let data = streamed_resource_payload(&host.mask_archive, &name)
                        .map_err(|error| error.to_string())?;
                    let decoded = advhd_image::decode_png_rgba8(&data, Default::default())
                        .map_err(|error| error.to_string())?;
                    replaced_mask = Some(layer.to_vec());
                    Ok(ImagePayload::Standard(Rc::new(decoded)))
                },
                StringLimits {
                    max_expansions: 128,
                    max_units: 32768,
                },
            )
            .unwrap_or_else(|error| panic!("layer mask at {location:?}: {error:?}"));
            let script = location
                .origin
                .or_else(|| call_scripts.identity(vm.active_program()))
                .expect("layer mask script identity");
            host.record_layer_draws(&scene, script, instruction, replaced_mask.as_deref());
            executed.push(0x40);
            continue;
        }
        if location.opcode == Some(0x32) {
            vm.step_face(&mut host).unwrap();
            executed.push(0x32);
            continue;
        }
        if location.opcode == Some(0xe6) {
            vm.begin_parallel().unwrap();
            parallel_ticks = 0;
            executed.push(0xe6);
            continue;
        }
        if matches!(location.opcode, Some(0x56 | 0x5c)) {
            vm.step_noise(&mut noise_effects, |bytes| {
                assert!(bytes.is_ascii());
                bytes.iter().map(|b| u16::from(*b)).collect()
            })
            .unwrap_or_else(|error| panic!("named effect at {location:?}: {error:02x?}"));
            executed.push(location.opcode.unwrap());
            continue;
        }
        if location.opcode == Some(0x66) {
            vm.step_transition_mask(&mut host).unwrap();
            executed.push(0x66);
            continue;
        }
        if location.opcode == Some(0x15) {
            name_host.encoding = text_encoding_for(vm.active_program());
            vm.step_speaker(&mut name_host).unwrap();
            on_audio(AudioEvent::Speaker {
                name: String::from_utf16(&name_host.text).unwrap(),
            });
            executed.push(0x15);
            continue;
        }
        if matches!(location.opcode, Some(0x67 | 0x68)) {
            vm.step_scene_shake(TransitionSettings {
                speed: 0,
                first_tick_cap: 16,
            })
            .unwrap();
            executed.push(location.opcode.unwrap());
            if callback_session && vm.has_pending_shake_wait() {
                timer_wait_pc = location.pc;
                timer_wait_ticks = 0;
                if let Some(wait) = vm.pending_text() {
                    parallel_text_wait = Some(wait);
                    if !update(SceneUpdate::ParallelTextVisible {
                        id: wait.id,
                        parallel: false,
                        root_checkpoint: scene_phase_checkpoint_enabled
                            && published_phase_root.is_some_and(|root| root.id == wait.id),
                    }) {
                        return false;
                    }
                }
                continue;
            }
            if vm.has_pending_shake_wait() {
                assert_eq!(
                    vm.step(|_| None).unwrap(),
                    ScriptStepOutcome::WaitingForSceneShake
                );
                assert!(!vm.consume_scene_shake_completion());
                let mut completed = false;
                for tick in 0u64.. {
                    if !update(SceneUpdate::PollCancellation) {
                        return false;
                    }
                    if pacing_scene && !update(SceneUpdate::EffectTick(16)) {
                        return false;
                    }
                    vm.advance_timers(16);
                    vm.consume_timer_events();
                    noise_effects.advance(16);
                    vm.advance_animations(&mut scene, 16, 16, -1);
                    update_sound_scene(&scene, &mut audio, &mut on_audio, |p| p.size());
                    vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                        .unwrap();
                    let mixed_transition =
                        mixed_scene_phase_checkpoint_enabled && async_scene_transition.is_some();
                    let mixed_finished =
                        mixed_scene_phase_checkpoint_enabled && vm.advance_scene_shake(16);
                    if mixed_finished {
                        assert!(vm.consume_scene_shake_completion());
                    }
                    if !advance_scene_transition(
                        &mut vm,
                        &mut host,
                        &scene,
                        &noise_effects,
                        &mut async_scene_transition,
                        &mut phase_effects,
                        &mut update,
                    ) {
                        return false;
                    }
                    let finished = if mixed_scene_phase_checkpoint_enabled {
                        mixed_finished
                    } else {
                        vm.advance_scene_shake(16)
                    };
                    if pacing_scene && !mixed_transition && (tick % 4 == 0 || finished) {
                        let transform =
                            vm.scene_shake().unwrap().draw_frame(2, [1280, 720], || {
                                next_shake_random(&mut phase_effects.random)
                            });
                        phase_effects.last_shake = transform;
                        let render = || {
                            let frame = render_scene(&scene, &noise_effects, &host, location.pc);
                            frame.shake(transform)
                        };
                        if !update(SceneUpdate::Motion {
                            pc: location.pc,
                            render: &render,
                        }) {
                            return false;
                        }
                    }
                    if finished {
                        if !mixed_scene_phase_checkpoint_enabled {
                            assert!(vm.consume_scene_shake_completion());
                        }
                        completed = true;
                        break;
                    }
                }
                assert!(
                    completed,
                    "scene shake exceeded frame budget at {location:?}"
                );
            }
            continue;
        }
        if location.opcode == Some(0x1c) {
            if matches!(entry, StoryEntry::Scene { .. })
                && location.origin == Some("MAINMENU")
                && location.pc == 0x22a
                && vm.active_instruction().unwrap().unwrap().operands == b"openGallery\0\0\x02\0\0"
            {
                assert!(
                    !vm.control().flags()[127],
                    "original gallery return clears replay flag"
                );
                return update(SceneUpdate::SceneGallery {
                    frame: prepared_title
                        .take()
                        .expect("TITLE prepared return artwork"),
                });
            }
            let before = vm.shortcut_restrictions();
            // This opening probe runs in normal playback mode.
            vm.step_with_message_skip(|_| None, Some(false)).unwrap();
            let (gestures_disabled, data_disabled) = vm.shortcut_restrictions();
            if before != (gestures_disabled, data_disabled)
                && !update(SceneUpdate::ShortcutRestrictions {
                    gestures_disabled,
                    data_disabled,
                })
            {
                return false;
            }
            executed.push(0x1c);
            continue;
        }
        if let Some(opcode @ (0x1f | 0x29 | 0x2e)) = location.opcode {
            let audio = audio.as_mut().unwrap();
            vm.step_audio_stop_with_voice_key(
                audio,
                StringLimits {
                    max_expansions: 128,
                    max_units: 32768,
                },
                Some(b"char"),
            )
            .unwrap();
            for event in audio.playback.drain(..) {
                on_audio(event);
            }
            executed.push(opcode);
            continue;
        }
        if location.opcode == Some(0x35) {
            let mut canceled = false;
            let preparation = vm.step_movie_load(
                &mut scene,
                |name| Ok::<_, String>(name.iter().map(|&byte| u16::from(byte)).collect()),
                |resource, _| {
                    let resource =
                        String::from_utf16(resource).map_err(|error| error.to_string())?;
                    if !matches!(resource.as_str(), "OP.cmv" | "ED_01.cmv" | "ED_02.cmv") {
                        return Err(format!("unverified movie resource {resource:?}"));
                    }
                    if !update(SceneUpdate::MoviePrepare {
                        resource: &resource,
                    }) {
                        canceled = true;
                        return Err("movie preparation canceled".into());
                    }
                    Ok(ImagePayload::Movie { rgba: None })
                },
            );
            if canceled {
                return false;
            }
            preparation.unwrap_or_else(|error| {
                panic!(
                    "movie at {location:?} operands={:02x?}: {error:?}",
                    vm.active_instruction().unwrap().unwrap().operands
                )
            });
            executed.push(0x35);
            continue;
        }
        if location.opcode == Some(0x3a) {
            let complete = vm
                .step_movie_play(
                    &mut scene,
                    |name| Ok::<_, String>(name.iter().map(|&byte| u16::from(byte)).collect()),
                    |payload, mode| {
                        let ImagePayload::Movie { rgba } = payload else {
                            unreachable!()
                        };
                        let mut last = None;
                        if !update(SceneUpdate::MoviePlay {
                            pc: location.pc,
                            mode,
                            last: &mut last,
                        }) {
                            return Ok(false);
                        }
                        let last = last.ok_or("movie completed without a decoded final frame")?;
                        assert_eq!((last.width, last.height), (1280, 720));
                        *rgba = Some(
                            last.argb
                                .into_iter()
                                .flat_map(|pixel| {
                                    let [alpha, red, green, blue] = pixel.to_be_bytes();
                                    [red, green, blue, alpha]
                                })
                                .collect::<Vec<_>>()
                                .into(),
                        );
                        Ok(true)
                    },
                )
                .unwrap_or_else(|error| {
                    panic!(
                        "movie at {location:?} operands={:02x?}: {error:?}",
                        vm.active_instruction().unwrap().unwrap().operands
                    )
                });
            if !complete {
                return false;
            }
            executed.push(0x3a);
            continue;
        }
        if location.opcode == Some(0x3f) {
            vm.step_layer_order(
                &mut scene,
                |bytes| host.decode_layer_name(bytes),
                StringLimits {
                    max_expansions: 128,
                    max_units: 32768,
                },
            )
            .unwrap();
            executed.push(0x3f);
            continue;
        }
        if include_pna_play && location.opcode == Some(0x52) {
            let operands = vm.active_instruction().unwrap().unwrap().operands;
            let p = advhd_script::native_pna::PnaPlayParameters::parse(operands).unwrap();
            let limits = StringLimits {
                max_expansions: 128,
                max_units: 32768,
            };
            let layer = vm
                .named_strings()
                .resolve(
                    &host.decode_layer_name(p.layer).unwrap(),
                    StringMode::Expanded,
                    limits,
                )
                .unwrap();
            let animation = vm
                .named_strings()
                .resolve(
                    &host.decode_layer_name(p.animation).unwrap(),
                    StringMode::Expanded,
                    limits,
                )
                .unwrap();
            let outcome = vm
                .step_pna_playback(
                    &mut scene,
                    &mut host,
                    StringLimits {
                        max_expansions: 128,
                        max_units: 32768,
                    },
                    16,
                )
                .unwrap_or_else(|error| {
                    panic!("PNA playback at {location:?} operands={operands:02x?}: {error:?}")
                });
            if vm.pna_wait_blocks_dispatch() && unsealed_animation_batch {
                vm.end_animation_dispatch_batch();
                unsealed_animation_batch = false;
            }
            executed.push(0x52);
            if matches!(
                outcome,
                ScriptStepOutcome::Control(advhd_vm::StepOutcome::Advanced { .. })
            ) {
                // Native mode 0 starts the clock without a script wait.
                continue;
            }
            if callback_session || (pna_input_enabled && p.mode == 2 && p.callback.is_empty()) {
                pna_wait_pc = location.pc;
                timer_wait_ticks = 0;
                if let Some(wait) = vm.pending_text() {
                    parallel_text_wait = Some(wait);
                    if !update(SceneUpdate::ParallelTextVisible {
                        id: wait.id,
                        parallel: false,
                        root_checkpoint: scene_phase_checkpoint_enabled
                            && published_phase_root.is_some_and(|root| root.id == wait.id),
                    }) {
                        return false;
                    }
                }
                continue;
            }
            assert_eq!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForPnaAnimation
            );
            assert_eq!(vm.consume_pna_events(), 0);
            let mut selected = Vec::new();
            loop {
                if !update(SceneUpdate::PollCancellation) {
                    return false;
                }
                let count = vm.advance_pna_animations(&mut scene, 16);
                let graphic = &scene.layer(&layer).unwrap().payload;
                let track = graphic.pna.as_ref().unwrap().track(&animation).unwrap();
                if let Some(frame) = track
                    .current_frame()
                    .filter(|frame| selected.last() != Some(frame))
                {
                    let ImagePayload::Pna { images, .. } = &graphic.payload else {
                        unreachable!("PNA playback requires frame records")
                    };
                    images[usize::try_from(frame).unwrap()]
                        .image()
                        .unwrap_or_else(|error| {
                            panic!("PNA frame {frame} at {location:?}: {error}")
                        });
                    selected.push(frame);
                    if pacing_scene {
                        let render = || render_scene(&scene, &noise_effects, &host, location.pc);
                        if !update(SceneUpdate::Motion {
                            pc: location.pc,
                            render: &render,
                        }) {
                            return false;
                        }
                    }
                }
                if pacing_scene && !update(SceneUpdate::EffectTick(16)) {
                    return false;
                }
                assert_eq!(
                    vm.step(|_| None).unwrap(),
                    ScriptStepOutcome::WaitingForPnaAnimation
                );
                assert_eq!(vm.consume_pna_events(), count);
                if !vm.pna_wait_blocks_dispatch() {
                    break;
                }
            }
            if is_opening && !transferred && location.pc < 3301 {
                assert_eq!(selected, [0, 1, 2, 3]);
            }
            if is_opening && !transferred && location.pc == 3497 {
                assert_eq!(selected, [0, 1, 2]);
            }
            if is_opening && !transferred && location.pc == 5771 {
                assert_eq!(selected, [0, 1, 2]);
            }
            if is_opening && !transferred && location.pc == 7678 {
                assert_eq!(selected, [0, 1, 2, 3, 4]);
            }
            assert!(!selected.is_empty());
            assert_eq!(vm.consume_pna_events(), 0);
            println!("OPENING_PNA_PLAY selected_frames={selected:?} normal_clock=true event_type=10 completion_injected=false motion_events={pacing_scene}");
            continue;
        }
        if include_pna && matches!(location.opcode, Some(0x51 | 0x6b)) {
            vm.step_pna_key(
                &mut scene,
                |bytes| {
                    if !bytes.is_ascii() {
                        return Err("fixture only supports ASCII names");
                    }
                    Ok(bytes.iter().map(|&b| b as u16).collect())
                },
                StringLimits {
                    max_expansions: 128,
                    max_units: 32768,
                },
            )
            .unwrap();
            executed.push(location.opcode.unwrap());
            continue;
        }
        if include_pna && location.opcode == Some(0x39) {
            vm.step_character_parts(
                &mut scene,
                &mut host,
                GraphicsHostState {
                    capture_object_present: true,
                    notification_enabled: true,
                },
                StringLimits {
                    max_expansions: 128,
                    max_units: 32768,
                },
            )
            .unwrap();
            executed.push(0x39);
            continue;
        }
        if include_pna && location.opcode == Some(0x34) {
            vm.step_pna_graphics(
                &mut scene,
                &mut host,
                GraphicsHostState {
                    capture_object_present: true,
                    notification_enabled: true,
                },
                StringLimits {
                    max_expansions: 128,
                    max_units: 32768,
                },
            )
            .unwrap();
            executed.push(0x34);
            continue;
        }
        if include_sound && location.opcode == Some(0x6e) {
            vm.step_named_string(
                |bytes| {
                    if !bytes.is_ascii() {
                        return Err("fixture requires ASCII named strings");
                    }
                    Ok(bytes.iter().map(|&b| b as u16).collect())
                },
                StringLimits {
                    max_expansions: 128,
                    max_units: 32768,
                },
            )
            .unwrap();
            executed.push(0x6e);
            continue;
        }
        if include_sound && location.opcode == Some(0x28) {
            // This fixture currently creates only standard graphics; reject
            // unexpected associations instead of claiming the actor scan works.
            assert!(scene.layer_order().iter().all(|n| scene
                .layer(n)
                .unwrap()
                .associated_name
                .is_empty()));
            let audio = audio.as_mut().unwrap();
            vm.step_sound(audio)
                .unwrap_or_else(|error| panic!("sound at {location:?}: {error:?}"));
            for event in audio.playback.drain(..) {
                on_audio(event);
            }
            executed.push(0x28);
            continue;
        }
        if (include_bgm && location.opcode == Some(0x20))
            || (include_sound && location.opcode == Some(0x2a))
        {
            let audio = audio.as_mut().unwrap();
            vm.step_audio_volume(audio).unwrap_or_else(|error| {
                panic!(
                    "audio volume at {location:?} operands={:02x?}: {error:?}",
                    vm.active_instruction().unwrap().unwrap().operands
                )
            });
            for event in audio.playback.drain(..) {
                on_audio(event);
            }
            executed.push(location.opcode.unwrap());
            continue;
        }
        if include_bgm && location.opcode == Some(0x1e) {
            let audio = audio.as_mut().unwrap();
            vm.step_bgm(audio).unwrap();
            for playback in audio.playback.drain(..) {
                on_audio(playback);
            }
            executed.push(0x1e);
            continue;
        }
        if include_next_layer
            && matches!(
                location.opcode,
                Some(0x47 | 0x48 | 0x57 | 0x58 | 0x97..=0x99)
            )
        {
            let resolve_name = |name: &[u8]| {
                if name.is_ascii() {
                    Ok(name.iter().map(|&b| u16::from(b)).collect())
                } else {
                    Err("fixture only supports observed ASCII names".to_string())
                }
            };
            let operands = vm.active_instruction().unwrap().unwrap().operands;
            let animation_outcome = if matches!(location.opcode, Some(0x97..=0x99)) {
                vm.step_camera_animation(&mut scene, resolve_name)
            } else {
                vm.step_animation(&mut scene, resolve_name, || {
                    host.prepare_transition_resources()
                })
            }
            .unwrap_or_else(|error| {
                panic!("animation at {location:?} operands={operands:02x?}: {error:?}")
            });
            executed.push(location.opcode.unwrap());
            if matches!(
                animation_outcome,
                ScriptStepOutcome::AnimationDispatched {
                    batch_end: false,
                    ..
                }
            ) {
                unsealed_animation_batch = true;
            }
            if matches!(
                animation_outcome,
                ScriptStepOutcome::AnimationDispatched {
                    batch_end: true,
                    ..
                }
            ) {
                unsealed_animation_batch = false;
                if vm.parallel_active() {
                    parallel_boundary = true;
                    continue;
                }
                if callback_session {
                    animation_wait_pc = location.pc;
                    timer_wait_ticks = 0;
                    if let Some(wait) = vm.pending_text() {
                        parallel_text_wait = Some(wait);
                        if !update(SceneUpdate::ParallelTextVisible {
                            id: wait.id,
                            parallel: false,
                            root_checkpoint: scene_phase_checkpoint_enabled
                                && published_phase_root.is_some_and(|root| root.id == wait.id),
                        }) {
                            return false;
                        }
                    }
                    continue;
                }
                assert_eq!(
                    vm.step(|_| None).unwrap(),
                    ScriptStepOutcome::WaitingForAnimation
                );
                assert_eq!(
                    vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                        .unwrap(),
                    0
                );
                // A native whole-sequence repeat may be infinite. Host cancellation
                // still exits through update; animation frames are not a script budget.
                for tick in 0u64.. {
                    if !update(SceneUpdate::PollCancellation) {
                        return false;
                    }
                    let input_script = vm
                        .location()
                        .origin
                        .or_else(|| call_scripts.identity(vm.active_program()))
                        .expect("animation input source is in the loaded script map");
                    if mixed_scene_phase_checkpoint_enabled
                        && vm.pending_animation_input().is_some()
                        && published_animation_input != vm.pending_animation_input()
                    {
                        phase_effects.draw(&vm);
                    }
                    let transform = vm
                        .scene_shake()
                        .filter(|s| s.active())
                        .and(phase_effects.last_shake);
                    let animation_finish = |frame: Frame| frame.shake(transform);
                    let phase = scene_phase_checkpoint_enabled.then(|| {
                        let transition = async_scene_transition.as_ref().map(|transition| {
                            let progress = vm
                                .transition_progress()
                                .expect("active scene transition clock");
                            match transition.kind {
                                AsyncTransitionKind::Captured(_) => {
                                    ScenePhaseTransition::Captured { progress }
                                }
                                AsyncTransitionKind::Masked => {
                                    ScenePhaseTransition::Masked { progress }
                                }
                            }
                        });
                        (
                            // Legacy inner batches do not tick shake; J9 permits
                            // only the verified mixed capture and shake contract.
                            if mixed_scene_phase_checkpoint_enabled {
                                (transition.is_none() || phase_effects.capture_verified)
                                    && vm.scene_shake().is_none_or(|s| {
                                        !s.active() || (s.kind(), s.stage()) == (3, 2)
                                    })
                            } else {
                                !vm.scene_shake().is_some_and(|s| s.active())
                            },
                            transition,
                        )
                    });
                    if !poll_animation_input(
                        &mut vm,
                        &mut scene,
                        &mut published_animation_input,
                        AnimationInputContext {
                            scene_effect_history: mixed_scene_phase_checkpoint_enabled
                                && (transform.is_some() || async_scene_transition.is_some()),
                            script: input_script,
                            phase,
                            mixed: mixed_scene_phase_checkpoint_enabled,
                            finish_render: (mixed_scene_phase_checkpoint_enabled
                                && !staged_scene_capture_enabled
                                && transform.is_some())
                            .then_some(&animation_finish as &dyn Fn(Frame) -> Frame),
                        },
                        |scene| {
                            render_scene(scene, &noise_effects, &host, location.pc).shake(
                                if staged_scene_capture_enabled {
                                    transform
                                } else {
                                    None
                                },
                            )
                        },
                        &mut update,
                    ) {
                        return false;
                    }
                    let tick_update = if pacing_scene {
                        SceneUpdate::EffectTick(16)
                    } else {
                        SceneUpdate::AnimationTick(16)
                    };
                    if !update(tick_update) {
                        return false;
                    }
                    noise_effects.advance(16);
                    let shake_finished =
                        mixed_scene_phase_checkpoint_enabled && vm.advance_scene_shake(16);
                    if shake_finished {
                        vm.consume_scene_shake_completion();
                    }
                    let count = vm.advance_animations(&mut scene, 16, 16, -1);
                    let pna_finished = vm.advance_pna_animations(&mut scene, 16);
                    vm.consume_pna_events();
                    update_sound_scene(&scene, &mut audio, &mut on_audio, |p| p.size());
                    if async_scene_transition.is_none()
                        && (tick % 4 == 3 || count != 0 || pna_finished != 0 || shake_finished)
                    {
                        let transform = if mixed_scene_phase_checkpoint_enabled {
                            phase_effects.draw(&vm)
                        } else {
                            None
                        };
                        let render = || {
                            render_scene(&scene, &noise_effects, &host, location.pc)
                                .shake(transform)
                        };
                        let frame = if pacing_scene {
                            SceneUpdate::Motion {
                                pc: location.pc,
                                render: &render,
                            }
                        } else {
                            SceneUpdate::AnimationMotion {
                                pc: location.pc,
                                render: &render,
                            }
                        };
                        if !update(frame) {
                            return false;
                        }
                    } else if async_scene_transition.is_none() {
                        let render = || render_scene(&scene, &noise_effects, &host, location.pc);
                        if !present_read_only_scene(
                            location.pc,
                            &noise_effects,
                            vm.scene_shake(),
                            TransitionPresentation::Frame { render: &render },
                            &mut update,
                        ) {
                            return false;
                        }
                    }
                    if !advance_scene_transition(
                        &mut vm,
                        &mut host,
                        &scene,
                        &noise_effects,
                        &mut async_scene_transition,
                        &mut phase_effects,
                        &mut update,
                    ) {
                        return false;
                    }
                    assert_eq!(
                        vm.step(|_| None).unwrap(),
                        ScriptStepOutcome::WaitingForAnimation
                    );
                    if count != 0 {
                        assert_eq!(
                            vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                                .unwrap(),
                            count
                        );
                        if !vm.has_pending_animation_wait() {
                            break;
                        }
                    }
                    assert_eq!(
                        vm.consume_animation_events(|_, _, _| Ok::<(), ()>(()))
                            .unwrap(),
                        0
                    );
                }
                if let Some(id) = published_animation_input.take() {
                    if !update(SceneUpdate::AnimationWaitEnd { id }) {
                        return false;
                    }
                }
            }
            continue;
        }
        if include_transition && location.opcode == Some(0x65) {
            pacing_scene = callback_session
                || location.origin == Some(script_identity.as_str())
                    && (transferred || location.pc >= 10269);

            host.scene_snapshot = scene
                .layer_order()
                .iter()
                .map(|name| scene.layer(name).unwrap().payload.identity.clone())
                .collect();
            let previous_resets = host.special_resets;
            let settings = TransitionSettings {
                speed: 0,
                first_tick_cap: 16,
            };
            let transition_parameters = advhd_script::native_effects::TransitionParameters::parse(
                vm.active_instruction().unwrap().unwrap().operands,
            )
            .unwrap();
            let zoom = transition_parameters.effective_index() == 15;
            let captured_effect = match transition_parameters.effective_index() {
                5 => Some(CapturedTransition::DiagonalStripeWipe),
                6 => Some(CapturedTransition::ReverseDiagonalStripeWipe),
                7 if pacing_scene && !vm.parallel_active() => {
                    Some(CapturedTransition::StaggeredHorizontalWipe)
                }
                // Keep unsupported parallel/non-presented combinations inside
                // the composed-transition check below instead of plain Picture.
                8 => Some(CapturedTransition::ReverseStaggeredHorizontalWipe),
                9 => Some(CapturedTransition::StaggeredVerticalWipe),
                10 => Some(CapturedTransition::ReverseStaggeredVerticalWipe),
                11 => Some(CapturedTransition::VerticalSlide),
                13 => Some(CapturedTransition::HorizontalSlide),
                14 => Some(CapturedTransition::ReverseHorizontalSlide),
                16 => Some(CapturedTransition::ZoomInTarget),
                17 => Some(CapturedTransition::ZoomOutCapture),
                22 if pacing_scene && !vm.parallel_active() => {
                    Some(CapturedTransition::AdditiveFlash)
                }
                23 => Some(CapturedTransition::TileReveal),
                24 => Some(CapturedTransition::RadialShatter),
                25 => Some(CapturedTransition::Mosaic),
                28 => Some(CapturedTransition::RadialBlur),
                30 => Some(CapturedTransition::RotationTrail),
                31 => Some(CapturedTransition::ReverseRotationTrail),
                32 => Some(CapturedTransition::RolledWave),
                36 => Some(CapturedTransition::VerticalCrop),
                37 if pacing_scene && !vm.parallel_active() => {
                    Some(CapturedTransition::ReverseVerticalCrop)
                }
                38 if pacing_scene && !vm.parallel_active() => {
                    Some(CapturedTransition::HorizontalCrop)
                }
                39 if pacing_scene && !vm.parallel_active() => {
                    Some(CapturedTransition::ReverseHorizontalCrop)
                }
                _ => None,
            };
            if zoom || captured_effect.is_some() {
                assert!(
                    pacing_scene
                        && !vm.parallel_active()
                        && (transition_parameters.mode == 2
                            || (transition_parameters.mode == 0
                                && matches!(
                                    captured_effect,
                                    Some(
                                        CapturedTransition::Mosaic
                                            | CapturedTransition::RadialBlur
                                            | CapturedTransition::RotationTrail
                                            | CapturedTransition::VerticalCrop
                                            | CapturedTransition::HorizontalCrop
                                            | CapturedTransition::ReverseVerticalCrop
                                            | CapturedTransition::ReverseHorizontalCrop
                                            | CapturedTransition::ReverseRotationTrail
                                            | CapturedTransition::ReverseStaggeredVerticalWipe
                                            | CapturedTransition::ZoomOutCapture
                                            | CapturedTransition::TileReveal
                                            | CapturedTransition::AdditiveFlash
                                    )
                                )))
                        && transition_parameters.secondary == 0.0
                        && (transition_parameters.style == 0
                            || (transition_parameters.style == 1
                                && (zoom
                                    || matches!(
                                        captured_effect,
                                        Some(
                                            CapturedTransition::ZoomOutCapture
                                                | CapturedTransition::AdditiveFlash
                                        )
                                    )))
                            || (matches!(
                                captured_effect,
                                Some(
                                    CapturedTransition::HorizontalSlide
                                        | CapturedTransition::ZoomOutCapture
                                        | CapturedTransition::AdditiveFlash
                                )
                            ) && transition_parameters.style == 2)),
                    "unverified composed transition at {location:?}: {transition_parameters:?}"
                );
            }
            let occupied = vm.transition_progress().is_some();
            let result = vm
                .step_transition(&mut host, settings)
                .unwrap_or_else(|error| {
                    panic!("transition at {location:?}, {transition_parameters:?}: {error:?}")
                });
            if occupied
                && !vm.parallel_active()
                && transition_parameters.primary != 0.0
                && matches!(transition_parameters.mode, 0 | 2)
                && matches!(
                    result,
                    ScriptStepOutcome::TransitionDispatched {
                        started: false,
                        batch_end: true,
                        ..
                    }
                )
            {
                // 4990A0 leaves the original clock running, even though the
                // handler can still register a mode-2 completion wait.
                if transition_parameters.mode == 2 {
                    assert_eq!(
                        vm.step(|_| None).unwrap(),
                        ScriptStepOutcome::WaitingForTransition
                    );
                    loop {
                        if !update(SceneUpdate::PollCancellation) {
                            return false;
                        }
                        if pacing_scene && !update(SceneUpdate::EffectTick(16)) {
                            return false;
                        }
                        if mixed_scene_phase_checkpoint_enabled && vm.advance_scene_shake(16) {
                            vm.consume_scene_shake_completion();
                        }
                        if !advance_scene_transition(
                            &mut vm,
                            &mut host,
                            &scene,
                            &noise_effects,
                            &mut async_scene_transition,
                            &mut phase_effects,
                            &mut update,
                        ) {
                            return false;
                        }
                        if !vm.transition_active() {
                            break;
                        }
                    }
                    assert!(
                        !vm.transition_active(),
                        "occupied transition exceeded frame budget at {location:?}"
                    );
                }
                executed.push(0x65);
                continue;
            }
            let masked_effect = if pacing_scene
                && !vm.parallel_active()
                && matches!(
                    result,
                    ScriptStepOutcome::TransitionDispatched { started: true, .. }
                ) {
                match transition_parameters.effective_index() {
                    100 => Some(MaskedTransition::Fade),
                    101 => Some(MaskedTransition::ZoomTarget),
                    102 => Some(MaskedTransition::ZoomCapture),
                    _ => None,
                }
            } else {
                None
            };
            if pacing_scene
                && captured_effect.is_some()
                && matches!(
                    result,
                    ScriptStepOutcome::TransitionDispatched { started: false, .. }
                )
                && !update(SceneUpdate::UnstartedCapturedTransition { pc: location.pc })
            {
                return false;
            }
            if pacing_scene
                && (captured_effect.is_none()
                    || matches!(
                        result,
                        ScriptStepOutcome::TransitionDispatched { started: true, .. }
                    ))
            {
                let render = || {
                    let frame = render_scene(&scene, &noise_effects, &host, location.pc);
                    if zoom {
                        frame.zoomed(10.0)
                    } else {
                        frame
                    }
                };
                if let Some(effect) = masked_effect {
                    if !update(SceneUpdate::MaskedStart {
                        pc: location.pc,
                        effect,
                        mask: host.mask.as_deref().unwrap(),
                        render: &render,
                    }) {
                        return false;
                    }
                } else if let Some(effect) = captured_effect {
                    if !update(SceneUpdate::CapturedTransitionStart {
                        pc: location.pc,
                        effect,
                        render: &render,
                    }) {
                        return false;
                    }
                } else {
                    let fade = if transition_parameters.effective_index() == 0
                        && matches!(
                            result,
                            ScriptStepOutcome::TransitionDispatched { started: true, .. }
                        ) {
                        match transition_parameters.timing_plan(settings.speed).unwrap() {
                            advhd_script::native_effects::TimingPlan::Start {
                                primary_ticks,
                                secondary_ticks,
                            } => Some(SceneFade {
                                duration_ticks: primary_ticks.max(1),
                                delay_ticks: secondary_ticks,
                            }),
                            advhd_script::native_effects::TimingPlan::Clear => None,
                        }
                    } else {
                        None
                    };
                    if !update(SceneUpdate::Picture {
                        pc: location.pc,
                        fade,
                        render: &render,
                    }) {
                        return false;
                    }
                }
            }

            if matches!(
                result,
                ScriptStepOutcome::TransitionDispatched {
                    started: false,
                    batch_end: false,
                    ..
                }
            ) {
                // Original 65 dispatch with no capture advances without starting
                // a controller or registering a wait (MAINMENU FD clears it).
                assert!(!host.capture_present());
                eprintln!("NATIVE_TRANSITION_NO_CAPTURE location={location:?} parameters={transition_parameters:?}");
                executed.push(0x65);
                continue;
            }
            if vm.parallel_active() {
                assert!(matches!(
                    result,
                    ScriptStepOutcome::TransitionDispatched {
                        batch_end: true,
                        ..
                    }
                ));
                executed.push(0x65);
                parallel_boundary = true;
                continue;
            }
            if transition_parameters.primary == 0.0 {
                assert!(matches!(
                    result,
                    ScriptStepOutcome::TransitionDispatched {
                        started: false,
                        batch_end: true,
                        ..
                    }
                ));
                assert!(!host.injected_capture);
                executed.push(0x65);
                continue;
            }
            assert!(
                matches!(
                    result,
                    ScriptStepOutcome::TransitionDispatched {
                        started: true,
                        batch_end: true,
                        ..
                    }
                ),
                "transition at {location:?}: {result:?}"
            );
            if transition_parameters.mode == 0 || callback_session {
                // Mode zero starts the controller and ends this batch, but
                // does not register a wait. No completion event is invented.
                assert_eq!(
                    host.selected_effect,
                    Some((
                        transition_parameters.effect_index as u16,
                        transition_parameters.style
                    ))
                );
                assert!(!vm.consume_transition_completion(&mut host, true));
                let kind = if let Some(effect) = captured_effect {
                    Some(AsyncTransitionKind::Captured(effect))
                } else if masked_effect.is_some() {
                    Some(AsyncTransitionKind::Masked)
                } else {
                    None
                };
                async_scene_transition = kind.map(|kind| AsyncSceneTransition {
                    pc: location.pc,
                    ticks: 0,
                    kind,
                });
                timer_wait_pc = location.pc;
                timer_wait_ticks = 0;
                if let Some(wait) = vm.pending_text() {
                    parallel_text_wait = Some(wait);
                    if !update(SceneUpdate::ParallelTextVisible {
                        id: wait.id,
                        parallel: false,
                        root_checkpoint: scene_phase_checkpoint_enabled
                            && published_phase_root.is_some_and(|root| root.id == wait.id),
                    }) {
                        return false;
                    }
                }
                executed.push(0x65);
                continue;
            }
            assert_eq!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForTransition
            );
            assert!(!vm.consume_transition_completion(&mut host, true));
            // Additional samples must not add shake draws or advance named
            // noise/rain. Ordinary publications retain their existing policy.
            let presentation_only_allowed = noise_effects.effects().is_empty()
                && !vm.scene_shake().is_some_and(|shake| shake.active());
            let mut completed = false;
            for tick_index in 0u64.. {
                if !update(SceneUpdate::PollCancellation) {
                    return false;
                }
                if pacing_scene && !update(SceneUpdate::EffectTick(16)) {
                    return false;
                }
                let tick = vm.advance_transition(16);
                let progress = vm.transition_progress().unwrap_or(1.0);
                let scale = 1.0 + 9.0 * (1.0 - progress);
                let render =
                    || render_scene(&scene, &noise_effects, &host, location.pc).zoomed(scale);
                let presentation = if masked_effect.is_some() {
                    Some(TransitionPresentation::Masked { progress })
                } else if captured_effect.is_some() {
                    Some(TransitionPresentation::Captured { progress })
                } else if zoom {
                    Some(TransitionPresentation::Zoom { render: &render })
                } else {
                    None
                };
                if let Some(presentation) = presentation {
                    if !present_blocking_transition_tick(
                        location.pc,
                        tick_index,
                        tick.completion_event,
                        presentation_only_allowed,
                        presentation,
                        &mut update,
                    ) {
                        return false;
                    }
                }
                if tick.completion_event {
                    completed = true;
                    break;
                }
            }
            assert!(completed, "transition exceeded bounded frame budget");
            assert_eq!(
                vm.step(|_| None).unwrap(),
                ScriptStepOutcome::WaitingForTransition
            );
            assert!(vm.consume_transition_completion(&mut host, true));
            assert_eq!(
                host.selected_effect,
                Some((
                    transition_parameters.effect_index as u16,
                    transition_parameters.style
                ))
            );
            if is_opening {
                assert!(host.injected_capture);
            } // opening capture diagnostic
            assert_eq!(host.special_resets, previous_resets + 1);
            executed.push(0x65);
            continue;
        }
        if include_transition && matches!(location.opcode, Some(0x11 | 0x12)) {
            vm.step_timer(
                |name| host.decode_layer_name(name),
                TimerSettings {
                    speed: 0,
                    fast: false,
                },
            )
            .unwrap();
            if vm.timer_wait_blocks_dispatch() && unsealed_animation_batch {
                vm.end_animation_dispatch_batch();
                unsealed_animation_batch = false;
            }
            if vm.timer_wait_blocks_dispatch() && vm.parallel_active() {
                executed.push(0x12);
                parallel_boundary = true;
                continue;
            }
            if vm.timer_wait_blocks_dispatch() {
                // A callback timer yields to all existing registrations, including
                // the caller's text wait. Keep polling that page while timers run.
                if let Some(wait) = vm.pending_text() {
                    parallel_text_wait = Some(wait);
                    if !update(SceneUpdate::ParallelTextVisible {
                        id: wait.id,
                        parallel: false,
                        root_checkpoint: scene_phase_checkpoint_enabled
                            && published_phase_root.is_some_and(|root| root.id == wait.id),
                    }) {
                        return false;
                    }
                    executed.push(location.opcode.unwrap());
                    continue;
                }
                assert!(matches!(
                    vm.step(|_| None).unwrap(),
                    ScriptStepOutcome::WaitingForTimer
                        | ScriptStepOutcome::WaitingForAnimation
                        | ScriptStepOutcome::WaitingForSceneShake
                        | ScriptStepOutcome::WaitingForTransition
                ));
                if extended_stop > 1207 {
                    timer_wait_pc = location.pc;
                    timer_wait_ticks = 0;
                    executed.push(location.opcode.unwrap());
                    continue;
                } else {
                    for _ in 0..31 {
                        noise_effects.advance(16);
                        vm.advance_animations(&mut scene, 16, 16, -1);
                        update_sound_scene(&scene, &mut audio, &mut on_audio, |p| p.size());
                    }
                    noise_effects.advance(3);
                    vm.advance_animations(&mut scene, 3, 16, -1);
                    update_sound_scene(&scene, &mut audio, &mut on_audio, |p| p.size());
                    assert_eq!(vm.advance_timers(499), 0);
                    assert_eq!(vm.consume_timer_events(), 0);
                    noise_effects.advance(1);
                    vm.advance_animations(&mut scene, 1, 16, -1);
                    update_sound_scene(&scene, &mut audio, &mut on_audio, |p| p.size());
                    assert_eq!(vm.advance_timers(1), 1);
                    assert_eq!(
                        vm.step(|_| None).unwrap(),
                        ScriptStepOutcome::WaitingForTimer
                    );
                    assert_eq!(vm.consume_timer_events(), 1);
                }
            }
            executed.push(location.opcode.unwrap());
            continue;
        }
        let callback_context = vm.callback_active_context();
        let layer_draw_instruction =
            matches!(location.opcode, Some(0x33 | 0x37 | 0x42 | 0x43 | 0x46))
                .then(|| vm.active_instruction().unwrap().unwrap());
        let outcome = vm.step_with_graphics(
            &mut scene,
            &mut host,
            GraphicsHostState {
                capture_object_present: true,
                notification_enabled: true,
            },
            StringLimits {
                max_expansions: 128,
                max_units: 32768,
            },
            |name| {
                if callback_context {
                    callback_scripts.program(name, true)
                } else if include_pna || name == call_name {
                    call_scripts.program(name, false)
                } else {
                    None
                }
            },
        );
        if let (Some(instruction), Ok(ScriptStepOutcome::Control(StepOutcome::Advanced { .. }))) =
            (layer_draw_instruction, &outcome)
        {
            let script = location
                .origin
                .or_else(|| call_scripts.identity(vm.active_program()))
                .expect("drawing script identity");
            host.record_layer_draws(&scene, script, instruction, None);
        }
        match outcome {
            Ok(ScriptStepOutcome::NativeSnapshotResetRequested) => {
                // Original MAINMENU FD clears state17 and its snapshot name. This
                // entry has never enabled either (0xFA remains unsupported). The
                // native handler clears the capture marker only when present;
                // it does not release the captured image or scene layer data.
                if host.capture_present() {
                    host.clear_captured_layer();
                }
                after_prelude_reset = true;
                eprintln!("NATIVE_SNAPSHOT_RESET script={:?} pc=0x{:x} state17=false snapshot_name_empty=true", location.origin, location.pc);
                executed.push(0xfd);
            }
            Ok(ScriptStepOutcome::AutoSaveRequested { to, enabled, .. }) => {
                autosave_ordinal += 1;
                if !update(SceneUpdate::AutoSave {
                    script: &script_identity,
                    pc: to,
                    ordinal: autosave_ordinal,
                    enabled,
                    render: &|| render_scene(&scene, &noise_effects, &host, to),
                }) {
                    return false;
                }
                executed.push(0x19);
            }
            Ok(ScriptStepOutcome::TitlePreloadRequested) => {
                prepared_title = Some(
                    opening_title_background(opening_path.parent().unwrap())
                        .unwrap_or_else(|error| panic!("title artwork at {location:?}: {error}")),
                );
                executed.push(0x00);
            }
            Ok(ScriptStepOutcome::TitleMessageWindowReset) => {
                if !update(SceneUpdate::ClearDialogue) {
                    return false;
                }
                executed.push(0x1d);
            }
            Ok(ScriptStepOutcome::TitleMenuRequested) => {
                return update(SceneUpdate::TitleMenu {
                    completed_anna: vm.control().flags()[1008],
                    frame: prepared_title
                        .take()
                        .expect("TITLE prepared the title artwork"),
                });
            }
            Ok(ScriptStepOutcome::MessageWindowRequested(request)) => {
                #[cfg(feature = "lua-menu")]
                if window_effects_enabled && request.raw[0] != 255 {
                    let changed = window
                        .borrow_mut()
                        .as_mut()
                        .unwrap()
                        .apply(request.raw[0] != 0, request.callback_argument);
                    if changed {
                        let state = window.borrow();
                        let w = state.as_ref().unwrap();
                        if !update(SceneUpdate::WindowOpacity {
                            alphas: w.alphas,
                            open: w.open,
                            active: w.active(),
                            close_name: w.close_name,
                        }) {
                            return false;
                        }
                    }
                }
                match request.raw {
                    [0, 0] | [0, 1] => {
                        // J6 tracks WndDisp separately from the VM batch wait.
                        // Older journals retain synchronous window application.
                        vm.message_window_applied(request.id, false).unwrap();
                    }
                    [0xff, 1] if location.origin == Some("TITLE") => {
                        vm.message_window_applied(request.id, false).unwrap();
                        if !update(SceneUpdate::ClearDialogue) {
                            return false;
                        }
                    }
                    _ => panic!("unverified message window at {location:?}: {request:?}"),
                }
                if let Some(wait) = vm.pending_text() {
                    parallel_text_wait = Some(wait);
                    if !update(SceneUpdate::ParallelTextVisible {
                        id: wait.id,
                        parallel: false,
                        root_checkpoint: scene_phase_checkpoint_enabled
                            && published_phase_root.is_some_and(|root| root.id == wait.id),
                    }) {
                        return false;
                    }
                }
                executed.push(0x16);
            }
            Ok(ScriptStepOutcome::SceneCaptureRequested(request)) => {
                if include_transition && !include_next_layer && location.pc == 106 {
                    break;
                }
                // VM accepts only verified capture mode 0. Confirm the actual
                // decoded instruction rather than maintaining a list of story PCs.
                let instruction = vm.active_instruction().unwrap().unwrap();
                assert_eq!(instruction.opcode, 0x64);
                assert_eq!(instruction.operands, [0]);
                if callback_session
                    || (location.origin == Some(script_identity.as_str())
                        && (transferred || location.pc >= 10269))
                {
                    let transform = if mixed_scene_phase_checkpoint_enabled {
                        phase_effects.capture_verified = async_scene_transition.is_none()
                            || (staged_scene_capture_enabled
                                && async_scene_transition.as_ref().is_some_and(|t| {
                                    matches!(
                                        t.kind,
                                        AsyncTransitionKind::Captured(
                                            CapturedTransition::VerticalCrop
                                        )
                                    )
                                }));
                        if phase_effects.capture_verified {
                            phase_effects.draw(&vm)
                        } else {
                            eprintln!("MIXED_CAPTURE_UNVERIFIED location={location:?} operands={:02x?} reason=unverified active-transition capture version/effect; phase save unavailable", instruction.operands);
                            None
                        }
                    } else {
                        None
                    };
                    let render = || {
                        render_scene(&scene, &noise_effects, &host, location.pc).shake(transform)
                    };
                    let replace_active_source = (staged_scene_capture_enabled
                        && phase_effects.capture_verified)
                        .then(|| {
                            async_scene_transition.as_ref().map(|_| {
                                ScenePhaseTransition::Captured {
                                    progress: vm
                                        .transition_progress()
                                        .expect("active recapture clock"),
                                }
                            })
                        })
                        .flatten();
                    if !update(SceneUpdate::Capture {
                        render: &render,
                        replace_active_source,
                    }) {
                        return false;
                    }
                }
                host.injected_capture = true;
                vm.scene_captured(request.id).unwrap(); // test-only injected completion
                if let Some(wait) = vm.pending_text() {
                    parallel_text_wait = Some(wait);
                    if !update(SceneUpdate::ParallelTextVisible {
                        id: wait.id,
                        parallel: false,
                        root_checkpoint: scene_phase_checkpoint_enabled
                            && published_phase_root.is_some_and(|root| root.id == wait.id),
                    }) {
                        return false;
                    }
                }
                executed.push(0x64);
            }
            Ok(ScriptStepOutcome::Control(StepOutcome::AtEndOfBody)) if !is_opening => return true,
            Ok(result) => {
                assert!(
                    !transferred || vm.location() != location,
                    "no script progress at {location:?}: {result:?}"
                );
                executed.push(location.opcode.unwrap());
            }
            Err(GraphicsStepError::Session(SessionError::Control(
                VmError::UnsupportedOpcode {
                    pc: 67,
                    opcode: 0x65,
                },
            ))) if is_opening && !transferred => break,
            other => panic!("unexpected opening result at {location:?}: {other:?}"),
        }
    }
    assert!(
        !transferred,
        "script execution budget exhausted at {:?}",
        vm.location()
    );
    if matches!(
        extended_stop,
        0x13c57 | 0x214d3 | 0x269b8 | 0x2c886 | 0x2d6f7 | 0x2fd3d | 0x312a7 | 0x359d1 | 0x35b36
    ) {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.history.records().len(), 250);
        return true;
    }
    if extended_stop == 0xe016 {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.history.records().len(), 232);
        return true;
    }
    if extended_stop == 0xb57f {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.history.records().len(), 180);
        return true;
    }
    if extended_stop == 0x91e3 {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.history.records().len(), 149);
        return true;
    }
    if extended_stop == 0x7652 {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.history.records().len(), 109);
        return true;
    }
    if extended_stop == 0x6d78 {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.history.records().len(), 101);
        return true;
    }
    if extended_stop == 26200 {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.history.records().len(), 91);
        return true;
    }
    if extended_stop == 23883 {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.history.records().len(), 84);
        return true;
    }
    if extended_stop == 23146 {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.history.records().len(), 82);
        return true;
    }
    if extended_stop == 20494 {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.history.records().len(), 69);
        assert!(text_state
            .history
            .records()
            .back()
            .unwrap()
            .checkpoint
            .as_ref()
            .unwrap()
            .face
            .is_some());
        assert!(host.face.is_some());
        return true;
    }
    if extended_stop == 18965 {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.history.records().len(), 59);
        assert!(executed.contains(&0x39));
        return true;
    }
    if extended_stop == 17619 {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.history.records().len(), 55);
        return true;
    }
    if extended_stop == 15516 {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.history.records().len(), 39);
        return true;
    }
    if extended_stop == 15085 {
        assert_eq!(vm.location().pc, extended_stop);
        assert!(!vm.parallel_active());
        assert_eq!(text_state.history.records().len(), 37);
        assert_eq!(text_state.history.records()[34].entries[0].line_id, 34);
        return true;
    }
    if extended_stop == 14605 {
        assert_eq!(vm.location().pc, extended_stop);
        assert!(!vm.parallel_active());
        assert_eq!(text_state.history.records().len(), 34);
        return true;
    }
    if extended_stop == 13351 {
        assert_eq!(vm.location().pc, extended_stop);
        assert!(!vm.parallel_active());
        assert_eq!(text_state.history.records().len(), 24);
        assert_eq!(executed.iter().filter(|&&opcode| opcode == 0xe6).count(), 2);
        return true;
    }
    if extended_stop == 11648 {
        assert_eq!(vm.location().pc, extended_stop);
        assert!(!vm.parallel_active());
        assert_eq!(text_state.history.records().len(), 21);
        assert!(scene.layer(&[115, 116, 48, 56]).is_some());
        return true;
    }
    if extended_stop == 10870 {
        use advhd_vm::LayerEffect::{BlurHorizontal, BlurVertical};
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(vm.location().opcode, Some(0xe6));
        assert_eq!(text_state.history.records().len(), 21);
        let layer = scene.layer(&[115, 116, 48, 49]).unwrap();
        assert_eq!(
            layer.payload.effects,
            [BlurHorizontal, BlurHorizontal, BlurVertical, BlurVertical]
        );
        let g = &layer.payload;
        let ImagePayload::Standard(image) = &g.payload else {
            panic!("title blur requires standard image")
        };
        let mut frame = Frame::black(1280, 720);
        frame.standard(
            [image.width(), image.height()],
            image.rgba(),
            [g.vectors[0][0], g.vectors[0][1]],
            [g.vectors[2][0], g.vectors[2][1]],
            g.color,
            &g.effects,
        );
        assert!(frame
            .argb
            .iter()
            .any(|&pixel| pixel != 0xff000000_u32 as i32));
        return true;
    }
    if extended_stop == 10503 {
        assert_eq!(vm.location().pc, extended_stop);
        assert!(vm.pending_text().is_none());
        assert_eq!(text_state.history.records().len(), 21);
        assert!(noise_effects.effects().is_empty());
        assert!(!audio
            .as_ref()
            .unwrap()
            .sounds
            .keys()
            .any(|s| s == &"se01".encode_utf16().collect::<Vec<_>>()));
        return true;
    }
    if extended_stop == 10269 {
        assert_eq!(vm.location().pc, extended_stop);
        assert!(vm.pending_text().is_some());
        assert_eq!(text_state.history.records().len(), 21);
        assert_eq!(noise_effects.effects().len(), 1);
        return true;
    }
    if extended_stop == 9435 {
        assert_eq!(vm.location().pc, extended_stop);
        assert!(vm.pending_text().is_some());
        assert_eq!(text_state.history.records().len(), 17);
        assert!(!vm.speaker_name().is_empty());
        return true;
    }
    if extended_stop == 8396 {
        assert_eq!(vm.location().pc, extended_stop);
        assert!(vm.pending_text().is_none());
        assert_eq!(text_state.history.records().len(), 16);
        assert!(executed.ends_with(&[0x15, 0x1c, 0x01, 0x1f]));
        let audio = audio.as_ref().unwrap();
        assert!(audio.voice.is_none());
        assert_eq!(audio.detached_bgm.len(), 1);
        return true;
    }
    if matches!(extended_stop, 7478 | 7931 | 8334) {
        let pages = match extended_stop {
            7478 => 13,
            7931 => 15,
            _ => 16,
        };
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.current.as_ref().unwrap().line_id, pages - 1);
        assert_eq!(text_state.history.records().len(), pages as usize);
        assert_eq!(
            message_calls.iter().filter(|&&c| c == "clear_page").count(),
            pages as usize - 1
        );
        assert!(vm.pending_text().is_some());
        assert_eq!(vm.depth(), 0);
        println!("OPENING_EXTENDED_PAGES pc={extended_stop} history={pages} actual_script=true");
        return true;
    }
    if extended_stop == 5169 {
        assert_eq!(vm.location().pc, extended_stop);
        assert_eq!(text_state.current.as_ref().unwrap().line_id, 8);
        assert_eq!(text_state.history.records().len(), 9);
        assert_eq!(
            message_calls.iter().filter(|&&c| c == "clear_page").count(),
            8
        );
        assert!(vm.pending_text().is_some());
        assert_eq!(vm.depth(), 0);
        println!("OPENING_NINE_PAGES pc=5169 history=9 actual_script=true");
        return true;
    }
    if extended_stop == 3301 {
        assert_eq!(vm.location().pc, 3301);
        assert_eq!(text_state.current.as_ref().unwrap().line_id, 2);
        assert!(vm.pending_text().is_some());
        assert!(host.mask.is_some());
        assert_eq!(text_state.history.records().len(), 3);
        assert_eq!(
            message_calls.iter().filter(|&&c| c == "clear_page").count(),
            2
        );
        let checkpoint = text_state.history.records().back().unwrap();
        assert!(checkpoint
            .checkpoint
            .as_ref()
            .unwrap()
            .transition_mask
            .is_some());
        assert_eq!(
            scene.layer_order(),
            ["st01".encode_utf16().collect::<Vec<_>>()]
        );
        assert_eq!(
            String::from_utf16(
                &scene
                    .layer(&scene.layer_order()[0])
                    .unwrap()
                    .payload
                    .identity
                    .resource
            )
            .unwrap(),
            "EV_CO01A2M.PNG"
        );
        println!("OPENING_THIRD_PAGE pc=3301 real_resource=true pending_text=true");
        return true;
    }
    let mut expected = vec![0x16, 0x64, 0x37, 0x33, 0x04, 0x3f, 0x05, 0x46];
    if include_transition {
        expected.extend([0x65, 0x11, 0x12]);
    }
    if include_next_layer {
        expected.extend([
            0x64, 0x37, 0x33, 0x0b, 0x0b, 0x04, 0x3f, 0x05, 0x09, 0x09, 0x09, 0x09, 0x46, 0x46,
            0x65, 0x45, 0x09, 0x09, 0x45, 0x09, 0x09, 0x47, 0x48, 0x57,
        ]);
    }
    if include_bgm {
        expected.extend([0x1e, 0x0b]);
        let voice = audio.as_mut().unwrap().voice.as_mut().unwrap();
        let voice = voice.pcm.as_mut().expect("CPU regression PCM");
        assert_eq!(voice.clip().frames(), 4_874_210);
        assert_eq!(voice.position_frames(), 0);
        assert_eq!(voice.read_into(&mut [0; 2048]).unwrap(), 2048);
        assert_eq!(voice.position_frames(), 1024);
        assert_eq!(voice.remaining_replays(), -1);
        assert!(!voice.finished());
        println!("OPENING_BGM resource=original decoded=true pcm_pull_frames=1024 device_output=false completion_injected=false");
    }
    if include_sound {
        expected.extend([0x28, 0x64, 0x37, 0x6e, 0x6e]);
        let audio = audio.as_mut().unwrap();
        assert_eq!(
            audio.sounds.len(),
            if extended_stop > 1770 {
                0
            } else if extended_stop > 1207 {
                2
            } else if extended_stop > 1187 {
                0
            } else {
                1
            }
        );
        assert_eq!(
            vm.named_strings()
                .get(&"@ANIMATION_SETKEY".encode_utf16().collect::<Vec<_>>())
                .unwrap(),
            "st02".encode_utf16().collect::<Vec<_>>()
        );
        assert_eq!(
            vm.named_strings()
                .get(&"@ANIMATION_KEY".encode_utf16().collect::<Vec<_>>())
                .unwrap(),
            "st02_ANIME".encode_utf16().collect::<Vec<_>>()
        );
        let sound = if extended_stop > 1187 {
            if extended_stop <= 1207 {
                assert!(audio.sounds.is_empty());
            }
            assert_eq!(
                audio.detached_sounds.len(),
                if extended_stop > 1770 { 3 } else { 1 }
            );
            let (sound, fade) = &mut audio.detached_sounds[0];
            let fade = fade.as_ref().expect("positive native fade");
            assert_eq!(fade.tick(0).gain, 1.0);
            assert_eq!(fade.tick(250).gain, 0.5);
            assert!(!fade.tick(499).finished);
            assert!(fade.tick(500).finished);
            sound
        } else {
            audio.sounds.values_mut().next().unwrap()
        };
        let pcm = sound.voice.as_mut().expect("CPU regression PCM");
        let sound_frames = pcm.clip().frames();
        assert_eq!(
            sound_frames,
            if extended_stop <= 791 { 10848 } else { 51467 }
        );
        assert_eq!(pcm.position_frames(), 0);
        let mut output = vec![0; sound_frames * 2 + 2];
        assert_eq!(pcm.read_into(&mut output).unwrap(), sound_frames * 2);
        assert!(output.iter().any(|&v| v != 0));
        assert!(pcm.finished());
        assert!(sound.associated_name.is_empty());
        assert_eq!((sound.associated_context, sound.associated_value), (0, 0.0));
        assert!(!audio
            .voice
            .as_ref()
            .unwrap()
            .pcm
            .as_ref()
            .unwrap()
            .finished());
        println!("OPENING_SOUND resource=original pcm_frames={sound_frames} separate_bgm_retained=true offline_pull=true device_output=false completion_injected=false");
    }
    if include_pna {
        expected.extend([
            0x34, 0x04, 0x04, 0x3f, 0x05, 0x51, 0x51, 0x51, 0x51, 0x05, 0x46, 0x6e,
        ]);
    }
    if include_pna_play {
        expected.push(0x52);
    }
    if include_layer_order {
        expected.extend([
            0x64, 0x37, 0x33, 0x04, 0x3f, 0x05, 0x46, 0x33, 0x04, 0x3f, 0x05, 0x46,
        ]);
    }
    if extended_stop > 791 {
        expected.extend([
            0x65, 0x28, 0x45, 0x47, 0x47, 0x47, 0x47, 0x47, 0x47, 0x48, 0x11, 0x12,
        ]);
    }
    if extended_stop > 1187 {
        expected.extend([0x29, 0x29]);
    }
    if extended_stop > 1207 {
        expected.extend([
            0x64, 0x37, 0x33, 0xb, 0xb, 0x4, 0x3f, 0x5, 0x9, 0x9, 0x9, 0x9, 0x46, 0x46, 0x65, 0x45,
            0x9, 0x9, 0x45, 0x9, 0x9, 0x47, 0x48, 0x57, 0x28, 0x64, 0x33, 0x4, 0x3f, 0x5, 0x46,
            0x65, 0x11, 0x12, 0x64, 0x33, 0x4, 0x3f, 0x5, 0x46, 0x65, 0x28,
        ]);
    }
    if extended_stop > 1770 {
        expected.extend([
            0x67, 0x11, 0x12, 0x64, 0x37, 0x33, 0x4, 0x3f, 0x5, 0x46, 0x65, 0x29, 0x29, 0x64, 0x37,
            0x33, 0xb, 0xb, 0x4, 0x3f, 0x5, 0x9, 0x9, 0x9, 0x9, 0x46, 0x46, 0x65, 0x45, 0x9, 0x9,
            0x45, 0x9, 0x9, 0x47, 0x48, 0x57,
        ]);
    }
    if extended_stop > 2217 {
        expected.push(0x15);
        assert!(name_host.text.is_empty());
        assert!(!name_host.visible);
        assert_eq!(
            name_host.calls,
            if extended_stop > 2278 {
                vec![
                    "clear_name_component",
                    "nameWindowVisible(false)",
                    "clear_name_component",
                    "nameWindowVisible(false)",
                ]
            } else {
                vec!["clear_name_component", "nameWindowVisible(false)"]
            }
        );
        assert!(vm.speaker_name().is_empty());
    }
    if extended_stop > 2220 {
        expected.push(0x14);
    }
    if extended_stop > 2278 {
        expected.extend([0x15, 0x14]);
    }
    assert_eq!(executed, expected);
    assert_eq!(
        vm.control().pc(),
        if include_next_layer {
            if include_layer_order {
                extended_stop
            } else if include_pna_play {
                668
            } else if include_pna {
                635
            } else if include_sound {
                541
            } else if include_bgm {
                442
            } else {
                404
            }
        } else if include_transition {
            106
        } else {
            67
        }
    );
    assert_eq!(vm.depth(), 0);
    if extended_stop == 2323 {
        let first = delivered_input.unwrap();
        let second = vm.pending_text().unwrap();
        assert_eq!((first.from, first.next_pc), (2220, 2278));
        assert_eq!((second.from, second.next_pc), (2281, 2323));
        assert_ne!(first.id, second.id);
        assert_eq!(text_state.history.records().len(), 2);
        assert!(text_state.current.as_ref().unwrap().had_history);
        assert_eq!(text_state.current.as_ref().unwrap().line_id, 1);
        assert!(text_state.read_lines[&script_units].was_read(1).unwrap());
        assert_eq!(
            message.text,
            text_state.current.as_ref().unwrap().markup.text
        );
        assert_eq!(
            message_calls.iter().filter(|&&c| c == "clear_page").count(),
            1
        );
        assert_eq!(
            message_calls
                .iter()
                .filter(|&&c| c == "stopClickWaitAnimation")
                .count(),
            1
        );
        assert_eq!(
            vm.advance_text(
                first,
                &mut AdvanceHost {
                    audio: audio.as_mut().unwrap(),
                    message: &mut message,
                    calls: &mut message_calls,
                    clear_page: true,
                    stop_voice: true,
                }
            )
            .unwrap(),
            TextAdvance::Ignored
        );
        assert_eq!(vm.pending_text(), Some(second));
        println!("OPENING_TEXT_ADVANCE input=explicit_test_gesture first_wait=2278 second_wait=2323 history_records=2 stale_input=ignored rendered=false");
    }
    if extended_stop == 2278 {
        let wait = TextWait {
            id: 0,
            from: 2220,
            next_pc: 2278,
        };
        assert_eq!(vm.pending_text(), Some(wait));
        assert_eq!(
            message_calls,
            [
                "setMessageColor(previous_read)",
                "submit_text",
                "activate_text",
                "capture_checkpoint"
            ]
        );
        assert!(message.active && !message.read_color);
        assert!(message.text.contains(&10));
        assert!(message.text.iter().any(|&c| c > 0x7f));
        let current = text_state.current.as_ref().unwrap();
        assert_eq!(current.line_id, 0);
        assert!(!current.was_read && !current.had_history);
        assert!(current.markup.input_wait && current.markup.page_marker);
        assert_eq!(text_state.history.records().len(), 1);
        assert!(text_state.history.pending().is_empty());
        assert!(text_state.history.previous().unwrap().checkpoint.is_none());
        let saved = text_state.history.records()[0].checkpoint.as_ref().unwrap();
        assert_eq!(saved.vm.location(), vm.location());
        assert_eq!(saved.vm.pending_text(), Some(wait));
        assert_eq!(saved.pending, text_state.history.records()[0].entries);
        assert_eq!(saved.current, *current);
        assert!(saved.read[&script_units].was_read(0).unwrap());
        assert_eq!(saved.scene.layer_order(), scene.layer_order());
        assert_eq!(saved.message.text, message.text);
        assert!(saved.message.active && !saved.name.visible && saved.name.text.is_empty());
        assert_eq!(saved.captured_scene, host.scene_snapshot);
        assert_eq!(saved.capture_present, host.injected_capture);
        assert_eq!(saved.selected_effect, host.selected_effect);
        assert_eq!(saved.special_resets, host.special_resets);
        assert_eq!(saved.audio.detached_sounds.len(), 3);
        let mut restored = saved.vm.clone();
        assert_eq!(
            restored.step(|_| None).unwrap(),
            ScriptStepOutcome::WaitingForText(wait)
        );
        assert_eq!(
            vm.step_with_scene(&mut scene, |_| None).unwrap(),
            ScriptStepOutcome::WaitingForText(wait)
        );
        assert_eq!(
            vm.step_speaker(&mut name_host).unwrap(),
            ScriptStepOutcome::WaitingForText(wait)
        );
        assert_eq!(
            vm.run(100, |_| None, |_| {}).stop,
            RunStop::WaitingForText(wait)
        );
        assert_eq!(vm.control().pc(), 2278);
        println!("OPENING_TEXT_WAIT from_pc=0 text_pc=2220 waiting_pc=2278 read_id=0 history_records=1 checkpoint=retained_cpu_state restored_wait=true input_completion=false rendered=false device_output=false");
    }
    if extended_stop == 2220 {
        // Synchronous in-memory component snapshots. This is not yet a full
        // text checkpoint: message objects and history are not dispatched here.
        let saved_vm = vm.clone();
        let mut saved_scene = scene.clone();
        let mut saved_audio = audio.as_ref().unwrap().clone();
        assert_eq!(saved_vm.location(), vm.location());
        assert_eq!(saved_scene.layer_order(), scene.layer_order());
        let name = &scene.layer_order()[0];
        assert_eq!(
            saved_scene.layer(name).unwrap().payload.vectors,
            scene.layer(name).unwrap().payload.vectors
        );
        saved_scene.clear_all_layers();
        assert_eq!(scene.layer_order().len(), 1);
        let original_voice = audio
            .as_ref()
            .unwrap()
            .voice
            .as_ref()
            .unwrap()
            .pcm
            .as_ref()
            .unwrap();
        let saved_voice = saved_audio.voice.as_mut().unwrap().pcm.as_mut().unwrap();
        assert_eq!(
            saved_voice.position_frames(),
            original_voice.position_frames()
        );
        let before = original_voice.position_frames();
        assert_eq!(saved_voice.read_into(&mut [0; 2]).unwrap(), 2);
        assert_eq!(original_voice.position_frames(), before);
        assert_eq!(saved_voice.position_frames(), before + 1);
        assert_eq!(saved_audio.detached_sounds.len(), 3);
        println!("OPENING_COMPONENT_CHECKPOINT pc=2220 scene_and_pcm_independent=true full_runtime_checkpoint=false text_wait_reached=false");
    }
    if extended_stop > 1770 {
        assert_eq!(
            scene.layer_order(),
            ["st01".encode_utf16().collect::<Vec<_>>()]
        );
        let graphic = &scene.layer(&scene.layer_order()[0]).unwrap().payload;
        for (actual, expected) in graphic.vectors[0].iter().zip([-260.0, -40.0, 0.0]) {
            assert!((*actual - expected).abs() < 0.001);
        }
        assert_eq!(graphic.vectors[2], [1.2, 1.2, 0.0]);
        assert_eq!(shake_completions, 1);
        assert!(!shake_draws.is_empty());
        assert!(shake_draws.iter().all(|v| v == &[-10.0, 9.0]));
        assert!(!vm.scene_shake().unwrap().active());
        println!("OPENING_SHAKE frames={} normal_clock=true completion_injected=false rng=test_samples renderer=false",shake_draws.len());
    } else if extended_stop > 1207 {
        assert_eq!(
            scene.layer_order(),
            ["st01", "st02", "st03"].map(|n| n.encode_utf16().collect::<Vec<_>>())
        );
        let layer = &scene
            .layer(&"st01".encode_utf16().collect::<Vec<_>>())
            .unwrap()
            .payload;
        for (actual, expected) in layer.vectors[0].iter().zip([100.0, -740.0, 0.0]) {
            assert!((*actual - expected).abs() < 0.001);
        }
        assert_eq!(layer.vectors[2], [1.2, 1.2, 0.0]);
        assert_eq!(
            scene
                .layer(&"st03".encode_utf16().collect::<Vec<_>>())
                .unwrap()
                .payload
                .option,
            6
        );
    } else if include_layer_order {
        assert_eq!(
            scene.layer_order(),
            [
                "st09".encode_utf16().collect::<Vec<_>>(),
                "st10".encode_utf16().collect()
            ]
        );
        for name in scene.layer_order() {
            let graphic = &scene.layer(name).unwrap().payload;
            assert_eq!(graphic.kind, GraphicKind::Standard);
            assert_eq!(graphic.payload.size(), (1280, 720));
            if extended_stop <= 791 || name == &"st09".encode_utf16().collect::<Vec<_>>() {
                assert_eq!(graphic.vectors[0], [0.0; 3]);
            } else {
                assert!(graphic.vectors[0].iter().all(|v| v.is_finite()));
                assert!(graphic
                    .animations
                    .contains(&"ST_QUAKE".encode_utf16().collect::<Vec<_>>()));
                assert_ne!(graphic.vectors[0], [0.0; 3]);
            }
        }
    } else if include_pna {
        assert_eq!(
            scene.layer_order(),
            &["st02".encode_utf16().collect::<Vec<_>>()]
        );
        let layer = scene.layer(&scene.layer_order()[0]).unwrap();
        assert_eq!(layer.payload.kind, GraphicKind::Pna);
        assert!(layer.payload.enabled);
        assert_eq!(layer.payload.option, 1);
        let ImagePayload::Pna {
            canvas,
            images,
            prepared,
        } = &layer.payload.payload
        else {
            panic!("wrong layer kind")
        };
        assert_eq!(*canvas, (1280, 720));
        assert_eq!(images.len(), 4);
        assert!(images.iter().all(|p| {
            let image = p.image().unwrap();
            (image.width(), image.height()) == (1280, 720)
        }));
        let track = layer
            .payload
            .pna
            .as_ref()
            .unwrap()
            .track(&"st02_ANIME".encode_utf16().collect::<Vec<_>>())
            .unwrap();
        assert_eq!(track.unique_frames(), &[0, 1, 2, 3]);
        assert_eq!(
            track.keys().iter().map(|k| k.fraction).collect::<Vec<_>>(),
            if include_pna_play {
                vec![0.0, 0.25, 0.5, 0.75, 1.0]
            } else {
                vec![0.0, 0.25, 0.5, 0.75]
            }
        );
        assert_eq!(
            prepared.as_slice(),
            if include_pna_play {
                &[0, 1, 2, 3][..]
            } else {
                &[][..]
            }
        );
        println!(
            "OPENING_PNA decoded_images=4 initial_children=0 registered_keys=4 renderer=false"
        );
    } else if include_sound {
        assert!(scene.layer_order().is_empty());
    } else {
        assert_eq!(scene.layer_order().len(), 1);
        let layer = scene.layer(&scene.layer_order()[0]).unwrap();
        if !include_next_layer {
            assert_eq!(layer.payload.payload.size(), (1280, 720));
            assert_eq!(layer.payload.vectors[0], [0.0; 3]);
        } else {
            for (actual, expected) in layer.payload.vectors[0].iter().zip([-1080.0, -610.0, 0.0]) {
                assert!((*actual - expected).abs() < 0.001);
            }
            assert!(!layer
                .payload
                .animations
                .contains(&"effect01".encode_utf16().collect::<Vec<_>>()));
            assert_eq!(layer.payload.vectors[2], [0.85, 0.85, 0.0]);
            assert!(vm.control().flags()[1500] && vm.control().flags()[1632]);
            assert_eq!(&vm.control().numbers()[10..14], &[1.0; 4]);
        }
    }
    println!("OPENING_STATE_TRACE from_pc=0 resumed_pc={} transition_fixture={} host_events=injected resource=original rendered=false native_prefetch=false text_wait_reached={}", vm.control().pc(), include_transition, vm.pending_text().is_some());
    true
}

fn read_archive(path: &Path) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let size = file.metadata()?.len();
    if size > MAX_ARCHIVE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("archive exceeds {MAX_ARCHIVE_BYTES} bytes"),
        ));
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(MAX_ARCHIVE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_ARCHIVE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("archive exceeds {MAX_ARCHIVE_BYTES} bytes"),
        ));
    }
    Ok(bytes)
}

fn read_index_prefix(file: &mut File) -> io::Result<(Vec<u8>, u64)> {
    use std::io::{Seek, SeekFrom};
    file.seek(SeekFrom::Start(0))?;
    let length = file.metadata()?.len();
    let mut header = [0; 8];
    file.read_exact(&mut header)?;
    let index_size = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
    if index_size > 16 * 1024 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "test index limit exceeded",
        ));
    }
    let mut prefix = vec![0; 8 + index_size];
    prefix[..8].copy_from_slice(&header);
    file.read_exact(&mut prefix[8..])?;
    Ok((prefix, length))
}

fn streamed_resource_payload(path: &Path, name: &str) -> io::Result<Vec<u8>> {
    read_streamed_resource(path, name).map(|(payload, _)| payload)
}

fn read_streamed_resource(path: &Path, name: &str) -> io::Result<(Vec<u8>, u64)> {
    use std::io::{Seek, SeekFrom};
    let mut file = File::open(path)?;
    let (prefix, length) = read_index_prefix(&mut file)?;
    let index = advhd_archive::WillV2Index::parse(&prefix, length)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let entries: Vec<_> = index
        .entries()
        .iter()
        .filter(|e| e.name().eq_ignore_ascii_case(name))
        .collect();
    if entries.len() != 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected one resource entry",
        ));
    }
    let entry = entries[0];
    if entry.payload_size() > 64 * 1024 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "test resource payload limit exceeded",
        ));
    }
    file.seek(SeekFrom::Start(entry.payload_offset() as u64))?;
    let mut payload = vec![0; entry.payload_size()];
    file.read_exact(&mut payload)?;
    println!(
        "STREAMED_RESOURCE archive_bytes={length} index_bytes={} payload_bytes={}",
        prefix.len(),
        payload.len()
    );
    Ok((payload, entry.payload_offset() as u64))
}

// Explicit unity-volume, full-clip state fixture. Routing comes from the
// externally evaluated original Lua; this is not a production Lua adapter.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct OpeningAudioFixture {
    #[serde(skip)]
    resources: std::rc::Rc<std::cell::RefCell<session_resources::SessionResources>>,
    playback: Vec<AudioEvent>,
    archive: PathBuf,
    voice: Option<FixtureBgm>,
    se_archive: Option<PathBuf>,
    sounds: BTreeMap<Vec<u16>, FixtureSound>,
    voice_key: Vec<u16>,
    other_voice_key: Vec<u16>,
    bgm_cut: i32,
    skip: bool,
    mute: bool,
    associated_scene_objects: usize,
    stored_sound_associations: usize,
    pan_table: advhd_vm::PanTable,
    pan_layers: Vec<PanSceneLayer>,
    // The host owns device playback and fades. Only the CPU history fixture
    // needs to retain a detached decoded clip for inspection.
    decode_pcm: bool,
    retain_detached_pcm: bool,
    #[serde(skip)]
    detached_sounds: Vec<(FixtureSound, Option<advhd_audio::FadeOut>)>,
    #[serde(skip)]
    detached_bgm: Vec<(advhd_audio::PcmVoice, Option<advhd_audio::FadeOut>)>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct FixtureBgm {
    slot: Vec<u16>,
    resource: Vec<u16>,
    #[serde(skip)]
    pcm: Option<advhd_audio::PcmVoice>,
    volume_target: Option<u16>,
}

impl advhd_vm::BgmHost for OpeningAudioFixture {
    type Error = String;
    fn decode_slot(&mut self, bytes: &[u8]) -> Result<Vec<u16>, String> {
        if !bytes.is_ascii() {
            return Err("fixture requires ASCII name".into());
        }
        Ok(bytes.iter().map(|&b| b as u16).collect())
    }
    fn resolve_resource_name(&mut self, bytes: &[u8]) -> Result<Vec<u16>, String> {
        if bytes.contains(&b'/') || bytes.contains(&b'\\') || !bytes.contains(&b'.') {
            return Err("fixture only verifies an already normalized filename".into());
        }
        self.decode_slot(bytes)
    }
    fn configuration_volume(&mut self, _: &[u16]) -> Result<i32, String> {
        Ok(1000)
    }
    fn same_resource(&mut self, slot: &[u16], resource: &[u16]) -> Result<bool, String> {
        Ok(self
            .voice
            .as_ref()
            .is_some_and(|voice| voice.slot == slot && voice.resource == resource))
    }
    fn resolve_archive(&mut self, slot: &[u16], _: &[u16]) -> Result<Vec<u16>, String> {
        let slot = String::from_utf16(slot).map_err(|e| e.to_string())?;
        let slot = slot.to_ascii_lowercase();
        // getSoundArcFileName in the sample's ArcFileName.lua.
        let archive = if slot.contains("char") {
            "Voice.arc"
        } else if slot.contains("bgv") {
            "Se.arc"
        } else if slot.contains("bgm") {
            "Bgm.arc"
        } else if slot.contains("systemvoice") || slot.contains("configvoice") {
            "SysVoice.arc"
        } else {
            "Se.arc"
        };
        Ok(archive.encode_utf16().collect())
    }
    fn update_volume(&mut self, slot: &[u16], volume: i32, level: i16) -> Result<(), String> {
        if volume != 1000 || level != 10 {
            return Err("fixture only supports unity BGM reuse volume".into());
        }
        // The same-resource 1E path uses 4EB5B0 with duration zero.
        let voice = self
            .voice
            .as_mut()
            .expect("BGM reuse matched an active slot");
        if voice.volume_target.is_some() {
            let slot = String::from_utf16(slot).map_err(|error| error.to_string())?;
            voice.volume_target = None;
            self.playback.push(AudioEvent::Volume {
                slot,
                base_volume: 1000,
                fade_ticks: 0,
            });
        }
        Ok(())
    }
    fn start(
        &mut self,
        slot: &[u16],
        archive: &[u16],
        resource: &[u16],
        p: advhd_vm::BgmStart,
    ) -> Result<(), String> {
        if p.configuration_volume != 1000
            || p.level != 10
            || p.first_positive
            || p.first_ticks != 0
            || p.second_ticks != 0
            || p.control_u8 != 1
            || p.control_u32 != 0
            || p.control_i16 != -1
        {
            return Err("fixture does not implement fade, delay, gain or seek controls".into());
        }
        let slot_name = String::from_utf16(slot).map_err(|error| error.to_string())?;
        if let Some(active) = self.voice.as_ref().filter(|active| active.slot != slot) {
            let active_name = String::from_utf16(&active.slot).expect("ASCII fixture slot");
            return Err(format!(
                "overlapping BGM slots are unsupported: active={active_name} requested={slot_name}"
            ));
        }
        let expected: Vec<u16> = self
            .archive
            .file_name()
            .unwrap()
            .to_string_lossy()
            .encode_utf16()
            .collect();
        if archive != expected {
            return Err("archive identity mismatch".into());
        }
        let resource_name = String::from_utf16(resource).map_err(|e| e.to_string())?;
        let (bytes, metadata) =
            self.resources
                .borrow_mut()
                .audio(&self.archive, &resource_name, self.decode_pcm)?;
        let offset = metadata.offset;
        let source_channels = metadata.channels;
        let voice = self
            .decode_pcm
            .then(|| {
                let clip =
                    advhd_audio::PcmClip::decode_vorbis(bytes.as_ref().unwrap(), 44_100 * 60 * 10)
                        .map_err(|e| format!("{e:?}"))?;
                advhd_audio::PcmVoice::new(clip, p.control_i16).map_err(|e| format!("{e:?}"))
            })
            .transpose()?;
        self.voice = Some(FixtureBgm {
            slot: slot.to_vec(),
            resource: resource.to_vec(),
            pcm: voice,
            volume_target: None,
        });
        self.playback.push(AudioEvent::Play(AudioPlayback {
            slot: slot_name,
            archive: "Bgm.arc",
            offset,
            length: metadata.length,
            repeats: -1,
            base_volume: 1000,
            fade_in_ticks: 0,
            delay_ticks: 0,
            pan: 0,
            source_channels,
            associated_pan: false,
        }));
        Ok(())
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct FixtureSound {
    base_volume: u16,
    repeats: i16,
    #[serde(skip)]
    voice: Option<advhd_audio::PcmVoice>,
    associated_name: Vec<u16>,
    associated_context: i32,
    associated_value: f32,
    pan: i16,
    associated_identity: Option<PanLayerIdentity>,
}

type PanLayerIdentity = (advhd_vm::GraphicKind, advhd_vm::GraphicIdentity);

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct PanSceneLayer {
    key: Vec<u16>,
    image_stem: Vec<u8>,
    image_width: u32,
    projected_x: f32,
    centered: bool,
    identity: PanLayerIdentity,
}

fn update_sound_scene<P>(
    scene: &advhd_vm::SceneState<advhd_vm::StandardGraphic<P>, ()>,
    audio: &mut Option<OpeningAudioFixture>,
    on_audio: &mut impl FnMut(AudioEvent),
    size: impl Fn(&P) -> (u32, u32),
) {
    let Some(audio) = audio else {
        return;
    };
    let mut keys = scene.layer_order().to_vec();
    keys.sort(); // Native visual manager is an ordered map, independent of draw order.
    let layers = keys
        .into_iter()
        .map(|key| {
            let layer = &scene.layer(&key).unwrap().payload;
            let filename = String::from_utf16(&layer.identity.resource).unwrap();
            assert!(filename.is_ascii(), "PAN2 image encoding: {filename}");
            let stem = Path::new(&filename)
                .file_stem()
                .unwrap()
                .to_str()
                .unwrap()
                .as_bytes()
                .to_vec();
            assert_eq!(
                layer.vectors[1][1], 0.0,
                "PAN2 unsupported pitch for {filename}"
            );
            let (width, height) = size(&layer.payload);
            PanSceneLayer {
                key,
                image_stem: stem,
                image_width: width,
                projected_x: advhd_vm::planar_pan_x(
                    [width, height],
                    [1280, 720],
                    [layer.vectors[0][0], layer.vectors[0][1]],
                    [layer.vectors[2][0], layer.vectors[2][1]],
                    layer.vectors[1][2],
                    scene.camera_scale(),
                ),
                centered: layer.kind == advhd_vm::GraphicKind::Movie,
                identity: (layer.kind, layer.identity.clone()),
            }
        })
        .collect();
    audio.update_pan(layers);
    for event in audio.playback.drain(..) {
        on_audio(event);
    }
}
impl OpeningAudioFixture {
    fn associated_pan(&self, slot: &[u16]) -> (Vec<u16>, f32, i16, Option<PanLayerIdentity>) {
        let slot = String::from_utf16(slot).unwrap();
        assert!(slot.is_ascii(), "PAN2 slot encoding: {slot}");
        for layer in &self.pan_layers {
            if let Some(reference) = self.pan_table.reference(slot.as_bytes(), &layer.image_stem) {
                return (
                    layer.key.clone(),
                    reference,
                    if layer.centered {
                        0
                    } else {
                        advhd_vm::associated_pan(
                            layer.projected_x,
                            reference,
                            layer.image_width,
                            1280,
                        )
                    },
                    Some(layer.identity.clone()),
                );
            }
        }
        (Vec::new(), 0.0, 0, None)
    }

    fn update_pan(&mut self, layers: Vec<PanSceneLayer>) {
        self.pan_layers = layers;
        for (slot, sound) in &mut self.sounds {
            if sound.associated_context == 0 {
                continue;
            }
            let Some(layer) = self.pan_layers.iter().find(|layer| {
                layer.key == sound.associated_name
                    && Some(&layer.identity) == sound.associated_identity.as_ref()
            }) else {
                // 497704 clears the binding, preserving the last sound matrix.
                sound.associated_context = 0;
                sound.associated_name.clear();
                sound.associated_value = 0.0;
                sound.associated_identity = None;
                self.playback.push(AudioEvent::Pan {
                    slot: String::from_utf16(slot).unwrap(),
                    value: sound.pan,
                    associated: false,
                });
                continue;
            };
            let pan = if layer.centered {
                0
            } else {
                advhd_vm::associated_pan(
                    layer.projected_x,
                    sound.associated_value,
                    layer.image_width,
                    1280,
                )
            };
            if sound.pan != pan {
                sound.pan = pan;
                self.playback.push(AudioEvent::Pan {
                    slot: String::from_utf16(slot).unwrap(),
                    value: pan,
                    associated: true,
                });
            }
        }
    }
}

#[cfg(test)]
mod sound_pan_tests {
    use super::*;
    use advhd_vm::{AudioStop, AudioStopHost, AudioVolumeHost, AudioVolumeKind, BgmHost, BgmStart};

    fn fixture_audio() -> OpeningAudioFixture {
        OpeningAudioFixture {
            resources: Default::default(),
            playback: Vec::new(),
            archive: PathBuf::new(),
            voice: None,
            se_archive: None,
            sounds: BTreeMap::new(),
            voice_key: Vec::new(),
            other_voice_key: "bgv".encode_utf16().collect(),
            bgm_cut: 100,
            skip: false,
            mute: false,
            associated_scene_objects: 0,
            stored_sound_associations: 0,
            pan_table: Default::default(),
            pan_layers: Vec::new(),
            decode_pcm: false,
            retain_detached_pcm: false,
            detached_sounds: Vec::new(),
            detached_bgm: Vec::new(),
        }
    }

    #[test]
    fn bgm_events_keep_the_decoded_slot_through_volume_and_stops() {
        let root = std::env::temp_dir().join(format!("advhd-bgm-slot-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let archive = root.join("Bgm.arc");
        let payload = include_bytes!("../../../tests/fixtures/audio/synthetic-stereo.ogg");
        let names = ["BGM09.OGG", "BGM03.OGG"];
        let mut index = Vec::new();
        for (entry, name) in names.iter().enumerate() {
            index.extend((payload.len() as u32).to_le_bytes());
            index.extend(((entry * payload.len()) as u32).to_le_bytes());
            for unit in name.encode_utf16().chain([0]) {
                index.extend(unit.to_le_bytes());
            }
        }
        let mut data = (names.len() as u32).to_le_bytes().to_vec();
        data.extend((index.len() as u32).to_le_bytes());
        data.extend(index);
        for _ in names {
            data.extend(payload);
        }
        std::fs::write(&archive, data).unwrap();

        let mut audio = fixture_audio();
        audio.archive = archive.clone();
        let slot: Vec<u16> = "bgm02".encode_utf16().collect();
        let other_slot: Vec<u16> = "bgm03".encode_utf16().collect();
        let pattern: Vec<u16> = "02".encode_utf16().collect();
        let archive_name: Vec<u16> = "Bgm.arc".encode_utf16().collect();
        let resource: Vec<u16> = names[0].encode_utf16().collect();
        let replacement: Vec<u16> = names[1].encode_utf16().collect();
        let params = BgmStart {
            configuration_volume: 1000,
            level: 10,
            first_positive: false,
            first_ticks: 0,
            control_i16: -1,
            second_ticks: 0,
            control_u8: 1,
            control_u32: 0,
        };
        audio
            .start(&slot, &archive_name, &resource, params)
            .unwrap();
        audio
            .set_audio_volume(AudioVolumeKind::Bgm, &slot, 200, 500)
            .unwrap();
        audio.update_volume(&slot, 1000, 10).unwrap();
        audio.fade_exact_slot(&slot, 500).unwrap();
        audio
            .start(&slot, &archive_name, &resource, params)
            .unwrap();
        audio
            .start(&slot, &archive_name, &replacement, params)
            .unwrap();
        assert!(audio.same_resource(&slot, &replacement).unwrap());
        assert!(!audio.same_resource(&slot, &resource).unwrap());
        audio
            .stop_literal_matches(&pattern, AudioStop::Immediate)
            .unwrap();
        assert!(audio.voice.is_none());
        let events = std::mem::take(&mut audio.playback);

        audio
            .start(&slot, &archive_name, &resource, params)
            .unwrap();
        let overlap = audio.start(&other_slot, &archive_name, &resource, params);
        std::fs::remove_file(archive).unwrap();
        std::fs::remove_dir(root).unwrap();

        let signatures: Vec<_> = events
            .iter()
            .map(|event| match event {
                AudioEvent::Play(play) => ("play", play.slot.as_str(), 0),
                AudioEvent::Volume {
                    slot, fade_ticks, ..
                } => ("volume", slot.as_str(), *fade_ticks),
                AudioEvent::Stop { slot, fade_ticks } => ("stop", slot.as_str(), *fade_ticks),
                _ => panic!("unrelated audio event {event:?}"),
            })
            .collect();
        assert_eq!(
            signatures,
            [
                ("play", "bgm02", 0),
                ("volume", "bgm02", 500),
                ("volume", "bgm02", 0),
                ("stop", "bgm02", 500),
                ("play", "bgm02", 0),
                ("play", "bgm02", 0),
                ("stop", "bgm02", 0),
            ]
        );
        let error = overlap.unwrap_err();
        assert!(
            error.contains("bgm02") && error.contains("bgm03"),
            "{error}"
        );
        assert!(audio.same_resource(&slot, &resource).unwrap());
        assert_eq!(audio.playback.len(), 1);
    }

    #[test]
    fn volume_changes_preserve_sound_slot_and_pan() {
        let mut audio = fixture_audio();
        let slot: Vec<u16> = "se01".encode_utf16().collect();
        audio.sounds.insert(
            slot.clone(),
            FixtureSound {
                base_volume: 1000,
                repeats: -1,
                voice: None,
                associated_name: Vec::new(),
                associated_context: 0,
                associated_value: 0.0,
                pan: 60,
                associated_identity: None,
            },
        );
        for base_volume in [600, 400, 200] {
            audio
                .set_audio_volume(AudioVolumeKind::Sound, &slot, base_volume, 1000)
                .unwrap();
        }
        let missing: Vec<u16> = "se02".encode_utf16().collect();
        audio
            .set_audio_volume(AudioVolumeKind::Sound, &missing, 400, 1000)
            .unwrap();
        assert_eq!(
            audio.playback,
            [600, 400, 200].map(|base_volume| AudioEvent::Volume {
                slot: "se01".into(),
                base_volume,
                fade_ticks: 1000,
            })
        );
        assert_eq!(audio.sounds.len(), 1);
        let sound = &audio.sounds[&slot];
        assert_eq!((sound.base_volume, sound.pan), (200, 60));
        audio.sounds.get_mut(&slot).unwrap().repeats = 0;
        audio.playback.clear();
        assert_eq!(
            audio.set_audio_volume(AudioVolumeKind::Sound, &slot, 400, 1000),
            Err("2A requires an indefinitely looping sound slot, observed repeats=0".into())
        );
        assert_eq!(audio.sounds[&slot].base_volume, 200);
        assert!(audio.playback.is_empty());
    }

    #[test]
    fn bgm_volume_changes_preserve_the_exact_slot_and_resource() {
        let mut audio = fixture_audio();
        let slot: Vec<u16> = "bgm01".encode_utf16().collect();
        let resource: Vec<u16> = "BGM03.OGG".encode_utf16().collect();
        audio.voice = Some(FixtureBgm {
            slot: slot.clone(),
            resource: resource.clone(),
            pcm: None,
            volume_target: None,
        });
        audio.update_volume(&slot, 1000, 10).unwrap();
        assert!(audio.playback.is_empty());
        for base_volume in [0, 1000] {
            audio
                .set_audio_volume(AudioVolumeKind::Bgm, &slot, base_volume, 500)
                .unwrap();
        }
        let missing: Vec<u16> = "bgm02".encode_utf16().collect();
        audio
            .set_audio_volume(AudioVolumeKind::Bgm, &missing, 400, 500)
            .unwrap();
        assert_eq!(
            audio.playback,
            [0, 1000].map(|base_volume| AudioEvent::Volume {
                slot: "bgm01".into(),
                base_volume,
                fade_ticks: 500,
            })
        );
        let voice = audio.voice.as_ref().unwrap();
        assert_eq!(voice.slot, slot);
        assert_eq!(voice.resource, resource);
        assert_eq!(voice.volume_target, Some(1000));
        audio.update_volume(&slot, 1000, 10).unwrap();
        assert_eq!(
            audio.playback.last().unwrap(),
            &AudioEvent::Volume {
                slot: "bgm01".into(),
                base_volume: 1000,
                fade_ticks: 0,
            }
        );
        assert_eq!(audio.voice.as_ref().unwrap().volume_target, None);
    }

    #[test]
    fn movement_updates_pan_and_removed_layer_cannot_rebind_an_old_voice() {
        let key: Vec<u16> = "actor".encode_utf16().collect();
        let slot: Vec<u16> = "charHIN".encode_utf16().collect();
        let mut audio = fixture_audio();
        audio.sounds.insert(
            slot.clone(),
            FixtureSound {
                base_volume: 800,
                repeats: 0,
                voice: None,
                associated_name: key.clone(),
                associated_context: 1,
                associated_value: 308.0,
                pan: 66,
                associated_identity: Some((
                    advhd_vm::GraphicKind::Standard,
                    advhd_vm::GraphicIdentity {
                        archive: Vec::new(),
                        resource: "ST01C_L.PNA".encode_utf16().collect(),
                    },
                )),
            },
        );
        fn scene(x: f32) -> advhd_vm::SceneState<advhd_vm::StandardGraphic<()>, ()> {
            scene_resource(x, "ST01C_L.PNA")
        }
        fn scene_resource(
            x: f32,
            resource: &str,
        ) -> advhd_vm::SceneState<advhd_vm::StandardGraphic<()>, ()> {
            let mut scene = advhd_vm::SceneState::default();
            let layer = advhd_vm::StandardGraphic {
                kind: advhd_vm::GraphicKind::Standard,
                pna: None,
                identity: advhd_vm::GraphicIdentity {
                    archive: Vec::new(),
                    resource: resource.encode_utf16().collect(),
                },
                enabled: true,
                option: 0,
                association_mode: 0,
                vectors: [[x, 0., 0.], [0.; 3], [1.; 3]],
                color: [1.; 4],
                source_rect: None,
                effects: Vec::new(),
                payload: (),
                secondary_mask: None,
                secondary_mask_offset: [0.; 2],
                animations: Default::default(),
            };
            assert!(scene
                .insert_layer(
                    "actor".encode_utf16().collect(),
                    advhd_vm::SceneLayer {
                        associated_name: Vec::new(),
                        payload: layer
                    }
                )
                .is_ok());
            scene
        }
        let mut audio = Some(audio);
        let mut events = Vec::new();
        update_sound_scene(
            &scene(-100.),
            &mut audio,
            &mut |event| events.push(event),
            |_| (616, 1080),
        );
        let pan = advhd_vm::associated_pan(-100.0, 308.0, 616, 1280);
        assert_eq!(
            events.pop(),
            Some(AudioEvent::Pan {
                slot: "charHIN".into(),
                value: pan,
                associated: true
            })
        );
        update_sound_scene(
            &scene(-100.),
            &mut audio,
            &mut |event| events.push(event),
            |_| (616, 1080),
        );
        assert!(
            events.is_empty(),
            "Unchanged position emitted another pan command"
        );
        let identity = audio.as_ref().unwrap().sounds[&slot]
            .associated_identity
            .clone();
        update_sound_scene(
            &scene_resource(-100., "ST08A_L.PNA"),
            &mut audio,
            &mut |event| events.push(event),
            |_| (616, 1080),
        );
        assert_eq!(
            events.pop(),
            Some(AudioEvent::Pan {
                slot: "charHIN".into(),
                value: pan,
                associated: false
            })
        );
        assert!(audio.as_ref().unwrap().sounds[&slot]
            .associated_identity
            .is_none());
        update_sound_scene(
            &scene(10000.),
            &mut audio,
            &mut |event| events.push(event),
            |_| (616, 1080),
        );
        assert!(
            events.is_empty(),
            "A replacement layer rebound the old sound"
        );
        let sound = audio.as_mut().unwrap().sounds.get_mut(&slot).unwrap();
        sound.associated_name = key;
        sound.associated_context = 1;
        sound.associated_value = 308.0;
        sound.associated_identity = identity;
        update_sound_scene(
            &Default::default(),
            &mut audio,
            &mut |event| events.push(event),
            |_: &()| (616, 1080),
        );
        assert_eq!(
            events.pop(),
            Some(AudioEvent::Pan {
                slot: "charHIN".into(),
                value: pan,
                associated: false
            })
        );
        let sound = &audio.as_ref().unwrap().sounds[&slot];
        assert_eq!(
            (sound.associated_context, sound.associated_value, sound.pan),
            (0, 0.0, pan)
        );
        assert!(sound.associated_name.is_empty());
        update_sound_scene(
            &scene(10000.),
            &mut audio,
            &mut |event| events.push(event),
            |_| (616, 1080),
        );
        assert!(events.is_empty());
        assert_eq!(audio.as_ref().unwrap().sounds[&slot].pan, pan);
    }
}
impl advhd_vm::SoundHost for OpeningAudioFixture {
    fn prepare_sound(&mut self, slot: &[u16], _: &[u16]) -> Result<(), String> {
        let contains = |key: &[u16]| key.is_empty() || slot.windows(key.len()).any(|w| w == key);
        if self.skip
            || self.mute
            || self.bgm_cut != 100
            || self.associated_scene_objects != 0
            || self.stored_sound_associations != 0
            || contains(&self.other_voice_key)
        {
            return Err("unsupported sound context".into());
        }
        Ok(())
    }
    fn start_sound(
        &mut self,
        slot: &[u16],
        archive: &[u16],
        resource: &[u16],
        p: advhd_vm::SoundStart,
    ) -> Result<(), String> {
        if p.configuration_volume != 1000
            || !(0..=10).contains(&p.level)
            || p.repeats < -1
            || p.first_ticks < 0
            || p.second_ticks < 0
            || p.control_b != 0
            || p.control_u8 > 1
            || p.control_u32 != 0
        {
            return Err("unsupported sound device controls".into());
        }
        let archive_name = String::from_utf16(archive).map_err(|e| e.to_string())?;
        let path = match archive_name.as_str() {
            "Se.arc" => self
                .se_archive
                .as_ref()
                .ok_or("Se archive not supplied")?
                .clone(),
            "Voice.arc" => self.archive.with_file_name("Voice.arc"),
            _ => return Err("unsupported sound archive".into()),
        };
        let expected: Vec<u16> = path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .encode_utf16()
            .collect();
        if archive != expected {
            return Err("sound archive identity mismatch".into());
        }
        let name = String::from_utf16(resource).map_err(|e| e.to_string())?;
        let (bytes, metadata) = self
            .resources
            .borrow_mut()
            .audio(&path, &name, self.decode_pcm)?;
        let offset = metadata.offset;
        let source_channels = metadata.channels;
        let voice = self
            .decode_pcm
            .then(|| {
                let clip =
                    advhd_audio::PcmClip::decode_vorbis(bytes.as_ref().unwrap(), 44_100 * 60 * 10)
                        .map_err(|e| format!("{e:?}"))?;
                advhd_audio::PcmVoice::new(clip, p.repeats).map_err(|e| format!("{e:?}"))
            })
            .transpose()?;
        let envelope = advhd_audio::StartEnvelope::new(
            0,
            p.first_ticks,
            p.second_ticks,
            p.configuration_volume as u16,
            p.level,
        )
        .map_err(|e| format!("{e:?}"))?;
        let slot_name = String::from_utf16(slot).map_err(|e| e.to_string())?;
        let (associated_name, associated_value, pan, associated_identity) = if p.associated_pan {
            self.associated_pan(slot)
        } else {
            (Vec::new(), 0.0, p.control_a, None)
        };
        self.sounds.insert(
            slot.to_vec(),
            FixtureSound {
                base_volume: envelope.base_volume(),
                repeats: p.repeats,
                voice,
                associated_name,
                associated_context: i32::from(p.associated_pan),
                associated_value,
                pan,
                associated_identity,
            },
        );
        self.playback.push(AudioEvent::Play(AudioPlayback {
            slot: slot_name,
            archive: if archive_name == "Voice.arc" {
                "Voice.arc"
            } else {
                "Se.arc"
            },
            offset,
            length: metadata.length,
            repeats: p.repeats,
            base_volume: envelope.base_volume(),
            fade_in_ticks: p.first_ticks as u32,
            delay_ticks: p.second_ticks as u32,
            pan,
            source_channels,
            associated_pan: p.associated_pan,
        }));
        Ok(())
    }
}

impl advhd_vm::AudioVolumeHost for OpeningAudioFixture {
    type Error = String;

    fn decode_volume_slot(&mut self, bytes: &[u8]) -> Result<Vec<u16>, String> {
        <Self as advhd_vm::BgmHost>::decode_slot(self, bytes)
    }

    fn volume_configuration(
        &mut self,
        kind: advhd_vm::AudioVolumeKind,
        slot: &[u16],
    ) -> Result<i32, String> {
        if kind == advhd_vm::AudioVolumeKind::Sound
            && (self.other_voice_key.is_empty()
                || slot
                    .windows(self.other_voice_key.len())
                    .any(|part| part == self.other_voice_key))
        {
            return Err("unverified BGV volume control".into());
        }
        <Self as advhd_vm::BgmHost>::configuration_volume(self, slot)
    }

    fn set_audio_volume(
        &mut self,
        kind: advhd_vm::AudioVolumeKind,
        slot: &[u16],
        base_volume: u16,
        fade_ticks: u32,
    ) -> Result<(), String> {
        use advhd_vm::AudioVolumeKind;

        let name = String::from_utf16(slot).map_err(|error| error.to_string())?;
        match kind {
            AudioVolumeKind::Bgm => {
                let Some(voice) = self.voice.as_mut().filter(|voice| voice.slot == slot) else {
                    return Ok(());
                };
                voice.volume_target = Some(base_volume);
            }
            AudioVolumeKind::Sound => {
                let Some(sound) = self.sounds.get_mut(slot) else {
                    return Ok(());
                };
                if sound.repeats != -1 {
                    return Err(format!(
                        "2A requires an indefinitely looping sound slot, observed repeats={}",
                        sound.repeats
                    ));
                }
                sound.base_volume = base_volume;
            }
        }
        self.playback.push(AudioEvent::Volume {
            slot: name,
            base_volume,
            fade_ticks,
        });
        Ok(())
    }
}

impl advhd_vm::AudioStopHost for OpeningAudioFixture {
    type Error = String;
    fn decode_stop_pattern(&mut self, b: &[u8]) -> Result<Vec<u16>, String> {
        <Self as advhd_vm::BgmHost>::decode_slot(self, b)
    }
    fn fade_exact_slot(&mut self, slot: &[u16], ticks: u32) -> Result<(), String> {
        let voice = self.voice.as_ref().filter(|voice| voice.slot == slot);
        let volume = voice.and_then(|voice| voice.volume_target).unwrap_or(1000);
        let fade = std::num::NonZeroU32::new(ticks)
            .map(|duration| advhd_audio::FadeOut::new(0, duration, volume).unwrap());
        if voice.is_some() {
            let voice = self.voice.take().unwrap();
            if self.retain_detached_pcm {
                self.detached_bgm
                    .push((voice.pcm.expect("CPU checkpoint PCM"), fade));
            }
            if ticks != 0 {
                self.playback.push(AudioEvent::Stop {
                    slot: String::from_utf16(&voice.slot).expect("ASCII fixture slot"),
                    fade_ticks: ticks,
                });
            }
        } else if let Some(sound) = self.sounds.remove(slot) {
            if self.retain_detached_pcm {
                self.detached_sounds.push((sound, fade));
            }
            if ticks != 0 {
                self.playback.push(AudioEvent::Stop {
                    slot: String::from_utf16(slot).expect("ASCII fixture slot"),
                    fade_ticks: ticks,
                });
            }
        }
        Ok(())
    }

    fn stop_literal_matches(
        &mut self,
        p: &[u16],
        request: advhd_vm::AudioStop,
    ) -> Result<(), String> {
        let matches = |n: &[u16]| p.is_empty() || n.windows(p.len()).any(|s| s == p);
        // Only exact-slot BGM fades are verified. Immediate pattern stops
        // may remove the BGM along with matched SE slots.
        if let Some(voice) = self.voice.as_ref().filter(|voice| matches(&voice.slot)) {
            if request != advhd_vm::AudioStop::Immediate {
                return Err("BGM pattern fade is not implemented by this fixture".into());
            }
            let slot = String::from_utf16(&voice.slot).expect("ASCII fixture slot");
            self.voice = None;
            self.playback.push(AudioEvent::Stop {
                slot,
                fade_ticks: 0,
            });
        }
        let names: Vec<_> = self.sounds.keys().filter(|n| matches(n)).cloned().collect();
        for name in names {
            let sound = self.sounds.remove(&name).unwrap();
            let ticks = match request {
                advhd_vm::AudioStop::Immediate => Some(0),
                advhd_vm::AudioStop::Fade { ticks: 0 } => None,
                advhd_vm::AudioStop::Fade { ticks } => Some(ticks),
            };
            if let Some(fade_ticks) = ticks {
                self.playback.push(AudioEvent::Stop {
                    slot: String::from_utf16(&name).expect("ASCII fixture slot"),
                    fade_ticks,
                });
            }
            if let (true, advhd_vm::AudioStop::Fade { ticks }) = (self.retain_detached_pcm, request)
            {
                // Explicit relative tick origin and unity-volume CPU fixture.
                // No device acknowledgement or completed fade is invented.
                let fade = std::num::NonZeroU32::new(ticks)
                    .map(|d| advhd_audio::FadeOut::new(0, d, sound.base_volume).unwrap());
                self.detached_sounds.push((sound, fade));
            }
        }
        Ok(())
    }
}

// This sample's ARC PNGs can be aligned to 8 bytes with nonzero fill.
// D3DX texture readback matched the IEND-delimited image for all such entries.
fn decode_sample_png(bytes: &[u8]) -> Result<advhd_image::DecodedImage, String> {
    let (image, tail) = advhd_image::decode_embedded_png_rgba8(
        bytes,
        advhd_image::PngDecodeLimits {
            // Chip4.arc's ST02_MV_O.png (4712 脳 5170) needs 97,444,160 bytes.
            max_output_bytes: 96 * 1024 * 1024,
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())?;
    if !tail.is_empty() && (tail.len() > 7 || !bytes.len().is_multiple_of(8)) {
        return Err(format!(
            "unverified sample PNG trailer: {} bytes",
            tail.len()
        ));
    }
    Ok(image)
}

#[cfg(test)]
mod sample_image_tests {
    use super::*;
    #[test]
    fn sample_trailer_contract_does_not_weaken_png_integrity() {
        let png = vec![
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 16, 50, 9,
            251, 15, 0, 2, 148, 1, 156, 29, 91, 70, 95, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
            130,
        ];
        assert_eq!(
            decode_sample_png(&png).unwrap().rgba(),
            [0x12, 0x34, 0x56, 255]
        );
        let mut padded = png.clone();
        padded.resize(png.len().next_multiple_of(8), 0);
        assert!(decode_sample_png(&padded).is_ok());
        let mut oversized = padded.clone();
        oversized.extend([0; 8]);
        assert!(decode_sample_png(&oversized).is_err());
        padded.push(0);
        assert!(decode_sample_png(&padded).is_err());
        padded.pop();
        padded[png.len()..].fill(0x9b);
        assert_eq!(
            decode_sample_png(&padded).unwrap().rgba(),
            [0x12, 0x34, 0x56, 255]
        );
        let mut corrupt = png;
        corrupt[29] ^= 1;
        assert!(decode_sample_png(&corrupt).is_err());
    }
}
#[cfg(all(test, feature = "lua-menu"))]
mod after_story_tests {
    use super::*;

    fn run_original_after_to_title(selection: u8) {
        let mut scope = ProbeScope::through_composited_transitions();
        scope.retain_history_checkpoints = false;
        scope.delegate_audio_playback = true;
        let entry = StoryEntry::After {
            selection,
            permanent_flags: vec![1008, 1009, 1010, 1011, 1012, 3999],
        };
        let mut pages = 0;
        let mut title_events = 0;
        let mut animation_waits = 0;
        let mut parallel_polls = 0;
        let mut last_page = None;
        let completion_flag = match selection {
            1 => Some(1103),
            2 => Some(1107),
            3 => Some(1113),
            4 => Some(1117),
            5 => None,
            _ => unreachable!(),
        };
        let mut completion_flag_observed = false;
        let result = run_scene_probe_with_lazy_frames(
            &OpeningFiles::from_env(),
            scope,
            &entry,
            |text, wait, can_continue, _| {
                let script = String::from_utf16(&text.script).unwrap();
                assert!(can_continue, "unexpected bounded AFTER probe");
                pages += 1;
                eprintln!(
                    "AFTER_PAGE selection={selection} page={pages} script={script} from=0x{:x} resume=0x{:x} line={}",
                    wait.from, wait.next_pc, text.line_id
                );
                last_page = Some((script, wait.from, wait.next_pc));
                true
            },
            |_| {},
            |event| {
                match event {
                    SceneUpdate::PollParallelText {
                        can_auto_advance,
                        advance,
                        ..
                    } => {
                        parallel_polls += 1;
                        *advance = can_auto_advance;
                    }
                    SceneUpdate::AnimationWait { script, pc, .. } => {
                        animation_waits += 1;
                        eprintln!("AFTER_ANIMATION_WAIT selection={selection} script={script} pc=0x{pc:x}");
                    }
                    // Let the original animation/timer timeline finish. Text
                    // Advance above is the only synthesized player gesture.
                    SceneUpdate::PollAnimationWait { advance, .. } => *advance = false,
                    SceneUpdate::GalleryFlags { flags } => {
                        if completion_flag.is_some_and(|flag| flags.contains(&flag)) {
                            completion_flag_observed = true;
                        }
                    }
                    SceneUpdate::Choice {
                        script,
                        pc,
                        options,
                        ..
                    } => {
                        panic!(
                            "AFTER requires an explicit choice at {script}:0x{pc:x}: {options:?}"
                        );
                    }
                    SceneUpdate::TitleMenu { .. } => title_events += 1,
                    _ => {}
                }
                true
            },
        );
        eprintln!("AFTER_COMPLETE selection={selection} result={result} pages={pages} last_page={last_page:?} title_events={title_events} animation_waits={animation_waits} parallel_polls={parallel_polls} completion_flag={completion_flag:?} completion_flag_observed={completion_flag_observed}");
        assert!(result);
        assert!(pages > 14);
        assert_eq!(
            title_events, 1,
            "AFTER must naturally request TITLE, not reach a truncated body or EVRET"
        );
        if completion_flag.is_some() {
            assert!(completion_flag_observed);
        }
    }

    #[test]
    #[ignore = "requires licensed original archives; executes actual ANNA AFTER to TITLE"]
    fn original_anna_after_runs_to_natural_title() {
        run_original_after_to_title(1);
    }

    #[test]
    #[ignore = "requires licensed original archives; executes actual IYO AFTER to TITLE"]
    fn original_iyo_after_runs_to_natural_title() {
        run_original_after_to_title(2);
    }

    #[test]
    #[ignore = "requires licensed original archives; executes actual CLAIRE AFTER to TITLE"]
    fn original_claire_after_runs_to_natural_title() {
        run_original_after_to_title(3);
    }

    #[test]
    #[ignore = "requires licensed original archives; executes actual RIRI AFTER to TITLE"]
    fn original_riri_after_runs_to_natural_title() {
        run_original_after_to_title(4);
    }

    #[test]
    #[ignore = "requires licensed original archives; executes actual GRAND AFTER to TITLE"]
    fn original_grand_after_runs_to_natural_title() {
        run_original_after_to_title(5);
    }

    #[test]
    #[ignore = "requires licensed original archives; runs all five actual AFTER starts"]
    fn original_five_after_starts_execute_mainmenu_then_story_text() {
        for (selection, expected, first_pc, first_utf8_sha256) in [
            (
                1,
                "ANNA_1_12",
                0x2f3,
                "317403152e26db128b4f901c0dd1e53effd8354ebbfb201e1ce0eacd91f1c2e0",
            ),
            (
                2,
                "IYO_14",
                0x21b,
                "718556259faefbbbb9bb316989c5624aa7bf88936e6817be0baf87e1153e5f44",
            ),
            (
                3,
                "CLAIRE_13",
                0x3fb,
                "4c9e0cf81aa364af341e9b15227f3b78ac22824e8b631c2758fe0af67cba6507",
            ),
            (
                4,
                "RIRI_16",
                0x208,
                "c044ec1b757d5442b7fcd9724c3efaa7bd166b40f79e5a1596c5d73eaf8d0cac",
            ),
            (
                5,
                "GRAND_1_15",
                0x1ea,
                "a259f10466a0fc20926eadfe756401f69aa9add043dbb55602358ece2b32d3f2",
            ),
        ] {
            let mut scope = ProbeScope::through_composited_transitions();
            scope.retain_history_checkpoints = false;
            scope.delegate_audio_playback = true;
            scope.transferred_text_limit = Some(2);
            let flags = vec![1008, 1009, 1010, 1011, 1012, 3999];
            let entry = StoryEntry::After {
                selection,
                permanent_flags: flags.clone(),
            };
            let mut texts = 0;
            let mut flag_events = 0;
            let result = run_scene_probe_with_lazy_frames(
                &OpeningFiles::from_env(),
                scope,
                &entry,
                |text, wait, can_continue, _| {
                    assert_eq!(String::from_utf16(&text.script).unwrap(), expected);
                    if texts == 0 {
                        assert_eq!(wait.from, first_pc);
                        assert_eq!(text.line_id, 0);
                        use sha2::Digest;
                        let visible = String::from_utf16(&text.markup.text).unwrap();
                        assert_eq!(
                            format!("{:x}", sha2::Sha256::digest(visible.as_bytes())),
                            first_utf8_sha256
                        );
                    }
                    texts += 1;
                    can_continue
                },
                |_| {},
                |event| {
                    if let SceneUpdate::GalleryFlags { flags: observed } = event {
                        assert!(flags.iter().all(|flag| observed.contains(flag)));
                        flag_events += 1;
                    }
                    true
                },
            );
            assert!(result);
            assert_eq!(texts, 2);
            assert!(flag_events >= 1);
        }
    }
}

#[cfg(test)]
mod sample_text_encoding_tests {
    use super::*;
    #[test]
    fn archive_encoding_contract_is_strict_and_preserves_patch_and_original_text() {
        assert_eq!(
            String::from_utf16(&SampleTextEncoding::PatchGbk.decode(&[0xd6, 0xd0]).unwrap())
                .unwrap(),
            "中"
        );
        assert_eq!(
            String::from_utf16(
                &SampleTextEncoding::OriginalCp932
                    .decode(&[0x93, 0xfa, 0x96, 0x7b, 0x8c, 0xea])
                    .unwrap()
            )
            .unwrap(),
            "日本語"
        );
        assert!(SampleTextEncoding::PatchGbk.decode(&[0x81]).is_err());
        assert!(SampleTextEncoding::OriginalCp932.decode(&[0x81]).is_err());
    }
}

#[cfg(feature = "lua-menu")]
pub mod lua_window;

#[cfg(feature = "lua-menu")]
mod window_runtime;

#[cfg(all(test, feature = "lua-menu"))]
mod scene_story_tests {
    use super::*;
    use sha2::{Digest, Sha256};
    #[test]
    #[ignore = "requires licensed archives; executes Scene replay to original gallery return"]
    fn original_scene_runs_to_gallery() {
        let selections: Vec<u8> = std::env::var("ADVHD_SCENE_SELECTION")
            .map(|s| vec![s.parse().unwrap()])
            .unwrap_or_else(|_| (1..=18).collect());
        // Independent Rio1 operand oracle: hash each rendered UTF-8 page with its exact PCs.
        let expected = [
            (
                486,
                "ANNA_1_07",
                "f02150282d8645cc7c81e7a55f5f3dbfe060313ce3bd1c4b7490db95ae478d2e",
            ),
            (
                371,
                "ANNA_1_08",
                "8530a727ae385ff188fc62bf631d6213fe5dd909e3dd95606c8e1100afb7dd60",
            ),
            (
                364,
                "ANNA_1_09",
                "22c3ce55b4bb9de7302da91f6302cb7d0ee3af7d7a0ce3ba95eac9b9e516e53d",
            ),
            (
                429,
                "ANNA_1_12",
                "8ff2ef64dd756f507838ffea1d477649cf03c8ad80dd66798a0c766a178628d1",
            ),
            (
                507,
                "IYO_08",
                "33bf7c9236476521ee724a5c980ad3541e053d0a69b6d446313fe2c28c7242b1",
            ),
            (
                355,
                "IYO_09",
                "ae3f85c9d02ddb0cd3e99e2476731d1df3e59f636ae75c3845edd2907697ac7f",
            ),
            (
                410,
                "IYO_10",
                "ea2fe7c5923869860798dab59844c107d90acdaa9535865431b377ac6915507f",
            ),
            (
                402,
                "IYO_14",
                "f99803966ddf6153e3cdd67029fb4faebc1355b31ddd7ce1eed192b5c36dde97",
            ),
            (
                53,
                "CLAIRE_01",
                "496781b2baf45231c43eeac252d485aca23a52915c79cc6ab332d0a9c1072e88",
            ),
            (
                466,
                "CLAIRE_06",
                "b4494509b408ab68938fc7e519bbde2534530a1c274fa00d0ee7b0e4b9888c41",
            ),
            (
                272,
                "CLAIRE_08",
                "2b793499a06c31e30805dc33056ea64eb0e65a3d29fbe32a14c4a2c5453d8f15",
            ),
            (
                302,
                "CLAIRE_09",
                "88d2f0f3ec42ebf71e890803f06bde1ed6040af22022fac075ae35e6f5cc1e51",
            ),
            (
                198,
                "CLAIRE_10",
                "bac8a6d4846ea01798af5215017cbf2a422cbcda1e850066854fd4575ba26089",
            ),
            (
                370,
                "CLAIRE_13",
                "430bd8b4cf94e7e26b769684cbffc8046ad9cafc1895178663d0f6b2ca57c122",
            ),
            (
                389,
                "RIRI_10",
                "373c95b21d2ec3231ef0d053e1b02b680f31a5da4dbd0c2086b795d1f8441929",
            ),
            (
                336,
                "RIRI_11",
                "21bdbd0a8f752e208ae50277989b85a2bd38a74a5f63e34422bb2e1c61d07c6f",
            ),
            (
                458,
                "RIRI_13",
                "99f066bf7d0044eb0b29a09ebb2180c848b0d9e04f92c6fe8cf447b8506183d2",
            ),
            (
                359,
                "RIRI_16",
                "37dd79690e4e47b73461eb9e08c08840729f0b2920c88cdfad9066c4fe396c22",
            ),
        ];
        for selection in selections {
            let (expected_pages, expected_script, expected_digest) =
                expected[usize::from(selection - 1)];
            let mut transcript = Sha256::new();
            let mut scope = ProbeScope::through_composited_transitions();
            scope.retain_history_checkpoints = false;
            scope.delegate_audio_playback = true;
            let entry = StoryEntry::Scene {
                selection,
                permanent_flags: (1100..1118).chain([3999]).collect(),
            };
            let pages = std::cell::Cell::new(0);
            let mut returned = 0;
            let mut restricted = false;
            assert!(run_scene_probe_with_lazy_frames(
                &OpeningFiles::from_env(),
                scope,
                &entry,
                |text, wait, can_continue, _| {
                    assert!(can_continue);
                    pages.set(pages.get() + 1);
                    assert_eq!(String::from_utf16(&text.script).unwrap(), expected_script);
                    let digest =
                        Sha256::digest(String::from_utf16(&text.markup.text).unwrap().as_bytes());
                    transcript.update(format!("{}:{}:{digest:x}\n", wait.from, wait.next_pc));
                    eprintln!(
                        "SCENE_PAGE selection={selection} page={} script={} from={:x} resume={:x}",
                        pages.get(),
                        String::from_utf16(&text.script).unwrap(),
                        wait.from,
                        wait.next_pc
                    );
                    true
                },
                |_| {},
                |event| {
                    match event {
                        SceneUpdate::ShortcutRestrictions {
                            gestures_disabled,
                            data_disabled,
                        } => {
                            assert!(!gestures_disabled && data_disabled);
                            restricted = true;
                        }
                        SceneUpdate::GalleryFlags { flags } => {
                            assert!(flags.contains(&3999));
                            assert!((1100..1118).all(|flag| flags.contains(&flag)));
                        }
                        SceneUpdate::AutoSave { enabled, .. } => assert!(!enabled),
                        SceneUpdate::PollParallelText {
                            can_auto_advance,
                            advance,
                            ..
                        } => *advance = can_auto_advance,
                        SceneUpdate::PollAnimationWait { advance, .. } => *advance = false,
                        SceneUpdate::SceneGallery { .. } => returned += 1,
                        SceneUpdate::TitleMenu { .. } => {
                            panic!("Scene returned to title instead of gallery")
                        }
                        SceneUpdate::Choice { .. } => panic!("unverified choice in replay"),
                        _ => {}
                    }
                    true
                }
            ));
            assert!(restricted);
            assert_eq!(pages.get(), expected_pages);
            assert_eq!(format!("{:x}", transcript.finalize()), expected_digest);
            assert_eq!(returned, 1);
            eprintln!(
                "SCENE_COMPLETE selection={selection} pages={} returned={returned}",
                pages.get()
            );
        }
    }
}

#[cfg(test)]
mod blocking_transition_presentation_tests {
    use super::*;
    use advhd_vm::{
        NativeControlVm, NativeProgram, NativeScriptVm, TransitionCompletionHost, TransitionHost,
        TransitionSettings, VmSnapshot,
    };
    use std::cell::Cell;

    #[derive(Default)]
    struct Host {
        completions: usize,
    }
    impl TransitionCompletionHost for Host {
        fn clear_transition_capture(&mut self) {}
        fn has_mos(&mut self) -> bool {
            false
        }
        fn notify_mos(&mut self, _: bool) {}
        fn reset_special_layers(&mut self) {
            self.completions += 1;
        }
    }
    impl TransitionHost for Host {
        type Error = ();
        fn prepare_transition_resources(&mut self) -> Result<(), ()> {
            Ok(())
        }
        fn capture_present(&self) -> bool {
            true
        }
        fn effect_available(&self, _: u16) -> bool {
            true
        }
        fn select_transition(&mut self, _: u16, _: u8) -> Result<(), ()> {
            Ok(())
        }
        fn clear_captured_layer(&mut self) {}
    }

    #[derive(Debug, PartialEq)]
    struct Trace {
        ordinary: Vec<(u64, u32, bool)>,
        additional: Vec<(u64, u32)>,
        snapshots: Vec<Vec<u8>>,
        render_calls: usize,
        ticks: u64,
        completed: bool,
    }

    fn run(duration: u32, delay: u32, kind: u8, additional: bool, cancel_at: Option<u64>) -> Trace {
        let mut bytes = vec![0x65, 0, 0, 0];
        bytes.extend((duration as f32 / 1000.0).to_le_bytes());
        bytes.extend((delay as f32 / 1000.0).to_le_bytes());
        bytes.extend([1, 0]);
        let program = NativeProgram::decode(&bytes, 4)
            .unwrap()
            .with_origin("fixture".into());
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let mut host = Host::default();
        vm.step_transition(
            &mut host,
            TransitionSettings {
                speed: 0,
                first_tick_cap: 16,
            },
        )
        .unwrap();
        let render_calls = Cell::new(0);
        let mut result = Trace {
            ordinary: vec![],
            additional: vec![],
            snapshots: vec![],
            render_calls: 0,
            ticks: 0,
            completed: false,
        };
        // These are the real shake RNG and named-effect state used by Probe.
        // Presentation has no access to mutable state and must leave their bytes exact.
        let effects = ScenePhaseEffects {
            mixed: true,
            staged_capture: true,
            random: 0x8173a423,
            last_shake: None,
            capture_verified: true,
        };
        let noise = advhd_vm::noise::NamedEffects::default();
        let rng_before = state_codec::encode(&(&effects, &noise)).unwrap();
        for tick_index in 0..1000u64 {
            let tick = vm.advance_transition(16);
            let progress = vm.transition_progress().unwrap_or(1.0);
            let expected_bits = progress.to_bits();
            let scale = 1.0 + 9.0 * (1.0 - progress);
            let render = || {
                render_calls.set(render_calls.get() + 1);
                let mut frame = Frame::black(1, 1);
                frame.argb[0] = scale.to_bits() as i32;
                frame
            };
            let presentation = match kind {
                0 => TransitionPresentation::Masked { progress },
                1 => TransitionPresentation::Captured { progress },
                2 => TransitionPresentation::Zoom { render: &render },
                _ => unreachable!(),
            };
            let before = state_codec::encode(&VmSnapshot::capture(&vm).unwrap()).unwrap();
            let keep_running = present_blocking_transition_tick(
                99,
                tick_index,
                tick.completion_event,
                additional,
                presentation,
                &mut |event| {
                    match event {
                        SceneUpdate::MaskedProgress {
                            pc,
                            progress,
                            complete,
                            target,
                            finish_render,
                        }
                        | SceneUpdate::CapturedTransitionProgress {
                            pc,
                            progress,
                            complete,
                            target,
                            finish_render,
                        } => {
                            assert_eq!(pc, 99);
                            assert!(target.is_none() && finish_render.is_none());
                            assert_eq!(progress.to_bits(), expected_bits);
                            result
                                .ordinary
                                .push((tick_index, progress.to_bits(), complete));
                        }
                        SceneUpdate::Motion { pc, render } => {
                            assert_eq!(pc, 99);
                            assert_eq!(render().argb[0] as u32, scale.to_bits());
                            result.ordinary.push((
                                tick_index,
                                expected_bits,
                                tick.completion_event,
                            ));
                        }
                        SceneUpdate::TransitionPresentation { pc, presentation } => {
                            assert_eq!(pc, 99);
                            assert!(tick_index % 4 != 3 && !tick.completion_event);
                            match presentation {
                                TransitionPresentation::Masked { progress }
                                | TransitionPresentation::Captured { progress } => {
                                    assert_eq!(progress.to_bits(), expected_bits)
                                }
                                TransitionPresentation::Zoom { render } => {
                                    assert_eq!(render().argb[0] as u32, scale.to_bits())
                                }
                                TransitionPresentation::Frame { .. }
                                | TransitionPresentation::MaskedTarget { .. }
                                | TransitionPresentation::CapturedTarget { .. } => {
                                    panic!("unexpected async presentation in blocking test")
                                }
                            }
                            result.additional.push((tick_index, expected_bits));
                            if cancel_at == Some(tick_index) {
                                return false;
                            }
                        }
                        _ => panic!("unexpected non-presentation event"),
                    }
                    true
                },
            );
            let after = state_codec::encode(&VmSnapshot::capture(&vm).unwrap()).unwrap();
            assert_eq!(before, after, "presentation modified VM/clock state");
            assert_eq!(
                state_codec::encode(&(&effects, &noise)).unwrap(),
                rng_before
            );
            result.snapshots.push(after);
            result.ticks += 1;
            if !keep_running {
                break;
            }
            if tick.completion_event {
                result.completed = true;
                assert!(vm.consume_transition_completion(&mut host, true));
                assert!(!vm.consume_transition_completion(&mut host, true));
                assert!(!vm.advance_transition(16).completion_event);
                break;
            }
        }
        assert_eq!(host.completions, usize::from(result.completed));
        result.render_calls = render_calls.get();
        result
    }

    #[test]
    fn extra_samples_preserve_old_events_vm_clock_rng_and_unique_completion() {
        for kind in 0..3 {
            for duration in [1, 16, 32, 64, 65, 97, 700] {
                for delay in [0, 33] {
                    let old = run(duration, delay, kind, false, None);
                    let new = run(duration, delay, kind, true, None);
                    assert!(old.completed && new.completed);
                    assert_eq!(old.ordinary, new.ordinary);
                    assert_eq!(old.snapshots, new.snapshots);
                    assert_eq!(old.ticks, new.ticks);
                    assert_eq!(new.ordinary.iter().filter(|event| event.2).count(), 1);
                    assert_eq!(
                        new.ordinary.len() + new.additional.len(),
                        new.ticks as usize
                    );
                    if kind == 2 {
                        assert_eq!(old.render_calls, old.ordinary.len());
                        assert_eq!(new.render_calls, new.ticks as usize);
                    } else {
                        assert_eq!((old.render_calls, new.render_calls), (0, 0));
                    }
                }
            }
        }
    }

    #[test]
    fn additional_sample_cancellation_stops_before_any_completion_or_further_tick() {
        for kind in 0..3 {
            let stopped = run(700, 0, kind, true, Some(1));
            assert_eq!(stopped.ticks, 2);
            assert!(!stopped.completed);
            assert!(stopped.ordinary.is_empty());
            assert_eq!(stopped.additional.len(), 2);
        }
    }
}

#[cfg(test)]
mod read_only_scene_presentation_tests {
    use super::*;
    use advhd_vm::{
        NativeControlVm, NativeProgram, NativeScriptVm, SceneLayer, SceneState, StandardGraphic,
        TransitionCompletionHost, TransitionHost, TransitionSettings, VmSnapshot,
    };

    #[derive(Default)]
    struct Host;
    impl TransitionCompletionHost for Host {
        fn clear_transition_capture(&mut self) {}
        fn has_mos(&mut self) -> bool {
            false
        }
        fn notify_mos(&mut self, _: bool) {}
        fn reset_special_layers(&mut self) {}
    }
    impl TransitionHost for Host {
        type Error = ();
        fn prepare_transition_resources(&mut self) -> Result<(), ()> {
            Ok(())
        }
        fn capture_present(&self) -> bool {
            true
        }
        fn effect_available(&self, _: u16) -> bool {
            true
        }
        fn select_transition(&mut self, _: u16, _: u8) -> Result<(), ()> {
            Ok(())
        }
        fn clear_captured_layer(&mut self) {}
    }

    fn scene() -> SceneState<StandardGraphic<()>, ()> {
        let mut scene = SceneState::default();
        assert!(scene
            .insert_layer(
                "layer".encode_utf16().collect(),
                SceneLayer {
                    associated_name: vec![],
                    payload: StandardGraphic {
                        kind: advhd_vm::GraphicKind::Standard,
                        pna: None,
                        identity: advhd_vm::GraphicIdentity {
                            archive: vec![],
                            resource: vec![]
                        },
                        enabled: true,
                        option: 1,
                        association_mode: 0,
                        vectors: [[0.; 3], [0.; 3], [1.; 3]],
                        color: [1.; 4],
                        source_rect: None,
                        effects: vec![],
                        payload: (),
                        secondary_mask: None,
                        secondary_mask_offset: [0.; 2],
                        animations: Default::default(),
                    }
                }
            )
            .is_ok());
        scene
    }

    #[derive(Debug, PartialEq)]
    struct Trace {
        ordinary: Vec<(u64, u32, [u32; 2], bool)>,
        additional: Vec<(u64, u32, [u32; 2])>,
        state: Vec<Vec<u8>>,
        completed: bool,
    }

    fn run(kind: u8, additional: bool, cancel_at: Option<u64>) -> Trace {
        let mut bytes = vec![];
        if kind != 0 {
            bytes.extend([0x65, 0, 0, 0]);
            bytes.extend(0.097f32.to_le_bytes());
            bytes.extend(0.0f32.to_le_bytes());
            bytes.extend([0, 0]);
        }
        bytes.extend(b"\x47layer\0motion\0\x01\0\x02\0");
        for value in [10.0f32, 20.0, 0.0, 0.0, 0.097] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend([0, 0]);
        bytes.extend(0.0f32.to_le_bytes());
        bytes.extend(b"\x48layer\0motion\0\0\0\x02\0\0\x57layer\0\0\0");
        let program = NativeProgram::decode(&bytes, 8)
            .unwrap()
            .with_origin("fixture".into());
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let mut host = Host;
        if kind != 0 {
            vm.step_transition(
                &mut host,
                TransitionSettings {
                    speed: 0,
                    first_tick_cap: 16,
                },
            )
            .unwrap();
        }
        let mut scene = scene();
        for _ in 0..2 {
            vm.step_animation(
                &mut scene,
                |bytes| Ok::<_, ()>(bytes.iter().copied().map(u16::from).collect()),
                || Ok(()),
            )
            .unwrap();
        }
        let noise = advhd_vm::noise::NamedEffects::default();
        let mut phase = ScenePhaseEffects {
            mixed: true,
            staged_capture: true,
            random: 0x8173a423,
            last_shake: Some(advhd_vm::SceneShakeFrame::Transform {
                offset: [3., 4.],
                scale: [1.; 2],
            }),
            capture_verified: true,
        };
        let mut result = Trace {
            ordinary: vec![],
            additional: vec![],
            state: vec![],
            completed: false,
        };
        for tick in 0..100u64 {
            let count = vm.advance_animations(&mut scene, 16, 16, -1);
            let complete = if kind == 0 {
                count != 0
            } else {
                vm.advance_transition(16).completion_event
            };
            let progress = vm.transition_progress().unwrap_or(1.0);
            let vector = scene
                .layer(&"layer".encode_utf16().collect::<Vec<_>>())
                .unwrap()
                .payload
                .vectors[0];
            let expected = [vector[0].to_bits(), vector[1].to_bits()];
            let render = || {
                let mut frame = Frame::black(2, 1);
                frame.argb = expected.map(|bits| bits as i32).to_vec();
                frame
            };
            let ordinary = tick % 4 == 3 || complete;
            if ordinary {
                phase.draw(&vm);
                result
                    .ordinary
                    .push((tick, progress.to_bits(), expected, complete));
            }
            let snapshot = || {
                state_codec::encode(&(VmSnapshot::capture(&vm).unwrap(), &scene, &phase, &noise))
                    .unwrap()
            };
            let before = snapshot();
            let keep_running = if !ordinary && additional {
                let presentation = match kind {
                    0 => TransitionPresentation::Frame { render: &render },
                    1 => TransitionPresentation::MaskedTarget {
                        progress,
                        render: &render,
                    },
                    2 => TransitionPresentation::CapturedTarget {
                        progress,
                        render: &render,
                    },
                    _ => unreachable!(),
                };
                present_read_only_scene(99, &noise, vm.scene_shake(), presentation, &mut |event| {
                    let SceneUpdate::TransitionPresentation { pc, presentation } = event else {
                        panic!("not presentation-only")
                    };
                    assert_eq!(pc, 99);
                    let (actual_progress, render) = match presentation {
                        TransitionPresentation::Frame { render } => (progress, render),
                        TransitionPresentation::MaskedTarget { progress, render }
                        | TransitionPresentation::CapturedTarget { progress, render } => {
                            (progress, render)
                        }
                        _ => panic!("unexpected presentation kind"),
                    };
                    assert_eq!(actual_progress.to_bits(), progress.to_bits());
                    let actual: Vec<_> = render().argb.iter().map(|pixel| *pixel as u32).collect();
                    assert_eq!(actual, expected);
                    result
                        .additional
                        .push((tick, actual_progress.to_bits(), expected));
                    cancel_at != Some(tick)
                })
            } else {
                true
            };
            let after = snapshot();
            assert_eq!(
                after, before,
                "sample changed VM/scene/phase RNG/last_shake/noise"
            );
            result.state.push(after);
            if !keep_running {
                break;
            }
            if complete {
                result.completed = true;
                assert_eq!(
                    vm.consume_animation_events(|_, _, _| Ok::<_, ()>(()))
                        .unwrap(),
                    1
                );
                assert_eq!(
                    vm.consume_animation_events(|_, _, _| Ok::<_, ()>(()))
                        .unwrap(),
                    0
                );
                if kind != 0 {
                    assert!(vm.consume_transition_completion(&mut host, true));
                    assert!(!vm.consume_transition_completion(&mut host, true));
                    assert!(!vm.advance_transition(16).completion_event);
                }
                break;
            }
        }
        result
    }

    #[test]
    fn async_target_and_attribute_samples_preserve_ordinary_events_and_all_runtime_bytes() {
        for kind in 0..3 {
            let old = run(kind, false, None);
            let new = run(kind, true, None);
            assert!(old.completed && new.completed);
            assert_eq!(old.ordinary, new.ordinary);
            assert_eq!(old.state, new.state);
            assert_eq!(new.ordinary.iter().filter(|event| event.3).count(), 1);
            assert_eq!(new.ordinary.len() + new.additional.len(), new.state.len());
            assert_ne!(
                new.additional[0].2, new.additional[1].2,
                "target is not the live same-tick scene"
            );
            let canceled = run(kind, true, Some(1));
            assert!(!canceled.completed);
            assert_eq!(canceled.state.len(), 2);
            assert!(canceled.ordinary.is_empty());
        }
    }

    fn film_noise() -> advhd_vm::noise::NamedEffects {
        let mut bytes = b"\x56film\0\x05\x01\0".to_vec();
        for value in [0.0f32, 0., 0., 0., 0., 0., 1., 1., 1., 1., 0.] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.push(1);
        for value in [0.0f32, 1., 1., 1.] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend(b"\x01\0\0layer\0\0\0layer\0\0");
        bytes.extend(0.0f32.to_le_bytes());
        let program = NativeProgram::decode(&bytes, 2).unwrap();
        let mut vm = NativeScriptVm::new(NativeControlVm::new(&program, vec![], 0).unwrap(), 1);
        let mut noise = advhd_vm::noise::NamedEffects::default();
        vm.step_noise(&mut noise, |bytes| {
            bytes.iter().copied().map(u16::from).collect()
        })
        .unwrap();
        noise
    }

    #[test]
    fn active_shake_or_named_noise_reject_extra_samples_without_drawing_or_changing_rng() {
        let empty = advhd_vm::noise::NamedEffects::default();
        let noise = film_noise();
        let shake = advhd_vm::SceneShake::new(2, [2.; 2], 32, 16).unwrap();
        let mut inactive = shake.clone();
        assert!(!inactive.advance(16));
        assert!(inactive.advance(16));
        for kind in 0..3 {
            for (effects, shake, allowed) in [
                (&empty, None, true),
                (&empty, Some(&inactive), true),
                (&empty, Some(&shake), false),
                (&noise, None, false),
                (&noise, Some(&inactive), false),
            ] {
                let before = state_codec::encode(&(effects, shake)).unwrap();
                let render = || panic!("guard must not evaluate a render closure");
                let presentation = match kind {
                    0 => TransitionPresentation::Frame { render: &render },
                    1 => TransitionPresentation::MaskedTarget {
                        progress: 0.25,
                        render: &render,
                    },
                    2 => TransitionPresentation::CapturedTarget {
                        progress: 0.25,
                        render: &render,
                    },
                    _ => unreachable!(),
                };
                let mut calls = 0;
                let keep_running =
                    present_read_only_scene(99, effects, shake, presentation, &mut |_| {
                        calls += 1;
                        false
                    });
                assert_eq!(calls, usize::from(allowed));
                assert_eq!(keep_running, !allowed);
                assert_eq!(state_codec::encode(&(effects, shake)).unwrap(), before);
            }
        }
    }
}
