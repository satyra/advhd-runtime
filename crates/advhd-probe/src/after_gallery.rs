//! Verified AFTER character selection from the original LegacyGame.lua root.140.
//! This module describes original menu effects and a WS2 launch plan; it does not
//! execute a story, clear a live VM, or substitute the opening-scene probe.
use crate::{gallery::GalleryButton, read_streamed_resource};
use advhd_script::lua53::normalize_environment_function;
use mlua::{ChunkMode, Function, Lua, LuaOptions, StdLib, Table};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, path::Path};

const LEGACY_SHA: &str = "9bbe3bc337e2f403787a4b674b121386e7780805da20f500ede54af400ed54ba";

/// Merge the host's resource-identity-matched legacy ANNA completion evidence.
/// That legacy value was captured from the original VM's permanent flag 1008;
/// absence of evidence never revokes an already unlocked permanent flag.
pub fn merge_legacy_anna_completion(flags: &mut BTreeSet<u16>, completed: bool) {
    if completed {
        flags.insert(1008);
    }
}

#[derive(Debug)]
pub struct AfterGalleryMetadata {
    pub buttons: Vec<GalleryButton>,
    pub enabled: Vec<i32>,
    pub visible_children: Vec<i32>,
    pub transition_ms: u32,
    /// Original MenuEffectStart's final parameter: 0 outside a menu, 1 inside.
    pub transition_mode: i32,
    pub initial_variable99: i32,
}

#[derive(Debug, Clone, Copy)]
pub enum AfterGalleryInput {
    LeftRelease,
    RightRelease,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterGalleryAction {
    Start(u8),
    Back,
    Title,
    ConfirmQuit,
    None,
}

#[derive(Debug)]
pub struct AfterGalleryOutcome {
    pub action: AfterGalleryAction,
    pub variable99: Option<i32>,
    pub close_transition_ms: Option<u32>,
    pub stop_system_bgm_ms: Option<u32>,
    /// Original SetGameState(DISABLEDATA) is called only if it is currently true.
    pub toggle_disable_data: bool,
    pub restore_system_snapshot: bool,
    pub play_cancel_sound: bool,
    pub menu_enabled: bool,
    pub menu_execute: bool,
    /// Closed menus issue GAME_UNPAUSED,0 in MenuEffectEndJob, after their effect.
    pub unpause_after_effect: bool,
}

#[derive(Debug, Clone)]
pub struct AfterGalleryLaunchPlan {
    pub selection: u8,
    pub script_archive: &'static str,
    pub script_resource: &'static str,
    pub entry_pc: usize,
    pub clear_flags: std::ops::Range<usize>,
    pub clear_numbers: std::ops::Range<usize>,
    /// Mainmenu opcodes 0x0E and 0x0D, including all original operands.
    pub reset_instructions: [u8; 15],
    /// Original mainmenu segment: clear *, WHITE.PNG, FD, stop bgm, transition.
    pub prelude: Vec<u8>,
}

fn verified(root: &Path) -> Result<Vec<u8>, String> {
    let (bytes, _) = read_streamed_resource(&root.join("Script.arc"), "LegacyGame.lua")
        .map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&bytes)) != LEGACY_SHA {
        return Err("Unsupported LegacyGame.lua for AFTER (root.140)".into());
    }
    Ok(bytes)
}

fn function(lua: &Lua, bytes: &[u8], path: &[usize]) -> Result<Function, String> {
    let normalized = normalize_environment_function(bytes, path).map_err(|e| e.to_string())?;
    lua.load(&normalized)
        .set_mode(ChunkMode::Binary)
        .set_environment(lua.globals())
        .into_function()
        .map_err(|e| e.to_string())
}

