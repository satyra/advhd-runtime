//! Presentation of the verified gallery menu. Game actions and unlock flags stay
//! in the shared runtime; the host receives pixels and interpreted controls.
use crate::{
    after_gallery::AfterGalleryMetadata,
    gallery::{self, GalleryAction, GalleryButton, GalleryMetadata},
    menu::{MenuButton, MenuSprite},
    menu_layers::MenuLayer,
    Frame,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

pub struct GalleryScreen {
    pub root: PathBuf,
    pub metadata: GalleryMetadata,
    pub title: gallery::GalleryTitleMetadata,
    pub tab: u8,
    pub page: u8,
    pub scene_page: u8,
    pub playing: Option<u8>,
    pub flags: BTreeSet<u16>,
    layers: BTreeMap<String, MenuLayer>,
}

pub struct GalleryPresentation {
    pub frame: Frame,
    pub buttons: Vec<MenuButton>,
    pub enabled: Vec<i32>,
    /// Native layer groups for host-side opacity animation, without per-tick
    /// CPU composition or bitmap transfer. Empty outside the tab menu.
    pub layers: Vec<Vec<MenuSprite>>,
    pub content_actions: Vec<i32>,
    /// Original kind0 alpha hit tests, row-major 0/1, relative to button bounds.
    /// A value of 1 means alpha >= 0.01; kind1 retains rectangular hit testing.
    pub after_hit_masks: Vec<(i32, Vec<u8>, u32, u32)>,
}

impl GalleryScreen {
    pub fn new(root: &Path, flags: BTreeSet<u16>) -> Result<Self, String> {
        Ok(Self {
            root: root.into(),
            metadata: gallery::gallery_metadata(root)?,
            title: gallery::gallery_title_metadata(root, &flags)?,
            tab: 1,
            page: 1,
            scene_page: 1,
            playing: None,
            flags,
            layers: BTreeMap::new(),
        })
    }

    fn layer(&mut self, key: &str) -> Result<&mut MenuLayer, String> {
        if !self.layers.contains_key(key) {
            let resource = match key {
                "GalleryBase" => "SYS_GalleryBase.pna",
                "GTitle01" => "Sys_Title.pna",
                "CharSel01" => "Sys_AfterSelect.pna",
                "GalleryCg" => "SYS_GalleryCg.pna",
                "GalleryBgm" => "SYS_GalleryBGM.pna",
                "GalleryScene" => "SYS_GalleryReplay.pna",
                "SYS_SceneThumbnail" => "SYS_GalleryReplay_th.pna",
                "CgBrowser01" => "SYS_GalleryBrowser.pna",
                "SYS_CgThumbnail" => "SYS_GalleryCg_th.pna",
                _ => return Err(format!("Unverified gallery layer {key}")),
            };
            self.layers.insert(
                key.into(),
                MenuLayer::load(&self.root, "SysGraphic.arc", resource)?,
            );
        }
        Ok(self.layers.get_mut(key).unwrap())
    }

    fn sprite(&mut self, key: &str, index: i32) -> Result<MenuSprite, String> {
        if index == -1 {
            return Ok(MenuSprite {
                x: 0,
                y: 0,
                frame: Frame {
                    width: 1,
                    height: 1,
                    argb: vec![0],
                },
            });
        }
        let layer = self.layer(key)?;
        layer.initialize(index as usize, false)?;
        let part = layer.part(index as usize)?;
        Ok(MenuSprite {
            x: part.rect[0],
            y: part.rect[1],
            frame: part.bitmap(),
        })
    }

    fn draw_part(&mut self, frame: &mut Frame, key: &str, index: i32) -> Result<(), String> {
        let layer = self.layer(key)?;
        layer.initialize(index as usize, false)?;
        let original = layer.part(index as usize)?;
        let rect = original.rect;
        let mut part = layer.reference(index as usize, true)?;
        part.rect = rect;
        part.draw(frame);
        Ok(())
    }

    fn button(&mut self, def: &GalleryButton, selected: bool) -> Result<MenuButton, String> {
        let layer = self.layer(&def.layer)?;
        layer.initialize(def.hit as usize, false)?;
        let bounds = layer.part(def.hit as usize)?.rect;
        Ok(MenuButton {
            action: def.action,
            bounds,
            normal: self.sprite(
                &def.layer,
                if selected && def.selected >= 0 {
                    def.selected
                } else {
                    def.normal
                },
            )?,
            focused: self.sprite(
                &def.layer,
                if selected && def.selected >= 0 {
                    def.selected
                } else {
                    def.focused
                },
            )?,
            disabled: if def.disabled >= 0 {
                Some(self.sprite(&def.layer, def.disabled)?)
            } else {
                None
            },
        })
    }

    pub fn title_presentation(&mut self) -> Result<GalleryPresentation, String> {
        let mut frame = Frame::black(1280, 720);
        let mut children = self.title.visible_children.clone();
        children.sort_unstable_by(|a, b| b.cmp(a));
        for index in children {
            self.draw_part(&mut frame, "GTitle01", index)?;
        }
        let mut buttons = Vec::new();
        for def in self.title.buttons.clone() {
            buttons.push(self.button(&def, false)?);
        }
        // Preserve the original entry gates, including the independent AFTER flags.
        let enabled = self
            .title
            .enabled
            .iter()
            .copied()
            .filter(|id| matches!(id, -1 | 1..=4))
            .collect();
        Ok(GalleryPresentation {
            frame,
            buttons,
            enabled,
            layers: vec![],
            content_actions: vec![],
            after_hit_masks: vec![],
        })
    }

    pub fn after_presentation(
        &mut self,
        metadata: &AfterGalleryMetadata,
    ) -> Result<GalleryPresentation, String> {
        let mut frame = Frame::black(1280, 720);
        let mut children = metadata.visible_children.clone();
        children.sort_unstable_by(|a, b| b.cmp(a));
        for index in children {
            self.draw_part(&mut frame, "CharSel01", index)?;
        }
        let mut buttons = Vec::new();
        let mut after_hit_masks = Vec::new();
        for def in &metadata.buttons {
            let button = self.button(def, false)?;
            if def.kind == 0 {
                let hit = self.layer(&def.layer)?.part(def.hit as usize)?.bitmap();
                let mask = hit
                    .argb
                    .iter()
                    .map(|pixel| u8::from((*pixel as u32 >> 24) >= 3))
                    .collect();
                after_hit_masks.push((def.action, mask, hit.width, hit.height));
            }
            buttons.push(button);
        }
        Ok(GalleryPresentation {
            frame,
            buttons,
            enabled: metadata.enabled.clone(),
            layers: vec![],
            content_actions: vec![],
            after_hit_masks,
        })
    }

    pub fn presentation(&mut self) -> Result<GalleryPresentation, String> {
        self.tab_presentation(self.tab, self.page_for(self.tab), self.playing)
    }

    pub(crate) fn tab_presentation(
        &mut self,
        tab: u8,
        page: u8,
        playing: Option<u8>,
    ) -> Result<GalleryPresentation, String> {
        let mut frame = Frame::black(1280, 720);
        let base = vec![
            self.sprite("GalleryBase", 45)?,
            self.sprite("GalleryBase", 44)?,
        ];
        let logo = vec![self.sprite("GalleryBase", i32::from(tab))?];
        let mut content = Vec::new();
        let mut content_actions = Vec::new();
        for index in [45, 44, i32::from(tab)] {
            self.draw_part(&mut frame, "GalleryBase", index)?;
        }
        let mut buttons = Vec::new();
        let mut enabled = Vec::new();
        for def in self.metadata.base_buttons.clone() {
            buttons.push(self.button(&def, def.action == i32::from(tab))?);
            enabled.push(def.action);
        }
        if tab == 1 {
            for def in self.metadata.cg_page_buttons.clone() {
                content_actions.push(def.action);
                buttons.push(self.button(&def, def.action == 100 + i32::from(page))?);
                enabled.push(def.action);
            }
            for def in self.metadata.cg_slot_buttons.clone() {
                content_actions.push(def.action);
                let slot = (def.action - 200) as u8;
                let group = self
                    .metadata
                    .cg_groups
                    .iter()
                    .find(|g| g.page == page && g.slot == slot)
                    .cloned();
                let unlocked = group.as_ref().is_some_and(|g| self.flags.contains(&g.flag));
                if group.is_some() {
                    self.draw_part(&mut frame, "GalleryCg", 72 - i32::from(slot))?;
                    content.push(self.sprite("GalleryCg", 72 - i32::from(slot))?);
                }
                if unlocked {
                    let group = group.unwrap();
                    let layer = self.layer(&def.layer)?;
                    layer.initialize(def.hit as usize, false)?;
                    let bounds = layer.part(def.hit as usize)?.rect;
                    buttons.push(MenuButton {
                        action: def.action,
                        bounds,
                        normal: self.sprite("SYS_CgThumbnail", group.thumbnail_off)?,
                        focused: self.sprite("SYS_CgThumbnail", group.thumbnail_on)?,
                        disabled: None,
                    });
                    enabled.push(def.action);
                } else {
                    buttons.push(self.button(&def, false)?);
                }
            }
        } else if tab == 2 {
            for def in self.metadata.scene_page_buttons.clone() {
                content_actions.push(def.action);
                buttons.push(self.button(&def, def.action == 100 + i32::from(page))?);
                enabled.push(def.action);
            }
            for def in self.metadata.scene_slot_buttons.clone() {
                content_actions.push(def.action);
                let slot = (def.action - 200) as u8;
                let item = self
                    .metadata
                    .scene_items
                    .iter()
                    .find(|item| item.page == page && item.slot == slot)
                    .cloned();
                if let Some(item) = item {
                    self.draw_part(&mut frame, "GalleryScene", item.decoration)?;
                    content.push(self.sprite("GalleryScene", item.decoration)?);
                    if self.flags.contains(&item.flag) {
                        let layer = self.layer(&def.layer)?;
                        layer.initialize(def.hit as usize, false)?;
                        let bounds = layer.part(def.hit as usize)?.rect;
                        buttons.push(MenuButton {
                            action: def.action,
                            bounds,
                            normal: self.sprite("SYS_SceneThumbnail", item.thumbnail_off)?,
                            focused: self.sprite("SYS_SceneThumbnail", item.thumbnail_on)?,
                            disabled: None,
                        });
                        enabled.push(def.action);
                    } else {
                        buttons.push(self.button(&def, false)?);
                    }
                }
            }
        } else if tab == 3 {
            for def in self.metadata.bgm_buttons.clone() {
                content_actions.push(def.action);
                let index = (def.action - 300) as u8;
                let unlocked = if def.action == 10 {
                    playing.is_some()
                } else {
                    self.metadata
                        .bgm_tracks
                        .iter()
                        .any(|track| track.index == index && self.flags.contains(&track.flag))
                };
                buttons.push(self.button(&def, playing == Some(index) && def.action != 10)?);
                if unlocked {
                    enabled.push(def.action);
                }
            }
        } else {
            return Err(format!("Unverified gallery tab {tab}"));
        }
        Ok(GalleryPresentation {
            frame,
            buttons,
            enabled,
            layers: vec![base, content, logo],
            content_actions,
            after_hit_masks: vec![],
        })
    }

    pub fn browser_presentation(
        &mut self,
        image: &advhd_image::DecodedImage,
        viewport: &crate::cg_browser::CgViewport,
    ) -> Result<GalleryPresentation, String> {
        let mut frame = Frame::black(1280, 720);
        viewport.draw(image, &mut frame);
        // Every CG_PAGE image in this verified sample is 1280x720. The original
        // ActiveBrowserButton hides all five movement controls for these images.
        if viewport.movable() {
            return Err("Unverified movable CG menu artwork".into());
        }
        let def = self
            .metadata
            .browser_buttons
            .iter()
            .find(|b| b.action == 99)
            .ok_or("Original CG Next control missing")?
            .clone();
        Ok(GalleryPresentation {
            frame,
            buttons: vec![self.button(&def, false)?],
            enabled: vec![99],
            layers: vec![],
            content_actions: vec![],
            after_hit_masks: vec![],
        })
    }

    pub fn action(&mut self, action: i32) -> Result<GalleryAction, String> {
        let result = self.resolve_action(action)?;
        let (tab, page, playing) = self.state_after(&result);
        self.apply_state(tab, page, playing);
        Ok(result)
    }

    pub(crate) fn page_for(&self, tab: u8) -> u8 {
        if tab == 2 {
            self.scene_page
        } else {
            self.page
        }
    }

    pub(crate) fn apply_state(&mut self, tab: u8, page: u8, playing: Option<u8>) {
        self.tab = tab;
        if tab == 2 {
            self.scene_page = page
        } else {
            self.page = page
        }
        self.playing = playing;
    }

    pub(crate) fn state_after(&self, action: &GalleryAction) -> (u8, u8, Option<u8>) {
        let current_page = self.page_for(self.tab);
        match *action {
            GalleryAction::Tab(tab) => (tab, self.page_for(tab), self.playing),
            GalleryAction::CgPage(page) | GalleryAction::ScenePage(page) => {
                (self.tab, page, self.playing)
            }
            GalleryAction::PlayBgm(index) => (self.tab, current_page, Some(index)),
            GalleryAction::StopBgm => (self.tab, current_page, None),
            _ => (self.tab, current_page, self.playing),
        }
    }

    pub(crate) fn resolve_action(&self, action: i32) -> Result<GalleryAction, String> {
        let available = self
            .metadata
            .base_buttons
            .iter()
            .any(|b| b.action == action)
            || (self.tab == 1
                && self
                    .metadata
                    .cg_page_buttons
                    .iter()
                    .any(|b| b.action == action))
            || (self.tab == 1
                && self.metadata.cg_groups.iter().any(|g| {
                    g.page == self.page
                        && action == 200 + i32::from(g.slot)
                        && self.flags.contains(&g.flag)
                }))
            || (self.tab == 2
                && self
                    .metadata
                    .scene_page_buttons
                    .iter()
                    .any(|b| b.action == action))
            || (self.tab == 2
                && self.metadata.scene_items.iter().any(|item| {
                    item.page == self.scene_page
                        && action == 200 + i32::from(item.slot)
                        && self.flags.contains(&item.flag)
                }))
            || (self.tab == 3
                && ((action == 10 && self.playing.is_some())
                    || self.metadata.bgm_tracks.iter().any(|t| {
                        action == 300 + i32::from(t.index) && self.flags.contains(&t.flag)
                    })));
        if !available {
            return Err(format!("Gallery action {action} is locked or unavailable"));
        }
        gallery::gallery_action(&self.root, self.tab, self.page_for(self.tab), action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires original licensed game resources"]
    fn real_gallery_locked_and_unlocked_pages() {
        let archive = std::env::var_os("ADVHD_ARCHIVE_PATH").unwrap();
        let root = Path::new(&archive).parent().unwrap();
        let mut screen = GalleryScreen::new(root, BTreeSet::new()).unwrap();
        let locked = screen.presentation().unwrap();
        assert_eq!((locked.frame.width, locked.frame.height), (1280, 720));
        assert!(locked.enabled.contains(&2));
        assert!(!locked.enabled.contains(&201));
        assert!(screen.action(201).is_err());
        screen.flags.extend([1500, 1632, 1030]);
        let unlocked = screen.presentation().unwrap();
        assert!(unlocked.enabled.contains(&201));
        assert!(!unlocked.enabled.contains(&202));
        assert_eq!(screen.action(201).unwrap(), GalleryAction::OpenCg(1));
        let variants = crate::cg_browser::cg_group(root, 1).unwrap();
        let variant = variants.iter().find(|v| v.flag == 1632).unwrap();
        let image = crate::cg_browser::cg_image(root, &variant.resource).unwrap();
        let view = crate::cg_browser::CgViewport::new([image.width(), image.height()]);
        let browser = screen.browser_presentation(&image, &view).unwrap();
        assert_eq!(browser.enabled, vec![99]);
        assert_eq!(browser.buttons.len(), 1);
        assert_ne!(browser.frame.argb, locked.frame.argb);
        screen.action(108).unwrap();
        let last = screen.presentation().unwrap();
        assert!(!last.enabled.iter().any(|a| (201..=212).contains(a)));
        screen.action(3).unwrap();
        let music = screen.presentation().unwrap();
        assert!(music.enabled.contains(&301));
        assert!(!music.enabled.contains(&302));
        assert!(screen.action(302).is_err());
        assert_eq!(screen.action(301).unwrap(), GalleryAction::PlayBgm(1));
        assert!(screen.presentation().unwrap().enabled.contains(&10));
        assert_eq!(screen.action(10).unwrap(), GalleryAction::StopBgm);
        assert!(!screen.presentation().unwrap().enabled.contains(&10));
    }
}
