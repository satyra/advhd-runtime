use std::{cell::RefCell, path::Path};

use advhd_script::lua53::normalize_environment_function;
use mlua::{ChunkMode, Lua, LuaOptions, StdLib, Table};
use sha2::{Digest, Sha256};

use crate::{read_streamed_resource, AudioPlayback};

const VOICE_CHARACTERS: [&str; 9] = [
    "charHIN", "charANN", "charIYO", "charCRE", "charRIR", "charMUT", "charMIM", "charNIN",
    "charMUN",
];
const VOICE_SAMPLES: [&str; 9] = [
    "SYS_SAMPLE_HIN.ogg",
    "SYS_SAMPLE_ANN.ogg",
    "SYS_SAMPLE_IYO.ogg",
    "SYS_SAMPLE_CRE.ogg",
    "SYS_SAMPLE_RIR.ogg",
    "SYS_SAMPLE_MUT.ogg",
    "SYS_SAMPLE_MIM.ogg",
    "SYS_SAMPLE_NIN.ogg",
    "SYS_SAMPLE_MUN.ogg",
];

pub fn settings_voice_character(slot: &str) -> u32 {
    VOICE_CHARACTERS
        .iter()
        .position(|name| slot.eq_ignore_ascii_case(name))
        .map_or(0, |index| index as u32 + 1)
}

const LEGACY_GAME_SHA256: &str = "9bbe3bc337e2f403787a4b674b121386e7780805da20f500ede54af400ed54ba";

pub struct TitleEntrance {
    pub duration_ms: u32,
    pub music: AudioPlayback,
}

#[derive(Default)]
struct Effects {
    duration_ms: Option<u32>,
    music: Option<(String, String, String, u16)>,
    variable: Option<(u16, u16)>,
}

fn invalid(message: &'static str) -> mlua::Error {
    mlua::Error::RuntimeError(message.into())
}

fn run_title(root: &Path, effect: u8) -> Result<Effects, String> {
    let (original, _) = read_streamed_resource(&root.join("Script.arc"), "LegacyGame.lua")
        .map_err(|e| e.to_string())?;
    // Lua 5.3 does not verify instructions in binary chunks. Only execute the
    // verified sample bytecode, and give the extracted callback its own API.
    if format!("{:x}", Sha256::digest(&original)) != LEGACY_GAME_SHA256 {
        return Err("Unsupported LegacyGame.lua for the original title transition".into());
    }
    let function =
        normalize_environment_function(&original, &[134, 3]).map_err(|e| e.to_string())?;
    let rate = normalize_environment_function(&original, &[43]).map_err(|e| e.to_string())?;
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let effects = RefCell::new(Effects::default());
    lua.scope(|scope| {
        let env = lua.create_table()?;
        let classes = lua.create_table()?;
        env.set("cclass", &classes)?;

        let layers = lua.create_table()?;
        layers.set(
            "startTransition",
            scope.create_function(
                |_,
                 (_, name, first, last, duration, elapsed, kind): (
                    Table,
                    String,
                    u32,
                    u32,
                    f64,
                    f64,
                    u32,
                )| {
                    if (name.as_str(), first, last, elapsed, kind) != ("GameTitle", 0, 1, 0.0, 0) {
                        return Err(invalid("Unverified menu transition parameters"));
                    }
                    effects.borrow_mut().duration_ms = Some(duration.round() as u32);
                    Ok(())
                },
            )?,
        )?;
        let layer_class = lua.create_table()?;
        layer_class.set(
            "create",
            lua.create_function(move |_, _: Table| Ok(layers.clone()))?,
        )?;
        classes.set("lua_Layers", layer_class)?;

        let sounds = lua.create_table()?;
        sounds.set(
            "BgmPlay",
            scope.create_function(
                |_, (_, slot, archive, name, gain): (Table, String, String, String, u16)| {
                    effects.borrow_mut().music = Some((slot, archive, name, gain));
                    Ok(())
                },
            )?,
        )?;
        sounds.set("delete", lua.create_function(|_, _: Table| Ok(()))?)?;
        let sound_class = lua.create_table()?;
        sound_class.set(
            "new",
            lua.create_function(move |_, _: Table| Ok(sounds.clone()))?,
        )?;
        classes.set("lua_Sounds", sound_class)?;

        let clock = lua.create_table()?;
        clock.set("diff", lua.create_function(|_, _: Table| Ok(0))?)?;
        clock.set("delete", lua.create_function(|_, _: Table| Ok(()))?)?;
        let clock_class = lua.create_table()?;
        clock_class.set(
            "new",
            lua.create_function(move |_, _: Table| Ok(clock.clone()))?,
        )?;
        classes.set("lua_MeasureTime", clock_class)?;

        let cfunc = lua.create_table()?;
        cfunc.set(
            "LegacyGame__lua_SetVariable",
            scope.create_function(|_, value| {
                effects.borrow_mut().variable = Some(value);
                Ok(())
            })?,
        )?;
        env.set("cfunc", cfunc)?;
        env.set(
            "getSoundArcFileName",
            lua.create_function(|_, (kind, _): (String, String)| {
                if kind != "BGM" {
                    return Err(invalid("Unsupported sound route"));
                }
                Ok("Bgm.arc")
            })?,
        )?;
        env.set(
            "getSoundVolume",
            lua.create_function(|_, kind: String| {
                if kind != "BGM" {
                    return Err(invalid("Unsupported sound volume channel"));
                }
                Ok(500)
            })?,
        )?;
        env.set(
            "getEffectSpeed",
            lua.create_function(move |_, ()| Ok(effect))?,
        )?;
        env.set("LUA_SKIPSPEED_OMIT", 0.33)?;
        env.set("LUA_SKIPSPEED_NONE", 1e-6)?;
        env.set(
            "getEffectRate",
            lua.load(&rate)
                .set_environment(env.clone())
                .set_mode(ChunkMode::Binary)
                .into_function()?,
        )?;
        env.set("LUA_TRANSITION_NORMAL", 0)?;

        let menu = lua.create_table()?;
        let info = lua.create_table()?;
        info.set("SetName", "GameTitle")?;
        menu.set("MenuInf", &info)?;
        lua.load(&function)
            .set_name("@LegacyGame.lua:134.3")
            .set_environment(env)
            .set_mode(ChunkMode::Binary)
            .call::<()>((menu, 300, 0, 0))?;
        if !info.get::<bool>("enabled")? || !info.get::<bool>("effect")? {
            return Err(invalid("Title callback did not enable its transition"));
        }
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(effects.into_inner())
}

pub fn opening_title_entrance(root: &Path, effect: u8) -> Result<TitleEntrance, String> {
    let effects = run_title(root, effect)?;
    let duration_ms = effects
        .duration_ms
        .ok_or("Title callback did not start a transition")?;
    let (slot, archive, name, base_volume) =
        effects.music.ok_or("Title callback did not start music")?;
    if archive != "Bgm.arc" || effects.variable != Some((120, 20)) {
        return Err("Unsupported title callback state".into());
    }
    let (data, offset) =
        read_streamed_resource(&root.join(&archive), &name).map_err(|e| e.to_string())?;
    Ok(TitleEntrance {
        duration_ms,
        music: AudioPlayback {
            slot,
            archive: "Bgm.arc",
            offset,
            length: data.len() as u64,
            repeats: -1,
            base_volume,
            fade_in_ticks: 0,
            delay_ticks: 0,
            pan: 0,
            source_channels: advhd_audio::vorbis_channels(&data).map_err(|e| format!("{e:?}"))?,
            associated_pan: false,
        },
    })
}

const CONFIG_SHA256: &str = "3fd9dcc3dae0f85f12b7f7691e620e9f2cf9a9ff3330ecdb7276b3be8090044e";

pub struct OpacityScreen {
    pub speeds: [VolumeSlider; 2],
    pub background: crate::Frame,
    pub preview: ([i32; 4], crate::Frame),
    pub knob: ([i32; 4], crate::Frame),
    pub fill: ([i32; 4], crate::Frame),
    pub hit: [i32; 4],
    pub travel: [i32; 4],
}

pub struct OpacityUpdate {
    pub alpha: f32,
    pub fill_width: f32,
}

fn verified_config(root: &Path) -> Result<Vec<u8>, String> {
    let (chunk, _) = read_streamed_resource(&root.join("Script.arc"), "menu_config.lua")
        .map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&chunk)) != CONFIG_SHA256 {
        return Err("Unsupported menu_config.lua sample".into());
    }
    Ok(chunk)
}

/// Subset of the original P2 window opacity control and its artwork.
pub fn opening_opacity_screen(root: &Path) -> Result<OpacityScreen, String> {
    use crate::{menu_layers::MenuLayer, Frame};
    verified_config(root)?;
    let mut base = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_Base.pna")?;
    let mut page = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_P2.pna")?;
    if base.canvas() != (1280, 720) || page.canvas() != base.canvas() {
        return Err("Unsupported configuration canvas".into());
    }
    for index in [83, 84, 85, 86] {
        base.initialize(index, true)?;
    }
    for index in [10, 15, 16, 37, 42, 43, 46, 129, 145, 150, 151] {
        page.initialize(index, false)?;
    }
    for index in [
        4, 19, 31, 47, 49, 50, 58, 76, 81, 132, 135, 154, 161, 173, 186,
    ] {
        page.initialize(index, true)?;
    }
    let mut background = Frame::black(1280, 720);
    base.draw(&mut background);
    page.draw(&mut background);
    let preview = page.part(129)?;
    let knob = page.part(37)?;
    let fill = page.part(46)?;
    let speed = |action, hit, travel, knob| -> Result<VolumeSlider, String> {
        let knob = page.part(knob)?;
        Ok(VolumeSlider {
            action,
            hit: page.part(hit)?.rect,
            travel: page.part(travel)?.rect,
            knob: (knob.rect, knob.bitmap()),
        })
    };
    Ok(OpacityScreen {
        speeds: [speed(207, 16, 15, 10)?, speed(211, 151, 150, 145)?],
        background,
        preview: (preview.rect, preview.bitmap()),
        knob: (knob.rect, knob.bitmap()),
        fill: (fill.rect, fill.bitmap()),
        hit: page.part(43)?.rect,
        travel: page.part(42)?.rect,
    })
}

