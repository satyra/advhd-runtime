use std::path::Path;

use crate::{read_streamed_resource, Frame};

#[derive(Clone)]
pub struct MenuSprite {
    pub x: i32,
    pub y: i32,
    pub frame: Frame,
}

#[derive(Clone)]
pub struct MenuButton {
    pub action: i32,
    pub bounds: [i32; 4],
    pub normal: MenuSprite,
    pub focused: MenuSprite,
    pub disabled: Option<MenuSprite>,
}

// LegacyGame TitleMenuInit and MakeWindowBut, in hit/def/on/dis order.
const TITLE: &[(i32, [usize; 4])] = &[
    (100, [47, 58, 57, 56]),
    (110, [48, 63, 62, 61]),
    (101, [49, 68, 67, 66]),
    (102, [50, 73, 72, 71]),
    (103, [51, 78, 77, 76]),
    (104, [52, 83, 82, 81]),
];
const MESSAGE: &[(i32, [usize; 4])] = &[
    (7, [15, 40, 39, 38]),
    (8, [16, 45, 44, 43]),
    (9, [17, 50, 49, 48]),
    (10, [18, 55, 54, 53]),
    (4, [19, 60, 59, 58]),
    (3, [20, 65, 64, 63]),
    (2, [21, 70, 69, 68]),
    (11, [22, 75, 74, 73]),
    (5, [23, 80, 79, 78]),
    (1, [24, 85, 84, 83]),
    (6, [25, 90, 89, 89]),
];

/// Menu records for the verified non-trial sample and ordinary message window.
pub fn opening_menu(root: &Path, title: bool) -> Result<Vec<MenuButton>, String> {
    let (name, layout, height, y_offset) = if title {
        ("SYS_Title.pna", TITLE, 720, 0)
    } else {
        ("SYS_MSW.pna", MESSAGE, 196, 524)
    };
    let (bytes, _) =
        read_streamed_resource(&root.join("SysGraphic.arc"), name).map_err(|e| e.to_string())?;
    let pna = advhd_image::Pna::parse(&bytes).map_err(|e| format!("{e:?}"))?;
    if pna.canvas_size() != (1280, height) {
        return Err(format!("Unsupported {name} menu canvas"));
    }
    let sprite = |index: usize| -> Result<MenuSprite, String> {
        let part = pna
            .records()
            .get(index)
            .ok_or_else(|| format!("{name}: missing record {index}"))?;
        let child = crate::menu_layers::MenuPart::decode(part, true)
            .map_err(|error| format!("{name} record {index}: {error}"))?;
        let [x, y, _, _] = child.rect;
        Ok(MenuSprite {
            x,
            y: y + y_offset,
            frame: child.bitmap(),
        })
    };
    layout
        .iter()
        .map(|&(action, [hit, normal, focused, disabled])| {
            let hit = sprite(hit)?;
            // ui_button registers alpha threshold 0.01. Every pixel in these hit
            // records exceeds it, so the original hit region is the full rectangle.
            if hit.frame.argb.iter().any(|&pixel| (pixel as u32 >> 24) < 3) {
                return Err(format!(
                    "{name}: unsupported non-rectangular hit mask for {action}"
                ));
            }
            Ok(MenuButton {
                action,
                bounds: [
                    hit.x,
                    hit.y,
                    hit.frame.width as i32,
                    hit.frame.height as i32,
                ],
                normal: sprite(normal)?,
                focused: sprite(focused)?,
                disabled: (action != 6).then(|| sprite(disabled)).transpose()?,
            })
        })
        .collect()
}
