//! Original LegacyGame confirmation menu, interpreted in the shared core.
use std::path::Path;

use advhd_script::lua53::{normalize_environment_function, normalize_win32_chunk};
use mlua::{Lua, LuaOptions, StdLib, Table};
use sha2::{Digest, Sha256};

use crate::{menu::MenuButton, menu::MenuSprite, menu_layers::MenuLayer, read_streamed_resource};

type MenuPresentation = (String, Vec<(usize, bool)>, Vec<[i32; 5]>, Option<u32>, i32);

pub struct ConfirmationScreen {
    lua: Lua,
    /// Original leaf sprites in draw order, retaining straight alpha. The game
    /// Frame renderer targets an opaque scene and must not flatten this overlay.
    pub background_parts: Vec<MenuSprite>,
    pub buttons: Vec<MenuButton>,
    pub skip: bool,
    pub focus_action: i32,
    pub system_voice: Option<u32>,
    pub effects: Vec<ConfirmationEffect>,
}

/// Original setEffect arguments after the layer/name/effect-name triple.
pub struct ConfirmationEffect {
    pub kind: u32,
    pub values: [f64; 8],
}

pub struct ConfirmationUpdate {
    /// None means the checkbox changed and the dialog remains open.
    pub decision: Option<bool>,
    pub confirm_mask: u16,
    pub system_sound: Option<String>,
}

pub struct ConfirmationKey {
    pub focus_action: i32,
    pub activate_action: Option<i32>,
}

const SETUP: &str = r#"
LUA_CONFIRM_TITLE=1; LUA_CONFIRM_ALBUM=2; LUA_CONFIRM_OVERWRITE=3
LUA_CONFIRM_LOAD=4; LUA_CONFIRM_QUICKLOAD=5; LUA_CONFIRM_QUIT=6
LUA_CONFIRM_DEFAULT=7; LUA_CONFIRM_MEMLOAD=8; LUA_CONFIRM_SELECTLOAD=9
LUA_CONFIRM_CHANGESCN=20; LUA_CONFIRM_NMSSAVE=21; LUA_CONFIRM_SCNTOP=22
LUA_CONFIRM_DELETEGAME=23; LUA_CONFIRM_OK=24; LUA_CONFIRM_NMSLOAD=25; LUA_CONFIRM_RENMS=26
SYSVOICE_CONFIRMTITLE=11; SYSVOICE_CONFIRMGALLERY=10; SYSVOICE_CONFIRMOVERWRITE=8
SYSVOICE_CONFIRMLOAD=6; SYSVOICE_CONFIRMQUICK=5; SYSVOICE_CONFIRMQUIT=3
SYSVOICE_CONFIRMDEFAULT=9; SYSVOICE_ROLLBACK=17; SYSVOICE_RETURNPRECHOICE=18
LUA_PROCESS_GAME_PAUSED=1; LUA_PARAM_COLOR=1; LUA_PARAM_SCALE=2
LUA_EFFECT_OPACITY=1; LUA_EFFECT_SCALE=2
LUA_KEYCODE_LEFT='LEFT'; LUA_KEYCODE_RIGHT='RIGHT'; LUA_KEYCODE_ENTER='ENTER'; LUA_KEYCODE_SPACE='SPACE'
g_confirmDialog=0; g_EnableNMS=false; g_menuExecute=false
parts={}; button_defs={}; animations={}
function nothing()end
function getUItype()return ui_type end
function getEffectRate()return effect_rate end
function GetMenuMouseEnable()return true end
function SetAutoOncursor(a,b,hit,time)focus_hit=hit end
function playSystemVoice(id)voice=id end
function executeProcess(value)decision=value end
g_SysSEName={cancel='SYS02.ogg'}
local layers={}
function layers:initSubLayer(a,b,id,visible)parts[id]=visible~=0 end
function layers:setSubLayerVisible(a,b,id,visible)parts[id]=visible~=0 end
function layers:setParam(...)end
function layers:setEffect(...)animations[#animations+1]={...}end
function layers:startEffect(...)end
cclass={lua_Layers={create=function()return layers end},
 lua_AutoCursor={new=function()return {GetCursorPos=function()return 0,0 end,delete=nothing}end}}
cfunc={LegacyGame__lua_GetFlag=function(id)return id==127 and replay end,LegacyGame__lua_NeedProcess=nothing}
Menu={new=function()
 local menu={MenuInf={},MenuButtonData={}}
 function menu:MenuInit(name,resource)self.MenuInf.SetName=name;resource_name=resource;return true end
 function menu:MenuButtonSet(t,key,kind,layer,hit,normal,focused,selected,disabled,action,right,priority)
  local def={key=key,kind=kind,hit=hit,normal=normal,focused=focused,action=action,active=0}
  button_defs[#button_defs+1]=def
  t[key]={SubLayer={hit={no=hit}},bt_SetActive=function(self,value)def.active=value end}
 end
 function menu:MenuButtonInit()end
 function menu:GetMenuMouseEnable()return true end
 function menu:SystemSePlay(name)system_se=name end
 return menu
end}
"#;

fn verified(root: &Path, name: &str, expected: &str) -> Result<Vec<u8>, String> {
    let (bytes, _) =
        read_streamed_resource(&root.join("Script.arc"), name).map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&bytes)) != expected {
        return Err(format!("Unsupported {name} for original confirmation menu"));
    }
    Ok(bytes)
}

