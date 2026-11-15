use crate::{
    after_gallery::{self, AfterGalleryAction, AfterGalleryInput, AfterGalleryMetadata},
    cg_browser::{self, CgVariant, CgViewport},
    gallery::{self, GalleryAction},
    gallery_screen::{GalleryPresentation, GalleryScreen},
    AudioPlayback,
};
use std::{collections::BTreeSet, path::Path};
#[derive(Clone, Copy)]
pub struct GalleryPosition {
    pub cg_page: u8,
    pub scene_page: u8,
    pub playing: Option<u8>,
}
impl Default for GalleryPosition {
    fn default() -> Self {
        Self {
            cg_page: 1,
            scene_page: 1,
            playing: Some(20),
        }
    }
}

pub enum GalleryCommand {
    None,
    /// Host stops systembgm with the original 500ms fade, then starts the
    /// original mainmenu AFTER branch with these permanent flags.
    StartAfter {
        selection: u8,
        permanent_flags: BTreeSet<u16>,
        stop_fade_ms: u32,
    },
    /// Original Scene callback stops systembgm over 200ms and ends the menu immediately.
    StartScene {
        selection: u8,
        permanent_flags: BTreeSet<u16>,
        stop_fade_ms: u32,
    },
    Transition(u32),
    TabFade(u32),
    ReturnToEntry {
        music: Option<AudioPlayback>,
        transition_ms: u32,
    },
    Close {
        restart_title_music: bool,
    },
    Quit,
    StopBgm {
        fade_ms: u32,
    },
    Play(AudioPlayback),
    Enter {
        music: AudioPlayback,
        stop_fade_ms: u32,
        transition_ms: u32,
    },
}
struct Browser {
    variants: Vec<CgVariant>,
    index: usize,
    image: advhd_image::DecodedImage,
    viewport: CgViewport,
}
pub struct GalleryRuntime {
    screen: GalleryScreen,
    pub presentation: GalleryPresentation,
    browser: Option<Browser>,
    entry: bool,
    after: Option<AfterGalleryMetadata>,
}

impl GalleryRuntime {
    pub fn open(
        root: &Path,
        flags: BTreeSet<u16>,
        position: GalleryPosition,
    ) -> Result<(Self, GalleryCommand), String> {
        let mut screen = GalleryScreen::new(root, flags)?;
        if !(1..=screen.metadata.cg_pages).contains(&position.cg_page) {
            return Err("Invalid remembered CG page".into());
        }
        if !(1..=screen.metadata.scene_pages).contains(&position.scene_page) {
            return Err("Invalid remembered Scene page".into());
        }
        screen.page = position.cg_page;
        screen.scene_page = position.scene_page;
        // The entry screen selects the next tab; closeGallery preserves
        // variable100 (the CG page) in the running game session.
        screen.playing = Some(20);
        let command = GalleryCommand::Transition(screen.title.transition_ms);
        let presentation = screen.title_presentation()?;
        Ok((
            Self {
                screen,
                presentation,
                browser: None,
                entry: true,
                after: None,
            },
            command,
        ))
    }
    /// MAINMENU reopens openGallery(2) after Scene, retaining variable101 and
    /// variable120 (GalleryBgmStop(false) deliberately leaves that variable alone).
    pub fn resume_scene(
        root: &Path,
        flags: BTreeSet<u16>,
        position: GalleryPosition,
    ) -> Result<(Self, GalleryCommand), String> {
        let (mut runtime, _) = Self::open(root, flags, position)?;
        let command = if let Some(playing) = position.playing {
            GalleryCommand::Enter {
                music: gallery::gallery_bgm(root, playing, 500)?,
                stop_fade_ms: 10,
                transition_ms: 500,
            }
        } else {
            GalleryCommand::Transition(500)
        };
        runtime.presentation =
            runtime
                .screen
                .tab_presentation(2, position.scene_page, position.playing)?;
        runtime
            .screen
            .apply_state(2, position.scene_page, position.playing);
        runtime.entry = false;
        Ok((runtime, command))
    }

    pub fn position(&self) -> GalleryPosition {
        GalleryPosition {
            cg_page: self.screen.page,
            scene_page: self.screen.scene_page,
            playing: self.screen.playing,
        }
    }
    pub fn wheel(&mut self, amount: f32) -> Result<GalleryCommand, String> {
        if let Some(browser) = &mut self.browser {
            let mut viewport = browser.viewport;
            viewport.wheel(amount);
            self.presentation = self
                .screen
                .browser_presentation(&browser.image, &viewport)?;
            browser.viewport = viewport;
        }
        Ok(GalleryCommand::None)
    }

