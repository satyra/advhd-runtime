//! Font and edge parameters from the verified original include chain.
use std::path::Path;

use advhd_script::lua53::normalize_win32_chunk;
use mlua::{Lua, LuaOptions, StdLib, Table};
use sha2::{Digest, Sha256};

use crate::read_streamed_resource;

pub struct OriginalTextStyle {
    pub normal_rgba: u32,
    pub already_rgba: u32,
    pub normal_edge_rgba: u32,
    pub already_edge_rgba: u32,
    pub message_frame: u32,
    pub name_frame: u32,
    pub message_size: u32,
    pub font_name: String,
}

fn verified(root: &Path, name: &str, expected: &str) -> Result<Vec<u8>, String> {
    let (bytes, _) =
        read_streamed_resource(&root.join("Script.arc"), name).map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&bytes)) != expected {
        return Err(format!("Unsupported {name} for original text style"));
    }
    Ok(bytes)
}

pub fn original_text_style(root: &Path, ui_type: u8) -> Result<OriginalTextStyle, String> {
    if ui_type > 3 {
        return Err(format!("Unsupported original font UI type {ui_type}"));
    }
    // The actual include file loads LegacyGame_utf8; this is not a filename
    // heuristic for an optional translation or an unused alternative script.
    verified(
        root,
        "LegacyGame.inc",
        "7ed5dac9c292d0e7574e883821cc8b8819a995636c4df47a51a444c51a596fd6",
    )?;
    let font = verified(
        root,
        "LegacyGame_utf8.lua",
        "62d2ec74c56195425bf54c2c55a10f7717288436499f233c7d53ef62e2391265",
    )?;
    let original = verified(
        root,
        "LegacyGame.lua",
        "9bbe3bc337e2f403787a4b674b121386e7780805da20f500ede54af400ed54ba",
    )?;
    let lua = Lua::new_with(
        StdLib::TABLE | StdLib::MATH | StdLib::STRING,
        LuaOptions::default(),
    )
    .map_err(|e| e.to_string())?;
    let run = || -> mlua::Result<OriginalTextStyle> {
        lua.load(normalize_win32_chunk(&font).map_err(mlua::Error::external)?)
            .exec()?;
        lua.load(normalize_win32_chunk(&original).map_err(mlua::Error::external)?)
            .exec()?;
        let globals = lua.globals();
        let colors: Table = globals.get("g_message1Color")?;
        let options: Table = globals.get(format!("g_fontOption{ui_type}"))?;
        let sizes: Table = globals.get(format!("g_fontSize{ui_type}"))?;
        let fonts: Table = globals.get(format!("g_fonts{ui_type}"))?;
        Ok(OriginalTextStyle {
            normal_rgba: colors.get("normal")?,
            already_rgba: colors.get("already")?,
            normal_edge_rgba: colors.get("normalEdge")?,
            already_edge_rgba: colors.get("alreadyEdge")?,
            message_frame: options.get("MsgFrame")?,
            name_frame: options.get("NameFrame")?,
            message_size: sizes.get("MsgSize")?,
            font_name: fonts.get("name")?,
        })
    };
    run().map_err(|e| e.to_string())
}

/// Native 580F70 at frame=1: maximum of the original coverage in a 3×3
/// neighborhood, with one transparent pixel of padding on every side.
/// Input is the host rasterizer's 8-bit alpha; GDI's original 0..64 alpha
/// conversion happens before this operation in the original implementation.
pub fn outline_alpha_one_pixel(alpha: &[u8], width: usize, height: usize) -> Vec<u8> {
    assert_eq!(alpha.len(), width * height);
    let stride = width + 2;
    let mut outline = vec![0; stride * (height + 2)];
    for y in 0..height {
        for x in 0..width {
            let value = alpha[y * width + x];
            for dy in 0..3 {
                for dx in 0..3 {
                    let target = (y + dy) * stride + x + dx;
                    outline[target] = outline[target].max(value);
                }
            }
        }
    }
    outline
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_expands_one_pixel_without_blur_or_alpha_accumulation() {
        assert_eq!(outline_alpha_one_pixel(&[64], 1, 1), vec![64; 9]);
        assert_eq!(
            outline_alpha_one_pixel(&[64, 252], 2, 1),
            [64, 252, 252, 252].repeat(3)
        );
        assert_eq!(
            outline_alpha_one_pixel(&[0, 255, 0], 3, 1),
            [0, 255, 255, 255, 0].repeat(3)
        );
    }

    #[test]
    #[ignore = "requires local original AdvHD resources"]
    fn original_include_chain_supplies_font_edges_and_colors() {
        let archive = std::env::var_os("ADVHD_ARCHIVE_PATH").unwrap();
        let root = Path::new(&archive).parent().unwrap();
        for ui_type in 0..=3 {
            let style = original_text_style(root, ui_type).unwrap();
            assert_eq!(style.message_frame, 1);
            assert_eq!(style.name_frame, 1);
            assert_eq!(style.normal_rgba, 0x3f3548ff);
            assert_eq!(style.already_rgba, 0x53447dff);
            assert_eq!(style.normal_edge_rgba, 0xffffffff);
            assert_eq!(style.already_edge_rgba, 0xffffffff);
        }
    }
}