impl ConfirmationScreen {
    /// kind uses the existing settings ordering 0..8; 9 is restore defaults.
    /// The original Lua maps title to album when replay flag 127 is active.
    pub fn new(
        root: &Path,
        kind: u8,
        confirm_mask: u16,
        global_skip: bool,
        replay: bool,
        ui_type: u8,
        effect_rate: f64,
    ) -> Result<Self, String> {
        let original_kind = *[6, 1, 2, 9, 8, 3, 4, 5, 23, 7]
            .get(kind as usize)
            .ok_or_else(|| format!("Unsupported confirmation kind {kind}"))?;
        let original = verified(
            root,
            "LegacyGame.lua",
            "9bbe3bc337e2f403787a4b674b121386e7780805da20f500ede54af400ed54ba",
        )?;
        let config = verified(
            root,
            "menu_config.lua",
            "3fd9dcc3dae0f85f12b7f7691e620e9f2cf9a9ff3330ecdb7276b3be8090044e",
        )?;
        let lua = Lua::new_with(
            StdLib::TABLE | StdLib::MATH | StdLib::STRING,
            LuaOptions::default(),
        )
        .map_err(|e| e.to_string())?;
        let run = || -> mlua::Result<()> {
            let globals = lua.globals();
            globals.set("ui_type", ui_type)?;
            globals.set("effect_rate", effect_rate)?;
            globals.set("replay", replay)?;
            lua.load(SETUP).exec()?;
            lua.load(normalize_win32_chunk(&config).map_err(mlua::Error::external)?)
                .exec()?;
            globals.set("g_skipConfirm", global_skip)?;
            let flags: Table = globals.get("g_InfoDisableFlag")?;
            for index in 1..=9 {
                flags
                    .get::<Table>(index)?
                    .set("flag", confirm_mask & (1 << (index - 1)) != 0)?;
            }
            let function =
                normalize_environment_function(&original, &[101]).map_err(mlua::Error::external)?;
            lua.load(&function).call::<bool>(original_kind)?;
            let key =
                normalize_environment_function(&original, &[107]).map_err(mlua::Error::external)?;
            globals.set("original_dialog_key", lua.load(&key).into_function()?)?;
            Ok(())
        };
        run().map_err(|e| e.to_string())?;
        let skip = lua
            .globals()
            .get("g_skipConfirmJob")
            .map_err(|e| e.to_string())?;
        let mut screen = Self {
            lua,
            background_parts: Vec::new(),
            buttons: Vec::new(),
            skip,
            focus_action: 0,
            system_voice: None,
            effects: Vec::new(),
        };
        if !skip {
            screen.refresh(root)?;
        }
        for animation in screen
            .lua
            .globals()
            .get::<Table>("animations")
            .map_err(|e| e.to_string())?
            .sequence_values::<Table>()
        {
            let animation = animation.map_err(|e| e.to_string())?;
            let mut values = [0.0; 8];
            for (index, value) in values.iter_mut().enumerate() {
                *value = animation.get(index + 5).map_err(|e| e.to_string())?;
            }
            screen.effects.push(ConfirmationEffect {
                kind: animation.get(4).map_err(|e| e.to_string())?,
                values,
            });
        }
        Ok(screen)
    }