    fn open_variant(&mut self, variants: Vec<CgVariant>, index: usize) -> Result<(), String> {
        let image = cg_browser::cg_image(&self.screen.root, &variants[index].resource)?;
        let viewport = CgViewport::new([image.width(), image.height()]);
        self.presentation = self.screen.browser_presentation(&image, &viewport)?;
        self.browser = Some(Browser {
            variants,
            index,
            image,
            viewport,
        });
        Ok(())
    }
    pub fn action(&mut self, action: i32) -> Result<GalleryCommand, String> {
        let mut result = GalleryCommand::None;
        if self.entry {
            if !self.presentation.enabled.contains(&action) {
                return Err(format!(
                    "Gallery title action {action} is locked or unavailable"
                ));
            }
            match gallery::gallery_title_action(&self.screen.root, action)? {
                GalleryAction::After => {
                    let flags =
                        std::array::from_fn(|i| self.screen.flags.contains(&(1008 + i as u16)));
                    let metadata =
                        after_gallery::after_gallery_metadata(&self.screen.root, flags, true)?;
                    self.presentation = self.screen.after_presentation(&metadata)?;
                    result = GalleryCommand::Transition(metadata.transition_ms);
                    self.after = Some(metadata);
                    self.entry = false;
                }
                GalleryAction::Tab(tab) => {
                    let playing = self.screen.playing.unwrap_or(20);
                    result = GalleryCommand::Enter {
                        music: gallery::gallery_bgm(&self.screen.root, playing, 500)?,
                        stop_fade_ms: 10,
                        transition_ms: 500,
                    };
                    self.presentation = self.screen.tab_presentation(
                        tab,
                        self.screen.page_for(tab),
                        Some(playing),
                    )?;
                    self.entry = false;
                    self.screen.tab = tab;
                    self.screen.playing = Some(playing);
                }
                GalleryAction::Title => {
                    return Ok(GalleryCommand::Close {
                        restart_title_music: self.screen.playing != Some(20),
                    });
                }
                _ => return Err("Unsupported gallery entry result".into()),
            }
        } else if self.after.is_some() {
            return self.after_action(action, AfterGalleryInput::LeftRelease, true);
        } else if self.browser.is_some() {
            match cg_browser::cg_browser_action(action, false, action == -1)? {
                cg_browser::CgBrowserAction::None => {}
                cg_browser::CgBrowserAction::Exit => {
                    self.presentation = self.screen.presentation()?;
                    self.browser = None;
                }
                cg_browser::CgBrowserAction::Next => {
                    let browser = self.browser.as_ref().unwrap();
                    let next = browser.index + 1;
                    if next == browser.variants.len() {
                        self.presentation = self.screen.presentation()?;
                        self.browser = None;
                    } else {
                        self.open_variant(browser.variants.clone(), next)?;
                    }
                }
                _ => return Err("CG movement control is not enabled for this image".into()),
            }
        } else {
            let action = if action == -1 { 13 } else { action };
            let action = self.screen.resolve_action(action)?;
            let (tab, page, playing) = self.screen.state_after(&action);
            match action {
                GalleryAction::OpenCg(index) => {
                    let variants = cg_browser::cg_group(&self.screen.root, index)?
                        .into_iter()
                        .filter(|v| self.screen.flags.contains(&v.flag))
                        .collect::<Vec<_>>();
                    if !variants.is_empty() {
                        self.open_variant(variants, 0)?;
                    }
                    return Ok(result);
                }
                GalleryAction::OpenScene(selection) => {
                    crate::scene_replay::scene_replay_launch_plan(&self.screen.root, selection)?;
                    crate::read_streamed_resource(
                        &self.screen.root.join("Graphic.arc"),
                        "BLACK.PNG",
                    )
                    .map_err(|error| format!("Scene Graphic.arc/BLACK.PNG: {error}"))?;
                    return Ok(GalleryCommand::StartScene {
                        selection,
                        permanent_flags: self.screen.flags.clone(),
                        stop_fade_ms: 200,
                    });
                }
                GalleryAction::PlayBgm(index) => {
                    result =
                        GalleryCommand::Play(gallery::gallery_bgm(&self.screen.root, index, 500)?)
                }
                GalleryAction::StopBgm => result = GalleryCommand::StopBgm { fade_ms: 200 },
                GalleryAction::Back => {
                    let music = if self.screen.playing != Some(20) {
                        Some(gallery::gallery_bgm(&self.screen.root, 20, 500)?)
                    } else {
                        None
                    };
                    self.presentation = self.screen.title_presentation()?;
                    self.screen.playing = Some(20);
                    self.entry = true;
                    return Ok(GalleryCommand::ReturnToEntry {
                        music,
                        transition_ms: self.screen.title.transition_ms,
                    });
                }
                GalleryAction::Title => {
                    return Ok(GalleryCommand::Close {
                        restart_title_music: self.screen.playing != Some(20),
                    });
                }
                GalleryAction::Quit => return Ok(GalleryCommand::Quit),
                GalleryAction::Tab(tab) if tab != self.screen.tab => {
                    result = GalleryCommand::TabFade(300);
                }
                GalleryAction::Tab(_)
                | GalleryAction::CgPage(_)
                | GalleryAction::ScenePage(_)
                | GalleryAction::None => {}
                GalleryAction::After => {
                    return Err("AFTER is only available from GalleryTitle".into());
                }
            }
            self.presentation = self.screen.tab_presentation(tab, page, playing)?;
            self.screen.apply_state(tab, page, playing);
        }
        Ok(result)
    }
    fn after_action(
        &mut self,
        action: i32,
        input: AfterGalleryInput,
        mouse_enabled: bool,
    ) -> Result<GalleryCommand, String> {
        if matches!(input, AfterGalleryInput::LeftRelease)
            && action != 0
            && !self.after.as_ref().unwrap().enabled.contains(&action)
        {
            return Err(format!("AFTER action {action} is locked or unavailable"));
        }
        let outcome = after_gallery::after_gallery_action(
            &self.screen.root,
            action,
            input,
            mouse_enabled,
            false,
        )?;
        let command = match outcome.action {
            AfterGalleryAction::None => GalleryCommand::None,
            AfterGalleryAction::ConfirmQuit => GalleryCommand::Quit,
            AfterGalleryAction::Start(selection) => {
                // Reject missing/unsupported original scripts before closing the
                // menu or stopping its music. No story state has changed yet.
                after_gallery::after_gallery_launch_plan(&self.screen.root, selection)?;
                crate::read_streamed_resource(&self.screen.root.join("Graphic.arc"), "WHITE.PNG")
                    .map_err(|error| format!("AFTER Graphic.arc/WHITE.PNG: {error}"))?;
                GalleryCommand::StartAfter {
                    selection,
                    permanent_flags: self.screen.flags.clone(),
                    stop_fade_ms: outcome
                        .stop_system_bgm_ms
                        .ok_or("Original AFTER callback did not stop system BGM")?,
                }
            }
            AfterGalleryAction::Back => {
                self.presentation = self.screen.title_presentation()?;
                self.after = None;
                self.entry = true;
                // mainmenu reopens GalleryTitle with argument 0. It preserves
                // systembgm, unlike closeGallery's BGM restoration path.
                GalleryCommand::ReturnToEntry {
                    music: None,
                    transition_ms: self.screen.title.transition_ms,
                }
            }
            AfterGalleryAction::Title => GalleryCommand::Close {
                restart_title_music: false,
            },
        };
        Ok(command)
    }

