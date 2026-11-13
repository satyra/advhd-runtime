//! Verified CG_PAGE.ws2 groups and menu_gallery.lua CG viewport semantics.
//! Commercial resource names are read from the user's original archive.
use std::{ops::RangeInclusive, path::Path};

use advhd_image::DecodedImage;
use advhd_script::{Decoder, Footer8Envelope, Profile};
use sha2::{Digest, Sha256};

use crate::{read_streamed_resource, Frame};

pub const CG_DIFFERENCE_FLAGS: RangeInclusive<u16> = 1620..=2223;
const CG_SCRIPT_SHA: &str = "2ce1d4845fb525d3d16b5e3e95b765b688c24dbfe2d8526ea12e96ef8e2ecb54";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CgVariant {
    pub resource: String,
    pub flag: u16,
    pub pc: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CgGroup {
    pub index: u16,
    pub variants: Vec<CgVariant>,
}

/// Each group is selected by numeric variable 105; each PNG has its own flag.
/// This returns original order, without changing or inventing unlock state.
pub fn cg_groups(root: &Path) -> Result<Vec<CgGroup>, String> {
    let (raw, _) =
        read_streamed_resource(&root.join("Rio.arc"), "CG_PAGE.ws2").map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&raw)) != CG_SCRIPT_SHA {
        return Err("Unsupported CG_PAGE.ws2 sample".into());
    }
    let body = Footer8Envelope::split_raw(&raw)
        .map_err(|e| e.to_string())?
        .encoded_body
        .iter()
        .map(|v| v.rotate_right(2))
        .collect::<Vec<_>>();
    let mut decoder = Decoder::new(&body, Profile::AdvHd19910Candidate);
    let mut groups: Vec<CgGroup> = Vec::new();
    let mut flag = None;
    while let Some(instruction) = decoder.next_instruction().map_err(|e| e.to_string())? {
        let p = instruction.operands;
        match instruction.opcode {
            0x01 if p[..3] == [0x82, 105, 0] => {
                let index = f32::from_le_bytes(p[3..7].try_into().unwrap()) as u16;
                groups.push(CgGroup {
                    index,
                    variants: Vec::new(),
                });
            }
            0x01 if p[0] == 2 => flag = Some(u16::from_le_bytes([p[1], p[2]])),
            0x1c => {
                let mut fields = p.split(|v| *v == 0);
                let function = fields.next().unwrap();
                if function != b"openCgBrowser" {
                    return Err(format!(
                        "CG_PAGE.ws2 PC={:#x}: unknown Lua call {:?}",
                        instruction.pc, function
                    ));
                }
                let resource = String::from_utf8(fields.next().unwrap().to_vec())
                    .map_err(|e| e.to_string())?;
                groups
                    .last_mut()
                    .ok_or("CG call before group")?
                    .variants
                    .push(CgVariant {
                        resource,
                        flag: flag.take().ok_or("CG call without unlock condition")?,
                        pc: instruction.pc,
                    });
            }
            // The digest establishes the remaining variable99=-1 exit branches,
            // absolute end jumps, terminal return and native FF trailer.
            0x01 | 0x06 | 0x05 | 0xff => {}
            _ => {
                return Err(format!(
                    "CG_PAGE.ws2 PC={:#x}: opcode={:#x}",
                    instruction.pc, instruction.opcode
                ))
            }
        }
    }
    Ok(groups)
}

pub fn cg_group(root: &Path, index: u16) -> Result<Vec<CgVariant>, String> {
    cg_groups(root)?
        .into_iter()
        .find(|group| group.index == index)
        .map(|group| group.variants)
        .ok_or_else(|| format!("Unknown CG group {index}"))
}

/// Verified ArcFileName.lua root.1 EV prefixes; no archive search fallback.
pub fn cg_archive(resource: &str) -> Result<&'static str, String> {
    let lower = resource.to_ascii_lowercase();
    let archive = match lower.get(..4) {
        Some("ev_a") => "Chip6.arc",
        Some("ev_c") => "Chip7.arc",
        Some("ev_g" | "ev_i") => "Chip8.arc",
        Some("ev_r" | "ev_s") => "Chip9.arc",
        _ => return Err(format!("Unverified CG resource route: {resource}")),
    };
    Ok(archive)
}