    fn refresh(&mut self, root: &Path) -> Result<(), String> {
        let result = || -> mlua::Result<MenuPresentation> {
            let globals = self.lua.globals();
            let name = globals.get("resource_name")?;
            let parts = globals
                .get::<Table>("parts")?
                .pairs::<usize, bool>()
                .collect::<mlua::Result<Vec<_>>>()?;
            let mut defs = Vec::new();
            let hit: i32 = globals.get("focus_hit")?;
            let mut focus = 0;
            for def in globals
                .get::<Table>("button_defs")?
                .sequence_values::<Table>()
            {
                let def = def?;
                let action = def.get("action")?;
                let hit_id = def.get("hit")?;
                if hit_id == hit {
                    focus = action;
                }
                if def.get::<i32>("active")? == 0 {
                    defs.push([
                        action,
                        hit_id,
                        def.get("normal")?,
                        def.get("focused")?,
                        def.get("kind")?,
                    ]);
                }
            }
            Ok((name, parts, defs, globals.get("voice")?, focus))
        };
        let (name, mut parts, defs, voice, focus) = result().map_err(|e| e.to_string())?;
        let mut layer = MenuLayer::load(root, "AdvHD.cmv", &name)?;
        parts.sort_by_key(|(id, _)| std::cmp::Reverse(*id));
        self.background_parts.clear();
        for (id, visible) in parts {
            layer.initialize(id, visible)?;
            if visible {
                let part = layer.part(id)?;
                self.background_parts.push(MenuSprite {
                    x: part.rect[0],
                    y: part.rect[1],
                    frame: part.bitmap(),
                });
            }
        }
        self.buttons.clear();
        for [action, hit, normal, focused, _] in defs {
            for id in [hit, normal, focused] {
                layer.initialize(id as usize, false)?;
            }
            let sprite = |id: i32| -> Result<MenuSprite, String> {
                let part = layer.part(id as usize)?;
                Ok(MenuSprite {
                    x: part.rect[0],
                    y: part.rect[1],
                    frame: part.bitmap(),
                })
            };
            let hit_sprite = sprite(hit)?;
            // The normal bitmap is also the original 0.01-alpha hit mask.
            if hit != normal {
                return Err(format!(
                    "Unsupported separate confirmation hit mask {name}/{hit}"
                ));
            }
            self.buttons.push(MenuButton {
                action,
                bounds: [
                    hit_sprite.x,
                    hit_sprite.y,
                    hit_sprite.frame.width as i32,
                    hit_sprite.frame.height as i32,
                ],
                normal: sprite(normal)?,
                focused: sprite(focused)?,
                disabled: None,
            });
        }
        self.system_voice = voice;
        self.focus_action = focus;
        Ok(())
    }

