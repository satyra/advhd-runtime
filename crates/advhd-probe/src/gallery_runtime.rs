use crate::{
    cg_browser::{self, CgVariant, CgViewport},
    gallery::{self, GalleryAction},
    gallery_screen::{GalleryPresentation, GalleryScreen},
    AudioPlayback,
};
use std::{collections::BTreeSet, path::Path};
#[derive(Clone, Copy)]
pub struct GalleryPosition {
    pub cg_page: u8,
}
impl Default for GalleryPosition {
    fn default() -> Self {
        Self { cg_page: 1 }
    }
}

pub enum GalleryCommand {
    None,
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
        screen.page = position.cg_page;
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
            },
            command,
        ))
    }
    pub fn position(&self) -> GalleryPosition {
        GalleryPosition {
            cg_page: self.screen.page,
        }
    }
    pub fn wheel(&mut self, amount: f32) -> Result<GalleryCommand, String> {
        if let Some(browser) = &mut self.browser {
            browser.viewport.wheel(amount);
            self.refresh()?;
        }
        Ok(GalleryCommand::None)
    }

    fn refresh(&mut self) -> Result<(), String> {
        self.presentation = if self.entry {
            self.screen.title_presentation()?
        } else if let Some(browser) = &self.browser {
            self.screen
                .browser_presentation(&browser.image, &browser.viewport)?
        } else {
            self.screen.presentation()?
        };
        Ok(())
    }
    fn open_variant(&mut self, variants: Vec<CgVariant>, index: usize) -> Result<(), String> {
        let image = cg_browser::cg_image(&self.screen.root, &variants[index].resource)?;
        let viewport = CgViewport::new([image.width(), image.height()]);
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
            match gallery::gallery_title_action(&self.screen.root, action)? {
                GalleryAction::Tab(tab) => {
                    self.entry = false;
                    self.screen.tab = tab;
                    result = GalleryCommand::Enter {
                        music: gallery::gallery_bgm(
                            &self.screen.root,
                            self.screen.playing.unwrap_or(20),
                            500,
                        )?,
                        stop_fade_ms: 10,
                        transition_ms: 500,
                    };
                    self.screen.playing = Some(self.screen.playing.unwrap_or(20));
                }
                GalleryAction::Title => {
                    return Ok(GalleryCommand::Close {
                        restart_title_music: self.screen.playing != Some(20),
                    })
                }
                _ => return Err("Unsupported gallery entry result".into()),
            }
        } else if self.browser.is_some() {
            match cg_browser::cg_browser_action(action, false, action == -1)? {
                cg_browser::CgBrowserAction::None => {}
                cg_browser::CgBrowserAction::Exit => self.browser = None,
                cg_browser::CgBrowserAction::Next => {
                    let browser = self.browser.as_ref().unwrap();
                    let next = browser.index + 1;
                    if next == browser.variants.len() {
                        self.browser = None;
                    } else {
                        self.open_variant(browser.variants.clone(), next)?;
                    }
                }
                _ => return Err("CG movement control is not enabled for this image".into()),
            }
        } else {
            let action = if action == -1 { 13 } else { action };
            let previous_tab = self.screen.tab;
            match self.screen.action(action)? {
                GalleryAction::OpenCg(index) => {
                    let variants = cg_browser::cg_group(&self.screen.root, index)?
                        .into_iter()
                        .filter(|v| self.screen.flags.contains(&v.flag))
                        .collect::<Vec<_>>();
                    if !variants.is_empty() {
                        self.open_variant(variants, 0)?;
                    }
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
                    self.screen.playing = Some(20);
                    self.entry = true;
                    result = GalleryCommand::ReturnToEntry {
                        music,
                        transition_ms: self.screen.title.transition_ms,
                    };
                }
                GalleryAction::Title => {
                    return Ok(GalleryCommand::Close {
                        restart_title_music: self.screen.playing != Some(20),
                    })
                }
                GalleryAction::Quit => return Ok(GalleryCommand::Quit),
                GalleryAction::Tab(tab) if tab != previous_tab => {
                    result = GalleryCommand::TabFade(300);
                }
                GalleryAction::Tab(_) | GalleryAction::CgPage(_) | GalleryAction::None => {}
            }
        }
        self.refresh()?;
        Ok(result)
    }
    pub fn info(&self) -> String {
        let (description, mode) = if self.entry {
            (String::from("原版鉴赏入口"), "title")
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
                    self.screen.page,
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
