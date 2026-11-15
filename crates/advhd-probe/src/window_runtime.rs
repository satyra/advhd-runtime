use crate::lua_window::{self, WindowController, WindowPlan};
use std::path::Path;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct WindowRuntime {
    pub open: bool,
    pub alphas: [f32; 5],
    pub close_name: bool,
    controller: Option<WindowController>,
    plans: Vec<WindowPlan>,
}
impl WindowRuntime {
    pub fn load(root: &Path) -> Result<Self, String> {
        let mut plans = Vec::new();
        for open in [false, true] {
            for immediate in [false, true] {
                plans.push(lua_window::plan(root, open, immediate, false)?);
            }
        }
        Ok(Self {
            open: false,
            alphas: [1.0; 5],
            close_name: false,
            controller: None,
            plans,
        })
    }
    pub fn active(&self) -> bool {
        self.controller
            .as_ref()
            .is_some_and(WindowController::is_active)
    }
    pub fn apply(&mut self, open: bool, immediate: bool) -> bool {
        if self.open == open {
            return false;
        }
        self.open = open;
        let plan = &self.plans[usize::from(open) * 2 + usize::from(immediate)];
        self.close_name = plan.close_name;
        let controller = WindowController::new(plan, 16);
        let frame = controller.frame();
        self.controller = Some(controller);
        self.set_frame(frame);
        true
    }
    pub fn advance(&mut self, delta: u32) -> bool {
        if !self.active() {
            return false;
        }
        let frame = self.controller.as_mut().unwrap().advance(delta);
        self.set_frame(frame);
        true
    }
    fn set_frame(&mut self, frame: Vec<lua_window::WindowOpacity>) {
        for p in frame {
            let i = match p.layer.as_str() {
                "Msg01" => 0,
                "MsgMenu01" => 1,
                "Txt01" => 2,
                "Name01" => 3,
                "MsgFace" => 4,
                _ => unreachable!("validated original window layer"),
            };
            self.alphas[i] = p.alpha;
        }
    }
    pub fn blocks(&self, opcode: u8) -> bool {
        self.active()
            && (matches!(opcode, 0x0f | 0x14 | 0x15 | 0x19 | 0x1d)
                || self.open && matches!(opcode, 0x1a | 0x1b | 0xfa | 0x28 | 0x81))
    }
}