    pub fn action(&mut self, root: &Path, action: i32) -> Result<ConfirmationUpdate, String> {
        if ![1, 2, 4, 5].contains(&action) {
            return Err(format!("Unsupported confirmation action {action}"));
        }
        if !self.buttons.iter().any(|button| button.action == action) {
            return Err(format!("Inactive confirmation action {action}"));
        }
        let run = || -> mlua::Result<ConfirmationUpdate> {
            let globals = self.lua.globals();
            let menu: Table = globals.get("g_MenuDialog")?;
            menu.get::<mlua::Function>("MenuButtonJobPos")?
                .call::<()>((menu.clone(), action, "LU", 0, 0))?;
            let mut mask = 0;
            let flags: Table = globals.get("g_InfoDisableFlag")?;
            for index in 1..=9 {
                if flags.get::<Table>(index)?.get::<bool>("flag")? {
                    mask |= 1 << (index - 1);
                }
            }
            let mut sound = None;
            for def in globals
                .get::<Table>("button_defs")?
                .sequence_values::<Table>()
            {
                let def = def?;
                if def.get::<i32>("action")? == action {
                    sound = menu
                        .get::<Table>("MenuButtonData")?
                        .get::<Table>(def.get::<String>("key")?)?
                        .get("se_click")?;
                }
            }
            Ok(ConfirmationUpdate {
                decision: globals.get("decision")?,
                confirm_mask: mask,
                system_sound: sound,
            })
        };
        let update = run().map_err(|e| e.to_string())?;
        if update.decision.is_none() {
            self.refresh(root)?;
        }
        Ok(update)
    }