/// `flags` are exactly the permanent unlock flags 1008..=1012, in order.
/// The sample mainmenu calls openCharSelect with music argument 0, preserving BGM.
pub fn after_gallery_metadata(
    root: &Path,
    flags: [bool; 5],
    menu_already_open: bool,
) -> Result<AfterGalleryMetadata, String> {
    let bytes = verified(root)?;
    let lua = Lua::new_with(StdLib::TABLE | StdLib::STRING, LuaOptions::default())
        .map_err(|e| e.to_string())?;
    let env = lua.globals();
    let flags_table = lua.create_table().map_err(|e| e.to_string())?;
    for (i, value) in flags.into_iter().enumerate() {
        flags_table
            .set(1008 + i, value)
            .map_err(|e| e.to_string())?;
    }
    env.set("flags", flags_table).map_err(|e| e.to_string())?;
    env.set("g_menuExecute", menu_already_open)
        .map_err(|e| e.to_string())?;
    lua.load(r#"
      calls={};active={};visible={};vars={}
      function empty()end
      LUA_PROCESS_GAME_PAUSED='GAME_PAUSED'
      cclass={lua_Layers={create=function()return {
        initSubLayer=function(self,set,layer,index,enabled)if enabled==1 then visible[#visible+1]=index end end,
        setSnap=empty,copySnap=empty}end}}
      cfunc={LegacyGame__lua_GetFlag=function(key)return flags[key] end,
        LegacyGame__lua_SetVariable=function(key,value)vars[key]=value end,
        LegacyGame__lua_NeedProcess=function(kind,value)pause={kind,value}end}
      g_Menu={CharSelect={}}
      Menu={new=function(name)return {MenuInf={SetName=name},MenuButtonData={},
        MenuInit=function()return true end,
        MenuButtonSet=function(self,t,key,kind,layer,hit,normal,focused,selected,disabled,action,right,priority)
          calls[#calls+1]={key,layer,kind,hit,normal,focused,disabled,selected,action,right,priority}
          active[action]=0;t[key]={bt_SetActive=function(self,state)active[action]=state end}
        end,MenuButtonInit=empty,
        MenuEffectStart=function(self,duration,zero,mode)transition={duration,zero,mode}end}end}
    "#).exec().map_err(|e| e.to_string())?;
    function(&lua, &bytes, &[140])?
        .call::<()>((0, 0))
        .map_err(|e| e.to_string())?;
    let rows: Table = env.get("calls").map_err(|e| e.to_string())?;
    let active: Table = env.get("active").map_err(|e| e.to_string())?;
    let mut buttons = Vec::new();
    let mut enabled = Vec::new();
    for row in rows.sequence_values::<Table>() {
        let row = row.map_err(|e| e.to_string())?;
        let get = |n| row.get::<i32>(n).map_err(|e| e.to_string());
        let action = get(9)?;
        if active.get::<i32>(action).map_err(|e| e.to_string())? == 0 {
            enabled.push(action);
        }
        buttons.push(GalleryButton {
            key: row.get(1).map_err(|e| e.to_string())?,
            layer: row.get(2).map_err(|e| e.to_string())?,
            resource: "Sys_AfterSelect.pna".into(),
            archive: "SysGraphic.arc".into(),
            kind: get(3)?,
            hit: get(4)?,
            normal: get(5)?,
            focused: get(6)?,
            disabled: get(7)?,
            selected: get(8)?,
            action,
            right_action: get(10)?,
            priority: get(11)?,
            offset: [0, 0],
        });
    }
    let transition: Table = env.get("transition").map_err(|e| e.to_string())?;
    let vars: Table = env.get("vars").map_err(|e| e.to_string())?;
    let visible: Table = env.get("visible").map_err(|e| e.to_string())?;
    Ok(AfterGalleryMetadata {
        buttons,
        enabled,
        visible_children: visible
            .sequence_values()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?,
        transition_ms: transition.get(1).map_err(|e| e.to_string())?,
        transition_mode: transition.get(3).map_err(|e| e.to_string())?,
        initial_variable99: vars.get(99).map_err(|e| e.to_string())?,
    })
}

/// Dispatch only an enabled, hit-tested button, or action 0 for empty background.
/// This executes the original release callback; it does not change the host VM.
pub fn after_gallery_action(
    root: &Path,
    action: i32,
    input: AfterGalleryInput,
    mouse_enabled: bool,
    disable_data: bool,
) -> Result<AfterGalleryOutcome, String> {
    if !matches!(action, -2..=5 | 999) {
        return Err(format!(
            "Unverified AFTER action {action} at LegacyGame.lua root.140.1"
        ));
    }
    let bytes = verified(root)?;
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let env = lua.globals();
    env.set("mouse_enabled", mouse_enabled)
        .map_err(|e| e.to_string())?;
    env.set("disable_data", disable_data)
        .map_err(|e| e.to_string())?;
    lua.load(r#"
      function empty()end
      g_menuExecute=true;toggle=false;restore=false;cancel=false;quit=false
      LUA_STATE_DISABLEDATA='DISABLEDATA';LUA_CONFIRM_QUIT='QUIT'
      g_SysSEName={cancel='SYS02.ogg'}
      function openConfirm(kind)quit=true end
      cclass={lua_Layers={create=function()return {removeSnap=empty,
        rtSnap=function()restore=true end}end},
        lua_Sounds={new=function()return {BgmStop=function(self,key,time)stop=time end,delete=empty}end}}
      cfunc={LegacyGame__lua_SetVariable=function(key,value)if key~=99 then error('Unexpected AFTER variable')end;destination=value end,
        LegacyGame__lua_GetGameState=function()return disable_data end,
        LegacyGame__lua_SetGameState=function()toggle=true end}
      menu={MenuInf={enabled=true,effect=false},
        MenuEffectEnd=function(self,time)close=time end,
        GetMenuMouseEnable=function()return mouse_enabled end,
        SystemSePlay=function(self,key)cancel=true end}
    "#).exec().map_err(|e| e.to_string())?;
    let menu: Table = env.get("menu").map_err(|e| e.to_string())?;
    let event = match input {
        AfterGalleryInput::LeftRelease => "LU",
        AfterGalleryInput::RightRelease => "RU",
    };
    function(&lua, &bytes, &[140, 1])?
        .call::<()>((menu.clone(), action, event))
        .map_err(|e| e.to_string())?;
    let destination: Option<i32> = env.get("destination").map_err(|e| e.to_string())?;
    let quit: bool = env.get("quit").map_err(|e| e.to_string())?;
    let result = match (quit, destination) {
        (true, _) => AfterGalleryAction::ConfirmQuit,
        (_, Some(index @ 1..=5)) => AfterGalleryAction::Start(index as u8),
        (_, Some(-1)) => AfterGalleryAction::Back,
        (_, Some(-2)) => AfterGalleryAction::Title,
        (_, None) => AfterGalleryAction::None,
        _ => return Err(format!("Unverified AFTER destination {destination:?}")),
    };
    let menu_inf: Table = menu.get("MenuInf").map_err(|e| e.to_string())?;
    let menu_enabled: bool = menu_inf.get("enabled").map_err(|e| e.to_string())?;
    Ok(AfterGalleryOutcome {
        action: result,
        variable99: destination,
        close_transition_ms: env.get("close").map_err(|e| e.to_string())?,
        stop_system_bgm_ms: env.get("stop").map_err(|e| e.to_string())?,
        toggle_disable_data: env.get("toggle").map_err(|e| e.to_string())?,
        restore_system_snapshot: env.get("restore").map_err(|e| e.to_string())?,
        play_cancel_sound: env.get("cancel").map_err(|e| e.to_string())?,
        menu_execute: env.get("g_menuExecute").map_err(|e| e.to_string())?,
        menu_enabled,
        unpause_after_effect: !menu_enabled,
    })
}

/// Build the original mainmenu launch contract. It is a plan, not story playback.
pub fn after_gallery_launch_plan(
    root: &Path,
    selection: u8,
) -> Result<AfterGalleryLaunchPlan, String> {
    verified(root)?;
    let (resource, sha) = match selection {
        1 => (
            "anna_1_12.ws2",
            "04c395f97f3d7e57be4003fe69ace84998c755cda7bdd2f27db68b082b47f42c",
        ),
        2 => (
            "iyo_14.ws2",
            "8a2038d5eaa17c6d5784e8aa01d5e7f6f81f2fa02da65c6be07454cf62dd6c5f",
        ),
        3 => (
            "claire_13.ws2",
            "7ee17eba318401e288cfaab0403f70f6202b695ea4c82a4be1ff144e7347d5a9",
        ),
        4 => (
            "riri_16.ws2",
            "f87c904eaa9c4047f5be1463ce418cb1d2ac1fd23e12232717f8e75db1818470",
        ),
        5 => (
            "grand_1_15.ws2",
            "c9efd9d40c6c4f2bed72d518079ae160b76f1c8a1bc7b66ff41a2fd522f2f4a8",
        ),
        _ => return Err(format!("Unverified AFTER selection {selection}")),
    };
    let (script, _) =
        read_streamed_resource(&root.join("Rio1.arc"), resource).map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&script)) != sha {
        return Err(format!("Unsupported AFTER story sample {resource}"));
    }
    let (raw_main, _) =
        read_streamed_resource(&root.join("Rio.arc"), "mainmenu.ws2").map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&raw_main))
        != "e8c77b9914d2a4352f13c083485ca82846a7f833ba329b45e175a1eff4cc0945"
    {
        return Err("Unsupported mainmenu.ws2 for AFTER".into());
    }
    let main: Vec<u8> = raw_main[..raw_main.len() - 8]
        .iter()
        .map(|b| b.rotate_right(2))
        .collect();
    Ok(AfterGalleryLaunchPlan {
        selection,
        script_archive: "Rio1.arc",
        script_resource: resource,
        entry_pc: 0,
        clear_flags: 0..1000,
        clear_numbers: 0..200,
        reset_instructions: [0x0e, 0, 0, 0xe8, 3, 0, 0x0d, 0, 0, 0xc8, 0, 0, 0, 0, 0],
        prelude: main[0x556..0x583].to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_anna_completion_only_merges_verified_unlock() {
        let mut flags = BTreeSet::from([1009, 1012, 1500]);
        let original = flags.clone();
        merge_legacy_anna_completion(&mut flags, false);
        assert_eq!(flags, original);
        merge_legacy_anna_completion(&mut flags, true);
        assert_eq!(flags, BTreeSet::from([1008, 1009, 1012, 1500]));
        merge_legacy_anna_completion(&mut flags, false);
        assert!(flags.contains(&1008));
        merge_legacy_anna_completion(&mut flags, true);
        assert_eq!(flags, BTreeSet::from([1008, 1009, 1012, 1500]));
    }

    #[test]
    #[ignore = "requires original licensed Script.arc, Rio.arc and Rio1.arc"]
    fn original_after_contract() {
        let archive = std::env::var_os("ADVHD_ARCHIVE_PATH").unwrap();
        let root = Path::new(&archive).parent().unwrap();
        for mask in 0..32 {
            let flags = std::array::from_fn(|i| mask & (1 << i) != 0);
            let meta = after_gallery_metadata(root, flags, true).unwrap();
            assert_eq!(meta.buttons.len(), 8);
            assert_eq!(meta.visible_children, [1, 45]);
            assert_eq!(meta.transition_ms, 300);
            assert_eq!(meta.transition_mode, 1);
            assert_eq!(meta.initial_variable99, -1);
            for index in 1..=5 {
                assert_eq!(meta.enabled.contains(&index), flags[index as usize - 1]);
            }
        }
        for index in 1..=5 {
            let result =
                after_gallery_action(root, index, AfterGalleryInput::LeftRelease, true, true)
                    .unwrap();
            assert_eq!(result.action, AfterGalleryAction::Start(index as u8));
            assert_eq!(result.variable99, Some(index));
            assert_eq!(result.stop_system_bgm_ms, Some(500));
            assert_eq!(result.close_transition_ms, Some(0));
            assert!(result.toggle_disable_data && result.unpause_after_effect);
            assert!(!result.menu_enabled && !result.menu_execute);
            let plan = after_gallery_launch_plan(root, index as u8).unwrap();
            assert_eq!(plan.clear_flags, 0..1000);
            assert_eq!(plan.clear_numbers, 0..200);
            assert_eq!(plan.prelude[0..3], [0x37, b'*', 0]);
        }
        let back =
            after_gallery_action(root, 0, AfterGalleryInput::RightRelease, true, false).unwrap();
        assert_eq!(back.action, AfterGalleryAction::Back);
        assert!(back.restore_system_snapshot && back.play_cancel_sound);
        assert_eq!(back.close_transition_ms, None);
        assert!(back.menu_execute);
        let quit =
            after_gallery_action(root, 999, AfterGalleryInput::LeftRelease, true, false).unwrap();
        assert_eq!(quit.action, AfterGalleryAction::ConfirmQuit);
        assert!(quit.menu_enabled);
        let blocked =
            after_gallery_action(root, 0, AfterGalleryInput::RightRelease, false, false).unwrap();
        assert_eq!(blocked.action, AfterGalleryAction::None);
    }
}