pub fn settings_text_speed(root: &Path, action: u32, percent: u8) -> Result<u8, String> {
    if percent > 100 {
        return Err("Text speed exceeds original slider range".into());
    }
    let (slider_name, key) = match action {
        207 => ("SL_MsgSpeed", "g_msgspeed"),
        211 => ("SL_AutoSpeed", "g_autospeed"),
        _ => return Err(format!("Unsupported text speed action {action}")),
    };
    let config = verified_config(root)?;
    let callback = normalize_environment_function(&config, &[7, 40]).map_err(|e| e.to_string())?;
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let updated = std::cell::Cell::new(false);
    lua.scope(|scope| {
        let env = lua.create_table()?;
        let state = lua.create_table()?;
        let page = lua.create_table()?;
        let slider = lua.create_table()?;
        slider.set(
            "bt_GetParamX",
            lua.create_function(move |_, _: Table| Ok(percent))?,
        )?;
        slider.set(
            "bt_SetParamX",
            lua.create_function(move |_, (_, value): (Table, u8)| {
                if value != percent {
                    return Err(invalid("Unexpected text speed"));
                }
                Ok(())
            })?,
        )?;
        page.set(slider_name, slider)?;
        state.set("ButtonP2", page)?;
        state.set("SliderMoveNo", action)?;
        state.set(
            "Page2_SetActive",
            lua.create_function(|_, _: Table| Ok(()))?,
        )?;
        state.set("DeleteConfigNo", lua.create_function(|_, _: Table| Ok(()))?)?;
        env.set("startCfg2Preview", lua.create_function(|_, ()| Ok(()))?)?;
        env.set("LUA_PROCESS_UPDATEMSGSPEED", "UPDATEMSGSPEED")?;
        let funcs = lua.create_table()?;
        funcs.set(
            "LegacyGame__lua_NeedProcess",
            scope.create_function(|_, (key, value): (String, u8)| {
                if key != "UPDATEMSGSPEED" || value != 0 {
                    return Err(invalid("Unexpected text speed process"));
                }
                updated.set(true);
                Ok(())
            })?,
        )?;
        env.set("cfunc", funcs)?;
        lua.load(&callback)
            .set_environment(env.clone())
            .set_mode(ChunkMode::Binary)
            .call::<()>((state, 0, "LU", 0, 0))?;
        if updated.get() != (action == 207) {
            return Err(invalid("Original text speed update was not requested"));
        }
        env.get(key)
    })
    .map_err(|e| e.to_string())
}

pub fn message_glyph_delay(percent: u8) -> u32 {
    (350.0 - 350.0 * (f64::from(percent) / 100.0)).floor() as u32
}

pub fn auto_text_wait(percent: u8, utf16_units: u32) -> u64 {
    u64::from(percent) * 2 * u64::from(utf16_units)
}

