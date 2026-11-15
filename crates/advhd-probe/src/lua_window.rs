//! Original normal message-window callbacks. Timelines are independent of WS2
//! dispatch: 16 yields a batch; only selected following opcodes query WndDisp.
use std::path::Path;

use advhd_script::lua53::normalize_environment_function;
use advhd_vm::{AnimationCurve, OneShotAnimationScalar, TransitionClockPhase};
use mlua::{ChunkMode, Lua, LuaOptions, StdLib, Table};
use sha2::{Digest, Sha256};

use crate::read_streamed_resource;

const LEGACY_SHA256: &str = "9bbe3bc337e2f403787a4b674b121386e7780805da20f500ede54af400ed54ba";

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WindowTrack {
    pub layer: String,
    pub from: f32,
    pub to: f32,
    pub duration_ms: u32,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WindowPlan {
    pub open: bool,
    pub tracks: Vec<WindowTrack>,
    pub close_name: bool,
}

/// Execute the SHA-checked original callbacks for the sample's normal window.
/// `immediate` is the original callback argument, not the WS2 batch-yield flag.
pub fn plan(root: &Path, open: bool, immediate: bool, skip: bool) -> Result<WindowPlan, String> {
    plan_with_layout(root, open, immediate, skip, 0, 0)
}

/// Other layouts need their position/name-window effects implemented first.
pub fn plan_with_layout(
    root: &Path,
    open: bool,
    immediate: bool,
    skip: bool,
    window_id: i32,
    move_y: i32,
) -> Result<WindowPlan, String> {
    if (window_id, move_y) != (0, 0) {
        return Err(format!(
            "Unverified original window layout: window_id={window_id}, move_y={move_y}"
        ));
    }
    let (original, _) = read_streamed_resource(&root.join("Script.arc"), "LegacyGame.lua")
        .map_err(|e| e.to_string())?;
    if format!("{:x}", Sha256::digest(&original)) != LEGACY_SHA256 {
        return Err("Unsupported LegacyGame.lua for the original message window".into());
    }
    let callback = normalize_environment_function(&original, &[15, if open { 51 } else { 52 }])
        .map_err(|e| e.to_string())?;
    let lua = Lua::new_with(StdLib::NONE, LuaOptions::default()).map_err(|e| e.to_string())?;
    let env = lua.create_table().map_err(|e| e.to_string())?;
    env.set(
        "assert",
        lua.globals()
            .get::<mlua::Function>("assert")
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    env.set("skip", skip).map_err(|e| e.to_string())?;
    // Coordinates and zero move are the verified root/root15 defaults of the
    // SHA-checked sample. The recording surface excludes position animations.
    lua.load(r#"
        tracks = {}
        initial = {}
        close_name = false
        local layers = {}
        function layers:cancelEffect(set, layer, name)
            assert(set == 'system' and name == 'WndDisp')
            assert(layer == 'Msg01' or layer == 'MsgMenu01' or layer == 'Txt01' or layer == 'MsgFace')
        end
        function layers:setParam(set, layer, kind, x, y, z, a)
            assert(set == 'system')
            if kind == 'COLOR' then
                assert(x == 1 and y == 1 and z == 1 and (a == 0 or a == 1))
                initial[layer] = a
            else
                assert(kind == 'POS')
                assert((layer == 'Msg01' and x == 0 and y == 524)
                    or (layer == 'Txt01' and x == 195 and y == 570)
                    or (layer == 'Name01' and x == 275 and y == 526))
                assert(z == 0 and a == 0)
            end
        end
        function layers:setEffect(set, layer, name, kind, x, y, z, displacement, curve, duration, delay, repeat_count)
            assert(set == 'system' and name == 'WndDisp' and kind == 'OPACITY')
            assert(x == 0 and y == 0 and z == 0 and curve == 0 and delay == 0 and repeat_count == 0)
            assert(layer == 'Msg01' or layer == 'MsgMenu01' or layer == 'Txt01')
            local from = assert(initial[layer])
            tracks[#tracks + 1] = {layer=layer, from=from, to=from+displacement, duration=duration}
        end
        function layers:startEffect(set, layer, name, repeat_count)
            assert(set == 'system' and name == 'WndDisp' and repeat_count == 0)
        end
        cclass = {
            lua_Layers={create=function() return layers end},
            lua_AutoCursor={new=function() return {
                GetCursorPos=function() return 0,0 end, delete=function() end
            } end}
        }
        cfunc={LegacyGame__lua_GetGameState=function(key) assert(key=='MSGSKIP'); return skip end}
        LUA_STATE_MSGSKIP='MSGSKIP'
        -- Original511773..51179A registers5C6F08, a double1e-6.
        LUA_SKIPSPEED_NONE=0.000001
        LUA_PARAM_COLOR='COLOR'; LUA_PARAM_POS='POS'
        LUA_EFFECT_OPACITY='OPACITY'; LUA_EFFECT_POS='POS'
        g_windowID=0; g_messageWindowType=0
        g_MSWTxtPos={x=195,y=570}; g_MSWTxtPosN={x=0,y=0}
        g_MSWNamePos={x=275,y=526}
        menu={MenuInf={enabled=true,effect=false}, MswPos={x=0,y=524,move=0}}
        function menu:nameWindowVisible(show) assert(show==false);close_name=true end
        function menu:setButtonActive() end
        function menu:HopOne() end
        function menu:windowOpenTips() end
    "#).set_environment(env.clone()).exec().map_err(|e| e.to_string())?;
    lua.load(&callback)
        .set_name("@LegacyGame.lua:15.window")
        .set_environment(env.clone())
        .set_mode(ChunkMode::Binary)
        .into_function()
        .and_then(|f| f.call::<()>((env.get::<Table>("menu")?, immediate)))
        .map_err(|e| e.to_string())?;
    let tracks = env
        .get::<Table>("tracks")
        .map_err(|e| e.to_string())?
        .sequence_values::<Table>()
        .map(|row| {
            let row = row.map_err(|e| e.to_string())?;
            let duration: f64 = row.get("duration").map_err(|e| e.to_string())?;
            // Original4FF5D0 converts the Lua double through580B40 (nearest).
            Ok(WindowTrack {
                layer: row.get("layer").map_err(|e| e.to_string())?,
                from: row.get("from").map_err(|e| e.to_string())?,
                to: row.get("to").map_err(|e| e.to_string())?,
                duration_ms: duration.round() as u32,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(WindowPlan {
        open,
        tracks,
        close_name: env.get("close_name").map_err(|e| e.to_string())?,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowOpacity {
    pub layer: String,
    pub alpha: f32,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct ActiveTrack {
    layer: String,
    value: f32,
    scalar: OneShotAnimationScalar,
}

/// WndDisp's linear opacity tracks use the existing native427F10/427F70 clock.
/// No input, waiting record or script completion is implied by this controller.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct WindowController {
    open: bool,
    active: bool,
    tracks: Vec<ActiveTrack>,
}

impl WindowController {
    pub fn new(plan: &WindowPlan, first_tick_cap: u32) -> Self {
        Self {
            open: plan.open,
            active: !plan.tracks.is_empty(),
            tracks: plan
                .tracks
                .iter()
                .map(|track| ActiveTrack {
                    layer: track.layer.clone(),
                    value: track.from,
                    scalar: OneShotAnimationScalar::new(
                        AnimationCurve::Linear,
                        track.to - track.from,
                        track.duration_ms,
                        0,
                        first_tick_cap,
                    ),
                })
                .collect(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn frame(&self) -> Vec<WindowOpacity> {
        let mut frame: Vec<_> = self
            .tracks
            .iter()
            .map(|track| WindowOpacity {
                layer: track.layer.clone(),
                alpha: track.value,
            })
            .collect();
        // Original15.1 only restores layer colors when MenuInf.enabled=true.
        // Closing EndJob does nothing; preserve native f32 addition residue.
        if self.open && !self.active {
            frame.push(WindowOpacity {
                layer: "MsgFace".into(),
                alpha: 1.0,
            });
        }
        frame
    }

    pub fn advance(&mut self, delta_ms: u32) -> Vec<WindowOpacity> {
        if self.active {
            self.active = false;
            for track in &mut self.tracks {
                track.value += track.scalar.advance(delta_ms);
                self.active |= track.scalar.phase() != TransitionClockPhase::Finished;
            }
            if self.open && !self.active {
                for track in &mut self.tracks {
                    track.value = 1.0;
                }
            }
        }
        self.frame()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(open: bool, duration_ms: u32) -> WindowPlan {
        WindowPlan {
            open,
            close_name: !open,
            tracks: vec![WindowTrack {
                layer: "Msg01".into(),
                from: if open { 0.0 } else { 1.0 },
                to: if open { 1.0 } else { 0.0 },
                duration_ms,
            }],
        }
    }

    #[test]
    fn native_200ms_close_has_thirteen_ticks_and_keeps_f32_residue() {
        let mut controller = WindowController::new(&fixture(false, 200), 16);
        assert_eq!(controller.frame()[0].alpha, 1.0);
        for _ in 0..12 {
            controller.advance(16);
            assert!(controller.is_active());
        }
        assert_eq!(controller.frame()[0].alpha.to_bits(), 0x3d23d718);
        controller.advance(16);
        assert!(!controller.is_active());
        assert_eq!(controller.frame()[0].alpha.to_bits(), 0x33000000);
    }

    #[test]
    fn zero_duration_still_needs_a_native_tick_and_open_restores_face() {
        let mut controller = WindowController::new(&fixture(true, 0), 16);
        controller.advance(0);
        assert!(controller.is_active());
        let frame = controller.advance(16);
        assert!(!controller.is_active());
        assert_eq!(
            frame,
            vec![
                WindowOpacity {
                    layer: "Msg01".into(),
                    alpha: 1.0
                },
                WindowOpacity {
                    layer: "MsgFace".into(),
                    alpha: 1.0
                }
            ]
        );
    }

    #[test]
    fn unknown_layout_fails_before_reading_resources() {
        assert!(
            plan_with_layout(Path::new("missing"), false, false, false, 0, 1)
                .unwrap_err()
                .contains("move_y=1")
        );
    }

    #[test]
    #[ignore = "Requires the locally licensed original Script.arc"]
    fn original_window_callbacks_produce_native_layer_plans() {
        let root = std::env::var("ADVHD_WINDOW_RESOURCE_ROOT").unwrap();
        for open in [false, true] {
            for immediate in [false, true] {
                for skip in [false, true] {
                    let plan = plan(Path::new(&root), open, immediate, skip).unwrap();
                    assert_eq!(plan.close_name, !open);
                    assert_eq!(
                        plan.tracks
                            .iter()
                            .map(|t| t.layer.as_str())
                            .collect::<Vec<_>>(),
                        vec!["Msg01", "MsgMenu01", "Txt01"]
                    );
                    assert!(plan
                        .tracks
                        .iter()
                        .all(|t| t.duration_ms == if immediate || skip { 0 } else { 200 }));
                }
            }
        }
    }
}