    /// An empty-background RU is a different original callback from LU Ret.
    /// Hosts play the original cancel SE for a successful AFTER RU return.
    pub fn right_release(&mut self, mouse_enabled: bool) -> Result<GalleryCommand, String> {
        if self.after.is_some() {
            self.after_action(0, AfterGalleryInput::RightRelease, mouse_enabled)
        } else {
            self.action(-1)
        }
    }

    pub fn info(&self) -> String {
        let (description, mode) = if self.entry {
            (String::from("原版鉴赏入口"), "title")
        } else if self.after.is_some() {
            (String::from("原版后日谈角色选择"), "after")
        } else if let Some(b) = &self.browser {
            (
                format!(
                    "原版CG鉴赏 · {} · 差分 {}/{}",
                    b.variants[b.index].resource,
                    b.index + 1,
                    b.variants.len()
                ),
                "browser",
            )
        } else {
            (
                format!(
                    "原版鉴赏 · tab={} · page={} · playing={}",
                    self.screen.tab,
                    self.screen.page_for(self.screen.tab),
                    self.screen.playing.unwrap_or(0)
                ),
                "menu",
            )
        };
        format!(
            "{description}\n{mode}\n{}\n{}",
            self.presentation
                .enabled
                .iter()
                .map(i32::to_string)
                .collect::<Vec<_>>()
                .join(","),
            self.presentation
                .content_actions
                .iter()
                .map(i32::to_string)
                .collect::<Vec<_>>()
                .join(",")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires original licensed gallery resources"]
    fn gallery_failed_actions_preserve_the_displayed_boundary() {
        let archive = std::env::var_os("ADVHD_ARCHIVE_PATH").unwrap();
        let root = Path::new(&archive).parent().unwrap();
        let temporary =
            std::env::temp_dir().join(format!("advhd-gallery-atomic-{}", std::process::id()));
        std::fs::create_dir(&temporary).unwrap();
        struct Fixture(std::path::PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                std::fs::remove_dir_all(&self.0).unwrap();
            }
        }
        let fixture = Fixture(temporary);
        for name in ["Script.arc", "SysGraphic.arc"] {
            std::fs::hard_link(root.join(name), fixture.0.join(name))
                .or_else(|_| std::fs::copy(root.join(name), fixture.0.join(name)).map(|_| ()))
                .unwrap();
        }
        let gallery_metadata = gallery::gallery_metadata(&fixture.0).unwrap();
        let track = gallery_metadata
            .bgm_tracks
            .iter()
            .find(|track| track.index != 20)
            .unwrap();
        let mut runtime = GalleryRuntime::open(
            &fixture.0,
            BTreeSet::from([track.flag, 1100]),
            GalleryPosition::default(),
        )
        .unwrap()
        .0;
        let title_info = runtime.info();
        let title_pixels = runtime.presentation.frame.argb.clone();
        let bgm = fixture.0.join("Bgm.arc");
        assert!(runtime.action(3).is_err());
        assert_eq!(runtime.info(), title_info);
        assert_eq!(runtime.presentation.frame.argb, title_pixels);

        std::fs::hard_link(root.join("Bgm.arc"), &bgm)
            .or_else(|_| std::fs::copy(root.join("Bgm.arc"), &bgm).map(|_| ()))
            .unwrap();
        assert!(matches!(
            runtime.action(3).unwrap(),
            GalleryCommand::Enter { .. }
        ));
        let menu_info = runtime.info();
        let menu_pixels = runtime.presentation.frame.argb.clone();
        let track_action = 300 + i32::from(track.index);
        std::fs::remove_file(&bgm).unwrap();
        assert!(runtime.action(track_action).is_err());
        assert_eq!(runtime.info(), menu_info);
        assert_eq!(runtime.presentation.frame.argb, menu_pixels);
        assert!(matches!(
            runtime.action(13).unwrap(),
            GalleryCommand::ReturnToEntry { music: None, .. }
        ));
        assert_eq!(runtime.info(), title_info);
        std::fs::hard_link(root.join("Bgm.arc"), &bgm)
            .or_else(|_| std::fs::copy(root.join("Bgm.arc"), &bgm).map(|_| ()))
            .unwrap();
        runtime.action(2).unwrap();
        let scene_info = runtime.info();
        let scene_frame = runtime.presentation.frame.argb.clone();
        assert!(
            runtime.action(201).is_err(),
            "missing Scene scripts must reject before menu closes"
        );
        for name in ["Rio.arc", "Rio1.arc"] {
            std::fs::hard_link(root.join(name), fixture.0.join(name))
                .or_else(|_| std::fs::copy(root.join(name), fixture.0.join(name)).map(|_| ()))
                .unwrap();
        }
        assert!(matches!(runtime.action(201), Err(error) if error.contains("BLACK.PNG")));
        assert_eq!(runtime.info(), scene_info);
        assert_eq!(runtime.presentation.frame.argb, scene_frame);
    }

    #[test]
    #[ignore = "requires original licensed gallery/AFTER resources"]
    fn original_after_right_release_and_alpha_threshold() {
        let archive = std::env::var_os("ADVHD_ARCHIVE_PATH").unwrap();
        let root = Path::new(&archive).parent().unwrap();
        let (mut runtime, _) =
            GalleryRuntime::open(root, (1008..=1012).collect(), GalleryPosition::default())
                .unwrap();
        runtime.action(4).unwrap();
        let (bytes, _) =
            crate::read_streamed_resource(&root.join("SysGraphic.arc"), "Sys_AfterSelect.pna")
                .unwrap();
        let pna = advhd_image::Pna::parse(&bytes).unwrap();
        for (action, mask, width, height) in &runtime.presentation.after_hit_masks {
            let def = runtime
                .after
                .as_ref()
                .unwrap()
                .buttons
                .iter()
                .find(|button| button.action == *action)
                .unwrap();
            let record = &pna.records()[def.hit as usize];
            assert_eq!(
                f64::from_le_bytes(record.raw_record()[28..36].try_into().unwrap()),
                1.0
            );
            let image =
                advhd_image::decode_png_rgba8(record.payload(), Default::default()).unwrap();
            assert_eq!((image.width(), image.height()), (*width, *height));
            // Read raw PNG alpha independently of MenuPart/bitmap mask generation.
            // Each original character hit contains all boundary alpha samples.
            for alpha in [0, 1, 2, 3, 255] {
                let index = image
                    .rgba()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .position(|pixel| pixel[3] == alpha)
                    .unwrap();
                assert_eq!(
                    mask[index],
                    u8::from(f32::from(alpha) / 255.0 >= 0.01),
                    "action={action}, alpha={alpha}, pixel={index}"
                );
            }
        }
        // The original RU handler accepts action0 only. RU on Ret(-1) must
        // remain open; LU Ret explicitly ends the effect, whereas RU0 does not.
        let ret_right = after_gallery::after_gallery_action(
            root,
            -1,
            AfterGalleryInput::RightRelease,
            true,
            false,
        )
        .unwrap();
        assert_eq!(ret_right.action, AfterGalleryAction::None);
        assert!(ret_right.menu_enabled);
        assert_eq!(ret_right.variable99, None);
        assert_eq!(ret_right.close_transition_ms, None);
        assert!(!ret_right.play_cancel_sound);
        let ret_left = after_gallery::after_gallery_action(
            root,
            -1,
            AfterGalleryInput::LeftRelease,
            true,
            false,
        )
        .unwrap();
        assert_eq!(ret_left.action, AfterGalleryAction::Back);
        assert_eq!(ret_left.close_transition_ms, Some(0));
        assert!(!ret_left.play_cancel_sound);
        let background_right = after_gallery::after_gallery_action(
            root,
            0,
            AfterGalleryInput::RightRelease,
            true,
            false,
        )
        .unwrap();
        assert_eq!(background_right.action, AfterGalleryAction::Back);
        assert_eq!(background_right.close_transition_ms, None);
        assert!(background_right.play_cancel_sound);
        assert!(matches!(
            runtime.right_release(true).unwrap(),
            GalleryCommand::ReturnToEntry {
                music: None,
                transition_ms: 300
            }
        ));
        assert_eq!(runtime.info().lines().nth(1), Some("title"));
    }

    #[test]
    #[ignore = "requires original licensed gallery/AFTER resources"]
    fn original_after_presentation_and_dispatch() {
        let archive = std::env::var_os("ADVHD_ARCHIVE_PATH").unwrap();
        let root = Path::new(&archive).parent().unwrap();
        let (mut locked, _) =
            GalleryRuntime::open(root, BTreeSet::new(), GalleryPosition::default()).unwrap();
        assert!(!locked.presentation.enabled.contains(&4));
        assert!(locked.action(4).is_err());
        for selection in 1..=5 {
            let permanent_flags = BTreeSet::from([1007 + u16::from(selection), 1500]);
            let (mut runtime, _) =
                GalleryRuntime::open(root, permanent_flags.clone(), GalleryPosition::default())
                    .unwrap();
            assert!(runtime.presentation.enabled.contains(&4));
            assert!(matches!(
                runtime.action(4).unwrap(),
                GalleryCommand::Transition(300)
            ));
            assert_eq!(runtime.info().lines().nth(1), Some("after"));
            assert_eq!(runtime.presentation.buttons.len(), 8);
            assert_eq!(
                runtime.presentation.enabled,
                vec![i32::from(selection), -1, -2, 999]
            );
            assert_eq!(runtime.presentation.after_hit_masks.len(), 5);
            for (action, mask, width, height) in &runtime.presentation.after_hit_masks {
                assert!((1..=5).contains(action));
                assert_eq!((*width, *height), (220, 467));
                assert_eq!(mask.len(), 220 * 467);
                assert_eq!(mask.iter().filter(|pixel| **pixel == 0).count(), 290);
                assert!(mask.iter().all(|pixel| *pixel <= 1));
                let button = runtime
                    .presentation
                    .buttons
                    .iter()
                    .find(|button| button.action == *action)
                    .unwrap();
                assert_eq!(button.bounds, [71 + (action - 1) * 230, 111, 220, 467]);
            }
            assert!(runtime.action(i32::from(selection % 5 + 1)).is_err());
            assert!(matches!(runtime.action(999).unwrap(), GalleryCommand::Quit));
            assert_eq!(runtime.info().lines().nth(1), Some("after"));
            assert!(matches!(
                runtime.right_release(false).unwrap(),
                GalleryCommand::None
            ));
            assert_eq!(runtime.info().lines().nth(1), Some("after"));
            assert!(matches!(
                runtime.action(-1).unwrap(),
                GalleryCommand::ReturnToEntry {
                    music: None,
                    transition_ms: 300
                }
            ));
            assert_eq!(runtime.info().lines().nth(1), Some("title"));
            runtime.action(4).unwrap();
            assert!(matches!(
                runtime.right_release(true).unwrap(),
                GalleryCommand::ReturnToEntry {
                    music: None,
                    transition_ms: 300
                }
            ));
            runtime.action(4).unwrap();
            assert!(matches!(
                runtime.action(-2).unwrap(),
                GalleryCommand::Close {
                    restart_title_music: false
                }
            ));
            match runtime.action(i32::from(selection)).unwrap() {
                GalleryCommand::StartAfter {
                    selection: actual,
                    permanent_flags: actual_flags,
                    stop_fade_ms,
                } => {
                    assert_eq!(actual, selection);
                    assert_eq!(actual_flags, permanent_flags);
                    assert_eq!(stop_fade_ms, 500);
                }
                _ => panic!("Expected original AFTER selection"),
            }
        }
    }
}

#[cfg(test)]
mod scene_tests {
    use super::*;
    #[test]
    #[ignore = "requires original licensed gallery resources"]
    fn original_scene_dispatch_page_memory_and_resume() {
        let archive = std::env::var_os("ADVHD_ARCHIVE_PATH").unwrap();
        let root = Path::new(&archive).parent().unwrap();
        let flags = BTreeSet::from([1117, 1030]);
        let (mut runtime, _) =
            GalleryRuntime::open(root, flags.clone(), GalleryPosition::default()).unwrap();
        assert!(runtime.presentation.enabled.contains(&2));
        assert!(matches!(
            runtime.action(2).unwrap(),
            GalleryCommand::Enter {
                transition_ms: 500,
                ..
            }
        ));
        assert!(runtime.action(201).is_err());
        runtime.action(102).unwrap();
        assert!(runtime.presentation.enabled.contains(&206));
        assert!(!runtime.presentation.enabled.contains(&207));
        runtime.action(1).unwrap();
        runtime.action(108).unwrap();
        runtime.action(3).unwrap();
        runtime.action(301).unwrap();
        runtime.action(2).unwrap();
        assert_eq!(runtime.position().cg_page, 8);
        assert_eq!(runtime.position().scene_page, 2);
        assert_eq!(runtime.position().playing, Some(1));
        match runtime.action(206).unwrap() {
            GalleryCommand::StartScene {
                selection,
                permanent_flags,
                stop_fade_ms,
            } => {
                assert_eq!(selection, 18);
                assert_eq!(permanent_flags, flags);
                assert_eq!(stop_fade_ms, 200);
            }
            _ => panic!("Expected original Scene dispatch"),
        }
        let position = runtime.position();
        let (mut resumed, command) =
            GalleryRuntime::resume_scene(root, flags.clone(), position).unwrap();
        assert!(matches!(
            command,
            GalleryCommand::Enter {
                transition_ms: 500,
                ..
            }
        ));
        assert!(resumed.presentation.enabled.contains(&206));
        assert_eq!(resumed.position().playing, Some(1));
        assert!(matches!(
            resumed.action(13).unwrap(),
            GalleryCommand::ReturnToEntry { .. }
        ));
        assert_eq!(resumed.info().lines().nth(1), Some("title"));
        let (_, command) = GalleryRuntime::resume_scene(
            root,
            flags,
            GalleryPosition {
                playing: None,
                ..position
            },
        )
        .unwrap();
        assert!(matches!(command, GalleryCommand::Transition(500)));
    }
}
