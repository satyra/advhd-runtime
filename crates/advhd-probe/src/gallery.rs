use crate::{read_streamed_resource, AudioPlayback};
use advhd_script::lua53::{normalize_environment_function, normalize_win32_chunk};
use mlua::{ChunkMode, Function, Lua, LuaOptions, StdLib, Table};
use sha2::{Digest, Sha256};
use std::{cell::RefCell, collections::BTreeSet, path::Path};
const SHA: &str = "1cdf42d04942770393bd65b3da32a0ca4eb9c15172a90bf02c482151192f3f6c";
#[derive(Debug, Clone)]
pub struct GalleryButton {
    pub key: String,
    pub layer: String,
    pub resource: String,
    pub archive: String,
    pub right_action: i32,
    pub priority: i32,
    pub kind: i32,
    pub hit: i32,
    pub normal: i32,
    pub focused: i32,
    pub disabled: i32,
    pub selected: i32,
    pub action: i32,
    pub offset: [i32; 2],
}
#[derive(Debug, Clone)]
pub struct GalleryCgGroup {
    pub key: String,
    pub index: u16,
    pub flag: u16,
    pub page: u8,
    pub slot: u8,
    pub thumbnail_on: i32,
    pub thumbnail_off: i32,
}
#[derive(Debug, Clone)]
pub struct GalleryBgmTrack {
    pub index: u8,
    pub flag: u16,
    pub resource: String,
}
#[derive(Debug, Clone)]
pub struct GallerySceneItem {
    pub index: u8,
    pub flag: u16,
    pub page: u8,
    pub slot: u8,
    pub thumbnail_on: i32,
    pub thumbnail_off: i32,
    pub decoration: i32,
}
#[derive(Debug)]
pub struct GalleryMetadata {
    pub base_buttons: Vec<GalleryButton>,
    pub cg_page_buttons: Vec<GalleryButton>,
    pub cg_slot_buttons: Vec<GalleryButton>,
    pub bgm_buttons: Vec<GalleryButton>,
    pub browser_buttons: Vec<GalleryButton>,
    pub cg_groups: Vec<GalleryCgGroup>,
    pub bgm_tracks: Vec<GalleryBgmTrack>,
    pub cg_pages: u8,
    pub scene_pages: u8,
    pub scene_page_buttons: Vec<GalleryButton>,
    pub scene_slot_buttons: Vec<GalleryButton>,
    pub scene_items: Vec<GallerySceneItem>,
}
#[derive(Debug, Clone, PartialEq)]
pub enum GalleryAction {
    After,
    Tab(u8),
    CgPage(u8),
    ScenePage(u8),
    OpenScene(u8),
    OpenCg(u16),
    PlayBgm(u8),
    StopBgm,
    Title,
    Back,
    Quit,
    None,
}
fn verified(root: &Path) -> Result<Vec<u8>, String> {
    let (b, _) = read_streamed_resource(&root.join("Script.arc"), "menu_gallery.lua")
        .map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&b)) != SHA {
        return Err("Unsupported menu_gallery.lua sample".into());
    }
    Ok(b)
}
fn function(lua: &Lua, bytes: &[u8], path: &[usize], env: Table) -> Result<Function, String> {
    let b = normalize_environment_function(bytes, path).map_err(|e| e.to_string())?;
    lua.load(&b)
        .set_mode(ChunkMode::Binary)
        .set_environment(env)
        .into_function()
        .map_err(|e| e.to_string())
}
/// Run the original button constructors. PNAP records remain the source of hit rectangles.
pub fn gallery_metadata(root: &Path) -> Result<GalleryMetadata, String> {
    let bytes = verified(root)?;
    let lua = Lua::new_with(StdLib::TABLE | StdLib::STRING, LuaOptions::default())
        .map_err(|e| e.to_string())?;
    let chunk = normalize_win32_chunk(&bytes).map_err(|e| e.to_string())?;
    lua.load(&chunk)
        .set_mode(ChunkMode::Binary)
        .exec()
        .map_err(|e| e.to_string())?;
    let env = lua.globals();
    let base = function(&lua, &bytes, &[3, 19], env.clone())?;
    env.set("originalInitGallery", base)
        .map_err(|e| e.to_string())?;
    let browser = function(&lua, &bytes, &[17, 22], env.clone())?;
    env.set("originalInitBrowser", browser)
        .map_err(|e| e.to_string())?;
    lua.load(r#"
 calls={}
 function empty() end
 function button(self,t,key,kind,layer,hit,normal,focused,selected,disabled,action,x,y)
  calls[#calls+1]={key,layer,kind,hit,normal,focused,disabled,selected,action,x,y}
  t[key]={bt_SetActive=empty}
 end
 s={MenuInf={SetName='Gallery'},MenuButton={SetList=empty},MenuButtonData={},MenuButtonSet=button,MenuLoadLayer=empty,LoadSystemMenu=empty,MenuButtonInit=empty,ActiveBrowserButton=empty,initPageGallery=empty}
 cclass={lua_Layers={create=function()return {initSubLayer=empty}end}}
 cfunc={LegacyGame__lua_GetVariable=function()return 0 end}
 g_Menu={GalleryMenu={ptr=s}}
 GalleryCgMenu(s); GalleryBgmMenu(s); GallerySceneMenu(s)
 originalInitGallery(s,0);baseCount=#calls
 s:InitCgButton('GalleryCg');cgCount=#calls
 s:InitBgmButton('GalleryBgm');bgmCount=#calls
 s:InitSceneButton('GalleryScene');sceneCount=#calls
 sceneItems={}
 cfunc.LegacyGame__lua_GetFlag=function(k)sceneFlag=k;return true end
 for page=1,s.SceneMenu.PageMax do
  for slot=1,s.SceneMenu.ThAllMax do
   if s:GetSceneFlag(page,slot)~=-1 then
    local on,off=s:GetReplayThumbnailOnOff(page,slot)
    local _,deco=s:SceneThDeco(slot)
    sceneItems[#sceneItems+1]={s:GetReplayRetNo(page,slot),sceneFlag,page,slot,on,off,deco}
   end
  end
 end
 originalInitBrowser(s)
 "#).exec().map_err(|e|e.to_string())?;
    let rows: Table = env.get("calls").map_err(|e| e.to_string())?;
    let base_count: usize = env.get("baseCount").map_err(|e| e.to_string())?;
    let cg_count: usize = env.get("cgCount").map_err(|e| e.to_string())?;
    let bgm_count: usize = env.get("bgmCount").map_err(|e| e.to_string())?;
    let scene_count: usize = env.get("sceneCount").map_err(|e| e.to_string())?;
    let mut metadata = GalleryMetadata {
        base_buttons: vec![],
        cg_page_buttons: vec![],
        cg_slot_buttons: vec![],
        bgm_buttons: vec![],
        browser_buttons: vec![],
        cg_groups: vec![],
        bgm_tracks: vec![],
        cg_pages: 8,
        scene_pages: 2,
        scene_page_buttons: vec![],
        scene_slot_buttons: vec![],
        scene_items: vec![],
    };
    for (i, row) in rows.sequence_values::<Table>().enumerate() {
        let row = row.map_err(|e| e.to_string())?;
        let get = |n| row.get::<i32>(n).map_err(|e| e.to_string());
        let layer: String = row.get(2).map_err(|e| e.to_string())?;
        let resource = match layer.as_str() {
            "GalleryBase" => "SYS_GalleryBase.pna",
            "GalleryCg" => "SYS_GalleryCg.pna",
            "GalleryBgm" => "SYS_GalleryBGM.pna",
            "GalleryScene" => "SYS_GalleryReplay.pna",
            "CgBrowser01" => "SYS_GalleryBrowser.pna",
            _ => return Err(format!("Unverified gallery layer {layer}")),
        }
        .into();
        let b = GalleryButton {
            archive: "SysGraphic.arc".into(),
            resource,
            right_action: get(10)?,
            priority: get(11)?,
            key: row.get(1).map_err(|e| e.to_string())?,
            layer: row.get(2).map_err(|e| e.to_string())?,
            kind: get(3)?,
            hit: get(4)?,
            normal: get(5)?,
            focused: get(6)?,
            disabled: get(7)?,
            selected: get(8)?,
            action: get(9)?,
            offset: [0, 0],
        };
        if i < base_count {
            metadata.base_buttons.push(b)
        } else if i < cg_count {
            if b.action < 200 {
                metadata.cg_page_buttons.push(b)
            } else {
                metadata.cg_slot_buttons.push(b)
            }
        } else if i < bgm_count {
            metadata.bgm_buttons.push(b)
        } else if i < scene_count {
            if b.action < 200 {
                metadata.scene_page_buttons.push(b)
            } else {
                metadata.scene_slot_buttons.push(b)
            }
        } else {
            metadata.browser_buttons.push(b)
        }
    }
    let scene_items: Table = env.get("sceneItems").map_err(|e| e.to_string())?;
    for row in scene_items.sequence_values::<Table>() {
        let row = row.map_err(|e| e.to_string())?;
        metadata.scene_items.push(GallerySceneItem {
            index: row.get(1).map_err(|e| e.to_string())?,
            flag: row.get(2).map_err(|e| e.to_string())?,
            page: row.get(3).map_err(|e| e.to_string())?,
            slot: row.get(4).map_err(|e| e.to_string())?,
            thumbnail_on: row.get(5).map_err(|e| e.to_string())?,
            thumbnail_off: row.get(6).map_err(|e| e.to_string())?,
            decoration: row.get(7).map_err(|e| e.to_string())?,
        });
    }
    let mut keys = Vec::new();
    for (prefix, count) in [
        ("CO", 13),
        ("ANN", 15),
        ("IYO", 15),
        ("CLA", 15),
        ("RIR", 15),
        ("SD", 4),
    ] {
        for n in 1..=count {
            keys.push(format!("EV_{prefix}{n:02}"));
        }
    }
    for key in ["EV_SD_ANN", "EV_SD_IYO", "EV_SD_CLA", "EV_SD_RIR"] {
        keys.push(key.into());
    }
    for n in 1..=5 {
        keys.push(format!("EV_GRA{n:02}"));
    }
    for index in 1..=86u16 {
        let page = ((index - 1) / 12 + 1) as u8;
        let slot = ((index - 1) % 12 + 1) as u8;
        metadata.cg_groups.push(GalleryCgGroup {
            key: keys[usize::from(index - 1)].clone(),
            index,
            flag: 1499 + index,
            page,
            slot,
            thumbnail_on: 101 - i32::from(page - 1) * 14 - i32::from(slot - 1),
            thumbnail_off: 205 - i32::from(page - 1) * 14 - i32::from(slot - 1),
        });
    }
    for index in 1..=22u8 {
        let resource = match index {
            1..=18 => format!("BGM{index:02}.ogg"),
            19 => "BGMOP.ogg".into(),
            20 => "BGMOPInst.ogg".into(),
            21 => "BGMED.ogg".into(),
            22 => "BGMEDInst.ogg".into(),
            _ => unreachable!(),
        };
        metadata.bgm_tracks.push(GalleryBgmTrack {
            index,
            flag: 1029 + u16::from(index),
            resource,
        });
    }
    Ok(metadata)
}
/// Interpret the verified original release callbacks; action numbers never leave the shared core.
pub fn gallery_action(
    root: &Path,
    tab: u8,
    page: u8,
    action: i32,
) -> Result<GalleryAction, String> {
    let bytes = verified(root)?;
    if ![1, 2, 3].contains(&tab) || !(1..=if tab == 2 { 2 } else { 8 }).contains(&page) {
        return Err(format!("Unverified gallery state tab={tab} page={page}"));
    }
    let supported = matches!(action, 0 | 1 | 2 | 3 | 10..=13)
        || tab == 1 && matches!(action,101..=108|120|121|201..=212)
        || tab == 2
            && (matches!(action, 101..=102 | 120 | 121)
                || (201..=212).contains(&action)
                    && (i32::from(page) - 1) * 12 + action - 200 <= 18)
        || tab == 3 && matches!(action, 301..=322);
    if !supported {
        return Err(format!("Unverified gallery action {action}"));
    }
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let env = lua.globals();
    lua.load(r#"
 function empty() end
 resultKind=0;resultIndex=0;vars={}
 cclass={lua_Layers={create=function()return {rtSnap=empty}end}}
 cfunc={LegacyGame__lua_SetVariable=function(k,v)vars[k]=v end}
 function openConfirm()resultKind=7 end
 s={CgMenu={ThAllMax=12},SceneMenu={ThAllMax=12},MenuButton={},BT_DataBace={},
 CGPageInit=function(self,n)resultKind=2;resultIndex=n end,
 ScenePageInit=function(self,n)resultKind=9;resultIndex=n end,
 GallerySetBgmButton=function(self,n)resultKind=4;resultIndex=n end,
 BGMPageInit=empty,
 initPageGallery=function(self,n)resultKind=1;resultIndex=n end,
 GalleryBgmStop=function()resultKind=5 end,
 PlayTitleSound=empty,
 closeGallery=function()if vars[99]==1 then resultKind=3;resultIndex=vars[105] elseif vars[99]==2 then resultKind=10;resultIndex=vars[110] elseif vars[99]==-1 then resultKind=6 else resultKind=8 end end}
 "#).exec().map_err(|e|e.to_string())?;
    let info = lua.create_table().map_err(|e| e.to_string())?;
    info.set("Page", tab).map_err(|e| e.to_string())?;
    info.set("CgPage", page).map_err(|e| e.to_string())?;
    info.set("ScenePage", page).map_err(|e| e.to_string())?;
    env.set("g_GalleryInfo", info).map_err(|e| e.to_string())?;
    let menu: Table = env.get("s").map_err(|e| e.to_string())?;
    for (name, path) in [
        ("CgButtonJob", vec![4, 1]),
        ("GetCgRetNo", vec![4, 5]),
        ("SceneButtonJob", vec![5, 1]),
        ("GetReplayRetNo", vec![5, 5]),
        ("GalleryBgmButtonJob", vec![6, 10]),
    ] {
        menu.set(name, function(&lua, &bytes, &path, env.clone())?)
            .map_err(|e| e.to_string())?;
    }
    function(&lua, &bytes, &[3, 1], env.clone())?
        .call::<()>((menu, action, "LU", 0, 0))
        .map_err(|e| e.to_string())?;
    let kind: i32 = env.get("resultKind").map_err(|e| e.to_string())?;
    let index: i32 = env.get("resultIndex").map_err(|e| e.to_string())?;
    Ok(match kind {
        0 => GalleryAction::None,
        1 => GalleryAction::Tab(index as u8),
        2 if (1..=8).contains(&index) => GalleryAction::CgPage(index as u8),
        3 if (1..=86).contains(&index) => GalleryAction::OpenCg(index as u16),
        4 => GalleryAction::PlayBgm(index as u8),
        5 => GalleryAction::StopBgm,
        6 => GalleryAction::Back,
        7 => GalleryAction::Quit,
        8 => GalleryAction::Title,
        9 if (1..=2).contains(&index) => GalleryAction::ScenePage(index as u8),
        10 if (1..=18).contains(&index) => GalleryAction::OpenScene(index as u8),
        _ => {
            return Err(format!(
                "Original gallery callback outside verified range kind={kind} index={index}"
            ));
        }
    })
}
pub fn gallery_bgm(root: &Path, index: u8, volume: u16) -> Result<AudioPlayback, String> {
    let bytes = verified(root)?;
    if !(1..=22).contains(&index) {
        return Err(format!("Invalid gallery music index {index}"));
    }
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let playback = RefCell::new(None);
    lua.scope(|scope| {
        let env = lua.create_table()?;
        let sounds = lua.create_table()?;
        sounds.set(
            "BgmPlay",
            scope.create_function(
                |_, (_, slot, archive, name, gain): (Table, String, String, String, u16)| {
                    *playback.borrow_mut() = Some((slot, archive, name, gain));
                    Ok(())
                },
            )?,
        )?;
        sounds.set("delete", lua.create_function(|_, _: Table| Ok(()))?)?;
        let class = lua.create_table()?;
        class.set(
            "new",
            lua.create_function(move |_, _: Table| Ok(sounds.clone()))?,
        )?;
        let classes = lua.create_table()?;
        classes.set("lua_Sounds", class)?;
        env.set("cclass", classes)?;
        let cfunc = lua.create_table()?;
        cfunc.set(
            "LegacyGame__lua_SetVariable",
            lua.create_function(|_, (key, _): (u16, u16)| {
                if key != 120 {
                    return Err(mlua::Error::RuntimeError(
                        "Unexpected gallery variable".into(),
                    ));
                }
                Ok(())
            })?,
        )?;
        env.set("cfunc", cfunc)?;
        env.set(
            "getSoundArcFileName",
            lua.create_function(|_, (_kind, _extension): (String, String)| Ok("Bgm.arc"))?,
        )?;
        env.set(
            "getSoundVolume",
            lua.create_function(move |_, _: String| Ok(volume))?,
        )?;
        let menu = lua.create_table()?;
        let bgm = lua.create_table()?;
        bgm.set("Etc", lua.create_table()?)?;
        menu.set("BgmMenu", bgm)?;
        let f = function(&lua, &bytes, &[6, 5], env).map_err(mlua::Error::RuntimeError)?;
        f.call::<()>((menu, index))
    })
    .map_err(|e| e.to_string())?;
    let (slot, archive, name, base_volume) = playback
        .into_inner()
        .ok_or("Original gallery callback did not play BGM")?;
    let (data, offset) =
        read_streamed_resource(&root.join(&archive), &name).map_err(|e| e.to_string())?;
    Ok(AudioPlayback {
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires legally supplied AdvHD.cmv and Script.arc"]
    fn real_gallery_callbacks_and_metadata() {
        let archive = std::env::var_os("ADVHD_ARCHIVE_PATH").unwrap();
        let root = Path::new(&archive).parent().unwrap();
        let data = gallery_metadata(root).unwrap();
        assert_eq!(
            (
                data.base_buttons.len(),
                data.cg_page_buttons.len(),
                data.cg_slot_buttons.len(),
                data.bgm_buttons.len(),
                data.browser_buttons.len()
            ),
            (6, 8, 12, 23, 6)
        );
        assert_eq!(
            (
                data.cg_groups[85].key.as_str(),
                data.cg_groups[85].flag,
                data.cg_groups[85].thumbnail_off
            ),
            ("EV_GRA05", 1585, 106)
        );
        assert_eq!(
            (data.bgm_buttons[21].action, data.bgm_buttons[21].disabled),
            (322, 2)
        );
        assert_eq!(
            gallery_action(root, 1, 8, 202).unwrap(),
            GalleryAction::OpenCg(86)
        );
        assert!(gallery_action(root, 1, 8, 203).is_err());
        assert_eq!(
            gallery_action(root, 3, 1, 322).unwrap(),
            GalleryAction::PlayBgm(22)
        );
        assert_eq!(
            gallery_action(root, 1, 1, 11).unwrap(),
            GalleryAction::Title
        );
        let bgm = gallery_bgm(root, 20, 500).unwrap();
        assert_eq!(bgm.slot, "systembgm");
        assert_eq!(bgm.base_volume, 500);
        assert!(bgm.length > 0);
    }
}
#[derive(Debug)]
pub struct GalleryTitleMetadata {
    pub buttons: Vec<GalleryButton>,
    pub enabled: Vec<i32>,
    pub visible_children: Vec<i32>,
    pub transition_ms: u32,
}
fn verified_legacy(root: &Path) -> Result<Vec<u8>, String> {
    let (bytes, _) = read_streamed_resource(&root.join("Script.arc"), "LegacyGame.lua")
        .map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&bytes))
        != "9bbe3bc337e2f403787a4b674b121386e7780805da20f500ede54af400ed54ba"
    {
        return Err("Unsupported LegacyGame.lua for GalleryTitle".into());
    }
    Ok(bytes)
}
/// Execute openGalleryTitle and its real GalleryTitleInit, including Aft flag gating.
pub fn gallery_title_metadata(
    root: &Path,
    flags: &BTreeSet<u16>,
) -> Result<GalleryTitleMetadata, String> {
    let bytes = verified_legacy(root)?;
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let env = lua.globals();
    let values = lua.create_table().map_err(|e| e.to_string())?;

    for flag in 1008..=1012 {
        values
            .set(flag, flags.contains(&flag))
            .map_err(|e| e.to_string())?;
    }
    env.set("flags", values).map_err(|e| e.to_string())?;
    lua.load(r#"
    calls={};visible={};active={}
    function empty()end
    cclass={lua_Layers={create=function()return {
      initSubLayer=function(self,set,layer,index,enabled)if enabled==1 then visible[#visible+1]=index end end,
      copySnap=empty}end}}
    cfunc={LegacyGame__lua_GetFlag=function(key)return flags[key]==true end,
      LegacyGame__lua_SetVariable=function()error('Unexpected GalleryTitle initialization variable')end}
    g_Menu={GalleryTitle={}}
    Menu={new=function(name)return {MenuInf={SetName=name},MenuButtonData={},
      MenuInit=function()return true end,
      MenuButtonSet=function(self,t,key,kind,layer,hit,normal,focused,selected,disabled,action,right,priority)
        calls[#calls+1]={key,layer,kind,hit,normal,focused,disabled,selected,action,right,priority}
        active[action]=0;t[key]={bt_SetActive=function(self,state)active[action]=state end}
      end,MenuButtonInit=empty,
      MenuEffectStart=function(self,duration)transition=duration end}end}
    "#).exec().map_err(|e|e.to_string())?;
    function(&lua, &bytes, &[135], env.clone())?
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
            enabled.push(action)
        }
        buttons.push(GalleryButton {
            key: row.get(1).map_err(|e| e.to_string())?,
            layer: row.get(2).map_err(|e| e.to_string())?,
            resource: "Sys_Title.pna".into(),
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
    let visible: Table = env.get("visible").map_err(|e| e.to_string())?;
    Ok(GalleryTitleMetadata {
        buttons,
        enabled,
        visible_children: visible
            .sequence_values::<i32>()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?,
        transition_ms: env.get("transition").map_err(|e| e.to_string())?,
    })
}
/// Release callback writes variable103 with the selected destination.
pub fn gallery_title_action(root: &Path, action: i32) -> Result<GalleryAction, String> {
    if !matches!(action, -1 | 1..=4) {
        return Err(format!("Unsupported GalleryTitle action {action}"));
    }
    let bytes = verified_legacy(root)?;
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let env = lua.globals();
    lua.load(r#"
    function empty()end
    cclass={lua_Layers={create=function()return {removeSnap=empty,rtSnap=empty}end}}
    cfunc={LegacyGame__lua_SetVariable=function(key,value)if key~=103 then error('Unexpected GalleryTitle variable')end;destination=value end}
    menu={MenuInf={}}
    "#).exec().map_err(|e|e.to_string())?;
    let menu: Table = env.get("menu").map_err(|e| e.to_string())?;
    function(&lua, &bytes, &[135, 1], env.clone())?
        .call::<()>((menu, action, "LU"))
        .map_err(|e| e.to_string())?;
    let destination: i32 = env.get("destination").map_err(|e| e.to_string())?;
    match destination {
        1..=3 => Ok(GalleryAction::Tab(destination as u8)),
        -1 => Ok(GalleryAction::Title),
        4 => Ok(GalleryAction::After),
        _ => Err(format!("Unverified GalleryTitle destination {destination}")),
    }
}
#[cfg(test)]
mod title_tests {
    use super::*;
    #[test]
    #[ignore = "requires original licensed Script.arc"]
    fn real_gallery_title_entry_and_destinations() {
        let archive = std::env::var_os("ADVHD_ARCHIVE_PATH").unwrap();
        let root = Path::new(&archive).parent().unwrap();
        let m = gallery_title_metadata(root, &BTreeSet::new()).unwrap();
        assert_eq!(m.visible_children, vec![0, 8, 87]);
        assert_eq!(m.transition_ms, 300);
        assert_eq!(m.buttons.len(), 5);
        assert_eq!(m.enabled, vec![1, 2, 3, -1]);
        assert_eq!(
            gallery_title_action(root, 1).unwrap(),
            GalleryAction::Tab(1)
        );
        assert_eq!(
            gallery_title_action(root, 3).unwrap(),
            GalleryAction::Tab(3)
        );
        assert_eq!(
            gallery_title_action(root, -1).unwrap(),
            GalleryAction::Title
        );
        assert_eq!(
            gallery_title_action(root, 2).unwrap(),
            GalleryAction::Tab(2)
        );
        assert_eq!(gallery_title_action(root, 4).unwrap(), GalleryAction::After);
        for mask in 0..32 {
            let flags = (1008..=1012)
                .filter(|flag| mask & (1 << (flag - 1008)) != 0)
                .collect();
            let unlocked = gallery_title_metadata(root, &flags).unwrap();
            assert_eq!(unlocked.enabled.contains(&4), mask != 0);
        }
    }
}

#[cfg(test)]
mod scene_tests {
    use super::*;
    #[test]
    #[ignore = "requires original licensed Script.arc"]
    fn original_scene_buttons_flags_and_callbacks() {
        let archive = std::env::var_os("ADVHD_ARCHIVE_PATH").unwrap();
        let root = Path::new(&archive).parent().unwrap();
        let metadata = gallery_metadata(root).unwrap();
        assert_eq!(metadata.scene_pages, 2);
        assert_eq!(metadata.scene_items.len(), 18);
        assert_eq!(metadata.scene_page_buttons.len(), 2);
        assert_eq!(metadata.scene_slot_buttons.len(), 12);
        for (i, button) in metadata.scene_page_buttons.iter().enumerate() {
            let shift = 6 * i as i32;
            assert_eq!(
                (
                    button.hit,
                    button.normal,
                    button.focused,
                    button.selected,
                    button.disabled
                ),
                (54 - shift, 54 - shift, 53 - shift, 52 - shift, -1)
            );
            assert_eq!(
                (
                    button.kind,
                    button.action,
                    button.right_action,
                    button.priority
                ),
                (1, 101 + i as i32, 0, 0)
            );
        }
        for (i, button) in metadata.scene_slot_buttons.iter().enumerate() {
            assert_eq!(
                (
                    button.hit,
                    button.normal,
                    button.focused,
                    button.selected,
                    button.disabled
                ),
                (85 - i as i32, -1, -1, -1, -1)
            );
            assert_eq!(
                (
                    button.kind,
                    button.action,
                    button.right_action,
                    button.priority
                ),
                (1, 201 + i as i32, 0, 0)
            );
        }
        for item in &metadata.scene_items {
            assert_eq!(item.flag, 1099 + u16::from(item.index));
            assert_eq!(
                item.thumbnail_on,
                21 - 14 * i32::from(item.page - 1) - i32::from(item.slot - 1)
            );
            assert_eq!(
                item.thumbnail_off,
                45 - 14 * i32::from(item.page - 1) - i32::from(item.slot - 1)
            );
            assert_eq!(item.decoration, 72 - i32::from(item.slot));
            assert_eq!(
                gallery_action(root, 2, item.page, 200 + i32::from(item.slot)).unwrap(),
                GalleryAction::OpenScene(item.index)
            );
        }
        assert_eq!(
            gallery_action(root, 1, 8, 2).unwrap(),
            GalleryAction::Tab(2)
        );
        assert_eq!(
            gallery_action(root, 2, 1, 102).unwrap(),
            GalleryAction::ScenePage(2)
        );
        assert_eq!(
            gallery_action(root, 2, 2, 101).unwrap(),
            GalleryAction::ScenePage(1)
        );
        for action in 207..=212 {
            assert!(gallery_action(root, 2, 2, action).is_err());
        }
    }
}