/// Run the original P2 selection/drag callback for slider 209. The host
/// provides the normalized control value and consumes the resulting alpha.
pub fn opening_opacity_callback(root: &Path, percent: u8) -> Result<OpacityUpdate, String> {
    if percent > 100 {
        return Err("Opacity percent exceeds the original slider range".into());
    }
    let chunk = verified_config(root)?;
    let extract =
        |index| normalize_environment_function(&chunk, &[7, index]).map_err(|e| e.to_string());
    let movement = extract(47)?;
    let preview = extract(48)?;
    let slider_fill = extract(46)?;
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let result = RefCell::new(None);
    let fill_width = RefCell::new(None);
    lua.scope(|scope| {
        let env = lua.create_table()?;
        let load = |chunk: &[u8]| {
            lua.load(chunk)
                .set_environment(env.clone())
                .set_mode(ChunkMode::Binary)
                .into_function()
        };
        env.set(
            "ConfigGetPageKeyName",
            lua.create_function(|_, page: u32| {
                if page != 2 {
                    return Err(invalid("Unexpected settings page"));
                }
                Ok("ConfigPage002")
            })?,
        )?;
        env.set("LUA_PARAM_COLOR", "COLOR")?;
        env.set("LUA_PARAM_RECT", "RECT")?;
        env.set("pairs", lua.globals().get::<mlua::Function>("pairs")?)?;
        let layers = lua.create_table()?;
        layers.set(
            "setSubLayerParam",
            scope.create_function(
                |_,
                 (_, group, layer, id, kind, a, b, c, d): (
                    Table,
                    String,
                    String,
                    u32,
                    String,
                    f32,
                    f32,
                    f32,
                    f32,
                )| {
                    if group != "configBase" || layer != "ConfigPage002" {
                        return Err(invalid("Unexpected settings layer"));
                    }
                    match (kind.as_str(), id) {
                        ("COLOR", 129) if (a, b, c) == (1.0, 1.0, 1.0) => {
                            result.replace(Some(d));
                        }
                        ("COLOR", 82) if (a, b, c) == (1.0, 1.0, 1.0) => {}
                        ("RECT", 46) if (a, b, d) == (0.0, 0.0, 7.0) => {
                            fill_width.replace(Some(c));
                        }
                        _ => return Err(invalid("Unexpected opacity layer parameters")),
                    }
                    Ok(())
                },
            )?,
        )?;
        let classes = lua.create_table()?;
        let layer_class = lua.create_table()?;
        layer_class.set(
            "create",
            lua.create_function(move |_, _: Table| Ok(layers.clone()))?,
        )?;
        classes.set("lua_Layers", layer_class)?;
        env.set("cclass", classes)?;

        let state = lua.create_table()?;
        state.set("SliderMoveNo", 209)?;
        state.set("P2MswBase", 129)?;
        state.set("P2NameBase", 82)?;
        state.set("setCfg2WindowAlpa", load(&preview)?)?;
        state.set("SetSlideActP2", load(&slider_fill)?)?;
        let slider = lua.create_table()?;
        slider.set(
            "bt_GetParamX",
            lua.create_function(move |_, _: Table| Ok(percent))?,
        )?;
        slider.set(
            "bt_SetParamX",
            lua.create_function(move |_, (_, value): (Table, u8)| {
                if value != percent {
                    return Err(invalid("Unexpected opacity slider value"));
                }
                Ok(())
            })?,
        )?;
        let buttons = lua.create_table()?;
        buttons.set("SL_OpaWin", slider)?;
        state.set("ButtonP2", buttons)?;
        let bar = lua.create_table()?;
        bar.set("def", 46)?;
        bar.set("on", -1)?;
        bar.set("w", 296)?;
        bar.set("h", 7)?;
        bar.set("icon_x", 30)?;
        let bars = lua.create_table()?;
        bars.set("SL_OpaWin", bar)?;
        state.set("P2SlideBar", bars)?;
        let item = lua.create_table()?;
        item.set("selCursor_selName", "")?;
        state.set("ItemP2", item)?;

        load(&movement)?.call::<()>((state, ""))?;
        if env.get::<u8>("g_messagealpha")? != percent {
            return Err(invalid("Original callback did not update message opacity"));
        }
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    Ok(OpacityUpdate {
        alpha: result
            .into_inner()
            .ok_or("Original callback did not update preview alpha")?,
        fill_width: fill_width
            .into_inner()
            .ok_or("Original callback did not update slider fill")?,
    })
}

pub fn settings_page_artwork(root: &Path, has_resume: bool) -> Result<crate::Frame, String> {
    use crate::{menu_layers::MenuLayer, Frame};
    let mut base = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_Base.pna")?;
    let mut page = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_P1.pna")?;
    for index in [83, 84, 85, 86] {
        base.initialize(index, true)?;
    }
    for index in [5, 51, 59, 78, 97, 121, 210, 248, 272] {
        page.initialize(index, true)?;
    }
    page.initialize(103, true)?;
    page.initialize(147, true)?;
    for index in 0..9 {
        page.initialize(151 + 6 * index, true)?;
    }
    let mut frame = Frame::black(1280, 720);
    base.draw(&mut frame);
    page.draw(&mut frame);
    for reference in p1_preview(&verified_config(root)?, &mut page, has_resume)? {
        reference.draw(&mut frame);
    }
    Ok(frame)
}

pub fn settings_skip_indicator(
    root: &Path,
    skip_all: bool,
    release_at_choice: bool,
) -> Result<Vec<crate::menu::MenuSprite>, String> {
    let mut pna = crate::menu_layers::MenuLayer::load(root, "SysGraphic.arc", "SYS_Skip.pna")?;
    [
        10,
        if skip_all { 7 } else { 8 },
        if release_at_choice { 3 } else { 4 },
        1,
    ]
    .into_iter()
    .map(|index| {
        pna.initialize(index, true)?;
        let part = pna.part(index)?;
        Ok(crate::menu::MenuSprite {
            x: 1095 + part.rect[0],
            y: 720 - 156 + part.rect[1],
            frame: part.bitmap(),
        })
    })
    .collect()
}

pub struct SettingsButtonState {
    pub page: u8,
    pub effect: u8,
    pub skip_all: bool,
    pub read_color: bool,
    pub release_options: u8,
    pub click_voice: bool,
    pub draw_skip_icon: bool,
    pub secondary_button: u8,
    pub aspect: u8,
    pub cursor: u8,
    pub character: u8,
    pub data_page: u8,
    pub gesture_disabled: bool,
    pub fullscreen: bool,
    pub edit_mask: i32,
    pub play_in_background: bool,
    pub enable_pan: bool,
    pub confirm_mask: u16,
    pub mouse_auto_move: bool,
}

pub fn settings_buttons(
    root: &Path,
    state: SettingsButtonState,
) -> Result<Vec<crate::menu::MenuButton>, String> {
    let SettingsButtonState {
        page,
        effect,
        skip_all,
        read_color,
        release_options,
        click_voice,
        draw_skip_icon,
        secondary_button,
        aspect,
        cursor,
        character,
        data_page,
        gesture_disabled,
        fullscreen,
        edit_mask,
        play_in_background,
        enable_pan,
        confirm_mask,
        mouse_auto_move,
    } = state;
    use crate::menu::{MenuButton, MenuSprite};
    use crate::menu_layers::MenuLayer;
    let mut buttons = Vec::new();
    let mut append = |layer: &mut MenuLayer,
                      action,
                      [hit, normal, focused, active]: [usize; 4],
                      selected: bool|
     -> Result<(), String> {
        for index in [hit, normal, focused, active] {
            layer.initialize(index, false)?;
        }
        let sprite = |index| -> Result<MenuSprite, String> {
            let part = layer.part(index)?;
            Ok(MenuSprite {
                x: part.rect[0],
                y: part.rect[1],
                frame: part.bitmap(),
            })
        };
        buttons.push(MenuButton {
            action,
            bounds: layer.part(hit)?.rect,
            normal: sprite(if selected { active } else { normal })?,
            focused: sprite(focused)?,
            disabled: if (431..=440).contains(&action) {
                Some(sprite(normal)?)
            } else {
                None
            },
        });
        Ok(())
    };
    let mut base = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_Base.pna")?;
    append(&mut base, 1, [55, 55, 54, 53], page == 1)?;
    append(&mut base, 2, [49, 49, 48, 47], page == 2)?;
    append(&mut base, 3, [43, 43, 42, 41], page == 3)?;
    append(&mut base, 4, [37, 37, 36, 35], page == 4)?;
    append(&mut base, 5, [31, 31, 30, 29], page == 5)?;
    append(&mut base, 6, [25, 25, 24, 23], page == 6)?;
    append(&mut base, 7, [19, 19, 18, 17], page == 7)?;
    append(&mut base, 11, [63, 63, 62, 63], false)?;
    append(&mut base, 10, [78, 78, 77, 76], false)?;
    append(&mut base, 12, [68, 68, 67, 68], false)?;
    append(&mut base, 13, [73, 73, 72, 73], false)?;
    if page == 7 {
        let mut gesture = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_P7.pna")?;
        append(&mut gesture, 770, [103, 103, 102, 101], gesture_disabled)?;
        append(&mut gesture, 771, [97, 97, 96, 95], !gesture_disabled)?;
    }
    if matches!(page, 4 | 5) {
        let mut data = load_data_art(root, page)?;
        for index in 0..if page == 5 { 10 } else { 9 } {
            let record = 51 - 5 * index;
            append(
                &mut data,
                401 + index as i32,
                [record, record, record - 1, record - 2],
                usize::from(data_page) == index + 1,
            )?;
        }
        let resource = if page == 4 {
            "Sys_Config_P4Del.pna"
        } else {
            "Sys_Config_P5Del.pna"
        };
        let mut edit = MenuLayer::load(root, "AdvHD.cmv", resource)?;
        if edit_mask < 0 {
            append(&mut edit, 495, [17, 17, 16, 15], false)?;
        } else {
            append(&mut edit, 496, [12, 12, 11, 10], false)?;
            append(&mut edit, 497, [7, 7, 6, 5], false)?;
        }
        for index in 0..10 {
            if edit_mask >= 0 {
                if data_page != 10 {
                    let marked = edit_mask & (1 << index) != 0;
                    let record = if marked { 24 } else { 26 } + 8 * index;
                    append(
                        &mut edit,
                        if marked { 470 } else { 450 } + index as i32,
                        [record, record, record - 1, record],
                        false,
                    )?;
                }
                continue;
            }
            let record = 62 + 8 * index;
            append(
                &mut data,
                431 + index as i32,
                [record, record, record - 1, record - 2],
                false,
            )?;
        }
    }
    if page == 1 {
        let mut page = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_P1.pna")?;
        append(&mut page, 101, [65, 65, 64, 63], !fullscreen)?;
        append(&mut page, 102, [70, 70, 69, 68], fullscreen)?;
        append(&mut page, 121, [235, 235, 234, 233], play_in_background)?;
        append(&mut page, 122, [240, 240, 239, 238], !play_in_background)?;
        append(&mut page, 112, [108, 108, 107, 106], mouse_auto_move)?;
        append(&mut page, 113, [113, 113, 112, 111], !mouse_auto_move)?;
        for index in 0..9 {
            let record = 154 + 6 * index;
            append(
                &mut page,
                150 + index as i32,
                [record, record, record - 1, record],
                false,
            )?;
        }
        for (action, mode, records) in [
            (103, 1, [10, 10, 9, 8]),
            (104, 0, [15, 15, 14, 13]),
            (105, 2, [20, 20, 19, 18]),
            (106, 3, [25, 25, 24, 23]),
        ] {
            append(&mut page, action, records, aspect == mode)?;
        }
        for (action, mode, records) in [
            (127, 0, [127, 127, 126, 125]),
            (128, 1, [132, 132, 131, 130]),
            (116, 2, [137, 137, 136, 135]),
        ] {
            append(&mut page, action, records, cursor == mode)?;
        }
        for (mode, records) in [[84, 84, 83, 82], [89, 89, 88, 87], [94, 94, 93, 92]]
            .into_iter()
            .enumerate()
        {
            append(
                &mut page,
                109 + mode as i32,
                records,
                usize::from(effect) == mode,
            )?;
        }
        append(&mut page, 117, [216, 216, 215, 214], draw_skip_icon)?;
        append(&mut page, 118, [221, 221, 220, 219], !draw_skip_icon)?;
        for (mode, records) in [
            [269, 269, 268, 267],
            [264, 264, 263, 262],
            [254, 254, 253, 252],
            [259, 259, 258, 257],
        ]
        .into_iter()
        .enumerate()
        {
            append(
                &mut page,
                123 + mode as i32,
                records,
                usize::from(secondary_button) == mode,
            )?;
        }
    }
    if page == 3 {
        let mut page = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_P3.pna")?;
        append(&mut page, 301, [203, 203, 202, 201], click_voice)?;
        append(&mut page, 302, [208, 208, 207, 206], !click_voice)?;
        append(&mut page, 303, [222, 222, 221, 220], enable_pan)?;
        append(&mut page, 304, [227, 227, 226, 225], !enable_pan)?;
        append(&mut page, 350, [148, 148, 147, 148], false)?;
        append(&mut page, 351, [55, 55, 54, 55], false)?;
        append(&mut page, 352, [288, 288, 287, 288], false)?;
        for index in 0..VOICE_CHARACTERS.len() {
            let normal = 282 - index * 5;
            append(
                &mut page,
                330 + index as i32,
                [normal, normal, normal - 1, normal - 2],
                usize::from(character) == index + 1,
            )?;
        }
    }
    if page == 2 {
        let mut page = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_P2.pna")?;
        append(&mut page, 201, [178, 178, 177, 176], !skip_all)?;
        append(&mut page, 202, [183, 183, 182, 181], skip_all)?;
        append(&mut page, 213, [64, 64, 63, 62], read_color)?;
        append(&mut page, 214, [69, 69, 68, 67], !read_color)?;
        append(&mut page, 203, [189, 189, 188, 189], false)?;
        append(&mut page, 205, [164, 164, 163, 164], false)?;
        let index = buttons.len() - 2;
        for (offset, record) in [187, 162].into_iter().enumerate() {
            if release_options & (1 << offset) != 0 {
                page.initialize(record, true)?;
                let marker = page.part(record)?;
                let button = &mut buttons[index + offset];
                for sprite in [&mut button.normal, &mut button.focused] {
                    let mut mark = page.reference(record, true)?;
                    mark.rect[0] = marker.rect[0] - sprite.x;
                    mark.rect[1] = marker.rect[1] - sprite.y;
                    mark.draw(&mut sprite.frame);
                }
            }
        }
    }
    if page == 1 {
        let mut artwork = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_P1.pna")?;
        for button in buttons
            .iter_mut()
            .filter(|button| (150..=158).contains(&button.action))
        {
            let index = (button.action - 150) as usize;
            if confirm_mask & (1 << index) != 0 {
                let record = 152 + 6 * index;
                artwork.initialize(record, true)?;
                let marker = artwork.part(record)?;
                for sprite in [&mut button.normal, &mut button.focused] {
                    let mut mark = artwork.reference(record, true)?;
                    mark.rect[0] = marker.rect[0] - sprite.x;
                    mark.rect[1] = marker.rect[1] - sprite.y;
                    mark.draw(&mut sprite.frame);
                }
            }
        }
    }
    Ok(buttons)
}

pub fn settings_audio_sample(
    root: &Path,
    action: u32,
    character: u8,
) -> Result<AudioPlayback, String> {
    let config = verified_config(root)?;
    let (prototype, archive, resource, channel, expected_slot) = match action {
        350 => (60, "Se.arc", "SE_04a_022.ogg", "se", "ConfTestSE"),
        351 => (55, "Voice.arc", "HIN_CO_0002.ogg", "char", "ConfTestVoice"),
        352 => (
            55,
            "SysVoice.arc",
            VOICE_SAMPLES
                .get(usize::from(character.wrapping_sub(1)))
                .copied()
                .ok_or("Unsupported audition character")?,
            "configvoice",
            "ConfTestVoice",
        ),
        _ => return Err(format!("Unsupported audio test action {action}")),
    };
    let callback =
        normalize_environment_function(&config, &[7, prototype]).map_err(|e| e.to_string())?;
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let played = std::cell::Cell::new(false);
    lua.scope(|scope| {
        let env = lua.create_table()?;
        let state = lua.create_table()?;
        let sounds = lua.create_table()?;
        sounds.set(
            "SndStop",
            lua.create_function(|_, (_self, _slot): (Table, String)| Ok(()))?,
        )?;
        sounds.set("delete", lua.create_function(|_, _: Table| Ok(()))?)?;
        sounds.set(
            "SndPlay",
            scope.create_function(
                |_, (_, slot, path, name, volume): (Table, String, String, String, u32)| {
                    if slot != expected_slot
                        || path != archive
                        || !name.eq_ignore_ascii_case(resource)
                        || volume != 1000
                    {
                        return Err(invalid("Unexpected original audition parameters"));
                    }
                    played.set(true);
                    Ok(())
                },
            )?,
        )?;
        let class = lua.create_table()?;
        class.set(
            "new",
            lua.create_function(move |_, _: Table| Ok(sounds.clone()))?,
        )?;
        let classes = lua.create_table()?;
        classes.set("lua_Sounds", class)?;
        env.set("cclass", classes)?;
        env.set(
            "getSoundArcFileName",
            lua.create_function(move |_, (key, _): (String, String)| {
                if key != channel {
                    return Err(invalid("Unexpected original audition channel"));
                }
                Ok(archive)
            })?,
        )?;
        if action == 350 {
            state.set(
                "SetTestSeVol",
                lua.create_function(|_, (_, _): (Table, u32)| Ok(()))?,
            )?;
        } else {
            state.set(
                "SetTestVoiceVol",
                lua.create_function(|_, (_, _, _): (Table, u32, u32)| Ok(()))?,
            )?;
            // The aggregate voice sample uses the fallback when there is any enabled character.
            env.set("pairs", lua.globals().get::<mlua::Function>("pairs")?)?;
            state.set("selCharMax", 9)?;
            let enabled = lua.create_table()?;
            enabled.set(1, true)?;
            state.set("CharEnableList", enabled)?;
            let keys = lua.create_table()?;
            let sample_numbers = lua.create_table()?;
            for (index, name) in VOICE_CHARACTERS.iter().enumerate() {
                keys.set(index + 1, *name)?;
                sample_numbers.set(index + 1, 1)?;
            }
            env.set("g_charKeys", keys)?;
            state.set("sampleVoiceNoChar", sample_numbers)?;
            let volumes = lua.create_table()?;
            let bgm = lua.create_table()?;
            bgm.set("vol", 500)?;
            volumes.set(1, bgm)?;
            env.set("g_volume", volumes)?;
            env.set(
                "getSoundIndex",
                lua.create_function(|_, key: String| {
                    if key != "bgm" {
                        return Err(invalid("Unexpected audition volume channel"));
                    }
                    Ok(1)
                })?,
            )?;
        }
        let callback = lua
            .load(&callback)
            .set_environment(env)
            .set_mode(ChunkMode::Binary);
        if action == 350 {
            callback.call::<()>((state, 1000))?;
        } else {
            callback.call::<()>((
                state,
                if action == 351 {
                    999
                } else {
                    u32::from(character)
                },
                1000,
                1,
            ))?;
        }
        if !played.get() {
            return Err(invalid("Original audition did not request playback"));
        }
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    let (data, offset) =
        read_streamed_resource(&root.join(archive), resource).map_err(|e| e.to_string())?;
    Ok(AudioPlayback {
        slot: expected_slot.into(),
        archive,
        offset,
        length: data.len() as u64,
        repeats: 0,
        base_volume: if action == 350 { 800 } else { 1000 },
        fade_in_ticks: 0,
        delay_ticks: 0,
        pan: 0,
        source_channels: advhd_audio::vorbis_channels(&data).map_err(|e| format!("{e:?}"))?,
        associated_pan: false,
    })
}

/// Dispatch the original settings button-up branch. Android receives the
/// selected page or the effect preference written by that branch.
pub fn settings_action(root: &Path, action: u32, checked: bool) -> Result<u32, String> {
    let config = verified_config(root)?;
    let (prototype, key) = match action {
        1..=7 => (6, "selectedPage"),
        10 | 12 | 13 => (6, "confirmKind"),
        101 | 102 => (28, "screenMode"),
        103..=106 => (28, "g_zoomMode"),
        109..=111 => (28, "g_effectSpeed"),
        112 | 113 => (28, "g_mouseAutoMove"),
        117 | 118 => (28, "g_drawSkipIcon"),
        121 | 122 => (28, "g_deactiveMode"),
        123..=126 => (28, "g_MouseRButton"),
        116 | 127 | 128 => (28, "cursor"),
        150..=158 => (28, "g_InfoDisableFlag"),
        201 | 202 => (40, "g_allskip"),
        203 => (40, "g_selectReleaseSkip"),
        205 => (40, "g_selectReleaseAuto"),
        213 | 214 => (40, "g_ReadColorChange"),
        301 | 302 => (54, "g_clickVoice"),
        303 | 304 => (54, "g_enablePan"),
        330..=338 => (54, "selChar"),
        770 | 771 => (100, "g_gestureDisable"),
        _ => return Err(format!("Unsupported settings action {action}")),
    };
    let callback =
        normalize_environment_function(&config, &[7, prototype]).map_err(|e| e.to_string())?;
    let page_key = normalize_environment_function(&config, &[1]).map_err(|e| e.to_string())?;
    let lua = Lua::new_with(StdLib::STRING, LuaOptions::default()).map_err(|e| e.to_string())?;
    (|| -> mlua::Result<u32> {
        let env = lua.create_table()?;
        env.set("g_SavedDataUpdateWeight", false)?;
        env.set("g_configPage", 1)?;
        env.set("string", lua.globals().get::<Table>("string")?)?;
        env.set(
            "ConfigGetPageKeyName",
            lua.load(&page_key)
                .set_environment(env.clone())
                .set_mode(ChunkMode::Binary)
                .into_function()?,
        )?;
        env.set("pairs", lua.globals().get::<mlua::Function>("pairs")?)?;
        let confirmations = lua.create_table()?;
        for index in 1..=9 {
            let entry = lua.create_table()?;
            entry.set("flag", action == 149 + index && checked)?;
            confirmations.set(index, entry)?;
        }
        env.set("g_InfoDisableFlag", &confirmations)?;
        let state = lua.create_table()?;
        if key == "confirmKind" {
            env.set("LUA_CONFIRM_DEFAULT", 10)?;
            env.set("LUA_CONFIRM_TITLE", 12)?;
            env.set("LUA_CONFIRM_QUIT", 13)?;
            let output = state.clone();
            env.set(
                "openConfirm",
                lua.create_function(move |_, kind: u32| output.set("confirmKind", kind))?,
            )?;
        }
        if key == "screenMode" {
            env.set("g_screenMode", u8::from(!checked))?;
            state.set("screenMode", u8::from(checked))?;
            let cfunc = lua.create_table()?;
            let state_output = state.clone();
            cfunc.set(
                "LegacyGame__lua_NeedProcess",
                lua.create_function(move |_, (key, argument): (String, u8)| {
                    if key != "SCREENMODE" || argument != 0 {
                        return Err(invalid("Unexpected screen mode request"));
                    }
                    state_output.set("screenMode", u8::from(!checked))
                })?,
            )?;
            env.set("LUA_PROCESS_SCREENMODE", "SCREENMODE")?;
            env.set("cfunc", cfunc)?;
        }
        if key == "g_gestureDisable" {
            let menu = lua.create_table()?;
            menu.set("selCursor", -1)?;
            state.set("MenuButton", menu)?;
            for name in ["Page7_SetActive", "DragEnd"] {
                state.set(name, lua.create_function(|_, _: mlua::MultiValue| Ok(()))?)?;
            }
        }
        if key == "selChar" {
            state.set("selCharMax", VOICE_CHARACTERS.len())?;
            state.set("StopTestVoice", lua.create_function(|_, _: Table| Ok(()))?)?;
        }
        if (103..=106).contains(&action) {
            let cfunc = lua.create_table()?;
            cfunc.set(
                "LegacyGame__lua_NeedProcess",
                lua.create_function(|_, (key, mode): (String, u8)| {
                    if key != "ASPECTMODE" || mode > 3 {
                        return Err(invalid("Unexpected aspect mode request"));
                    }
                    Ok(())
                })?,
            )?;
            env.set("cfunc", cfunc)?;
            env.set("LUA_PROCESS_ASPECTMODE", "ASPECTMODE")?;
        }
        if key == "cursor" {
            let buttons = lua.create_table()?;
            env.set("g_hideCursor", 0)?;
            state.set("ButtonP1", buttons)?;
        }
        if matches!(action, 203 | 205) {
            env.set(key, checked)?;
            let page = lua.create_table()?;
            page.set("SkipOptOnOff", lua.create_table()?)?;
            page.set("AutoOptOnOff", lua.create_table()?)?;
            state.set("ButtonP2", page)?;
        }
        state.set(
            "initConfigPage",
            lua.create_function(|_, (state, page, refresh): (Table, u32, bool)| {
                if refresh || !matches!(page, 1..=7) {
                    return Err(invalid("Unsupported page change"));
                }
                state.set("selectedPage", page)
            })?,
        )?;
        state.set(
            "Page1_SetActive",
            lua.create_function(|_, _: Table| Ok(()))?,
        )?;
        state.set(
            "Page2_SetActive",
            lua.create_function(|_, _: Table| Ok(()))?,
        )?;
        state.set(
            "Page3_SetActive",
            lua.create_function(|_, (_, page): (Table, String)| {
                if page != "ConfigPage003" {
                    return Err(invalid("Unexpected voice settings page"));
                }
                Ok(())
            })?,
        )?;
        state.set("DeleteConfigNo", lua.create_function(|_, _: Table| Ok(()))?)?;
        state.set("SliderMoveNo", -1)?;
        state.set(
            "updatePreviewSize",
            lua.create_function(|_, (_, key): (Table, String)| {
                if key != "ConfigPage001" {
                    return Err(invalid("Unexpected preview page"));
                }
                Ok(())
            })?,
        )?;
        for callback in [
            "P1_ButtonJobLU",
            "P2_ButtonJobLU",
            "P3_ButtonJobLU",
            "DataPage_ButtonJobLU",
            "P7_ButtonJobLU",
        ] {
            state.set(
                callback,
                lua.create_function(|_, _: mlua::MultiValue| Ok(()))?,
            )?;
        }
        lua.load(&callback)
            .set_environment(env.clone())
            .set_mode(ChunkMode::Binary)
            .call::<()>((state.clone(), action, "LU", 0, 0))?;
        match key {
            "g_InfoDisableFlag" => confirmations
                .get::<Table>(action - 149)?
                .get::<bool>("flag")
                .map(u32::from),
            "selectedPage" | "selChar" | "screenMode" | "confirmKind" => state.get(key),
            "cursor" => {
                if env.get::<bool>("g_hideCursorOn")? {
                    env.get("g_hideCursor")
                } else {
                    Ok(2)
                }
            }
            "g_allskip"
            | "g_ReadColorChange"
            | "g_selectReleaseSkip"
            | "g_selectReleaseAuto"
            | "g_clickVoice"
            | "g_enablePan"
            | "g_drawSkipIcon"
            | "g_mouseAutoMove"
            | "g_deactiveMode"
            | "g_gestureDisable" => env.get::<bool>(key).map(u32::from),
            _ => env.get(key),
        }
    })()
    .map_err(|e| e.to_string())
}

/// Evaluate the sample's original default-setting callback. The Android host
/// rebuilds its own settings views and applies the returned semantic values.
pub fn settings_defaults(root: &Path) -> Result<Vec<(String, u32)>, String> {
    let config = verified_config(root)?;
    let callback = normalize_environment_function(&config, &[10]).map_err(|e| e.to_string())?;
    let page_key = normalize_environment_function(&config, &[1]).map_err(|e| e.to_string())?;
    let lua = Lua::new_with(StdLib::STRING, LuaOptions::default()).map_err(|e| e.to_string())?;
    (|| -> mlua::Result<Vec<(String, u32)>> {
        let env = lua.create_table()?;
        env.set("pairs", lua.globals().get::<mlua::Function>("pairs")?)?;
        env.set("g_CASTOFF", false)?;
        env.set("g_menuExecute", true)?;
        env.set("g_configPage", 1)?;
        env.set("string", lua.globals().get::<Table>("string")?)?;
        env.set(
            "ConfigGetPageKeyName",
            lua.load(&page_key)
                .set_environment(env.clone())
                .set_mode(ChunkMode::Binary)
                .into_function()?,
        )?;
        let menu = lua.create_table()?;
        menu.set("Config", lua.create_table()?)?;
        env.set("g_Menu", menu)?;
        let confirmations = lua.create_table()?;
        for index in 1..=9 {
            let entry = lua.create_table()?;
            entry.set("flag", true)?;
            confirmations.set(index, entry)?;
        }
        env.set("g_InfoDisableFlag", &confirmations)?;
        let volumes = lua.create_table()?;
        let names: Vec<_> = [
            "bgm",
            "se",
            "systemse",
            "movie",
            "systemVoice",
            "bgv",
            "char",
        ]
        .into_iter()
        .chain(VOICE_CHARACTERS.iter().copied())
        .collect();
        for (index, name) in names.iter().enumerate() {
            let entry = lua.create_table()?;
            entry.set("name", *name)?;
            volumes.set(index + 1, entry)?;
        }
        env.set("g_volume", &volumes)?;
        let gestures = lua.create_table()?;
        env.set("g_gestureFunc", &gestures)?;
        env.set(
            "changeMessageWindow",
            lua.create_function(|_, (id, reset): (i32, bool)| {
                if id != -1 || !reset {
                    return Err(invalid("Unexpected default message window request"));
                }
                Ok(())
            })?,
        )?;
        let cfunc = lua.create_table()?;
        for process in ["ASPECTMODE", "UPDATEBGV", "UPDATEBGMCUT"] {
            env.set(format!("LUA_PROCESS_{process}"), process)?;
        }
        cfunc.set(
            "LegacyGame__lua_NeedProcess",
            lua.create_function(|_, (process, argument): (String, u32)| {
                if !matches!(
                    process.as_str(),
                    "ASPECTMODE" | "UPDATEBGV" | "UPDATEBGMCUT"
                ) || argument != 0
                {
                    return Err(invalid("Unexpected default settings process"));
                }
                Ok(())
            })?,
        )?;
        cfunc.set(
            "LegacyGame__lua_NeedVolumeUpdate",
            lua.create_function(|_, name: String| {
                if !matches!(
                    name.as_str(),
                    "bgm" | "se" | "movie" | "systemse" | "char" | "bgv" | "systemVoice"
                ) {
                    return Err(invalid("Unexpected default volume update"));
                }
                Ok(())
            })?,
        )?;
        env.set("cfunc", cfunc)?;
        lua.load(&callback)
            .set_environment(env.clone())
            .set_mode(ChunkMode::Binary)
            .call::<()>(())?;
        let mut result = Vec::new();
        for key in [
            "g_autospeed",
            "g_msgspeed",
            "g_messagealpha",
            "g_messageWindowType",
            "g_allskip",
            "g_selectReleaseSkip",
            "g_selectReleaseAuto",
            "g_effectSpeed",
            "g_drawSkipIcon",
            "g_mouseAutoMove",
            "g_skipConfirm",
            "g_hideCursor",
            "g_hideCursorOn",
            "g_zoomMode",
            "g_deactiveMode",
            "g_MouseRButton",
            "g_ReadColorChange",
            "g_clickVoice",
            "g_enablePan",
            "g_bgvVoiceMute",
            "g_bgmCutPer",
            "g_sysVoiceChar",
            "g_gestureDisable",
        ] {
            let value = match env.get::<mlua::Value>(key)? {
                mlua::Value::Boolean(value) => u32::from(value),
                mlua::Value::Integer(value) => value as u32,
                mlua::Value::Number(value) => value as u32,
                _ => return Err(invalid("Original default value has an unexpected type")),
            };
            result.push((key.into(), value));
        }
        for index in 1..=4 {
            result.push((format!("gesture.{index}"), gestures.get(index)?));
        }
        for index in 1..=9 {
            result.push((
                format!("confirm.{}", index - 1),
                u32::from(confirmations.get::<Table>(index)?.get::<bool>("flag")?),
            ));
        }
        for (index, name) in names.iter().enumerate() {
            result.push((
                format!("volume.{name}"),
                volumes.get::<Table>(index + 1)?.get("vol")?,
            ));
        }
        Ok(result)
    })()
    .map_err(|e| e.to_string())
}

fn load_data_art(root: &Path, page: u8) -> Result<crate::menu_layers::MenuLayer, String> {
    let resource = match page {
        4 => "Sys_Config_P4.pna",
        5 => "Sys_Config_P5.pna",
        _ => return Err(format!("Unknown data tab {page}")),
    };
    crate::menu_layers::MenuLayer::load(root, "AdvHD.cmv", resource)
}

pub struct GestureArtwork {
    pub background: crate::Frame,
    pub palette: [[i32; 4]; 14],
    pub drops: [[i32; 4]; 4],
    pub icons: Vec<crate::Frame>,
}

pub fn settings_gesture_art(root: &Path) -> Result<GestureArtwork, String> {
    use crate::{menu_layers::MenuLayer, Frame};
    let mut base = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_Base.pna")?;
    let mut page = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_P7.pna")?;
    let mut icon = MenuLayer::load(root, "SysGraphic.arc", "SYS_Arrow.pna")?;
    for index in [83, 84, 85, 86] {
        base.initialize(index, true)?;
    }
    for index in [4, 77, 80, 83, 85, 90, 106] {
        page.initialize(index, true)?;
    }
    let mut palette = [[0; 4]; 14];
    let mut drops = [[0; 4]; 4];
    let mut icons = Vec::new();
    for (index, rect) in palette.iter_mut().enumerate() {
        page.initialize(8 + index, true)?;
        *rect = page.part(8 + index)?.rect;
        icon.initialize(index + 1, false)?;
        icons.push(icon.part(index + 1)?.bitmap());
    }
    for (index, rect) in drops.iter_mut().enumerate() {
        page.initialize(73 + index, true)?;
        *rect = page.part(73 + index)?.rect;
    }
    let mut background = Frame::black(1280, 720);
    base.draw(&mut background);
    page.draw(&mut background);
    Ok(GestureArtwork {
        background,
        palette,
        drops,
        icons,
    })
}

pub fn settings_gesture_assign(
    root: &Path,
    current: [u8; 4],
    before: i8,
    target: u8,
    action: u8,
) -> Result<[u8; 4], String> {
    if !(-1..=4).contains(&before) || before == 0 || !(1..=4).contains(&target) || action > 14 {
        return Err("Unsupported gesture assignment".into());
    }
    let config = verified_config(root)?;
    let callback = normalize_environment_function(&config, &[7, 97]).map_err(|e| e.to_string())?;
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    (|| -> mlua::Result<[u8; 4]> {
        let env = lua.create_table()?;
        let assignments = lua.create_table()?;
        for (index, value) in current.into_iter().enumerate() {
            assignments.set(index + 1, value)?;
        }
        env.set("g_gestureFunc", &assignments)?;
        let state = lua.create_table()?;
        let params = lua.create_table()?;
        params.set("DropNo", action)?;
        params.set("Before", before)?;
        state.set("DropParam", params)?;
        state.set("MenuButton", lua.create_table()?)?;
        state.set(
            "Page7_SetActive",
            lua.create_function(|_, _: Table| Ok(()))?,
        )?;
        state.set(
            "GetIconName",
            lua.create_function(|_, _: mlua::MultiValue| Ok("icon"))?,
        )?;
        state.set(
            "GetIconLay",
            lua.create_function(move |_, _: mlua::MultiValue| Ok(usize::from(action) + 1))?,
        )?;
        let classes = lua.create_table()?;
        let class = lua.create_table()?;
        let layers = lua.create_table()?;
        layers.set(
            "setSubLayerVisible",
            lua.create_function(|_, _: mlua::MultiValue| Ok(()))?,
        )?;
        class.set(
            "create",
            lua.create_function(move |_, _: Table| Ok(layers.clone()))?,
        )?;
        classes.set("lua_Layers", class)?;
        env.set("cclass", classes)?;
        lua.load(&callback)
            .set_environment(env)
            .set_mode(ChunkMode::Binary)
            .call::<()>((state, 750 + u32::from(target)))?;
        Ok([
            assignments.get(1)?,
            assignments.get(2)?,
            assignments.get(3)?,
            assignments.get(4)?,
        ])
    })()
    .map_err(|error| error.to_string())
}

/// Original Shortcut page is a static keyboard/mouse reference, verified in
/// the Win32 sample. Its two PNAP leaves contain the complete page content.
pub fn settings_shortcut_art(root: &Path) -> Result<crate::Frame, String> {
    use crate::menu_layers::MenuLayer;
    verified_config(root)?;
    let mut base = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_Base.pna")?;
    let mut page = MenuLayer::load(root, "AdvHD.cmv", "SYS_Config_P6.pna")?;
    for index in [83, 84, 85, 86] {
        base.initialize(index, true)?;
    }
    for index in [0, 1] {
        page.initialize(index, true)?;
    }
    let mut frame = crate::Frame::black(1280, 720);
    base.draw(&mut frame);
    page.draw(&mut frame);
    Ok(frame)
}

pub fn settings_data_art(root: &Path, page: u8) -> Result<crate::Frame, String> {
    use crate::{menu_layers::MenuLayer, Frame};
    let mut base = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_Base.pna")?;
    let mut data = load_data_art(root, page)?;
    for index in [83, 84, 85, 86] {
        base.initialize(index, true)?;
    }
    for index in 0..10 {
        data.initialize(58 + 8 * index, true)?;
    }
    let mut frame = Frame::black(1280, 720);
    base.draw(&mut frame);
    data.draw(&mut frame);
    Ok(frame)
}

pub fn settings_data_action(
    root: &Path,
    tab: u8,
    page: u8,
    action: u32,
    exists: bool,
) -> Result<[u32; 2], String> {
    if !matches!(tab, 4 | 5)
        || !(1..=if tab == 5 { 10 } else { 9 }).contains(&page)
        || !(matches!(action, 401..=410 | 431..=440))
        || (tab == 4 && action == 410)
        || (tab == 5 && action >= 431 && !exists)
    {
        return Err(format!(
            "Unsupported data action tab={tab} page={page} action={action}"
        ));
    }
    let config = verified_config(root)?;
    let callback = normalize_environment_function(&config, &[7, 80]).map_err(|e| e.to_string())?;
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let request = std::cell::Cell::new(None);
    lua.scope(|scope| {
        let env = lua.create_table()?;
        let state = lua.create_table()?;
        let info = lua.create_table()?;
        info.set("page", page)?;
        env.set("g_dataInfo", &info)?;
        env.set("g_configPage", tab)?;
        env.set("g_DATAPAGEMAX", 10)?;
        env.set("g_saveComment", "")?;
        env.set("LUA_PROCESS_SAVEGAME", "SAVE")?;
        env.set("LUA_CONFIRM_OVERWRITE", 2)?;
        env.set("LUA_CONFIRM_LOAD", 3)?;
        env.set("DATA_MODE_NORMAL", "normal")?;
        env.set("DATA_MODE_QUICK", "quick")?;
        env.set("DATA_MODE_AUTO", "auto")?;
        if page == 10 {
            let quick = lua.create_table()?;
            for index in 1..=5 {
                quick.set(index, index)?;
            }
            env.set("g_quickOrder", quick.clone())?;
            env.set("g_autoOrder", quick)?;
        }
        env.set(
            "ConfigGetPageKeyName",
            lua.create_function(|_, _: u8| Ok("data"))?,
        )?;
        env.set(
            "initThumbnail",
            lua.create_function(|_, _: mlua::MultiValue| Ok(()))?,
        )?;
        env.set(
            "playSystemVoice",
            lua.create_function(|_, _: mlua::MultiValue| Ok(()))?,
        )?;
        env.set(
            "openConfirm",
            scope.create_function(|_, kind: u32| {
                request.set(Some((kind, None)));
                Ok(())
            })?,
        )?;
        let cfunc = lua.create_table()?;
        for name in [
            "CSaveDataManager__lua_IsData",
            "CSaveDataManager__lua_GetEnabled",
        ] {
            cfunc.set(
                name,
                lua.create_function(move |_, (mode, index): (String, u32)| {
                    if mode != "normal"
                        && !(page == 10
                            && matches!(mode.as_str(), "quick" | "auto")
                            && (1..=5).contains(&index))
                    {
                        return Err(invalid("Unexpected data mode"));
                    }
                    Ok(exists)
                })?,
            )?;
        }
        cfunc.set(
            "LegacyGame__lua_NeedProcess",
            scope.create_function(|_, (process, index): (String, u32)| {
                if process != "SAVE" {
                    return Err(invalid("Unexpected data process"));
                }
                request.set(Some((1, Some(index))));
                Ok(())
            })?,
        )?;
        cfunc.set(
            "LegacyGame__lua_SetSaveComment",
            lua.create_function(|_, _: String| Ok(()))?,
        )?;
        cfunc.set(
            "LegacyGame__lua_GetGameState",
            lua.create_function(|_, _: mlua::Value| Ok(false))?,
        )?;
        env.set("cfunc", cfunc)?;
        state.set("MenuInf", lua.create_table()?)?;
        for name in [
            "deleteThumbnail",
            "DataPage_SetActive",
            "SetConfigButtonActive",
        ] {
            state.set(name, lua.create_function(|_, _: mlua::MultiValue| Ok(()))?)?;
        }
        lua.load(&callback)
            .set_environment(env)
            .set_mode(ChunkMode::Binary)
            .call::<()>((state, action, "LU", 0, 0))?;
        let page = info.get::<u32>("page")?;
        if action < 431 {
            Ok([0, page])
        } else {
            let (kind, requested_index) = request
                .get()
                .ok_or_else(|| invalid("Original data action did not request an operation"))?;
            if page == 10 {
                let index = info.get::<u32>("data_no")?;
                return Ok([
                    kind,
                    if index < 5 {
                        201 + index
                    } else if index == 5 {
                        0
                    } else {
                        95 + index
                    },
                ]);
            }
            let index = (page - 1) * 10 + info.get::<u32>("data_no")?;
            if requested_index.is_some_and(|original| original != index + 1) {
                return Err(invalid("Original save index differs from data page"));
            }
            Ok([kind, index + 1])
        }
    })
    .map_err(|error| error.to_string())
}
pub fn settings_delete_action(
    root: &Path,
    tab: u8,
    page: u8,
    action: u32,
    editing: bool,
    marked: &[u32],
) -> Result<Vec<u32>, String> {
    if !matches!(tab, 4 | 5)
        || !(1..=9).contains(&page)
        || !matches!(action, 450..=459 | 470..=479 | 495..=498)
        || (action == 495) == editing
        || marked.iter().any(|index| !(1..=90).contains(index))
    {
        return Err(format!(
            "Unsupported delete action page={page} action={action}"
        ));
    }
    let config = verified_config(root)?;
    let prototype = if action == 498 { 81 } else { 80 };
    let callback =
        normalize_environment_function(&config, &[7, prototype]).map_err(|e| e.to_string())?;
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let cancel = normalize_environment_function(&config, &[7, 82]).map_err(|e| e.to_string())?;
    let confirm = std::cell::Cell::new(false);
    let deleted = RefCell::new(Vec::<u32>::new());
    lua.scope(|scope| {
        let env = lua.create_table()?;
        let state = lua.create_table()?;
        let info = lua.create_table()?;
        info.set("page", page)?;
        env.set("g_dataInfo", info)?;
        env.set("g_configPage", tab)?;
        env.set(
            "ConfigGetPageKeyName",
            lua.create_function(|_, _: mlua::Value| Ok("data"))?,
        )?;
        env.set(
            "initThumbnail",
            lua.create_function(|_, _: mlua::MultiValue| Ok(()))?,
        )?;
        for name in ["deleteThumbnail", "DataPage_SetActive"] {
            state.set(name, lua.create_function(|_, _: mlua::MultiValue| Ok(()))?)?;
        }
        let entries = lua.create_table()?;
        for index in marked {
            entries.set(*index, true)?;
        }
        state.set("DeleteSaveData", &entries)?;
        state.set("DeleteSaveCount", marked.len())?;
        state.set("UseDataEdit", true)?;
        state.set("EditFlag", editing)?;
        state.set(
            "EditCancel",
            lua.load(&cancel)
                .set_environment(env.clone())
                .set_mode(ChunkMode::Binary)
                .into_function()?,
        )?;
        env.set("LUA_CONFIRM_DELETEGAME", 1)?;
        env.set(
            "openConfirm",
            scope.create_function(|_, kind: u32| {
                confirm.set(kind == 1);
                Ok(())
            })?,
        )?;
        let sort = lua.create_table()?;
        sort.set(
            "Toggle",
            scope.create_function(|_, (_, index): (Table, u32)| {
                deleted.borrow_mut().push(index);
                Ok(())
            })?,
        )?;
        sort.set("DeleteData", lua.create_function(|_, _: Table| Ok(()))?)?;
        env.set("g_sortData", sort)?;
        env.set("pairs", lua.globals().get::<mlua::Function>("pairs")?)?;
        env.set(
            "playSystemVoice",
            lua.create_function(|_, _: mlua::Value| Ok(()))?,
        )?;
        let function = lua
            .load(&callback)
            .set_environment(env)
            .set_mode(ChunkMode::Binary)
            .into_function()?;
        if action == 498 {
            function.call::<()>(state)?;
            return Ok(deleted.borrow().clone());
        }
        function.call::<()>((&state, action, "LU", 0, 0))?;
        let mut result = vec![
            u32::from(state.get::<bool>("EditFlag")?),
            u32::from(confirm.get()),
        ];
        if let Some(entries) = state.get::<Option<Table>>("DeleteSaveData")? {
            for pair in entries.pairs::<u32, bool>() {
                let (index, enabled) = pair?;
                if enabled {
                    result.push(index);
                }
            }
        }
        Ok(result)
    })
    .map_err(|e| e.to_string())
}
fn p1_preview(
    config: &[u8],
    page: &mut crate::menu_layers::MenuLayer,
    has_resume: bool,
) -> Result<Vec<crate::menu_layers::MenuPart>, String> {
    use std::collections::BTreeMap;
    let prototype = normalize_environment_function(config, &[7, 29]).map_err(|e| e.to_string())?;
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let source = RefCell::new(page);
    let refs = RefCell::new(BTreeMap::new());
    lua.scope(|scope| {
        let env = lua.create_table()?;
        env.set("g_menuExecute", true)?;
        env.set("g_TrialFlag", 0)?;
        env.set("g_GameType", 1)?;
        env.set("LUA_PARAM_SIZE", "SIZE")?;
        env.set("LUA_PARAM_POS", "POS")?;
        env.set("LUA_STATE_ENABLELOAD", "ENABLELOAD")?;
        env.set("pairs", lua.globals().get::<mlua::Function>("pairs")?)?;
        let cfunc = lua.create_table()?;
        cfunc.set(
            "CSaveDataManager__lua_IsResume",
            lua.create_function(move |_, ()| Ok(has_resume))?,
        )?;
        cfunc.set(
            "LegacyGame__lua_GetGameState",
            lua.create_function(move |_, key: String| {
                if key != "ENABLELOAD" {
                    return Err(invalid("Unexpected preview game state"));
                }
                Ok(has_resume)
            })?,
        )?;
        env.set("cfunc", cfunc)?;
        let layers = lua.create_table()?;
        layers.set(
            "getScreenAspect",
            lua.create_function(|_, _: mlua::MultiValue| Ok((16, 9, 1280, 720)))?,
        )?;
        layers.set(
            "initSubLayer",
            scope.create_function(
                |_, (_, group, key, index, visible): (Table, String, String, usize, u8)| {
                    if (group.as_str(), key.as_str(), index, visible)
                        != ("configBase", "ConfigPage001", 51, 1)
                    {
                        return Err(invalid("Unexpected P1 preview initialization"));
                    }
                    source
                        .borrow_mut()
                        .initialize(index, true)
                        .map_err(mlua::Error::RuntimeError)
                },
            )?,
        )?;
        layers.set(
            "getSubLayerParam",
            scope.create_function(
                |_,
                 (_, group, key, index, param, _, _, _, _): (
                    Table,
                    String,
                    String,
                    usize,
                    String,
                    f32,
                    f32,
                    f32,
                    f32,
                )| {
                    if (group.as_str(), key.as_str()) != ("configBase", "ConfigPage001") {
                        return Err(invalid("Unexpected P1 preview source"));
                    }
                    let [x, y, w, h] = source
                        .borrow()
                        .part(index)
                        .map_err(mlua::Error::RuntimeError)?
                        .rect;
                    match param.as_str() {
                        "POS" => Ok((x, y, 0, 0)),
                        "SIZE" => Ok((w, h, 0, 0)),
                        _ => Err(invalid("Unexpected P1 preview query")),
                    }
                },
            )?,
        )?;
        layers.set(
            "insertPNARefLayer",
            scope.create_function(
                |_,
                 (_, group, dest, key, index, visible): (
                    Table,
                    String,
                    String,
                    String,
                    usize,
                    u8,
                )| {
                    if (group.as_str(), key.as_str(), visible) != ("configBase", "ConfigPage001", 1)
                    {
                        return Err(invalid("Unexpected P1 reference parameters"));
                    }
                    let mut source = source.borrow_mut();
                    source
                        .initialize(index, false)
                        .map_err(mlua::Error::RuntimeError)?;
                    let reference = source
                        .reference(index, true)
                        .map_err(mlua::Error::RuntimeError)?;
                    refs.borrow_mut().insert(dest, reference);
                    Ok(true)
                },
            )?,
        )?;
        layers.set(
            "setParam",
            scope.create_function(
                |_,
                 (_, group, dest, kind, x, y, z, w): (
                    Table,
                    String,
                    String,
                    String,
                    i32,
                    i32,
                    i32,
                    i32,
                )| {
                    if (group.as_str(), kind.as_str(), z, w) != ("configBase", "POS", 0, 0) {
                        return Err(invalid("Unexpected P1 reference transform"));
                    }
                    refs.borrow_mut()
                        .get_mut(&dest)
                        .ok_or_else(|| invalid("P1 reference is missing"))?
                        .rect[..2]
                        .copy_from_slice(&[x, y]);
                    Ok(())
                },
            )?,
        )?;
        let layer_class = lua.create_table()?;
        layer_class.set(
            "create",
            lua.create_function(move |_, _: Table| Ok(layers.clone()))?,
        )?;
        let classes = lua.create_table()?;
        classes.set("lua_Layers", layer_class)?;
        env.set("cclass", classes)?;
        let menu = lua.create_table()?;
        menu.set("initConfigP1_BBase", 51)?;
        let sample = lua.create_table()?;
        for (name, index) in [
            ("BaseStd", 48),
            ("Logo", 29),
            ("ComMenu", 33),
            ("LoadDef", 36),
            ("LoadDis", 37),
            ("ContDef", 40),
            ("ContDis", 41),
            ("GalleryDef", 44),
            ("GalleryDis", 45),
        ] {
            sample.set(name, index)?;
        }
        menu.set("P1TitleSample", sample)?;
        lua.load(&prototype)
            .set_environment(env)
            .set_mode(ChunkMode::Binary)
            .call::<()>((menu, "ConfigPage001"))
    })
    .map_err(|e| e.to_string())?;
    let mut refs = refs.into_inner();
    [1, 2, 3, 4, 5, 7]
        .into_iter()
        .map(|index| {
            refs.remove(&format!("preview{index}"))
                .ok_or_else(|| format!("Missing P1 preview layer {index}"))
        })
        .collect()
}

const VOLUME_SLIDERS: &[(u32, &str, &str, [usize; 5])] = &[
    (320, "SL_CharVol", "personal", [297, 298, 293, 302, 290]),
    (308, "SL_MasterVol", "master", [17, 16, 11, 20, 5]),
    (310, "SL_BgmVol", "bgm", [39, 38, 33, 42, 27]),
    (312, "SL_SeVol", "se", [66, 65, 60, 69, 49]),
    (324, "SL_SysSeVol", "systemse", [88, 87, 82, 91, 76]),
    (314, "SL_MovieVol", "movie", [130, 131, 126, 135, 121]),
    (316, "SL_VoiceVol", "char", [157, 158, 153, 162, 142]),
    (318, "SL_VoiceBgmVol", "bgm-cut", [179, 180, 175, 184, 169]),
    (
        326,
        "SL_SysVoiceVol",
        "systemVoice",
        [108, 109, 104, 113, 98],
    ),
];

pub struct VolumeScreen {
    pub background: crate::Frame,
    pub sliders: Vec<VolumeSlider>,
}
pub struct VolumeSlider {
    pub action: u32,
    pub hit: [i32; 4],
    pub travel: [i32; 4],
    pub knob: ([i32; 4], crate::Frame),
}

pub fn settings_volume_screen(root: &Path, character: u8) -> Result<VolumeScreen, String> {
    use crate::{menu_layers::MenuLayer, Frame};
    let mut base = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_Base.pna")?;
    let mut page = MenuLayer::load(root, "AdvHD.cmv", "Sys_Config_P3.pna")?;
    for index in [83, 84, 85, 86] {
        base.initialize(index, true)?;
    }
    for index in [197, 211] {
        page.initialize(index, true)?;
    }
    if !(1..=VOICE_CHARACTERS.len() as u8).contains(&character) {
        return Err(format!("Unsupported voice character {character}"));
    }
    page.initialize(318 - usize::from(character), true)?;
    let mut sliders = Vec::new();
    for &(action, _, _, [hit, travel, knob, bar, label]) in VOLUME_SLIDERS {
        for index in [hit, travel, knob] {
            page.initialize(index, false)?;
        }
        page.initialize(bar, true)?;
        if label == 49 {
            // The verified translation replaces this label with a wider PNG.
            if page.initialize(label, true).is_err() {
                page.initialize_replaced_art(label, [120, 25])?;
            }
        } else if action != 320 {
            page.initialize(label, true)?;
        }
        let knob = page.part(knob)?;
        sliders.push(VolumeSlider {
            action,
            hit: page.part(hit)?.rect,
            travel: page.part(travel)?.rect,
            knob: (knob.rect, knob.bitmap()),
        });
    }
    let mut background = Frame::black(1280, 720);
    base.draw(&mut background);
    page.draw(&mut background);
    Ok(VolumeScreen {
        background,
        sliders,
    })
}

pub fn settings_volume_action(
    root: &Path,
    action: u32,
    percent: u8,
    character: u8,
) -> Result<u32, String> {
    if percent > 100 {
        return Err("Volume exceeds original slider range".into());
    }
    let &(_, slider_key, mut channel, _) = VOLUME_SLIDERS
        .iter()
        .find(|&&(id, ..)| id == action)
        .ok_or("Unsupported volume slider")?;
    if action == 320 {
        channel = VOICE_CHARACTERS
            .get(usize::from(character.wrapping_sub(1)))
            .copied()
            .ok_or("Unsupported voice character")?;
    }
    let config = verified_config(root)?;
    let callback = normalize_environment_function(&config, &[7, 54]).map_err(|e| e.to_string())?;
    let page_key = normalize_environment_function(&config, &[1]).map_err(|e| e.to_string())?;
    let lua = Lua::new_with(StdLib::STRING, LuaOptions::default()).map_err(|e| e.to_string())?;
    let mixer_output = std::cell::Cell::new(None);
    let channel_updated = std::cell::Cell::new(false);
    lua.scope(|scope| {
        let env = lua.create_table()?;
        if channel == "char" || action == 320 {
            // The host applies the common voice value to its dialogue tracks.
            // Per-character and mapped BGV gains require their own state.
            env.set("pairs", lua.globals().get::<mlua::Function>("pairs")?)?;
            env.set("g_BgvKeyToVolkey", lua.create_table()?)?;
        }
        env.set("string", lua.globals().get::<Table>("string")?)?;
        env.set(
            "ConfigGetPageKeyName",
            lua.load(&page_key)
                .set_environment(env.clone())
                .set_mode(ChunkMode::Binary)
                .into_function()?,
        )?;
        let mixer = lua.create_table()?;
        mixer.set(
            "getMasterMute",
            lua.create_function(|_, _: Table| Ok(false))?,
        )?;
        mixer.set(
            "setMasterVolume",
            scope.create_function(|_, (_, value): (Table, u32)| {
                mixer_output.set(Some(value));
                Ok(())
            })?,
        )?;
        env.set("g_mixer", mixer)?;
        let volumes = lua.create_table()?;
        let entry = lua.create_table()?;
        entry.set("name", channel)?;
        volumes.set(1, &entry)?;
        env.set("g_volume", volumes)?;
        env.set(
            "getSoundIndex",
            lua.create_function(move |_, key: String| {
                if key != channel {
                    return Err(invalid("Unexpected volume channel"));
                }
                Ok(1)
            })?,
        )?;
        let functions = lua.create_table()?;
        env.set("LUA_PROCESS_UPDATEBGMCUT", "UPDATEBGMCUT")?;
        functions.set(
            "LegacyGame__lua_NeedProcess",
            scope.create_function(|_, (process, argument): (String, u32)| {
                if channel != "bgm-cut" || process != "UPDATEBGMCUT" || argument != 0 {
                    return Err(invalid("Unexpected sound settings process"));
                }
                channel_updated.set(true);
                Ok(())
            })?,
        )?;
        functions.set(
            "LegacyGame__lua_NeedVolumeUpdate",
            scope.create_function(|_, key: String| {
                if key != channel {
                    return Err(invalid("Unexpected volume update"));
                }
                channel_updated.set(true);
                Ok(())
            })?,
        )?;
        env.set("cfunc", functions)?;
        let state = lua.create_table()?;
        let slider = lua.create_table()?;
        slider.set(
            "bt_GetParamX",
            lua.create_function(move |_, _: Table| Ok(percent))?,
        )?;
        slider.set(
            "bt_SetParamX",
            lua.create_function(move |_, (_, value): (Table, u8)| {
                if value != percent {
                    return Err(invalid("Unexpected volume slider position"));
                }
                Ok(())
            })?,
        )?;
        let buttons = lua.create_table()?;
        buttons.set(slider_key, slider)?;
        if channel == "se" {
            // This layout has a separate system SE slider, so the original
            // callback leaves system SE volume unchanged.
            buttons.set("SL_SysSeVol", lua.create_table()?)?;
        }
        if channel == "char" {
            buttons.set("SL_SysVoiceVol", lua.create_table()?)?;
        }
        state.set("ButtonP3", buttons)?;
        state.set("SliderMoveNo", action)?;
        if action == 320 {
            state.set("selChar", character)?;
            state.set(
                "getPersonalIndex",
                lua.create_function(|_, _: Table| Ok(1))?,
            )?;
            state.set(
                "SetTestVoiceVol",
                lua.create_function(|_, (_, _, _): (Table, u8, u32)| Ok(()))?,
            )?;
        }
        state.set(
            "SetTestSeVol",
            lua.create_function(|_, (_, volume): (Table, u32)| {
                if volume > 1000 {
                    return Err(invalid("Unexpected SE test volume"));
                }
                Ok(())
            })?,
        )?;
        state.set(
            "Page3_SetActive",
            lua.create_function(|_, (_, page): (Table, String)| {
                if page != "ConfigPage003" {
                    return Err(invalid("Unexpected sound settings page"));
                }
                Ok(())
            })?,
        )?;
        state.set("DeleteConfigNo", lua.create_function(|_, _: Table| Ok(()))?)?;
        lua.load(&callback)
            .set_environment(env.clone())
            .set_mode(ChunkMode::Binary)
            .call::<()>((state, 0, "LU", 0, 0))?;
        if channel == "master" {
            mixer_output
                .get()
                .map(|v| v * 10)
                .ok_or_else(|| invalid("Original callback did not update master volume"))
        } else if channel_updated.get() && channel == "bgm-cut" {
            Ok(env.get::<u32>("g_bgmCutPer")? * 10)
        } else if channel_updated.get() {
            entry.get::<u32>("vol")
        } else {
            Err(invalid("Original callback did not update channel volume"))
        }
    })
    .map_err(|e| e.to_string())
}

pub fn scene_effect_rate(mode: u8) -> f64 {
    match mode {
        1 => 0.33,
        2 => 1e-6,
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires legally supplied AdvHD.cmv"]
    fn real_data_page_callback_indices() {
        use super::{settings_action, settings_data_action, settings_delete_action};
        let archive = std::env::var_os("ADVHD_ARCHIVE_PATH").unwrap();
        let root = std::path::Path::new(&archive).parent().unwrap();
        assert_eq!(settings_action(root, 112, false).unwrap(), 1);
        assert_eq!(settings_action(root, 113, true).unwrap(), 0);
        assert_eq!(settings_action(root, 6, false).unwrap(), 6);
        let shortcut = super::settings_shortcut_art(root).unwrap();
        assert_eq!((shortcut.width, shortcut.height), (1280, 720));
        assert!(shortcut.argb.iter().any(|p| *p as u32 != 0xff000000));
        for action in [10, 12, 13] {
            assert_eq!(settings_action(root, action, false).unwrap(), action);
        }
        let defaults: std::collections::BTreeMap<_, _> = super::settings_defaults(root)
            .unwrap()
            .into_iter()
            .collect();
        assert_eq!(defaults["g_clickVoice"], 0);
        assert_eq!(defaults["g_messagealpha"], 80);
        assert_eq!(defaults["volume.bgm"], 500);
        assert_eq!(defaults["volume.charHIN"], 800);
        assert_eq!(defaults["gesture.1"], 6);
        for action in 150..=158 {
            assert_eq!(settings_action(root, action, false).unwrap(), 1);
            assert_eq!(settings_action(root, action, true).unwrap(), 0);
        }
        assert_eq!(settings_action(root, 303, false).unwrap(), 1);
        assert_eq!(settings_action(root, 304, true).unwrap(), 0);
        assert_eq!(settings_action(root, 121, false).unwrap(), 1);
        assert_eq!(settings_action(root, 122, true).unwrap(), 0);
        assert_eq!(
            settings_data_action(root, 4, 2, 440, false).unwrap(),
            [1, 20]
        );
        assert_eq!(
            settings_data_action(root, 4, 2, 440, true).unwrap(),
            [2, 20]
        );
        for index in 0..5 {
            assert_eq!(
                settings_data_action(root, 5, 10, 431 + index, true).unwrap(),
                [3, 201 + index]
            );
        }
        assert_eq!(
            settings_data_action(root, 5, 10, 437, true).unwrap(),
            [3, 101]
        );
        assert_eq!(
            settings_delete_action(root, 5, 2, 495, false, &[]).unwrap(),
            [1, 0]
        );
        assert_eq!(
            settings_delete_action(root, 5, 2, 459, true, &[]).unwrap(),
            [1, 0, 20]
        );
        assert_eq!(
            settings_delete_action(root, 5, 2, 479, true, &[20]).unwrap(),
            [1, 0]
        );
        assert_eq!(
            settings_delete_action(root, 5, 2, 497, true, &[20]).unwrap(),
            [0, 0]
        );
        assert_eq!(
            settings_delete_action(root, 5, 2, 496, true, &[20]).unwrap(),
            [1, 1, 20]
        );
        assert_eq!(
            settings_delete_action(root, 5, 2, 498, true, &[20]).unwrap(),
            [20]
        );
    }
}
