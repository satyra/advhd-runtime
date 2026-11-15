# 开场 PC396 的属性动画输入与异步转场

2026-11-15，限定已校验 AdvHD 1.9.9.10 样本。修复共享 VM 的已验证输入组合，不通过 Android 忽略异常或隐藏点击绕过。

## 原问题和参数

本机 `round121/device/round121-baseline-opening/device.log` 记录：用户可点击的 B106 之后，在 B396 投递真实动画输入 id0，旧 VM 返回 `UnsupportedInputContext { pc: 396, context: "transition" }`。自然等待可以通过，但合法点击会终止会话。

原 `AdvHD.cmv` 中 CO_01 的相关指令按现有解码契约独立回读：

- PC237：65，effect38、style0、primary原 f32 `0x3e99999a`（0.3秒）、secondary0、mode0、空资源。异步转场仍可活动。
- PC323：47，直接名称 st01/effect01，group1、curve2、indirect mask C0，原 f32 参数 [5,6,0,0]，duration `0x3ecccccd`（0.4秒）、repeat0、delay0。前两值通过数值变量间接读取，不把原值5/6当作位移。
- PC376：48，同层同名、repeat override0、mode2、flag0、空 callback。
- PC396：57，直接名称 st01、i16 history limit0。

结构解码与输入行为分别验证。原资源、解码完整脚本和商业程序仅保留在本机。

## 原码输入证据

本机 `D:/codex/analysis/round121/position-input-transition-oracle.py/json` 复用 round98 原码 harness，先核对 EXE SHA256 `f3826cfc878aec4fee75b624fd8b04245e5bd26b915f6ca78836dfa8ae9c59b1`。实际执行原 490750/423C30/45F3B0 建立 group1、curve2、400ms、mode2 属性等待；原 47283D/472767 消费空 type0 手势，423EE0 请求完成，424050 推进属性控制器；独立原 427EC0/427F10/427F70 建立和推进300ms转场clock。

实验明确使用合成 resolved 位移 [160,20,0,0]，不冒充原脚本变量5/6的实际值。转场scene索引设38，未执行原D3D效果。资源、字符串、分配和数学替身继承既有harness，43F910仅替换为原队列布局的追加sink；原事件消费者运行至473A6D队列空，未执行后续57或OS窗口。

两个控制器推进100ms后点击，属性位置、下一PC396以及转场17个clock字段均不变。下一属性帧才到 [160,20,0] 并唯一产生type5；点击和该属性更新均不产生type6。转场继续按原clock自然到299ms，再1ms完成。由此放行该组合的属性输入，不强制完成转场或推进脚本PC。

## Runtime 范围

保留已有 IYO effect22 缩放组合，并新增 effect38/style0/0.3秒/secondary0/mode0 下的单普通属性等待：仅group1的两个位置通道、单段curve2/400ms/delay0、无整轮重播，48须repeat override0/mode2/flag0/空callback，随后同层57 limit0。按现有原生登记顺序设置finish请求，后续逻辑帧和type5完成才释放等待。

阻塞转场、不同效果或时长、不同curve、非零重播或history，以及既有未验证timer/PNA/多属性/窗口/capture/shake交叉条件继续在改状态前明确报错。没有改存档版本、journal事件编码或Android点击分发。

## 回归

- 原资源定向测试 `crates/advhd-probe/tests/real_opening_transition_input.rs`：实际从CO_01入口运行，点击B106和B396，首次正文到PC2278且完整帧尺寸1280×720。修复前稳定复现同一transition错误，修复后通过。原日志为本机 `opening-position-input-red.log` 与 `opening-position-input-green.log`。
- VM合成回归断言点击当下PC、转场进度、位置及等待不变；下一帧位置完成、type5消费和转场299→300自然完成；点击后的VM/scene clone保持同一行为。参数反例保留原拒绝及状态不变。
- animation_session单测32项通过，证据 `D:/codex/analysis/round121/opening-position-input-vm.log`。设备验收由主任务另行记录，本节不将CPU结果冒称设备结果。