pub fn cg_image(root: &Path, resource: &str) -> Result<DecodedImage, String> {
    let archive = cg_archive(resource)?;
    let (bytes, _) = read_streamed_resource(&root.join(archive), resource)
        .map_err(|e| format!("{archive}/{resource}: {e}"))?;
    crate::decode_sample_png(&bytes)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CgBrowserAction {
    None,
    Move([f32; 2]),
    ShowClose,
    HideClose,
    Next,
    Exit,
}

/// Original mouseLup action IDs. Action99 hides the close overlay before
/// advancing; right release hides it before leaving the entire CG group.
pub fn cg_browser_action(
    action: i32,
    close_visible: bool,
    right: bool,
) -> Result<CgBrowserAction, String> {
    if right {
        return Ok(if close_visible {
            CgBrowserAction::HideClose
        } else {
            CgBrowserAction::Exit
        });
    }
    Ok(match action {
        0 => CgBrowserAction::None,
        1 => CgBrowserAction::Move([0.0, -100.0]),
        2 => CgBrowserAction::Move([0.0, 100.0]),
        3 => CgBrowserAction::Move([-100.0, 0.0]),
        4 => CgBrowserAction::Move([100.0, 0.0]),
        5 => CgBrowserAction::ShowClose,
        99 => {
            if close_visible {
                CgBrowserAction::HideClose
            } else {
                CgBrowserAction::Next
            }
        }
        _ => return Err(format!("Unverified CG browser action {action}")),
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CgViewport {
    pub size: [u32; 2],
    pub viewport: [u32; 2],
    pub position: [f32; 2],
    pub scale: f32,
    pub min_scale: f32,
}

impl CgViewport {
    /// LoadCg root.17.24: its fit-to-window branch is disabled by literal false.
    pub fn new(size: [u32; 2]) -> Self {
        Self::with_viewport(size, [1280, 720])
    }

    pub fn with_viewport(size: [u32; 2], viewport: [u32; 2]) -> Self {
        Self {
            size,
            viewport,
            position: std::array::from_fn(|i| (viewport[i] as f32 - size[i] as f32) / 2.0),
            scale: 1.0,
            min_scale: 0.5,
        }
    }

    /// PosCalc root.17.20 clamps to the scaled edge, centering smaller images.
    pub fn move_to(&mut self, position: [f32; 2]) {
        self.position = std::array::from_fn(|i| {
            let size = self.size[i] as f32;
            let viewport = self.viewport[i] as f32;
            let offset = (size * self.scale - size) / 2.0;
            if size * self.scale < viewport {
                (viewport - size) / 2.0
            } else {
                position[i].clamp(viewport - size - offset, offset)
            }
        });
    }

    /// ScaleCg root.17.16 is available to the runtime; this sample's mouse wheel
    /// handler explicitly disables zoom and instead pans vertically by 10.
    pub fn zoom(&mut self, scale: f32) {
        self.scale = scale.clamp(self.min_scale, 1.0);
        self.move_to(self.position);
    }

    pub fn drag(&mut self, delta: [f32; 2]) {
        self.move_to(std::array::from_fn(|i| self.position[i] + delta[i]));
    }

    pub fn wheel(&mut self, amount: f32) {
        self.drag([0.0, amount * 10.0]);
    }

    pub fn movable(&self) -> bool {
        (0..2).any(|i| self.size[i] as f32 * self.scale > self.viewport[i] as f32)
    }

    pub fn draw(&self, image: &DecodedImage, target: &mut Frame) {
        // Frame::standard also scales about the original image center.
        target.standard(
            self.size,
            image.rgba(),
            self.position,
            [self.scale; 2],
            [1.0; 4],
            &[],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_image_centers_and_scaled_edges_remain_clamped() {
        let mut view = CgViewport::new([2560, 1440]);
        assert_eq!(view.position, [-640.0, -360.0]);
        view.drag([10000.0, -10000.0]);
        assert_eq!(view.position, [0.0, -720.0]);
        view.zoom(0.5);
        assert_eq!(view.position, [-640.0, -360.0]);
        assert!(!view.movable());
    }

    #[test]
    fn close_overlay_precedes_group_navigation() {
        assert_eq!(
            cg_browser_action(99, true, false).unwrap(),
            CgBrowserAction::HideClose
        );
        assert_eq!(
            cg_browser_action(99, false, false).unwrap(),
            CgBrowserAction::Next
        );
        assert_eq!(
            cg_browser_action(0, false, true).unwrap(),
            CgBrowserAction::Exit
        );
    }

    #[test]
    #[ignore = "requires original local CG_PAGE and graphics archives"]
    fn original_cg_groups_and_every_difference_resource() {
        let root = std::env::var_os("ADVHD_GAME_DIR").expect("ADVHD_GAME_DIR");
        let root = Path::new(&root);
        let groups = cg_groups(root).unwrap();
        assert_eq!(groups.len(), 86);
        assert_eq!(groups[0].variants[0].flag, 1620);
        assert_eq!(groups[0].variants[12].flag, 1632);
        let first = &groups[0].variants[0];
        let (padded, _) = read_streamed_resource(
            &root.join(cg_archive(&first.resource).unwrap()),
            &first.resource,
        )
        .unwrap();
        assert!(advhd_image::decode_png_rgba8(&padded, Default::default()).is_err());
        let (_, tail) =
            advhd_image::decode_embedded_png_rgba8(&padded, Default::default()).unwrap();
        assert!(!tail.is_empty());
        assert!(tail.len() <= 7 && padded.len().is_multiple_of(8));
        let mut flags = Vec::new();
        for (i, group) in groups.iter().enumerate() {
            assert_eq!(usize::from(group.index), i + 1);
            for variant in &group.variants {
                flags.push(variant.flag);
                let image = cg_image(root, &variant.resource).unwrap();
                assert!(image.width() > 0 && image.height() > 0);
            }
        }
        flags.sort();
        assert_eq!(flags, CG_DIFFERENCE_FLAGS.collect::<Vec<_>>());
    }
}
