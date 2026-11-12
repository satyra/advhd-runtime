use advhd_image::{decode_png_rgba8, Pna, PnaRecord};
use std::{collections::BTreeMap, path::Path, rc::Rc};

use crate::{read_streamed_resource, Frame};

/// A PNAP-backed layer whose children are initialized by the UI script.
pub struct MenuLayer {
    bytes: Vec<u8>,
    canvas: (u32, u32),
    initialized: BTreeMap<usize, MenuPart>,
}

pub struct MenuPart {
    pub rect: [i32; 4],
    pub color: [f32; 4],
    pub visible: bool,
    image: Rc<advhd_image::DecodedImage>,
}

impl MenuLayer {
    pub fn load(root: &Path, archive: &str, resource: &str) -> Result<Self, String> {
        let (bytes, _) = read_streamed_resource(&root.join(archive), resource)
            .map_err(|error| format!("{archive}/{resource}: {error}"))?;
        let canvas = Pna::parse(&bytes)
            .map_err(|error| error.to_string())?
            .canvas_size();
        Ok(Self {
            bytes,
            canvas,
            initialized: BTreeMap::new(),
        })
    }

    pub fn canvas(&self) -> (u32, u32) {
        self.canvas
    }

    pub fn initialize(&mut self, index: usize, visible: bool) -> Result<(), String> {
        self.initialize_child(index, visible, None)
    }

    #[cfg(feature = "lua-menu")]
    pub(crate) fn initialize_replaced_art(
        &mut self,
        index: usize,
        dimensions: [u32; 2],
    ) -> Result<(), String> {
        self.initialize_child(index, true, Some(dimensions))
    }

    fn initialize_child(
        &mut self,
        index: usize,
        visible: bool,
        dimensions: Option<[u32; 2]>,
    ) -> Result<(), String> {
        // Native 4D3472 returns success immediately for an existing child.
        if self.initialized.contains_key(&index) {
            return Ok(());
        }
        let pna = Pna::parse(&self.bytes).map_err(|error| error.to_string())?;
        let record = pna
            .records()
            .get(index)
            .ok_or_else(|| format!("Missing PNAP child {index}"))?;
        self.initialized
            .insert(index, MenuPart::decode_child(record, visible, dimensions)?);
        Ok(())
    }

    pub fn part(&self, index: usize) -> Result<&MenuPart, String> {
        self.initialized
            .get(&index)
            .ok_or_else(|| format!("PNAP child {index} has not been initialized"))
    }

    /// Native 4970F0/4DCE00 retain the child texture and create a separate layer.
    pub fn reference(&self, index: usize, visible: bool) -> Result<MenuPart, String> {
        let part = self.part(index)?;
        let [_, _, width, height] = part.rect;
        Ok(MenuPart {
            rect: [0, 0, width, height],
            color: [1.0; 4],
            visible,
            image: Rc::clone(&part.image),
        })
    }

    /// Draw visible leaf parts in the observed native PNAP traversal order.
    pub fn draw(&self, target: &mut Frame) {
        for part in self.initialized.values().rev().filter(|part| part.visible) {
            part.draw(target);
        }
    }
}

impl MenuPart {
    pub fn draw(&self, target: &mut Frame) {
        if self.visible {
            let [x, y, width, height] = self.rect;
            target.standard(
                [width as u32, height as u32],
                self.image.rgba(),
                [x as f32, y as f32],
                [1.0; 2],
                self.color,
                &[],
            );
        }
    }
    pub(crate) fn decode(record: &PnaRecord<'_>, visible: bool) -> Result<Self, String> {
        Self::decode_child(record, visible, None)
    }

    fn decode_child(
        record: &PnaRecord<'_>,
        visible: bool,
        dimensions: Option<[u32; 2]>,
    ) -> Result<Self, String> {
        let raw = record.raw_record();
        if raw[..4] != [0; 4] || raw[24..28] != [0; 4] {
            return Err("Unsupported PNAP menu child layout".into());
        }
        // Native 4899BF/489A14 convert the record scalar to the child color alpha.
        let alpha = f64::from_le_bytes(raw[28..36].try_into().unwrap());
        if !(0.0..=1.0).contains(&alpha) {
            return Err(format!("Unsupported PNAP menu child alpha {alpha}"));
        }
        let image = decode_png_rgba8(record.payload(), Default::default())
            .map_err(|error| error.to_string())?;
        if [image.width(), image.height()]
            != dimensions.unwrap_or([record.width(), record.height()])
        {
            return Err("PNAP child dimensions differ from PNG".into());
        }
        Ok(Self {
            rect: [
                record.x(),
                record.y(),
                image.width() as i32,
                image.height() as i32,
            ],
            color: [1.0, 1.0, 1.0, alpha as f32],
            visible,
            image: Rc::new(image),
        })
    }

    pub(crate) fn bitmap(&self) -> Frame {
        Frame {
            width: self.image.width(),
            height: self.image.height(),
            argb: self
                .image
                .rgba()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&[r, g, b, a]| {
                    let alpha = (f32::from(a) * self.color[3]).round() as u8;
                    i32::from_be_bytes([alpha, r, g, b])
                })
                .collect(),
        }
    }
}