    /// Interpret the original dialog key callback. The host supplies its actual
    /// current focus and entrance/exit gate; activation follows the normal action API.
    pub fn key(
        &self,
        key: &str,
        selected_action: i32,
        input_enabled: bool,
    ) -> Result<ConfirmationKey, String> {
        if !["LEFT", "RIGHT", "ENTER", "SPACE"].contains(&key) {
            return Err(format!("Unsupported confirmation key {key}"));
        }
        let run = || -> mlua::Result<ConfirmationKey> {
            let globals = self.lua.globals();
            let menu: Table = globals.get("g_MenuDialog")?;
            let definitions: Table = globals.get("button_defs")?;
            let data: Table = menu.get("MenuButtonData")?;
            let buttons = self.lua.create_table()?;
            buttons.set("selCursor", "")?;
            buttons.set("selListKey", data.clone())?;
            for def in definitions.clone().sequence_values::<Table>() {
                let def = def?;
                let name: String = def.get("key")?;
                let selected =
                    def.get::<i32>("action")? == selected_action && def.get::<i32>("active")? == 0;
                data.get::<Table>(name.clone())?
                    .set("focusflag", selected)?;
                if selected {
                    buttons.set("selCursor", name)?;
                }
            }
            menu.set("MenuButton", buttons)?;
            menu.get::<Table>("MenuInf")?
                .set("effect", !input_enabled)?;
            globals.set("decision", mlua::Value::Nil)?;
            let prior_hit: Option<i32> = globals.get("focus_hit")?;
            globals.set("focus_hit", mlua::Value::Nil)?;
            globals
                .get::<mlua::Function>("original_dialog_key")?
                .call::<()>(("Dialog01", 0, key, false))?;
            let requested: Option<i32> = globals.get("focus_hit")?;
            globals.set("focus_hit", prior_hit)?;
            let mut focus = selected_action;
            if let Some(hit) = requested {
                for def in definitions.sequence_values::<Table>() {
                    let def = def?;
                    if def.get::<i32>("hit")? == hit {
                        focus = def.get("action")?;
                    }
                }
            }
            let decision: Option<bool> = globals.get("decision")?;
            globals.set("decision", mlua::Value::Nil)?;
            Ok(ConfirmationKey {
                focus_action: focus,
                activate_action: decision.map(|yes| if yes { 1 } else { 2 }),
            })
        };
        run().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires local original AdvHD resources"]
    fn original_confirmations_render_and_callbacks_preserve_kind() {
        let archive = std::env::var_os("ADVHD_ARCHIVE_PATH").unwrap();
        let root = Path::new(&archive).parent().unwrap();
        for kind in 0..=9 {
            let mut screen = ConfirmationScreen::new(root, kind, 0, false, false, 0, 1.0).unwrap();
            assert!(!screen.skip);
            let dim = &screen.background_parts[0];
            assert_eq!(
                (dim.x, dim.y, dim.frame.width, dim.frame.height),
                (0, 0, 1280, 720)
            );
            assert!(dim
                .frame
                .argb
                .iter()
                .all(|pixel| (*pixel as u32 >> 24) == 102));
            // The window's original transparent border must not turn opaque
            // when exported as an overlay over the still-visible game scene.
            assert!(screen.background_parts[2]
                .frame
                .argb
                .iter()
                .any(|pixel| (*pixel as u32 >> 24) == 0));
            assert_eq!(screen.focus_action, if kind == 8 { 2 } else { 1 });
            assert_eq!(screen.buttons.len(), if kind == 9 { 2 } else { 3 });
            assert_eq!(screen.effects.len(), 3);
            assert_eq!(screen.effects[0].values[5], 250.0);
            let blocked = screen.key("RIGHT", 1, false).unwrap();
            assert_eq!(blocked.focus_action, 1);
            assert_eq!(blocked.activate_action, None);
            assert_eq!(screen.key("RIGHT", 1, true).unwrap().focus_action, 2);
            assert_eq!(screen.key("LEFT", 2, true).unwrap().focus_action, 1);
            assert_eq!(
                screen.key("ENTER", 1, true).unwrap().activate_action,
                Some(1)
            );
            assert_eq!(
                screen.key("ENTER", 2, true).unwrap().activate_action,
                Some(2)
            );
            assert_eq!(
                screen.key("SPACE", 1, true).unwrap().activate_action,
                Some(2)
            );
            if kind < 9 {
                assert!(screen.buttons.iter().any(|button| button.action == 4));
                assert!(!screen.buttons.iter().any(|button| button.action == 5));
                assert!(screen.action(root, 5).is_err());
                let checked = screen.action(root, 4).unwrap();
                assert_eq!(checked.decision, None);
                assert_eq!(checked.confirm_mask, 1 << kind);
                assert!(screen.buttons.iter().any(|button| button.action == 5));
                assert_eq!(screen.key("RIGHT", 1, true).unwrap().focus_action, 2);
                assert_eq!(screen.key("ENTER", 5, true).unwrap().activate_action, None);
                let unchecked = screen.action(root, 5).unwrap();
                assert_eq!(unchecked.confirm_mask, 0);
                assert!(screen.buttons.iter().any(|button| button.action == 4));
            }
            assert_eq!(screen.action(root, 2).unwrap().decision, Some(false));
            let mut screen = ConfirmationScreen::new(root, kind, 0, false, false, 0, 1.0).unwrap();
            assert_eq!(screen.action(root, 1).unwrap().decision, Some(true));
            if kind < 9 {
                assert!(
                    ConfirmationScreen::new(root, kind, 1 << kind, false, false, 0, 1.0)
                        .unwrap()
                        .skip
                );
            }
        }
        let ordinary = ConfirmationScreen::new(root, 6, 0, false, false, 0, 1.0).unwrap();
        let quick = ConfirmationScreen::new(root, 7, 0, false, false, 0, 1.0).unwrap();
        assert_ne!(
            ordinary.background_parts.last().unwrap().frame.argb,
            quick.background_parts.last().unwrap().frame.argb
        );
        assert_eq!(ordinary.system_voice, Some(6));
        assert_eq!(quick.system_voice, Some(5));
        assert!(
            ConfirmationScreen::new(root, 6, 0, true, false, 0, 1.0)
                .unwrap()
                .skip
        );
        assert!(
            ConfirmationScreen::new(root, 1, 1 << 2, false, true, 0, 1.0)
                .unwrap()
                .skip
        );
    }
}
